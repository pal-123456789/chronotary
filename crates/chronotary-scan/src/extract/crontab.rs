//! Crontab line classification per cronie.

use chronotary_core::{
    Dialect, Limits, ParseOptions, Runtime, ZoneSource, ZoneSpec, escape_for_display, lookup, parse,
};

use crate::extract::{Extracted, Extraction, QuoteStyle, RawSpan, detect_line_ending, file_name};
use crate::finding::FindingDraft;
use crate::meta::{LineEnding, SourceKind, SourceMeta};

/// A token and its byte range in a line.
struct Token {
    start: usize,
    end: usize,
    text: String,
}

/// Pending diagnostics for an invalid `CRON_TZ` that has not seen its first job yet.
struct PendingZone {
    line: u32,
    col: u32,
    value: String,
    hint: String,
    width: u32,
}

/// Extract schedules from one crontab with the default settings.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "INVARIANT: the extraction signature is exercised by unit tests"
    )
)]
pub(crate) fn extract_crontab(bytes: &str, rel: &str, system_tab: bool) -> Vec<Extracted> {
    extract_crontab_inner(bytes, rel, system_tab).schedules
}

/// Extract schedules and findings from one crontab.
pub(crate) fn extract_crontab_inner(bytes: &str, rel: &str, system_tab: bool) -> Extraction {
    extract_crontab_inner_runtime(bytes, rel, system_tab, Runtime::Cronie)
}

/// Extract schedules and findings from one crontab for a selected runtime.
pub(crate) fn extract_crontab_inner_runtime(
    bytes: &str,
    rel: &str,
    system_tab: bool,
    runtime: Runtime,
) -> Extraction {
    let bytes = bytes.strip_prefix('\u{feff}').unwrap_or(bytes);
    CrontabExtractor::new(bytes, rel, system_tab, runtime).run(bytes)
}

struct CrontabExtractor<'a> {
    rel: &'a str,
    system_tab: bool,
    runtime: Runtime,
    kind: SourceKind,
    line_ending: LineEnding,
    final_newline: bool,
    env: Vec<(String, String)>,
    zone: Option<ZoneSpec>,
    zone_source: ZoneSource,
    pending_zone: Option<PendingZone>,
    zone_invalid: bool,
}

impl<'a> CrontabExtractor<'a> {
    fn new(bytes: &str, rel: &'a str, system_tab: bool, runtime: Runtime) -> Self {
        let kind = if system_tab && is_cron_d(rel) {
            SourceKind::CronD
        } else {
            SourceKind::Crontab
        };
        Self {
            rel,
            system_tab,
            runtime,
            kind,
            line_ending: detect_line_ending(bytes),
            final_newline: bytes.ends_with('\n'),
            env: Vec::new(),
            zone: None,
            zone_source: ZoneSource::None,
            pending_zone: None,
            zone_invalid: false,
        }
    }

