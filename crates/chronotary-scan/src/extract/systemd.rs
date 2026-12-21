//! Extraction from systemd `.timer` unit files.
//!
//! Only `[Timer]` lines are read: every `OnCalendar=` becomes one schedule,
//! an empty assignment resets the list, and the jitter options that move the
//! real firing time travel in `SourceMeta` for CP019.

use chronotary_core::{Dialect, Runtime, ZoneSource};

use crate::ScanNote;
use crate::extract::{Extracted, Extraction, detect_line_ending, file_name};
use crate::meta::{SourceKind, SourceMeta};

const TIMER_OPTIONS: [&str; 5] = [
    "AccuracySec",
    "RandomizedDelaySec",
    "FixedRandomDelay",
    "RandomizedOffsetSec",
    "Persistent",
];

struct Segment {
    start: usize,
    end: usize,
    line: u32,
    text: String,
}

struct LogicalLine {
    text: String,
    segments: Vec<Segment>,
}

impl LogicalLine {
    /// Map a byte offset in the joined line to its one-based physical line and UTF-16 column.
    fn location(&self, offset: usize) -> (u32, u32) {
        let Some(last) = self.segments.last() else {
            return (1, 1);
        };
        for (index, segment) in self.segments.iter().enumerate() {
            let is_last = index.saturating_add(1) == self.segments.len();
            if offset < segment.end || is_last {
                let relative = offset.saturating_sub(segment.start).min(segment.text.len());
                let prefix = segment.text.get(..relative).unwrap_or("");
                let col = u32::try_from(prefix.encode_utf16().count())
                    .unwrap_or(u32::MAX)
                    .saturating_add(1);
                return (segment.line, col);
            }
        }
        (last.line, 1)
    }
}

fn ends_with_continuation(line: &str) -> bool {
    let backslashes = line.chars().rev().take_while(|ch| *ch == '\\').count();
    backslashes % 2 == 1
}

fn logical_lines(text: &str) -> Vec<LogicalLine> {
    let mut lines = Vec::new();
    let mut current = LogicalLine {
        text: String::new(),
        segments: Vec::new(),
    };
    let mut open = false;
    for (index, raw) in text.split('\n').enumerate() {
        let line_number = u32::try_from(index).unwrap_or(u32::MAX).saturating_add(1);
        let mut line = raw.strip_suffix('\r').unwrap_or(raw).to_string();
        let continuation = ends_with_continuation(&line);
        if continuation {
            line.pop();
        }
        let start = current.text.len();
        current.text.push_str(&line);
        let end = current.text.len();
        current.segments.push(Segment {
            start,
            end,
            line: line_number,
            text: line,
        });
        if continuation {
            open = true;
        } else {
            if open || !current.segments.is_empty() {
                lines.push(std::mem::replace(
                    &mut current,
                    LogicalLine {
                        text: String::new(),
                        segments: Vec::new(),
                    },
                ));
            }
            open = false;
        }
    }
    if open || !current.segments.is_empty() {
        lines.push(current);
    }
    lines
}

fn unquote(value: &str) -> (&str, usize) {
    let bytes = value.as_bytes();
    if value.len() >= 2
        && ((bytes.first() == Some(&b'"') && bytes.last() == Some(&b'"'))
            || (bytes.first() == Some(&b'\'') && bytes.last() == Some(&b'\'')))
    {
        (value.get(1..value.len().saturating_sub(1)).unwrap_or(""), 1)
    } else {
        (value, 0)
    }
}

fn set_option(options: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some(existing) = options.iter_mut().find(|(name, _)| name == key) {
        existing.1 = value.to_string();
    } else {
        options.push((key.to_string(), value.to_string()));
    }
}

fn timer_meta(rel: &str, text: &str, options: &[(String, String)]) -> SourceMeta {
    SourceMeta {
        kind: SourceKind::Timer,
        line_ending: detect_line_ending(text),
        final_newline: text.ends_with('\n'),
        file_name: file_name(rel),
        timer_options: options.to_vec(),
        ..SourceMeta::default()
    }
}

