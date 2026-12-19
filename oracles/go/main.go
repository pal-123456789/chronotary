// Command oracles/go reads MOD-00 §8.3 query JSONL from stdin and writes the
// robfig/cron v3.0.1 answer JSONL to stdout, with one manifest line first.
package main

import (
	"bufio"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	cron "github.com/robfig/cron/v3"
)

const (
	oracleID = "robfig-v3.0.1"
	version  = "v3.0.1"
	script   = "oracles/go/main.go"
)

type query struct {
	Qid    string   `json:"qid"`
	Expr   string   `json:"expr"`
	Zone   string   `json:"zone"`
	Op     string   `json:"op"`
	From   *string  `json:"from"`
	N      *int     `json:"n"`
	Probes []string `json:"probes"`
}

type manifest struct {
	V             int    `json:"v"`
	Kind          string `json:"kind"`
	Oracle        string `json:"oracle"`
	OracleVersion string `json:"oracle_version"`
	Runtime       string `json:"runtime"`
	OracleTzdata  string `json:"oracle_tzdata"`
	Script        string `json:"script"`
	ScriptSHA256  string `json:"script_sha256"`
	QueriesSHA256 string `json:"queries_sha256"`
	GeneratedUTC  string `json:"generated_utc"`
}

type answer struct {
	V            int     `json:"v"`
	Kind         string  `json:"kind"`
	Qid          string  `json:"qid"`
	Oracle       string  `json:"oracle"`
	Status       string  `json:"status"`
	Result       any     `json:"result"`
	Local        any     `json:"local"`
	Err          *string `json:"err"`
	OracleTzdata string  `json:"oracle_tzdata"`
	PrevStatus   string  `json:"prev_status,omitempty"`
	MatchKind    string  `json:"match_kind,omitempty"`
}

func main() {
	input, err := io.ReadAll(os.Stdin)
	if err != nil {
		fmt.Fprintf(os.Stderr, "read stdin: %v\n", err)
		os.Exit(1)
	}
	tzdata := tzdataVersion()
	out := bufio.NewWriter(os.Stdout)
	enc := json.NewEncoder(out)
	enc.SetEscapeHTML(false)
	header := manifest{
		V:             1,
		Kind:          "manifest",
		Oracle:        oracleID,
		OracleVersion: version,
		Runtime:       runtimeVersion(),
		OracleTzdata:  tzdata,
		Script:        script,
		ScriptSHA256:  scriptSHA256(),
		QueriesSHA256: sha256Hex(input),
		GeneratedUTC:  time.Now().UTC().Format(time.RFC3339),
	}
	if err := enc.Encode(header); err != nil {
		fmt.Fprintf(os.Stderr, "write manifest: %v\n", err)
		os.Exit(1)
	}
	for _, line := range strings.Split(string(input), "\n") {
		line = strings.TrimSpace(strings.TrimSuffix(line, "\r"))
		if line == "" {
			continue
		}
		var q query
		if err := json.Unmarshal([]byte(line), &q); err != nil {
			rec := failureAnswer("", "crashed", fmt.Sprintf("bad query JSON: %v", err), tzdata)
			_ = enc.Encode(rec)
			continue
		}
		rec := answerQuery(q, tzdata)
		if err := enc.Encode(rec); err != nil {
			fmt.Fprintf(os.Stderr, "write answer: %v\n", err)
			os.Exit(1)
		}
	}
	if err := out.Flush(); err != nil {
		fmt.Fprintf(os.Stderr, "flush: %v\n", err)
		os.Exit(1)
	}
}

func runtimeVersion() string {
	return fmt.Sprintf("%s %s/%s", runtime.Version(), runtime.GOOS, runtime.GOARCH)
}

func tzdataVersion() string {
	if value := os.Getenv("ORACLE_TZDATA"); value != "" {
		return value
	}
	path := filepath.Join(runtime.GOROOT(), "lib", "time", "update.bash")
	data, err := os.ReadFile(path)
	if err == nil {
		for _, line := range strings.Split(string(data), "\n") {
			if strings.HasPrefix(line, "CODE=") {
				return strings.TrimSpace(strings.TrimPrefix(line, "CODE="))
			}
		}
	}
	return "unknown"
}

func scriptSHA256() string {
	if value := os.Getenv("ORACLE_SCRIPT_SHA256"); value != "" {
		return value
	}
	for _, candidate := range []string{script, filepath.Join("..", "..", script)} {
		data, err := os.ReadFile(candidate)
		if err == nil {
			return sha256Hex(data)
		}
	}
	return "unknown"
}

func sha256Hex(data []byte) string {
	sum := sha256.Sum256(data)
	return hex.EncodeToString(sum[:])
}