    fn run(mut self, bytes: &str) -> Extraction {
        let mut extraction = Extraction::default();
        let mut line_base = 0usize;
        for (index, raw_line) in bytes.split_inclusive('\n').enumerate() {
            let line_number = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
            let line = raw_line.strip_suffix('\n').unwrap_or(raw_line);
            let line = line.strip_suffix('\r').unwrap_or(line);
            let trimmed = line.trim_start_matches([' ', '\t']);
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                self.process_line(line_number, line, line_base, &mut extraction);
            }
            line_base = line_base.saturating_add(raw_line.len());
        }
        finalize_pending(&mut extraction, &mut self.pending_zone, None);
        extraction
    }

    fn process_line(
        &mut self,
        line_number: u32,
        line: &str,
        line_base: usize,
        extraction: &mut Extraction,
    ) {
        if let Some(env_line) = parse_env_line(line) {
            update_env(&mut self.env, &env_line.name, &env_line.value);
            if env_line.name == "CRON_TZ" {
                self.handle_cron_tz(&env_line, line, line_number, extraction);
            }
            return;
        }
        let entry = parse_entry(line, self.system_tab);
        // EC-SCAN-038: an unknown CRON_TZ makes cronie run every following job in UTC;
        // those entries are not linted until a later assignment gives a known zone.
        if self.zone_invalid {
            if self.pending_zone.is_some() {
                finalize_pending(extraction, &mut self.pending_zone, entry.time);
            }
            return;
        }
        self.push_entry(entry, line, line_number, line_base, extraction);
    }

    fn handle_cron_tz(
        &mut self,
        env_line: &EnvLine,
        line: &str,
        line_number: u32,
        extraction: &mut Extraction,
    ) {
        if self.runtime != Runtime::Cronie {
            // CIT-DEBIAN-03 / CIT-VIXIE-03: Debian and vixie4 do not read CRON_TZ;
            // the line stays in crontab_env for CP015 and scheduling uses the system zone.
            self.zone = None;
            self.zone_source = ZoneSource::None;
            self.zone_invalid = false;
            return;
        }
        finalize_pending(extraction, &mut self.pending_zone, None);
        // CIT-CRONIE-05: CRON_TZ applies to the entries that follow until changed
        // (cronie man/crontab.5 L184-188).
        self.zone_invalid = false;
        if env_line.value.is_empty() {
            self.zone = None;
            self.zone_source = ZoneSource::None;
            return;
        }
        match lookup(&env_line.value) {
            Ok((found, _)) => {
                self.zone = Some(found.spec().clone());
                self.zone_source = ZoneSource::CronTz;
            }
            Err(diagnostic) => {
                let hint = zone_hint(&diagnostic);
                let col = column_of(line, env_line.value_start);
                self.pending_zone = Some(PendingZone {
                    line: line_number,
                    col,
                    value: env_line.value.clone(),
                    hint,
                    width: crate::extract::utf16_width(&env_line.value),
                });
                self.zone = None;
                self.zone_source = ZoneSource::None;
                self.zone_invalid = true;
            }
        }
    }

    fn push_entry(
        &mut self,
        entry: ParsedEntry,
        line: &str,
        line_number: u32,
        line_base: usize,
        extraction: &mut Extraction,
    ) {
        let col = column_of(line, entry.start);
        // EC-SCAN-042: a five-field line without a command is ignored by cronie.
        if entry.missing_command {
            let end_col = col.saturating_add(crate::extract::utf16_width(&entry.expr));
            let mut draft = FindingDraft::at(
                "SC008",
                line_number,
                col,
                line_number,
                end_col.max(col.saturating_add(1)),
                "no command: cronie ignores this line".to_string(),
            );
            draft.dialect = Some(Dialect::Vixie);
            draft.runtime = Some(self.runtime);
            extraction.findings.push(draft);
            return;
        }
        let meta = SourceMeta {
            kind: self.kind,
            k8s_time_zone: None,
            k8s_deadline: None,
            k8s_concurrency_policy: None,
            crontab_env: self.env.clone(),
            timer_options: Vec::new(),
            line_ending: self.line_ending,
            final_newline: self.final_newline,
            file_name: file_name(self.rel),
            command: entry.command.clone(),
        };
        let expr_start = line_base.saturating_add(entry.start);
        let expr_end = expr_start.saturating_add(entry.expr.len());
        let raw = Some(RawSpan {
            start: expr_start,
            end: expr_end,
            style: QuoteStyle::CrontabFields,
            fields: entry
                .fields
                .iter()
                .map(|(start, end)| {
                    (
                        line_base.saturating_add(*start),
                        line_base.saturating_add(*end),
                    )
                })
                .collect(),
        });
        extraction.schedules.push(Extracted {
            expr: entry.expr,
            dialect: Dialect::Vixie,
            runtime: self.runtime,
            zone: self.zone.clone(),
            zone_source: self.zone_source,
            line: line_number,
            col_utf16: col,
            meta,
            notes: Vec::new(),
            name: None,
            command: entry.command,
            raw,
        });
    }
}

fn column_of(line: &str, byte_index: usize) -> u32 {
    u32::try_from(
        line.get(..byte_index)
            .map_or(0, |prefix| prefix.encode_utf16().count())
            .saturating_add(1),
    )
    .unwrap_or(1)
}

fn is_cron_d(rel: &str) -> bool {
    rel.rsplit_once('/')
        .and_then(|(parent, _)| parent.rsplit('/').next())
        .is_some_and(|name| name == "cron.d")
}

struct EnvLine {
    name: String,
    value: String,
    value_start: usize,
}