/// Extract every `[Timer] OnCalendar=` assignment and its timer options.
pub(crate) fn extract_systemd(text: &str, rel: &str) -> Extraction {
    let mut extraction = Extraction::default();
    let mut section = String::new();
    let mut entries: Vec<(String, u32, u32)> = Vec::new();
    let mut options: Vec<(String, String)> = Vec::new();
    for logical in logical_lines(text) {
        let trimmed = logical.text.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.trim_matches(['[', ']']).trim().to_string();
            continue;
        }
        if section != "Timer" {
            continue;
        }
        let Some(eq) = logical.text.find('=') else {
            continue;
        };
        let key = logical.text.get(..eq).unwrap_or("").trim();
        let raw_value = logical.text.get(eq.saturating_add(1)..).unwrap_or("");
        let leading = raw_value.len().saturating_sub(raw_value.trim_start().len());
        let (value, quote_offset) = unquote(raw_value.trim());
        if key == "OnCalendar" {
            if value.is_empty() {
                entries.clear();
            } else {
                let (line, col) = logical.location(
                    eq.saturating_add(1)
                        .saturating_add(leading)
                        .saturating_add(quote_offset),
                );
                entries.push((value.to_string(), line, col));
            }
        } else if TIMER_OPTIONS.contains(&key) {
            set_option(&mut options, key, value);
        }
    }
    let meta = timer_meta(rel, text, &options);
    for (expr, line, col) in entries {
        extraction.schedules.push(Extracted {
            expr,
            dialect: Dialect::Systemd,
            runtime: Runtime::Systemd,
            zone: None,
            zone_source: ZoneSource::None,
            line,
            col_utf16: col,
            meta: meta.clone(),
            notes: Vec::<ScanNote>::new(),
            name: None,
            command: None,
            raw: None,
        });
    }
    extraction
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMER: &str = "[Unit]\nDescription=demo\n\n[Timer]\nOnCalendar=Mon..Fri 09:00\nRandomizedDelaySec=1h\nAccuracySec=1min\n\n[Install]\nWantedBy=timers.target\n";

    /// The extractor reads `OnCalendar` values with their exact file position and
    /// carries the timer options that move the real firing time.
    #[test]
    fn timer_extractor_reads_oncalendar_and_jitter_options() {
        let extraction = extract_systemd(TIMER, "deploy/demo.timer");
        assert_eq!(extraction.schedules.len(), 1);
        let schedule = &extraction.schedules[0];
        assert_eq!(schedule.expr, "Mon..Fri 09:00");
        assert_eq!(schedule.line, 5);
        assert_eq!(schedule.col_utf16, 12);
        assert_eq!(schedule.dialect, Dialect::Systemd);
        assert_eq!(schedule.runtime, Runtime::Systemd);
        assert_eq!(schedule.meta.kind, SourceKind::Timer);
        assert_eq!(
            schedule.meta.timer_options,
            vec![
                ("RandomizedDelaySec".to_string(), "1h".to_string()),
                ("AccuracySec".to_string(), "1min".to_string())
            ]
        );
    }

    /// All `OnCalendar` lines are extracted; an empty assignment resets the list.
    #[test]
    fn timer_extractor_resets_the_oncalendar_list_on_an_empty_assignment() {
        let text = "[Timer]\nOnCalendar=daily\nOnCalendar=weekly\nOnCalendar=\nOnCalendar=hourly\n";
        let extraction = extract_systemd(text, "x.timer");
        let exprs: Vec<&str> = extraction
            .schedules
            .iter()
            .map(|schedule| schedule.expr.as_str())
            .collect();
        assert_eq!(exprs, vec!["hourly"]);
        assert_eq!(extraction.schedules[0].line, 5);
    }

    /// Comments, continuation lines, quotes and other sections follow systemd syntax.
    #[test]
    fn timer_extractor_handles_comments_continuations_and_sections() {
        let text = "[Service]\nOnCalendar=yearly\n[Timer]\n# comment\n; other comment\nOnCalendar=\"Mon..Fri \\\n 09:00\"\nOnCalendar=Sat *-*-1..7 18:00\n";
        let extraction = extract_systemd(text, "x.timer");
        let exprs: Vec<&str> = extraction
            .schedules
            .iter()
            .map(|schedule| schedule.expr.as_str())
            .collect();
        assert_eq!(exprs, vec!["Mon..Fri  09:00", "Sat *-*-1..7 18:00"]);
        assert_eq!(extraction.schedules[0].line, 6);
        assert_eq!(extraction.schedules[1].line, 8);
    }

    /// A later assignment of the same scalar option replaces the earlier value.
    #[test]
    fn timer_extractor_keeps_the_last_scalar_option() {
        let text = "[Timer]\nOnCalendar=daily\nRandomizedDelaySec=1h\nRandomizedDelaySec=0\n";
        let extraction = extract_systemd(text, "x.timer");
        assert_eq!(
            extraction.schedules[0].meta.timer_options,
            vec![("RandomizedDelaySec".to_string(), "0".to_string())]
        );
    }
}