func answerQuery(q query, tzdata string) (rec answer) {
	defer func() {
		if recovered := recover(); recovered != nil {
			rec = failureAnswer(q.Qid, "crashed", fmt.Sprintf("panic: %v", recovered), tzdata)
		}
	}()
	n := 1
	if q.N != nil {
		n = *q.N
		if n < 0 {
			n = 0
		}
	}
	schedule, parseErr := parseSchedule(q)
	if parseErr != nil {
		return failureAnswer(q.Qid, "parse_error", parseErr.Error(), tzdata)
	}
	switch q.Op {
	case "parse":
		return okAnswer(q.Qid, []string{}, []string{}, tzdata)
	case "prev":
		rec := failureAnswer(q.Qid, "ok", "", tzdata)
		rec.Result = nil
		rec.Local = nil
		rec.PrevStatus = "unsupported"
		return rec
	case "next", "":
		return nextAnswer(q, schedule, n, tzdata)
	case "match":
		return matchAnswer(q, schedule, tzdata)
	default:
		return failureAnswer(q.Qid, "crashed", fmt.Sprintf("unknown op %q", q.Op), tzdata)
	}
}

func parseSchedule(q query) (schedule cron.Schedule, err error) {
	defer func() {
		if recovered := recover(); recovered != nil {
			schedule = nil
			err = fmt.Errorf("panic: %v", recovered)
		}
	}()
	return cron.ParseStandard("TZ=" + q.Zone + " " + q.Expr)
}

func nextAnswer(q query, schedule cron.Schedule, n int, tzdata string) answer {
	if q.From == nil {
		return failureAnswer(q.Qid, "crashed", "next query without from", tzdata)
	}
	anchor, err := time.Parse(time.RFC3339, *q.From)
	if err != nil {
		return failureAnswer(q.Qid, "parse_error", fmt.Sprintf("bad from: %v", err), tzdata)
	}
	location, err := time.LoadLocation(q.Zone)
	if err != nil {
		return failureAnswer(q.Qid, "parse_error", fmt.Sprintf("bad zone: %v", err), tzdata)
	}
	status := "ok"
	results := make([]string, 0, n)
	locals := make([]string, 0, n)
	instant := anchor.UTC()
	for range n {
		instant = schedule.Next(instant)
		if instant.IsZero() {
			status = "no_result"
			break
		}
		results = append(results, formatUTC(instant))
		locals = append(locals, formatLocal(instant, location))
	}
	rec := okAnswer(q.Qid, results, locals, tzdata)
	rec.Status = status
	return rec
}

func matchAnswer(q query, schedule cron.Schedule, tzdata string) answer {
	matches := make([]bool, 0, len(q.Probes))
	for _, probe := range q.Probes {
		instant, err := time.Parse(time.RFC3339, probe)
		if err != nil {
			return failureAnswer(q.Qid, "parse_error", fmt.Sprintf("bad probe: %v", err), tzdata)
		}
		next := schedule.Next(time.Unix(instant.Unix()-1, 0).UTC())
		matches = append(matches, !next.IsZero() && next.Unix() == instant.Unix())
	}
	rec := okAnswer(q.Qid, matches, []string{}, tzdata)
	rec.MatchKind = "derived"
	return rec
}

func okAnswer(qid string, result any, local any, tzdata string) answer {
	return answer{
		V:            1,
		Kind:         "answer",
		Qid:          qid,
		Oracle:       oracleID,
		Status:       "ok",
		Result:       result,
		Local:        local,
		Err:          nil,
		OracleTzdata: tzdata,
	}
}

func failureAnswer(qid, status, message, tzdata string) answer {
	var errValue *string
	if message != "" {
		clean := asciiLimit(message, 200)
		errValue = &clean
	}
	return answer{
		V:            1,
		Kind:         "answer",
		Qid:          qid,
		Oracle:       oracleID,
		Status:       status,
		Result:       nil,
		Local:        nil,
		Err:          errValue,
		OracleTzdata: tzdata,
	}
}

func asciiLimit(value string, limit int) string {
	var out strings.Builder
	for _, runeValue := range value {
		if out.Len() >= limit {
			break
		}
		if runeValue >= 0x20 && runeValue < 0x7f {
			out.WriteRune(runeValue)
		} else {
			out.WriteByte('?')
		}
	}
	return out.String()
}

func formatUTC(instant time.Time) string {
	return instant.UTC().Format("2006-01-02T15:04:05Z")
}

func formatLocal(instant time.Time, location *time.Location) string {
	return instant.In(location).Format("2006-01-02T15:04:05-07:00")
}