fn parse_env_line(line: &str) -> Option<EnvLine> {
    let bytes = line.as_bytes();
    let mut start = 0usize;
    while bytes
        .get(start)
        .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
    {
        start = start.saturating_add(1);
    }
    let equals = line.get(start..)?.find('=')?.saturating_add(start);
    let raw_name = line.get(start..equals)?.trim_end_matches([' ', '\t']);
    if raw_name.is_empty() || raw_name.bytes().any(|byte| byte == b' ' || byte == b'\t') {
        return None;
    }
    let mut value_start = equals.saturating_add(1);
    while bytes
        .get(value_start)
        .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
    {
        value_start = value_start.saturating_add(1);
    }
    let rest = line.get(value_start..).unwrap_or("");
    let end = rest.trim_end_matches([' ', '\t']);
    let (value, value_start) = if end.starts_with('"') || end.starts_with('\'') {
        let quote = end.chars().next().unwrap_or('"');
        if end.len() >= 2 && end.ends_with(quote) {
            (
                end.get(1..end.len().saturating_sub(1))
                    .unwrap_or("")
                    .to_string(),
                value_start.saturating_add(1),
            )
        } else {
            (end.to_string(), value_start)
        }
    } else {
        (end.to_string(), value_start)
    };
    Some(EnvLine {
        name: raw_name.to_string(),
        value,
        value_start,
    })
}

fn update_env(env: &mut Vec<(String, String)>, name: &str, value: &str) {
    if let Some(existing) = env.iter_mut().find(|(key, _)| key == name) {
        existing.1 = value.to_string();
    } else {
        env.push((name.to_string(), value.to_string()));
    }
}

fn zone_hint(diagnostic: &chronotary_core::Diagnostic) -> String {
    if let Some(hint) = diagnostic.hint.as_deref() {
        if let Some(start) = hint.find('`')
            && let Some(end) = hint
                .get(start.saturating_add(1)..)
                .and_then(|rest| rest.find('`'))
        {
            return hint
                .get(start.saturating_add(1)..start.saturating_add(1).saturating_add(end))
                .unwrap_or(hint)
                .to_string();
        }
        return hint.to_string();
    }
    "use an IANA name such as `America/New_York`".to_string()
}

fn finalize_pending(
    extraction: &mut Extraction,
    pending: &mut Option<PendingZone>,
    time: Option<(u8, u8)>,
) {
    let Some(pending) = pending.take() else {
        return;
    };
    let message = match time {
        Some((hour, minute)) => format!(
            "cronie does not report this: the job would run at {hour:02}:{minute:02} UTC; invalid CRON_TZ `{}`; hint: {}",
            escape_for_display(&pending.value),
            pending.hint
        ),
        None => format!(
            "cronie does not report this: the job would run in UTC; invalid CRON_TZ `{}`; hint: {}",
            escape_for_display(&pending.value),
            pending.hint
        ),
    };
    let mut draft = FindingDraft::at(
        "SC010",
        pending.line,
        pending.col,
        pending.line,
        pending
            .col
            .saturating_add(pending.width)
            .max(pending.col.saturating_add(1)),
        message,
    );
    draft.dialect = Some(Dialect::Vixie);
    draft.runtime = Some(Runtime::Cronie);
    extraction.findings.push(draft);
}

struct ParsedEntry {
    expr: String,
    start: usize,
    command: Option<String>,
    missing_command: bool,
    time: Option<(u8, u8)>,
    fields: Vec<(usize, usize)>,
}

fn token_ranges(tokens: &[Token], count: usize) -> Vec<(usize, usize)> {
    tokens
        .iter()
        .take(count)
        .map(|token| (token.start, token.end))
        .collect()
}

fn parse_entry(line: &str, system_tab: bool) -> ParsedEntry {
    let start = entry_start(line);
    let tokens = tokenize(line, start);
    if tokens
        .first()
        .is_some_and(|token| token.text.starts_with('@'))
    {
        return parse_macro(line, system_tab, start, &tokens);
    }
    parse_five(line, system_tab, start, &tokens)
}

