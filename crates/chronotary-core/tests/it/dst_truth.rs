//! The committed transition truth table against the P-016 timezone core.

// Test ids covered here: T-08-051 T-17-020.

use chronotary_core::tz::{Transition, TransitionCache, lookup};
use jiff::Timestamp;
use std::collections::BTreeMap;

const TRUTH_TABLE: &str = include_str!("../../../../fixtures/dst/truth_table.jsonl");
const VERSION: &str = include_str!("../../../../fixtures/dst/VERSION");

const ZONES_2024_2030: [&str; 14] = [
    "America/New_York",
    "Europe/London",
    "Europe/Dublin",
    "Australia/Lord_Howe",
    "Pacific/Chatham",
    "Africa/Casablanca",
    "America/Santiago",
    "Antarctica/Troll",
    "America/St_Johns",
    "Asia/Gaza",
    "America/Vancouver",
    "America/Edmonton",
    "America/Winnipeg",
    "America/Havana",
];

const CONTROL_ZONES_2024_2030: [&str; 4] = [
    "Asia/Kathmandu",
    "Asia/Tehran",
    "America/Sao_Paulo",
    "Pacific/Apia",
];

#[derive(Debug)]
struct TableRow {
    zone: String,
    utc: String,
    offset_before: i32,
    offset_after: i32,
    kind: String,
    delta: i32,
    source: String,
}

pub(super) fn instant(text: &str) -> i64 {
    text.parse::<Timestamp>()
        .expect("fixture instant parses")
        .as_second()
}

pub(super) fn expect_zone(name: &str) -> chronotary_core::tz::ZoneRef {
    lookup(name)
        .unwrap_or_else(|_| panic!("fixture zone {name} is accepted"))
        .0
}

fn split_top_level(body: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let mut start = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, character) in body.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
        } else if character == '"' {
            in_string = true;
        } else if character == ',' {
            fields.push(&body[start..index]);
            start = index + 1;
        }
    }
    fields.push(&body[start..]);
    fields
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .expect("JSON string is quoted");
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(character);
        }
    }
    out
}

fn parse_truth_table() -> Vec<TableRow> {
    let mut rows = Vec::new();
    for (line_number, line) in TRUTH_TABLE.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let body = line
            .strip_prefix('{')
            .and_then(|text| text.strip_suffix('}'))
            .expect("truth-table line is an object");
        let mut fields = BTreeMap::new();
        for field in split_top_level(body) {
            let (key, value) = field.split_once(':').expect("field has a colon");
            fields.insert(unquote(key), value.trim().to_string());
        }
        let text = |key: &str| -> String {
            let value = fields
                .get(key)
                .unwrap_or_else(|| panic!("line {} has no {key}", line_number + 1));
            unquote(value)
        };
        let number = |key: &str| -> i32 {
            let value = fields
                .get(key)
                .unwrap_or_else(|| panic!("line {} has no {key}", line_number + 1));
            value
                .parse()
                .unwrap_or_else(|_| panic!("line {} {key} is not an integer", line_number + 1))
        };
        rows.push(TableRow {
            zone: text("zone"),
            utc: text("utc"),
            offset_before: number("offset_before"),
            offset_after: number("offset_after"),
            kind: text("kind"),
            delta: number("delta"),
            source: text("source"),
        });
    }
    rows
}

fn check_transition_rows(rows: &[TableRow]) {
    for row in rows {
        assert!(
            row.delta == row.offset_after - row.offset_before,
            "{} delta must be after - before",
            row.utc
        );
        assert_eq!(
            row.kind == "no_offset_change",
            row.delta == 0,
            "{} kind must match a zero delta",
            row.utc
        );
        assert!(
            row.source.starts_with("tzdata 2026f "),
            "{} source must name the tzdata release",
            row.utc
        );
    }
}

fn check_zone_table(name: &str, expected: &[&TableRow]) {
    let zone = expect_zone(name);
    let from = instant("2024-01-01T00:00:00Z");
    let to = instant("2031-01-01T00:00:00Z");
    let mut cache = TransitionCache::new(&zone);
    cache
        .ensure(&zone, from, to)
        .expect("the fixture range is valid");
    let mut actual: Vec<Transition> = cache.in_range(from, to).to_vec();
    let mut expected_transitions: Vec<Transition> = expected
        .iter()
        .filter(|row| row.delta != 0)
        .map(|row| Transition {
            at: instant(&row.utc),
            before: row.offset_before,
            after: row.offset_after,
        })
        .collect();
    actual.sort_unstable_by_key(|transition| transition.at);
    expected_transitions.sort_unstable_by_key(|transition| transition.at);
    assert_eq!(actual, expected_transitions, "zone {name}");
    for row in expected.iter().filter(|row| row.delta == 0) {
        assert!(
            actual
                .iter()
                .all(|transition| transition.at != instant(&row.utc)),
            "{name} dropped the delta-0 row {}",
            row.utc
        );
    }
    for row in expected.iter().filter(|row| row.delta != 0) {
        let at = instant(&row.utc);
        let before = Timestamp::from_second(at - 1).expect("before instant is valid");
        let after = Timestamp::from_second(at).expect("after instant is valid");
        assert_eq!(
            zone.offset_at(before),
            row.offset_before,
            "{name} before {at}"
        );
        assert_eq!(zone.offset_at(after), row.offset_after, "{name} after {at}");
    }
}

fn rows_by_zone(rows: &[TableRow]) -> BTreeMap<&str, Vec<&TableRow>> {
    let mut by_zone: BTreeMap<&str, Vec<&TableRow>> = BTreeMap::new();
    for row in rows {
        by_zone.entry(row.zone.as_str()).or_default().push(row);
    }
    by_zone
}

#[test]
/// The transition truth table must equal jiff's independent parse for every listed zone.
fn t_08_051_truth_table_matches_core_transitions() {
    let rows = parse_truth_table();
    assert!(!rows.is_empty());
    check_transition_rows(&rows);
    let by_zone = rows_by_zone(&rows);
    assert_eq!(by_zone.len(), ZONES_2024_2030.len());
    for row in &rows {
        assert!(
            ZONES_2024_2030.contains(&row.zone.as_str()),
            "unexpected zone {}",
            row.zone
        );
    }
    for name in ZONES_2024_2030 {
        let expected = by_zone
            .get(name)
            .unwrap_or_else(|| panic!("{name} has no rows in the truth table"));
        check_zone_table(name, expected);
    }
    for name in CONTROL_ZONES_2024_2030 {
        let zone = expect_zone(name);
        let from = instant("2024-01-01T00:00:00Z");
        let to = instant("2031-01-01T00:00:00Z");
        let mut cache = TransitionCache::new(&zone);
        cache.ensure(&zone, from, to).expect("range is valid");
        assert!(
            cache.in_range(from, to).is_empty(),
            "{name} must have no transition in 2024-2030"
        );
    }
}

#[test]
/// Every truth-table row must agree with the core transition cache and its offsets.
fn t_17_020_core_transition_cache_matches_the_dst_truth_table() {
    let rows = parse_truth_table();
    check_transition_rows(&rows);
    for (name, expected) in rows_by_zone(&rows) {
        check_zone_table(name, &expected);
    }
    assert_eq!(
        chronotary_core::tz::tzdata_version(),
        VERSION.trim(),
        "tzdata_version must equal fixtures/dst/VERSION"
    );
    assert_eq!(chronotary_core::tz::tzdata_version(), "2026f");
}
