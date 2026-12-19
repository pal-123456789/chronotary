import org.quartz.CronExpression;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.text.ParseException;
import java.time.Instant;
import java.time.ZoneId;
import java.time.ZoneOffset;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.time.zone.ZoneRulesProvider;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;

/**
 * Foreign oracle harness for Quartz 2.5.2. It reads MOD-00 section 8.3 query
 * JSONL (a tab-separated fallback is accepted) and writes one manifest line
 * followed by one answer line per query. One bad query never ends the run.
 */
public final class QuartzOracle {
    private static final String ORACLE = "quartz-2.5.2";
    private static final String VERSION = "2.5.2";
    private static final String SCRIPT = "oracles/java/QuartzOracle.java";
    private static final DateTimeFormatter UTC_FORMAT =
            DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.ROOT).withZone(ZoneOffset.UTC);
    private static final DateTimeFormatter LOCAL_FORMAT =
            DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ssxxx", Locale.ROOT);

    private QuartzOracle() {
    }

    public static void main(String[] args) throws Exception {
        byte[] input = System.in.readAllBytes();
        String text = new String(input, StandardCharsets.UTF_8);
        String tzdb = ZoneRulesProvider.getVersions("UTC").lastKey();
        String runtime = "Java " + System.getProperty("java.version") + " "
                + System.getProperty("java.vendor");
        StringBuilder output = new StringBuilder();
        output.append(manifest(runtime, tzdb, sha256(input))).append('\n');
        for (String raw : text.split("\n", -1)) {
            String line = raw.endsWith("\r") ? raw.substring(0, raw.length() - 1) : raw;
            if (line.trim().isEmpty()) {
                continue;
            }
            try {
                Map<String, Object> query = line.stripLeading().startsWith("{")
                        ? asMap(new JsonParser(line).parse())
                        : parseTsv(line);
                output.append(process(query, tzdb)).append('\n');
            } catch (Throwable error) {
                output.append(failure("", "crashed", "bad query: " + error, tzdb)).append('\n');
            }
        }
        System.out.print(output);
    }

    private static String process(Map<String, Object> query, String tzdb) {
        String qid = stringValue(query.get("qid"), "");
        String expr = stringValue(query.get("expr"), "");
        String zone = stringValue(query.get("zone"), "");
        String op = stringValue(query.get("op"), "");
        int n = (int) longValue(query.get("n"), 1);
        if (n < 0) {
            n = 0;
        }
        ZoneId zoneId;
        try {
            zoneId = ZoneId.of(zone);
        } catch (Throwable error) {
            return failure(qid, "parse_error", "bad zone: " + error.getMessage(), tzdb);
        }
        CronExpression expression;
        try {
            expression = new CronExpression(expr);
            expression.setTimeZone(TimeZone.getTimeZone(zoneId));
        } catch (ParseException error) {
            return failure(qid, "parse_error", error.toString(), tzdb);
        } catch (Throwable error) {
            return failure(qid, "crashed", error.toString(), tzdb);
        }
        try {
            if (op.equals("parse")) {
                return success(qid, "ok", new ArrayList<>(), new ArrayList<>(), tzdb, null, null);
            }
            if (op.equals("prev")) {
                return previous(qid, expression, zoneId, query, n, tzdb);
            }
            if (op.isEmpty() || op.equals("next")) {
                return following(qid, expression, zoneId, query, n, tzdb);
            }
            if (op.equals("match")) {
                return matches(qid, expression, query, tzdb);
            }
            return failure(qid, "crashed", "unknown op " + op, tzdb);
        } catch (Throwable error) {
            return failure(qid, "crashed", error.toString(), tzdb);
        }
    }

    private static String following(String qid, CronExpression expression, ZoneId zone,
                                    Map<String, Object> query, int n, String tzdb) {
        Instant anchor;
        try {
            anchor = anchor(query.get("from"));
        } catch (Throwable error) {
            return failure(qid, "parse_error", "bad from: " + error.getMessage(), tzdb);
        }
        List<String> utc = new ArrayList<>();
        List<String> local = new ArrayList<>();
        String status = "ok";
        java.util.Date date = java.util.Date.from(anchor);
        for (int i = 0; i < n; i++) {
            date = expression.getTimeAfter(date);
            if (date == null) {
                status = "no_result";
                break;
            }
            utc.add(UTC_FORMAT.format(date.toInstant()));
            local.add(localFormat(date, zone));
        }
        return success(qid, status, utc, local, tzdb, null, null);
    }

    private static String previous(String qid, CronExpression expression, ZoneId zone,
                                   Map<String, Object> query, int n, String tzdb) {
        Instant anchor;
        try {
            anchor = anchor(query.get("from"));
        } catch (Throwable error) {
            return failure(qid, "parse_error", "bad from: " + error.getMessage(), tzdb);
        }
        List<String> utc = new ArrayList<>();
        List<String> local = new ArrayList<>();
        String status = "ok";
        java.util.Date date = java.util.Date.from(anchor);
        for (int i = 0; i < n; i++) {
            date = expression.getTimeBefore(date);
            if (date == null) {
                status = "no_result";
                break;
            }
            utc.add(UTC_FORMAT.format(date.toInstant()));
            local.add(localFormat(date, zone));
        }
        return success(qid, status, utc, local, tzdb, "derived", null);
    }

    private static String matches(String qid, CronExpression expression,
                                  Map<String, Object> query, String tzdb) {
        List<Boolean> answers = new ArrayList<>();
        Object rawProbes = query.get("probes");
        if (!(rawProbes instanceof List<?> probes)) {
            return failure(qid, "crashed", "match query without probes", tzdb);
        }
        try {
            for (Object probe : probes) {
                Instant instant = anchor(probe);
                answers.add(expression.isSatisfiedBy(java.util.Date.from(instant)));
            }
        } catch (Throwable error) {
            return failure(qid, "parse_error", "bad probe: " + error.getMessage(), tzdb);
        }
        return success(qid, "ok", answers, new ArrayList<>(), tzdb, null, "native");
    }

    private static String localFormat(java.util.Date date, ZoneId zone) {
        ZonedDateTime zoned = date.toInstant().atZone(zone);
        return zoned.format(LOCAL_FORMAT);
    }

    private static Instant anchor(Object value) {
        if (value instanceof Number number) {
            return Instant.ofEpochSecond(number.longValue());
        }
        String text = String.valueOf(value);
        if (text.matches("-?[0-9]+")) {
            return Instant.ofEpochSecond(Long.parseLong(text));
        }
        return Instant.parse(text);
    }

    private static Map<String, Object> parseTsv(String line) {
        String[] fields = line.split("\t", -1);
        if (fields.length < 4) {
            throw new IllegalArgumentException("TSV needs qid, expr, zone, from");
        }
        Map<String, Object> query = new LinkedHashMap<>();
        query.put("qid", fields[0]);
        query.put("expr", fields[1]);
        query.put("zone", fields[2]);
        query.put("from", fields[3]);
        long n = fields.length > 4 && !fields[4].isEmpty() ? Long.parseLong(fields[4]) : 1;
        query.put("n", n);
        List<String> probes = new ArrayList<>();
        if (fields.length > 5 && !fields[5].isEmpty()) {
            for (String probe : fields[5].split(",", -1)) {
                if (!probe.isEmpty()) {
                    probes.add(probe);
                }
            }
        }
        query.put("probes", probes);
        String op = fields.length > 6 && !fields[6].isEmpty()
                ? fields[6] : (probes.isEmpty() ? (n == 0 ? "parse" : "next") : "match");
        query.put("op", op);
        return query;
    }

    private static Map<String, Object> asMap(Object value) {
        if (value instanceof Map<?, ?> map) {
            Map<String, Object> result = new LinkedHashMap<>();
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                result.put(String.valueOf(entry.getKey()), entry.getValue());
            }
            return result;
        }
        throw new IllegalArgumentException("query is not a JSON object");
    }

    private static String stringValue(Object value, String fallback) {
        return value == null ? fallback : String.valueOf(value);
    }

    private static long longValue(Object value, long fallback) {
        if (value instanceof Number number) {
            return number.longValue();
        }
        if (value instanceof String text && !text.isEmpty()) {
            return Long.parseLong(text);
        }
        return fallback;
    }

    private static String manifest(String runtime, String tzdb, String queriesSha) {
        StringBuilder out = new StringBuilder();
        out.append("{\"v\":1,\"kind\":\"manifest\"");
        out.append(",\"oracle\":").append(jsonString(ORACLE));
        out.append(",\"oracle_version\":").append(jsonString(VERSION));
        out.append(",\"runtime\":").append(jsonString(runtime));
        out.append(",\"oracle_tzdata\":").append(jsonString(tzdb));
        out.append(",\"script\":").append(jsonString(SCRIPT));
        out.append(",\"script_sha256\":").append(jsonString(scriptSha()));
        out.append(",\"queries_sha256\":").append(jsonString(queriesSha));
        out.append(",\"generated_utc\":")
                .append(jsonString(Instant.now().truncatedTo(java.time.temporal.ChronoUnit.SECONDS).toString()));
        out.append('}');
        return out.toString();
    }

    private static String success(String qid, String status, List<?> result,
                                  List<String> local, String tzdb, String prevKind, String matchKind) {
        StringBuilder out = new StringBuilder();
        out.append("{\"v\":1,\"kind\":\"answer\"");
        out.append(",\"qid\":").append(jsonString(qid));
        out.append(",\"oracle\":").append(jsonString(ORACLE));
        out.append(",\"status\":").append(jsonString(status));
        out.append(",\"result\":").append(array(result));
        out.append(",\"local\":").append(array(local));
        out.append(",\"err\":null");
        out.append(",\"oracle_tzdata\":").append(jsonString(tzdb));
        if (prevKind != null) {
            out.append(",\"prev_kind\":").append(jsonString(prevKind));
        }
        if (matchKind != null) {
            out.append(",\"match_kind\":").append(jsonString(matchKind));
        }
        out.append('}');
        return out.toString();
    }

    private static String failure(String qid, String status, String message, String tzdb) {
        StringBuilder out = new StringBuilder();
        out.append("{\"v\":1,\"kind\":\"answer\"");
        out.append(",\"qid\":").append(jsonString(qid));
        out.append(",\"oracle\":").append(jsonString(ORACLE));
        out.append(",\"status\":").append(jsonString(status));
        out.append(",\"result\":null,\"local\":null");
        out.append(",\"err\":").append(jsonString(asciiLimit(message, 200)));
        out.append(",\"oracle_tzdata\":").append(jsonString(tzdb));
        out.append('}');
        return out.toString();
    }

    private static String array(List<?> values) {
        StringBuilder out = new StringBuilder("[");
        for (int i = 0; i < values.size(); i++) {
            if (i > 0) {
                out.append(',');
            }
            Object value = values.get(i);
            if (value instanceof Boolean || value instanceof Number) {
                out.append(value);
            } else {
                out.append(jsonString(String.valueOf(value)));
            }
        }
        return out.append(']').toString();
    }

    private static String asciiLimit(String value, int limit) {
        String text = value == null ? "" : value;
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < text.length() && out.length() < limit; i++) {
            char ch = text.charAt(i);
            out.append(ch >= 0x20 && ch < 0x7f ? ch : '?');
        }
        return out.toString();
    }

    private static String jsonString(String value) {
        StringBuilder out = new StringBuilder("\"");
        String text = value == null ? "" : value;
        for (int i = 0; i < text.length(); i++) {
            char ch = text.charAt(i);
            switch (ch) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                default -> {
                    if (ch < 0x20 || ch > 0x7e) {
                        out.append(String.format(Locale.ROOT, "\\u%04x", (int) ch));
                    } else {
                        out.append(ch);
                    }
                }
            }
        }
        return out.append('"').toString();
    }

    private static String scriptSha() {
        String fromEnv = System.getenv("ORACLE_SCRIPT_SHA256");
        if (fromEnv != null && !fromEnv.isEmpty()) {
            return fromEnv;
        }
        for (String candidate : new String[]{SCRIPT, "../../" + SCRIPT, "QuartzOracle.java"}) {
            try {
                if (Files.isRegularFile(Path.of(candidate))) {
                    return sha256(Files.readAllBytes(Path.of(candidate)));
                }
            } catch (Throwable ignored) {
                // Try the next location.
            }
        }
        return "unknown";
    }

    private static String sha256(byte[] data) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            byte[] hash = digest.digest(data);
            StringBuilder out = new StringBuilder();
            for (byte value : hash) {
                out.append(String.format(Locale.ROOT, "%02x", value & 0xff));
            }
            return out.toString();
        } catch (Throwable error) {
            return "unknown";
        }
    }

    /** A deliberately small JSON reader for the query fields; it handles no extensions. */
    private static final class JsonParser {
        private final String text;
        private int position;

        JsonParser(String text) {
            this.text = text;
        }

        Object parse() {
            Object value = value();
            skip();
            if (position != text.length()) {
                throw new IllegalArgumentException("trailing JSON");
            }
            return value;
        }

        private Object value() {
            skip();
            if (position >= text.length()) {
                throw new IllegalArgumentException("missing JSON value");
            }
            char ch = text.charAt(position);
            if (ch == '{') {
                return object();
            }
            if (ch == '[') {
                return array();
            }
            if (ch == '"') {
                return string();
            }
            if (text.startsWith("true", position)) {
                position += 4;
                return Boolean.TRUE;
            }
            if (text.startsWith("false", position)) {
                position += 5;
                return Boolean.FALSE;
            }
            if (text.startsWith("null", position)) {
                position += 4;
                return null;
            }
            return number();
        }

        private Map<String, Object> object() {
            Map<String, Object> map = new LinkedHashMap<>();
            position++;
            skip();
            if (peek('}')) {
                position++;
                return map;
            }
            while (true) {
                skip();
                String key = string();
                skip();
                expect(':');
                map.put(key, value());
                skip();
                if (peek('}')) {
                    position++;
                    return map;
                }
                expect(',');
            }
        }

        private List<Object> array() {
            List<Object> list = new ArrayList<>();
            position++;
            skip();
            if (peek(']')) {
                position++;
                return list;
            }
            while (true) {
                list.add(value());
                skip();
                if (peek(']')) {
                    position++;
                    return list;
                }
                expect(',');
            }
        }

        private String string() {
            expect('"');
            StringBuilder out = new StringBuilder();
            while (position < text.length()) {
                char ch = text.charAt(position++);
                if (ch == '"') {
                    return out.toString();
                }
                if (ch != '\\') {
                    out.append(ch);
                    continue;
                }
                char escaped = text.charAt(position++);
                switch (escaped) {
                    case '"' -> out.append('"');
                    case '\\' -> out.append('\\');
                    case '/' -> out.append('/');
                    case 'b' -> out.append('\b');
                    case 'f' -> out.append('\f');
                    case 'n' -> out.append('\n');
                    case 'r' -> out.append('\r');
                    case 't' -> out.append('\t');
                    case 'u' -> {
                        out.append((char) Integer.parseInt(text.substring(position, position + 4), 16));
                        position += 4;
                    }
                    default -> throw new IllegalArgumentException("bad JSON escape");
                }
            }
            throw new IllegalArgumentException("unterminated JSON string");
        }

        private Object number() {
            int start = position;
            while (position < text.length()) {
                char ch = text.charAt(position);
                if ((ch >= '0' && ch <= '9') || ch == '-' || ch == '+' || ch == '.' || ch == 'e'
                        || ch == 'E') {
                    position++;
                } else {
                    break;
                }
            }
            if (start == position) {
                throw new IllegalArgumentException("bad JSON token");
            }
            String token = text.substring(start, position);
            if (token.indexOf('.') < 0 && token.indexOf('e') < 0 && token.indexOf('E') < 0) {
                return Long.parseLong(token);
            }
            return Double.parseDouble(token);
        }

        private void skip() {
            while (position < text.length() && Character.isWhitespace(text.charAt(position))) {
                position++;
            }
        }

        private boolean peek(char expected) {
            return position < text.length() && text.charAt(position) == expected;
        }

        private void expect(char expected) {
            if (!peek(expected)) {
                throw new IllegalArgumentException("expected " + expected);
            }
            position++;
        }
    }
}