fn entry_start(line: &str) -> usize {
    // EC-SCAN-041: cronie accepts a leading `-` (or `-n`/`-q`) on a system tab and
    // treats the rest as the schedule, so the span starts at the minute.
    let bytes = line.as_bytes();
    let mut start = 0usize;
    while bytes
        .get(start)
        .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
    {
        start = start.saturating_add(1);
    }
    if bytes.get(start) == Some(&b'-') {
        let after = start.saturating_add(1);
        let rest = line.get(after..).unwrap_or("");
        let option = rest.starts_with("n ")
            || rest.starts_with("n\t")
            || rest.starts_with("q ")
            || rest.starts_with("q\t");
        start = if option {
            after.saturating_add(1)
        } else {
            after
        };
        while bytes
            .get(start)
            .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
        {
            start = start.saturating_add(1);
        }
    }
    start
}

fn parse_macro(
    line: &str,
    system_tab: bool,
    fallback_start: usize,
    tokens: &[Token],
) -> ParsedEntry {
    let Some(first) = tokens.first() else {
        return ParsedEntry {
            expr: String::new(),
            start: fallback_start,
            command: None,
            missing_command: true,
            time: None,
            fields: Vec::new(),
        };
    };
    let expr = line.get(first.start..first.end).unwrap_or("").to_string();
    let missing = if system_tab {
        tokens.len() < 3
    } else {
        tokens.len() < 2
    };
    let command_index = if system_tab { 2 } else { 1 };
    let command = if missing {
        None
    } else {
        tokens
            .get(command_index)
            .and_then(|token| line.get(token.start..))
            .map(|text| text.trim_end_matches([' ', '\t']).to_string())
    };
    ParsedEntry {
        expr,
        start: first.start,
        command,
        missing_command: missing,
        time: None,
        fields: vec![(first.start, first.end)],
    }
}

fn parse_five(line: &str, system_tab: bool, start: usize, tokens: &[Token]) -> ParsedEntry {
    if tokens.len() < 5 {
        let expr = line
            .get(start..)
            .unwrap_or("")
            .trim_end_matches([' ', '\t'])
            .to_string();
        return ParsedEntry {
            expr,
            start,
            command: None,
            missing_command: false,
            time: field_time(tokens),
            fields: token_ranges(tokens, tokens.len()),
        };
    }
    let Some(first) = tokens.first() else {
        return ParsedEntry {
            expr: String::new(),
            start,
            command: None,
            missing_command: false,
            time: None,
            fields: Vec::new(),
        };
    };
    let five_end = tokens.get(4).map_or(line.len(), |token| token.end);
    let five_expr = line.get(first.start..five_end).unwrap_or("").to_string();
    if system_tab {
        parse_system_five(line, tokens, five_expr, first.start)
    } else {
        parse_user_five(line, tokens, five_expr, five_end, first.start)
    }
}

fn parse_system_five(line: &str, tokens: &[Token], five_expr: String, start: usize) -> ParsedEntry {
    let missing = tokens.len() < 7;
    let command = if missing {
        None
    } else {
        tokens
            .get(6)
            .and_then(|token| line.get(token.start..))
            .map(|text| text.trim_end_matches([' ', '\t']).to_string())
    };
    ParsedEntry {
        expr: five_expr,
        start,
        command,
        missing_command: missing,
        time: field_time(tokens),
        fields: token_ranges(tokens, 5),
    }
}

fn parse_user_five(
    line: &str,
    tokens: &[Token],
    five_expr: String,
    five_end: usize,
    start: usize,
) -> ParsedEntry {
    if tokens.len() == 5 {
        return ParsedEntry {
            expr: five_expr,
            start,
            command: None,
            missing_command: true,
            time: field_time(tokens),
            fields: token_ranges(tokens, 5),
        };
    }
    if tokens.get(5).is_some_and(|token| field_like(&token.text)) {
        let six_end = tokens.get(5).map_or(five_end, |token| token.end);
        let expr = line.get(start..six_end).unwrap_or("").to_string();
        let command = tokens
            .get(6)
            .and_then(|token| line.get(token.start..))
            .map(|text| text.trim_end_matches([' ', '\t']).to_string());
        return ParsedEntry {
            expr,
            start,
            command,
            missing_command: false,
            time: field_time(tokens),
            fields: token_ranges(tokens, 6),
        };
    }
    let command = tokens
        .get(5)
        .and_then(|token| line.get(token.start..))
        .map(|text| text.trim_end_matches([' ', '\t']).to_string());
    ParsedEntry {
        expr: five_expr,
        start,
        command,
        missing_command: false,
        time: field_time(tokens),
        fields: token_ranges(tokens, 5),
    }
}

fn tokenize(line: &str, start: usize) -> Vec<Token> {
    let bytes = line.as_bytes();
    let mut tokens = Vec::new();
    let mut index = start;
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
        {
            index = index.saturating_add(1);
        }
        if index >= bytes.len() {
            break;
        }
        let token_start = index;
        while index < bytes.len()
            && bytes.get(index) != Some(&b' ')
            && bytes.get(index) != Some(&b'\t')
        {
            index = index.saturating_add(1);
        }
        let text = line.get(token_start..index).unwrap_or("").to_string();
        tokens.push(Token {
            start: token_start,
            end: index,
            text,
        });
    }
    tokens
}

fn field_like(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text
        .chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, '*' | ',' | '-' | '/'))
    {
        return true;
    }
    text.len() == 3 && text.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn field_time(tokens: &[Token]) -> Option<(u8, u8)> {
    let minute = tokens.first()?.text.parse::<u8>().ok()?;
    let hour = tokens.get(1)?.text.parse::<u8>().ok()?;
    if minute > 59 || hour > 23 {
        return None;
    }
    Some((hour, minute))
}

/// Whether any line is a valid five-field vixie entry with a command.
pub(crate) fn has_five_field_entry(text: &str) -> bool {
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.strip_suffix('\n').unwrap_or(raw_line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if parse_env_line(line).is_some() {
            continue;
        }
        let entry = parse_entry(line, false);
        if entry.missing_command {
            continue;
        }
        let tokens = tokenize(line, entry.start);
        if tokens.len() < 6 || tokens.get(5).is_some_and(|token| field_like(&token.text)) {
            continue;
        }
        if parse(
            &entry.expr,
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: None,
                limits: Limits::default(),
            },
        )
        .is_ok()
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test ids covered here: T-15-011 T-15-012 T-15-013 T-15-014 T-15-015
    // T-15-038 T-15-044 T-15-045 T-15-047 T-15-048.

    #[test]
    /// `CRON_TZ` is positional, so entries before and after a switch get different zones.
    fn t_15_011_cron_tz_switches_mid_file() {
        let text = "0 9 * * * /a\nCRON_TZ=Asia/Tokyo\n0 9 * * * /b\nCRON_TZ=America/New_York\n0 9 * * * /c\n";
        let extracted = extract_crontab(text, "ops/cron/user.crontab", false);
        assert_eq!(extracted.len(), 3);
        assert!(extracted[0].zone.is_none());
        assert_eq!(
            extracted[1].zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
        assert_eq!(
            extracted[2].zone,
            Some(ZoneSpec::Iana("America/New_York".to_string()))
        );
        assert_eq!(extracted[1].zone_source, ZoneSource::CronTz);
    }

    #[test]
    /// CRLF line endings are recorded and the entries still parse.
    fn t_15_012_crlf_crontab_still_extracts_entries() {
        let text = "0 7 * * * /bin/job\r\n";
        let extracted = extract_crontab(text, "ops/cron/user.crontab", false);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "0 7 * * *");
        assert_eq!(extracted[0].meta.line_ending, crate::meta::LineEnding::Crlf);
        assert!(extracted[0].meta.final_newline);
    }

    #[test]
    /// A missing final newline is recorded in the metadata for the last entry.
    fn t_15_013_missing_final_newline_is_recorded() {
        let text = "0 7 * * * /bin/job";
        let extracted = extract_crontab(text, "ops/cron/user.crontab", false);
        assert_eq!(extracted.len(), 1);
        assert!(!extracted[0].meta.final_newline);
        assert_eq!(extracted[0].meta.line_ending, crate::meta::LineEnding::None);
    }

    #[test]
    /// The command text is kept for command checks without being echoed by reporters.
    fn t_15_014_percent_command_is_preserved_for_lint() {
        let text = "0 5 * * * date +%Y > /tmp/stamp\n";
        let extracted = extract_crontab(text, "ops/cron/etc/cron.d/stamp", true);
        assert_eq!(extracted.len(), 1);
        assert!(
            extracted[0]
                .command
                .as_deref()
                .is_some_and(|command| command.contains("%Y"))
        );
    }

    #[test]
    /// An env line whose name is a digit is still an env assignment, not an entry.
    fn t_15_015_env_line_zero_equals_one_is_not_a_schedule() {
        let text = "0=1\n";
        let extracted = extract_crontab(text, "ops/cron/user.crontab", false);
        assert!(extracted.is_empty());
    }

    #[test]
    /// Spaces around the equals sign still make `CRON_TZ` an environment line.
    fn t_15_038_cron_tz_with_spaces_is_recognised() {
        let text = "CRON_TZ = Asia/Tokyo\n0 9 * * * /b\n";
        let extracted = extract_crontab(text, "ops/cron/user.crontab", false);
        assert_eq!(extracted.len(), 1);
        assert_eq!(
            extracted[0].zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
    }

    #[test]
    /// An unknown `CRON_TZ` becomes SC010 with the UTC sentence, the nearest name and no entry.
    fn t_15_044_invalid_cron_tz_reports_sc010_with_utc_sentence() {
        let text = "CRON_TZ=Asia/Tokio\n0 9 * * * /b\n";
        let extraction = extract_crontab_inner(text, "ops/cron/user.crontab", false);
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC010");
        assert!(
            extraction.findings[0]
                .message
                .contains("cronie does not report this: the job would run at 09:00 UTC")
        );
        assert!(extraction.findings[0].message.contains("Asia/Tokyo"));
    }

    #[test]
    /// A wrong-case zone is refused because Linux zone file names are case-sensitive.
    fn t_15_045_wrong_case_cron_tz_reports_sc010_with_exact_hint() {
        let text = "CRON_TZ=asia/tokyo\n0 9 * * * /b\n";
        let extraction = extract_crontab_inner(text, "ops/cron/user.crontab", false);
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings[0].rule, "SC010");
        assert!(extraction.findings[0].message.contains("Asia/Tokyo"));
    }

    #[test]
    /// Every entry below an unknown `CRON_TZ` is withheld, and a later known zone resumes extraction.
    fn invalid_cron_tz_skips_entries_until_the_zone_is_known() {
        let text =
            "CRON_TZ=Asia/Tokio\n0 9 * * * /a\n10 9 * * * /b\nCRON_TZ=Asia/Tokyo\n20 9 * * * /c\n";
        let extraction = extract_crontab_inner(text, "ops/cron/user.crontab", false);
        assert_eq!(extraction.schedules.len(), 1);
        assert_eq!(extraction.schedules[0].expr, "20 9 * * *");
        assert_eq!(
            extraction.schedules[0].zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC010");
        assert_eq!(extraction.findings[0].line, 1);
    }

    #[test]
    /// A leading `-` in a system cron.d line is stripped and the column starts at the minute.
    fn t_15_047_cron_d_leading_dash_keeps_the_minute_column() {
        let text = "-0 2 * * * root /b\n";
        let extracted = extract_crontab(text, "etc/cron.d/backup", true);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "0 2 * * *");
        assert_eq!(extracted[0].line, 1);
        assert_eq!(extracted[0].col_utf16, 2);
    }

    #[test]
    /// A five-field line with no command is SC008 and never becomes a schedule.
    fn t_15_048_missing_command_is_sc008_with_cronie_hint() {
        let text = "0 1 * * *\n";
        let extraction = extract_crontab_inner(text, "ops/cron/user.crontab", false);
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC008");
        assert!(extraction.findings[0].message.contains("no command"));
    }

    #[test]
    /// A six-field user line is refused with E005 rather than treating the sixth field as a command.
    fn six_field_user_line_reports_field_count() {
        let text = "0 0 * * * * /bin/job\n";
        let extraction = extract_crontab_inner(text, "ops/cron/user.crontab", false);
        assert_eq!(extraction.schedules.len(), 1);
        assert_eq!(extraction.schedules[0].expr, "0 0 * * * *");
    }

    #[test]
    /// The content sniff recognises only a five-field entry with a command.
    fn content_sniff_requires_a_five_field_command_line() {
        assert!(has_five_field_entry("0 7 * * * /bin/job\n"));
        assert!(!has_five_field_entry("0 7 * * *\n"));
        assert!(!has_five_field_entry("# 0 7 * * * /bin/job\n"));
        assert!(!has_five_field_entry("greetings\n"));
    }
}
