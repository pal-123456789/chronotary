//! `cargo xtask gen-queries`: seeded oracle query files (`SplitMix64`, zone lists).

use crate::rng::SplitMix64;
use crate::zones::{APIA_2011, DENY_ZONES, STABLE_ZONES};
use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZoneDatabase;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEMO: &str = "2026-12-18T18:00:00Z";
const ANCHORS: [&str; 7] = [
    "2025-01-01T00:00:00Z",
    "2026-03-08T00:00:00Z",
    "2026-11-01T00:00:00Z",
    DEMO,
    "2027-03-13T00:00:00Z",
    "2027-11-06T00:00:00Z",
    "2028-02-29T00:00:00Z",
];
const SHAPES: [&str; 12] = [
    "30 2 * * *",
    "30 1 * * *",
    "0 * * * *",
    "*/15 * * * *",
    "0 0 * * *",
    "45 2 * * *",
    "0 2 * * 0",
    "30 2 1 * *",
    "0 1-3 * * *",
    "0,30 1 * * *",
    "15 3 * * *",
    "* 2 * * *",
];
const MONTH_NAMES: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const DOW_NAMES: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const BAD_TOKENS: [&str; 24] = [
    "*/0",
    "1-",
    "5-2",
    "1#0",
    "1#7",
    "60",
    "24",
    "32",
    "13",
    "8",
    "0",
    "1,,2",
    "*/",
    "1/",
    "1-2-3",
    "L",
    "W",
    "?",
    "@minutely",
    "abc",
    "1#6",
    "*/2-5",
    "-1",
    "1.5",
];
const K8S_MACROS: [&str; 7] = [
    "@daily",
    "@hourly",
    "@weekly",
    "@monthly",
    "@yearly",
    "@annually",
    "@midnight",
];
const RARE_ANCHORS: [&str; 5] = [
    "2025-01-01T00:00:00Z",
    DEMO,
    "2096-03-01T00:00:00Z",
    "2099-01-01T00:00:00Z",
    "2100-01-01T00:00:00Z",
];
const RARE: [&str; 14] = [
    "0 0 29 2 *",
    "0 0 29 2 1",
    "0 0 29 2 */7",
    "0 0 30 2 *",
    "0 0 31 2 *",
    "0 0 31 4 *",
    "0 0 31 6 *",
    "0 0 31 9 *",
    "0 0 31 11 *",
    "0 9 */31,2-7 * 1",
    "0 0 1 * 1",
    "0 0 29 2 0",
    "59 23 31 2 *",
    "0 0 29 2 3-5",
];

#[derive(Serialize)]
struct Query {
    qid: String,
    dialect: &'static str,
    runtime: &'static str,
    expr: String,
    zone: String,
    op: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    n: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    probes: Option<Vec<String>>,
    evidence: &'static str,
    derivation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    cites: Option<Vec<String>>,
}

struct Seed {
    dialect: &'static str,
    runtime: &'static str,
    zone: String,
}

impl Seed {
    fn new(dialect: &'static str, runtime: &'static str, zone: &str) -> Self {
        Self {
            dialect,
            runtime,
            zone: zone.to_string(),
        }
    }
}

fn base(seed: &Seed, expr: &str, op: &'static str, derivation: String) -> Query {
    Query {
        qid: String::new(),
        dialect: seed.dialect,
        runtime: seed.runtime,
        expr: expr.to_string(),
        zone: seed.zone.clone(),
        op,
        from: None,
        n: None,
        tags: None,
        probes: None,
        evidence: "spec",
        derivation,
        cites: Some(vec!["R-06".to_string()]),
    }
}

fn normalize_tags(mut tags: Vec<String>) -> Option<Vec<String>> {
    tags.sort();
    tags.dedup();
    if tags.is_empty() { None } else { Some(tags) }
}

fn tag_list(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn next_q(
    seed: &Seed,
    expr: &str,
    from: &str,
    n: u32,
    tags: Vec<String>,
    derivation: String,
) -> Query {
    let mut query = base(seed, expr, "next", derivation);
    query.from = Some(from.to_string());
    query.n = Some(n);
    query.tags = normalize_tags(tags);
    query
}

fn prev_q(
    seed: &Seed,
    expr: &str,
    from: &str,
    n: u32,
    tags: Vec<String>,
    derivation: String,
) -> Query {
    let mut query = base(seed, expr, "prev", derivation);
    query.from = Some(from.to_string());
    query.n = Some(n);
    query.tags = normalize_tags(tags);
    query
}

fn match_q(
    seed: &Seed,
    expr: &str,
    from: &str,
    probes: Vec<String>,
    tags: Vec<String>,
    derivation: String,
) -> Query {
    let mut query = base(seed, expr, "match", derivation);
    query.from = Some(from.to_string());
    query.probes = Some(probes);
    query.tags = normalize_tags(tags);
    query
}

fn parse_q(seed: &Seed, expr: &str, tags: Vec<String>, derivation: String) -> Query {
    let mut query = base(seed, expr, "parse", derivation);
    query.tags = normalize_tags(tags);
    query
}

fn rand_below(rng: &mut SplitMix64, count: usize) -> usize {
    usize::try_from(rng.below(u64::try_from(count).unwrap_or(1))).unwrap_or(0)
}

fn pick_str<'a>(rng: &mut SplitMix64, items: &[&'a str]) -> &'a str {
    let index = rand_below(rng, items.len());
    items.get(index).copied().unwrap_or("")
}

fn rand_range(rng: &mut SplitMix64, low: u32, high: u32) -> u32 {
    if high <= low {
        return low;
    }
    let span = u64::from(high - low) + 1;
    let offset = rng.below(span);
    low + u32::try_from(offset).unwrap_or(low)
}

fn range_field(rng: &mut SplitMix64, low: u32, high: u32) -> String {
    let first = rand_range(rng, low, high);
    let second = rand_range(rng, low, high);
    match first.cmp(&second) {
        std::cmp::Ordering::Equal => first.to_string(),
        std::cmp::Ordering::Less => format!("{first}-{second}"),
        std::cmp::Ordering::Greater => format!("{second}-{first}"),
    }
}

fn list_field(rng: &mut SplitMix64, low: u32, high: u32) -> String {
    let count = 2 + rand_below(rng, 2);
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        if rng.below(100) < 75 {
            parts.push(rand_range(rng, low, high).to_string());
        } else {
            parts.push(range_field(rng, low, high));
        }
    }
    parts.join(",")
}

fn minute_field(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=24 => "*".to_string(),
        25..=39 => format!(
            "*/{}",
            pick_str(rng, &["2", "3", "5", "10", "15", "20", "30"])
        ),
        40..=59 => rand_range(rng, 0, 59).to_string(),
        60..=74 => range_field(rng, 0, 59),
        75..=89 => list_field(rng, 0, 59),
        _ => format!(
            "{}/{}",
            rand_range(rng, 0, 59),
            pick_str(rng, &["2", "5", "10", "15"])
        ),
    }
}

fn hour_field(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=29 => "*".to_string(),
        30..=39 => format!("*/{}", pick_str(rng, &["2", "3", "4", "6", "8", "12"])),
        40..=59 => rand_range(rng, 0, 23).to_string(),
        60..=79 => range_field(rng, 0, 23),
        80..=94 => list_field(rng, 0, 23),
        _ => format!(
            "{}/{}",
            rand_range(rng, 0, 23),
            pick_str(rng, &["2", "3", "6"])
        ),
    }
}

fn dom_field(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=29 => "*".to_string(),
        30..=44 => format!("*/{}", pick_str(rng, &["2", "3", "4", "5", "7", "10"])),
        45..=63 => {
            if rng.below(100) < 75 {
                rand_range(rng, 1, 28).to_string()
            } else {
                rand_range(rng, 29, 31).to_string()
            }
        }
        64..=78 => range_field(rng, 1, 28),
        79..=91 => list_field(rng, 1, 28),
        _ => format!("1-15/{}", pick_str(rng, &["2", "3", "5"])),
    }
}

fn month_field(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=34 => "*".to_string(),
        35..=49 => {
            if rng.below(2) == 0 {
                rand_range(rng, 1, 12).to_string()
            } else {
                pick_str(rng, &MONTH_NAMES).to_string()
            }
        }
        50..=64 => range_field(rng, 1, 12),
        65..=79 => list_field(rng, 1, 12),
        80..=94 => format!("*/{}", pick_str(rng, &["2", "3", "4", "6"])),
        _ => format!("{}/{}", rand_range(rng, 1, 12), pick_str(rng, &["2", "3"])),
    }
}

fn dow_field(rng: &mut SplitMix64, allow_seven: bool, allow_star_text: bool) -> String {
    match rng.below(100) {
        0..=34 => "*".to_string(),
        35..=49 => format!("*/{}", pick_str(rng, &["2", "3"])),
        50..=69 => {
            if allow_seven && rng.below(100) < 15 {
                "7".to_string()
            } else {
                rand_range(rng, 0, 6).to_string()
            }
        }
        70..=84 => range_field(rng, 0, 6),
        85..=94 => list_field(rng, 0, 6),
        95..=97 => pick_str(rng, &DOW_NAMES).to_string(),
        _ => {
            if allow_star_text {
                "*,1".to_string()
            } else {
                "*".to_string()
            }
        }
    }
}

fn second_field(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=34 => "0".to_string(),
        35..=49 => "*".to_string(),
        50..=64 => format!("*/{}", pick_str(rng, &["2", "5", "10", "15", "30"])),
        65..=79 => rand_range(rng, 0, 59).to_string(),
        80..=89 => list_field(rng, 0, 59),
        _ => range_field(rng, 0, 59),
    }
}

fn vixie_expr(rng: &mut SplitMix64) -> String {
    format!(
        "{} {} {} {} {}",
        minute_field(rng),
        hour_field(rng),
        dom_field(rng),
        month_field(rng),
        dow_field(rng, true, true)
    )
}

fn k8s_expr(rng: &mut SplitMix64) -> String {
    if rng.below(100) < 3 {
        return pick_str(rng, &K8S_MACROS).to_string();
    }
    let mut dom = dom_field(rng);
    let mut dow = dow_field(rng, false, true);
    if rng.below(100) < 6 {
        if rng.below(2) == 0 {
            dom = "?".to_string();
        } else {
            dow = "?".to_string();
        }
    }
    format!(
        "{} {} {} {} {}",
        minute_field(rng),
        hour_field(rng),
        dom,
        month_field(rng),
        dow
    )
}

fn quartz_dom(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=29 => "*".to_string(),
        30..=41 => format!("*/{}", pick_str(rng, &["2", "3", "5", "7", "10"])),
        42..=56 => {
            if rng.below(100) < 70 {
                rand_range(rng, 1, 28).to_string()
            } else {
                rand_range(rng, 29, 31).to_string()
            }
        }
        57..=66 => range_field(rng, 1, 28),
        67..=77 => list_field(rng, 1, 28),
        78..=84 => "L".to_string(),
        85..=90 => format!("L-{}", rand_range(rng, 1, 7)),
        91..=95 => "LW".to_string(),
        _ => format!("{}W", rand_range(rng, 1, 28)),
    }
}

fn quartz_dow(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=24 => "*".to_string(),
        25..=38 => format!("*/{}", pick_str(rng, &["2", "3", "4"])),
        39..=55 => {
            if rng.below(2) == 0 {
                rand_range(rng, 1, 7).to_string()
            } else {
                pick_str(rng, &DOW_NAMES).to_string()
            }
        }
        56..=66 => range_field(rng, 1, 7),
        67..=77 => list_field(rng, 1, 7),
        78..=86 => format!("{}#{}", rand_range(rng, 1, 7), rand_range(rng, 1, 5)),
        87..=93 => format!("{}L", rand_range(rng, 1, 7)),
        94..=97 => "L".to_string(),
        _ => "MON-FRI".to_string(),
    }
}

fn quartz_year(rng: &mut SplitMix64) -> String {
    match rng.below(100) {
        0..=20 => "*".to_string(),
        21..=65 => rand_range(rng, 2024, 2030).to_string(),
        _ => format!("{}-{}", 2024, rand_range(rng, 2025, 2030)),
    }
}

fn quartz_expr(rng: &mut SplitMix64) -> String {
    let (dom, dow) = if rng.below(2) == 0 {
        ("?".to_string(), quartz_dow(rng))
    } else {
        (quartz_dom(rng), "?".to_string())
    };
    let base = format!(
        "{} {} {} {} {} {}",
        second_field(rng),
        minute_field(rng),
        hour_field(rng),
        dom,
        month_field(rng),
        dow
    );
    if rng.below(100) < 20 {
        format!("{base} {}", quartz_year(rng))
    } else {
        base
    }
}

fn damage_expr(rng: &mut SplitMix64, expr: &str) -> String {
    let mut fields: Vec<String> = expr.split(' ').map(str::to_string).collect();
    if fields.is_empty() {
        return expr.to_string();
    }
    match rng.below(100) {
        0..=29 => {
            let index = rand_below(rng, fields.len());
            if let Some(slot) = fields.get_mut(index) {
                *slot = pick_str(rng, &BAD_TOKENS).to_string();
            }
        }
        30..=44 if fields.len() > 1 => {
            let index = rand_below(rng, fields.len());
            fields.remove(index);
        }
        45..=57 => {
            let index = rand_below(rng, fields.len());
            if let Some(field) = fields.get(index).cloned() {
                fields.insert(index, field);
            }
        }
        58..=69 => fields.push(pick_str(rng, &BAD_TOKENS).to_string()),
        70..=79 => {
            let index = rand_below(rng, fields.len());
            if let Some(slot) = fields.get_mut(index) {
                *slot = slot.replacen('0', "\u{ff10}", 1);
            }
            if rng.below(2) == 0 {
                return fields.join("\u{00a0}");
            }
        }
        80..=89 => {
            let index = rand_below(rng, fields.len());
            if let Some(slot) = fields.get_mut(index) {
                slot.push(if rng.below(2) == 0 { '-' } else { '/' });
            }
        }
        _ => {
            let index = rand_below(rng, fields.len());
            if let Some(slot) = fields.get_mut(index) {
                *slot = pick_str(rng, &["5-2", "7-1", "12-3", "60-70"]).to_string();
            }
        }
    }
    fields.join(" ")
}

fn rule_tags(expr: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() == 5 {
        let dom = fields.get(2).copied().unwrap_or("");
        let dow = fields.get(4).copied().unwrap_or("");
        if dom.starts_with('*') && dom != "*" && dow != "*" && dow != "?" {
            tags.push("dom-star-step".to_string());
        }
        if dow.contains('*') && dow != "*" && dow != "?" {
            tags.push("dom-star-text".to_string());
        }
        if dom != "*" && dom != "?" && dow != "*" && dow != "?" {
            tags.push("dom-dow-both".to_string());
        }
    }
    if expr.starts_with('@') {
        tags.push("macro".to_string());
    }
    tags
}

fn probes(from: &str, offsets: &[i64], align_minute: bool) -> Result<Vec<String>> {
    let timestamp: Timestamp = from
        .parse()
        .with_context(|| format!("parse anchor {from}"))?;
    let mut seconds = timestamp.as_second();
    if align_minute {
        seconds -= seconds.rem_euclid(60);
    }
    offsets
        .iter()
        .map(|offset| {
            Timestamp::from_second(seconds + *offset)
                .map(|value| value.to_string())
                .with_context(|| format!("probe offset {offset} from {from}"))
        })
        .collect()
}

fn epoch(rfc3339: &str) -> Result<i64> {
    let timestamp: Timestamp = rfc3339
        .parse()
        .with_context(|| format!("parse timestamp {rfc3339}"))?;
    Ok(timestamp.as_second())
}

struct Transition {
    at: i64,
    before: i32,
    after: i32,
}

fn transitions(zone: &str, start: i64, end: i64) -> Result<Vec<Transition>> {
    let database = TimeZoneDatabase::bundled();
    let tz = database.get(zone).with_context(|| format!("zone {zone}"))?;
    let start_ts = Timestamp::from_second(start).context("start timestamp")?;
    let end_ts = Timestamp::from_second(end).context("end timestamp")?;
    let mut previous = tz.to_offset(start_ts).seconds();
    let mut found = Vec::new();
    for transition in tz.following(start_ts) {
        let timestamp = transition.timestamp();
        if timestamp >= end_ts {
            break;
        }
        let after = transition.offset().seconds();
        if after != previous {
            found.push(Transition {
                at: timestamp.as_second(),
                before: previous,
                after,
            });
            previous = after;
        }
    }
    Ok(found)
}

fn generate_vixie(seed: u64) -> Result<Vec<Query>> {
    let mut rng = SplitMix64::new(seed ^ 0x5649_5849_4501);
    let utc = Seed::new("vixie", "cronie", "UTC");
    let mut out = vec![
        next_q(&utc, "5-5 * * * *", DEMO, 5, tag_list(&["ec:EC-RANGE-01"]), "EC-RANGE-01 equal range; vixie/cronsim read minute 5, croniter reads the whole field; R-06 3.3".to_string()),
        next_q(&utc, "0 0 * * 7", DEMO, 5, tag_list(&["ec:EC-DOW-01"]), "EC-DOW-01 DOW 7 is Sunday in vixie; robfig rejects it; R-06 3.3".to_string()),
        next_q(&utc, "59/15 * * * *", DEMO, 5, tag_list(&["ec:EC-STEP-01"]), "EC-STEP-01 N/step without a range; croniter 7.0 reads only minute 59; R-06 3.3".to_string()),
        next_q(&utc, "5/15 * * * *", DEMO, 5, tag_list(&["ec:EC-STEP-02"]), "EC-STEP-02 robfig N/step is N-max/step; R-06 3.3".to_string()),
        next_q(&utc, "0 0 */1 * 1", DEMO, 5, tag_list(&["ec:EC-DOMDOW-02", "dom-star-step"]), "EC-DOMDOW-02 DOM */1 keeps the star bit; robfig and cronie use AND; R-06 3.1".to_string()),
        next_q(&utc, "0 0 1 * *,1", DEMO, 5, tag_list(&["ec:EC-DOMDOW-04", "dom-star-text"]), "EC-DOMDOW-04 DOW text starts with *; cronie uses AND; R-06 3.1".to_string()),
    ];
    fill_vixie(&mut out, &mut rng, seed, 3000 - 2)?;
    out.push(next_q(
        &utc,
        "0 0 */2 * 1",
        DEMO,
        1,
        tag_list(&[
            "witness:vixie-odd-monday",
            "ec:EC-ORX-001",
            "ec:EC-ORX-028",
            "ec:EC-DOMDOW-01",
            "dom-star-step",
        ]),
        "witness from the README/demo; Vixie AND first fires on Monday 2026-12-21; R-06 2.3/8.5"
            .to_string(),
    ));
    out.push(next_q(
        &utc,
        "0 9 */31,2-7 * 1",
        DEMO,
        3,
        tag_list(&["witness:vixie-first-monday", "ec:EC-TR-027"]),
        "witness EC-TR-027 first-Monday line; demo clock is 2026-12-18; R-06 2.3".to_string(),
    ));
    Ok(out)
}

fn fill_vixie(out: &mut Vec<Query>, rng: &mut SplitMix64, seed: u64, target: usize) -> Result<()> {
    let mut row = 0u64;
    while out.len() < target {
        let expr = vixie_expr(rng);
        let zone = pick_str(rng, &STABLE_ZONES);
        let from = pick_str(rng, &ANCHORS);
        let seed_for_row = Seed::new("vixie", "cronie", zone);
        let tags = rule_tags(&expr);
        let derivation = format!(
            "SplitMix64 stream vixie seed {seed} row {row}; 5-field vixie grammar; anchor {from}"
        );
        let query = match row % 6 {
            0..=2 => next_q(&seed_for_row, &expr, from, 5, tags, derivation),
            3..=4 => prev_q(&seed_for_row, &expr, from, 5, tags, derivation),
            _ => match_q(
                &seed_for_row,
                &expr,
                from,
                probes(from, &[0, 60, 3600, 86400], true)?,
                tags,
                derivation,
            ),
        };
        out.push(query);
        row += 1;
    }
    Ok(())
}

fn generate_k8s(seed: u64) -> Result<Vec<Query>> {
    let mut rng = SplitMix64::new(seed ^ 0x4b38_534b_3801);
    let utc = Seed::new("k8s", "k8s", "UTC");
    let mut out = vec![
        next_q(&utc, "* * * * *", DEMO, 1, tag_list(&["ec:EC-ORX-002"]), "EC-ORX-002 robfig TZ=0 panics; zone 0 must be reported as parse_error/crashed, never abort; R-06 3.3/8".to_string()),
        next_q(&utc, "0 0 * * 7", DEMO, 1, tag_list(&["ec:EC-DOW-01"]), "EC-DOW-01 robfig DOW bounds 0-6; 7 is a parse error; R-06 3.3".to_string()),
        next_q(&utc, "0 0 ? * 1", DEMO, 1, tag_list(&["ec:EC-DOMDOW-03"]), "EC-DOMDOW-03 robfig treats ? as a star in DOM/DOW; R-06 2.3/3.1".to_string()),
    ];
    // The zone-0 query is assembled with the invalid zone on the next line.
    if let Some(first) = out.first_mut() {
        first.zone = "0".to_string();
    }
    fill_k8s(&mut out, &mut rng, seed, 2000 - 1)?;
    out.push(next_q(
        &utc,
        "0 0 */2 * 1",
        DEMO,
        1,
        tag_list(&[
            "witness:k8s-odd-monday",
            "ec:EC-ORX-001",
            "ec:EC-ORX-028",
            "ec:EC-DOMDOW-01",
            "dom-star-step",
        ]),
        "witness from the README/demo; robfig OR fires on Sunday 2026-12-19; R-06 2.3/8.5"
            .to_string(),
    ));
    Ok(out)
}

fn fill_k8s(out: &mut Vec<Query>, rng: &mut SplitMix64, seed: u64, target: usize) -> Result<()> {
    let mut row = 0u64;
    while out.len() < target {
        let expr = k8s_expr(rng);
        let zone = pick_str(rng, &STABLE_ZONES);
        let from = pick_str(rng, &ANCHORS);
        let seed_for_row = Seed::new("k8s", "k8s", zone);
        let tags = rule_tags(&expr);
        let derivation = format!(
            "SplitMix64 stream k8s seed {seed} row {row}; 5-field k8s/robfig grammar; anchor {from}"
        );
        let query = if row % 5 < 3 {
            next_q(&seed_for_row, &expr, from, 5, tags, derivation)
        } else {
            match_q(
                &seed_for_row,
                &expr,
                from,
                probes(from, &[0, 60, 3600, 86400], true)?,
                tags,
                derivation,
            )
        };
        out.push(query);
        row += 1;
    }
    Ok(())
}

fn generate_quartz(seed: u64) -> Result<Vec<Query>> {
    let mut rng = SplitMix64::new(seed ^ 0x515a_545a_0001);
    let utc = Seed::new("quartz", "quartz", "UTC");
    let mut out = vec![
        next_q(&utc, "0 0 12 L * ?", "2025-01-01T00:00:00Z", 12, tag_list(&["ec:EC-ORX-003"]), "EC-ORX-003 Quartz last day of month in 2025; 12 firings include 2025-02-28 and 2025-04-30; R-06 8".to_string()),
        next_q(&utc, "29 5 2 23 2 ? 2025", "2025-01-01T00:00:00Z", 1, tag_list(&["ec:EC-ORX-004"]), "EC-ORX-004 Quartz year field 2025 with a single February firing; R-06 8".to_string()),
        next_q(&utc, "0 0 0 ? * 2#5", DEMO, 4, tag_list(&["ec:EC-ORX-014", "ec:EC-ORX-027"]), "EC-ORX-014/027 Quartz fifth Monday (DOW 1=Sun, so 2#5); R-06 8".to_string()),
        next_q(&utc, "0 0 9 15W,LW * ?", "2027-01-01T00:00:00Z", 24, tag_list(&["ec:EC-QZ-079"]), "EC-QZ-079 measured on the Quartz 2.5.2 jar: 23 firings in 2027 and none on 2027-05-31; the 24th firing is in 2028; DIV-QZ-32".to_string()),
    ];
    fill_quartz(&mut out, &mut rng, seed)?;
    Ok(out)
}

fn fill_quartz(out: &mut Vec<Query>, rng: &mut SplitMix64, seed: u64) -> Result<()> {
    let mut row = 0u64;
    while out.len() < 2500 {
        let expr = quartz_expr(rng);
        let zone = pick_str(rng, &STABLE_ZONES);
        let from = pick_str(rng, &ANCHORS);
        let seed_for_row = Seed::new("quartz", "quartz", zone);
        let derivation = format!(
            "SplitMix64 stream quartz seed {seed} row {row}; 6/7-field Quartz grammar; anchor {from}"
        );
        let query = match row % 10 {
            0..=4 => next_q(&seed_for_row, &expr, from, 5, Vec::new(), derivation),
            5..=7 => prev_q(&seed_for_row, &expr, from, 3, Vec::new(), derivation),
            _ => match_q(
                &seed_for_row,
                &expr,
                from,
                probes(from, &[0, 1, 30, 3600], false)?,
                Vec::new(),
                derivation,
            ),
        };
        out.push(query);
        row += 1;
    }
    Ok(())
}

fn dst_grid(seed: u64) -> Result<Vec<Query>> {
    let start = epoch("2024-01-01T00:00:00Z")?;
    let end = epoch("2031-01-01T00:00:00Z")?;
    let mut out = Vec::new();
    for zone in STABLE_ZONES {
        for transition in transitions(zone, start, end)? {
            append_dst_transition(&mut out, zone, &transition, seed)?;
        }
    }
    let apia_start = epoch("2011-01-01T00:00:00Z")?;
    let apia_end = epoch("2012-01-01T00:00:00Z")?;
    for transition in transitions(APIA_2011, apia_start, apia_end)? {
        append_dst_transition(&mut out, APIA_2011, &transition, seed)?;
    }
    Ok(out)
}

fn append_dst_transition(
    out: &mut Vec<Query>,
    zone: &str,
    transition: &Transition,
    seed: u64,
) -> Result<()> {
    let kind = if transition.after > transition.before {
        "dst-gap"
    } else {
        "dst-fold"
    };
    let anchors = [transition.at - 10_800, transition.at - 1];
    for (anchor_index, anchor) in anchors.iter().enumerate() {
        let from = Timestamp::from_second(*anchor)
            .map(|value| value.to_string())
            .with_context(|| format!("anchor for transition at {}", transition.at))?;
        for (shape_index, shape) in SHAPES.iter().enumerate() {
            let mut tags = tag_list(&["dst", kind]);
            if zone == "Europe/Dublin" && *shape == "30 1 * * *" {
                tags.push("ec:EC-ORX-007".to_string());
            }
            let derivation = format!(
                "tzdata 2026f transition {} ({} -> {}); anchor = transition {} = {from}; shape {shape}; R-06 2.9/3.1",
                transition.at,
                transition.before,
                transition.after,
                if anchor_index == 0 { "- 3 h" } else { "- 1 s" }
            );
            let zone_seed = Seed::new("vixie", "cronie", zone);
            let query = match shape_index {
                0..=5 => next_q(&zone_seed, shape, &from, 6, tags, derivation),
                6..=8 => prev_q(&zone_seed, shape, &from, 6, tags, derivation),
                _ => match_q(
                    &zone_seed,
                    shape,
                    &from,
                    probes(&from, &[0, 60, 3600, -60, 86400, -3600], true)?,
                    tags,
                    derivation,
                ),
            };
            out.push(query);
            let _ = seed;
        }
    }
    Ok(())
}

fn dst_extras() -> Result<Vec<Query>> {
    let ny = Seed::new("vixie", "cronie", "America/New_York");
    let mut out = vec![
        next_q(&ny, "30 2 * * *", "2027-03-13T00:00:00Z", 3, tag_list(&["ec:EC-ORX-005", "ec:EC-ORX-026", "dst-gap"]), "EC-ORX-005/026 New York 2027-03-14 gap; anchor is the day before; R-06 8.5 row 1".to_string()),
        next_q(&Seed::new("vixie", "cronie", "Nowhere/Nope"), "0 0 * * *", DEMO, 1, tag_list(&["ec:EC-ORX-023"]), "EC-ORX-023 a zone missing from TZDIR must be crashed, never a silent UTC answer; R-06 18.6".to_string()),
    ];
    let fold_start = epoch("2027-01-01T00:00:00Z")?;
    let fold_end = epoch("2028-01-01T00:00:00Z")?;
    if let Some(fold) = transitions("Australia/Lord_Howe", fold_start, fold_end)?
        .into_iter()
        .find(|transition| transition.after < transition.before)
    {
        let from = Timestamp::from_second(fold.at - 10_800)?.to_string();
        out.push(next_q(
            &Seed::new("vixie", "cronie", "Australia/Lord_Howe"),
            "15 1 * * *",
            &from,
            3,
            tag_list(&["ec:EC-ORX-006", "dst-fold"]),
            format!(
                "EC-ORX-006 Lord Howe 30-minute fold at {}; anchor = transition - 3 h; R-06 8",
                fold.at
            ),
        ));
    }
    let apia_start = epoch("2011-12-01T00:00:00Z")?;
    let apia_end = epoch("2012-01-01T00:00:00Z")?;
    if let Some(skip) = transitions(APIA_2011, apia_start, apia_end)?
        .into_iter()
        .last()
    {
        let from = Timestamp::from_second(skip.at - 10_800)?.to_string();
        out.push(next_q(
            &Seed::new("vixie", "cronie", APIA_2011),
            "0 12 * * *",
            &from,
            3,
            tag_list(&["ec:EC-ORX-008", "dst-gap"]),
            format!(
                "EC-ORX-008 Apia 2011-12-30 skipped day at {}; anchor = transition - 3 h; R-06 8",
                skip.at
            ),
        ));
    }
    Ok(out)
}

fn dst_witnesses() -> Vec<Query> {
    let ny = Seed::new("vixie", "cronie", "America/New_York");
    let from = "2027-11-07T03:00:00Z";
    vec![
        next_q(
            &ny,
            "0 * * * *",
            from,
            5,
            tag_list(&["witness:dst-fold-wildcard", "dst-fold"]),
            "README/demo fold witness; fold at 2027-11-07T06:00Z minus 3 h; R-06 2.4/8.5"
                .to_string(),
        ),
        next_q(
            &ny,
            "0 0-23 * * *",
            from,
            5,
            tag_list(&["witness:dst-fold-fixed", "dst-fold"]),
            "README/demo fold witness; fixed job starts once in the repeated hour; R-06 2.4/8.5"
                .to_string(),
        ),
        next_q(
            &ny,
            "30 * * * *",
            from,
            5,
            tag_list(&["witness:dst-fold-wildcard-30", "dst-fold"]),
            "README/demo fold witness at :30; R-06 2.4/8.5".to_string(),
        ),
        next_q(
            &ny,
            "30 0-23 * * *",
            from,
            5,
            tag_list(&["witness:dst-fold-fixed-30", "dst-fold"]),
            "README/demo fold witness at :30 for the fixed job; R-06 2.4/8.5".to_string(),
        ),
    ]
}

fn generate_dst(seed: u64) -> Result<Vec<Query>> {
    let mut out = dst_grid(seed)?;
    out.extend(dst_extras()?);
    out.extend(dst_witnesses());
    Ok(out)
}

const ACCEPT_EDGES: [(&str, &str, &[&str], &str); 15] = [
    (
        "vixie",
        "*/0 * * * *",
        &["ec:EC-ORX-013"],
        "EC-ORX-013 step 0 refusal; R-06 8",
    ),
    (
        "vixie",
        "60 * * * *",
        &["ec:EC-ORX-013"],
        "EC-ORX-013 minute 60 refusal; R-06 8",
    ),
    (
        "vixie",
        "1- * * * *",
        &["ec:EC-ORX-013"],
        "EC-ORX-013 open range refusal; R-06 8",
    ),
    (
        "vixie",
        "0 0 * * 5-2",
        &["ec:EC-RANGE-02"],
        "EC-RANGE-02 reversed range; vixie/robfig reject, Quartz wraps; R-06 3.3",
    ),
    (
        "vixie",
        "5-5/0 * * * *",
        &["ec:EC-STEP-04"],
        "EC-STEP-04 step 0 refusal; R-06 3.3",
    ),
    (
        "quartz",
        "0 0 0 ? * 1#0",
        &["ec:EC-DOW-03"],
        "EC-DOW-03 croniter #0/#7 rejection; R-06 3.3",
    ),
    (
        "quartz",
        "0 0 0 ? * 1#7",
        &["ec:EC-DOW-03"],
        "EC-DOW-03 croniter #0/#7 rejection; R-06 3.3",
    ),
    (
        "vixie",
        "0 0 ? * 1",
        &["ec:EC-DOMDOW-03"],
        "EC-DOMDOW-03 ? in vixie must be refused; R-06 3.1",
    ),
    (
        "quartz",
        "0 0 0 1 * 1",
        &["ec:EC-DOMDOW-08"],
        "EC-DOMDOW-08 Quartz rejects both DOM and DOW specified; R-06 3.1",
    ),
    (
        "quartz",
        "0 0 0 ? * 1 2120",
        &["ec:EC-YEAR-01"],
        "EC-YEAR-01 Quartz year acceptance window; R-06 3.3",
    ),
    (
        "quartz",
        "0 0 0 ? * 1 2200",
        &["ec:EC-YEAR-02"],
        "EC-YEAR-02 croniter year range ends at 2099; R-06 3.3",
    ),
    (
        "k8s",
        "@every 1h30m",
        &["ec:EC-MACRO-01"],
        "EC-MACRO-01 robfig @every is a constant delay, not cron; R-06 3.3",
    ),
    (
        "vixie",
        "@minutely",
        &["ec:EC-MACRO-02"],
        "EC-MACRO-02 cron-parser-only macro must be refused; R-06 3.3",
    ),
    (
        "vixie",
        "\u{ff10} * * * *",
        &["ec:EC-PARSE-01", "accept-unicode"],
        "EC-PARSE-01 fullwidth digit must be refused; R-06 3.3",
    ),
    (
        "vixie",
        "0\u{00a0}0 * * *",
        &["ec:EC-PARSE-01", "accept-unicode"],
        "EC-PARSE-01 NBSP must be refused; R-06 3.3",
    ),
];

fn accept_edges() -> Vec<Query> {
    let utc = Seed::new("vixie", "cronie", "UTC");
    let k8s = Seed::new("k8s", "k8s", "UTC");
    let quartz = Seed::new("quartz", "quartz", "UTC");
    ACCEPT_EDGES
        .iter()
        .map(|(dialect, expr, tags, derivation)| {
            let seed = if *dialect == "k8s" {
                &k8s
            } else if *dialect == "quartz" {
                &quartz
            } else {
                &utc
            };
            parse_q(seed, expr, tag_list(tags), (*derivation).to_string())
        })
        .collect()
}

fn generate_accept(seed: u64) -> Vec<Query> {
    let mut rng = SplitMix64::new(seed ^ 0x4143_4345_5054);
    let mut out = accept_edges();
    fill_accept(&mut out, &mut rng, seed);
    out
}

fn fill_accept(out: &mut Vec<Query>, rng: &mut SplitMix64, seed: u64) {
    let mut row = 0u64;
    while out.len() < 1500 {
        let choice = rng.below(100);
        let (dialect, runtime, expr) = if choice < 70 {
            let base = vixie_expr(rng);
            let expr = if rng.below(100) < 55 {
                damage_expr(rng, &base)
            } else {
                base
            };
            ("vixie", "cronie", expr)
        } else if choice < 85 {
            let base = k8s_expr(rng);
            let expr = if rng.below(100) < 55 {
                damage_expr(rng, &base)
            } else {
                base
            };
            ("k8s", "k8s", expr)
        } else {
            let base = quartz_expr(rng);
            let expr = if rng.below(100) < 55 {
                damage_expr(rng, &base)
            } else {
                base
            };
            ("quartz", "quartz", expr)
        };
        let seed_for_row = Seed::new(dialect, runtime, "UTC");
        let derivation = format!(
            "SplitMix64 stream accept seed {seed} row {row}; parse corpus ({dialect}); R-06 2.11/3.3"
        );
        out.push(parse_q(&seed_for_row, &expr, Vec::new(), derivation));
        row += 1;
    }
}

fn generate_rare(seed: u64) -> Vec<Query> {
    let mut rng = SplitMix64::new(seed ^ 0x5241_5245_0001);
    let utc = Seed::new("vixie", "cronie", "UTC");
    let mut out = vec![
        next_q(&utc, "0 0 29 2 *", "2096-03-01T00:00:00Z", 3, tag_list(&["ec:EC-ORX-009", "rare"]), "EC-ORX-009 leap day from 2096-03-01; the next firing is 2104-02-29, an 8-year gap; R-06 2.11/8.5".to_string()),
        next_q(&utc, "0 0 29 2 1", "2025-01-01T00:00:00Z", 3, tag_list(&["rare"]), "R-06 2.3: robfig has no star bit for 0 0 29 2 1, so February Mondays are OR; sparse day-rule corpus".to_string()),
        prev_q(&utc, "0 0 31 2 *", "2025-01-01T00:00:00Z", 1, tag_list(&["rare"]), "R-06 2.11: an impossible February day checks the previous-side horizon and no_result".to_string()),
    ];
    fill_rare(&mut out, &mut rng, seed);
    out
}

fn fill_rare(out: &mut Vec<Query>, rng: &mut SplitMix64, seed: u64) {
    let mut row = 0u64;
    while out.len() < 200 {
        let expr = pick_str(rng, &RARE);
        let zone = pick_str(rng, &STABLE_ZONES);
        let from = pick_str(rng, &RARE_ANCHORS);
        let seed_for_row = Seed::new("vixie", "cronie", zone);
        let mut tags = rule_tags(expr);
        tags.push("rare".to_string());
        let derivation = format!(
            "SplitMix64 stream rare seed {seed} row {row}; sparse day-rule schedule; anchor {from}; R-06 2.11"
        );
        let query = if row % 5 < 2 {
            prev_q(&seed_for_row, expr, from, 3, tags, derivation)
        } else {
            next_q(&seed_for_row, expr, from, 3, tags, derivation)
        };
        out.push(query);
        row += 1;
    }
}

const USAGE: &str = "usage: cargo xtask gen-queries [--seed <u64>]";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn hash_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn render_set(queries: &mut [Query], set: &str) -> Result<String> {
    let mut rendered = String::new();
    for (index, query) in queries.iter_mut().enumerate() {
        query.qid = format!("Q-{set}-{:06}", index + 1);
        let line = serde_json::to_string(query)
            .with_context(|| format!("serialize {set} row {}", index + 1))?;
        rendered.push_str(&line);
        rendered.push('\n');
    }
    Ok(rendered)
}

fn write_set(directory: &Path, set: &str, queries: &mut [Query]) -> Result<(usize, String)> {
    let rendered = render_set(queries, set)?;
    let path = directory.join(format!("{set}.jsonl"));
    fs::write(&path, rendered.as_bytes()).with_context(|| format!("write {}", path.display()))?;
    Ok((queries.len(), hash_hex(rendered.as_bytes())))
}

/// Generate the six seeded query files and print their row counts and SHA-256 digests.
pub(crate) fn run(args: &[String]) -> Result<ExitCode> {
    let mut seed: u64 = 2026_1218;
    let mut index = 0;
    while index < args.len() {
        let Some(flag) = args.get(index).map(String::as_str) else {
            break;
        };
        match flag {
            "--seed" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("{USAGE}\nmissing value for --seed");
                    return Ok(ExitCode::from(64));
                };
                if let Ok(parsed) = value.parse::<u64>() {
                    seed = parsed;
                } else {
                    eprintln!("{USAGE}\ninvalid --seed value {value:?}");
                    return Ok(ExitCode::from(64));
                }
                index += 2;
            }
            other => {
                eprintln!("{USAGE}\nunknown argument {other:?}");
                return Ok(ExitCode::from(64));
            }
        }
    }
    let directory = repo_root().join("fixtures").join("oracle").join("queries");
    println!(
        "xtask gen-queries: {} stable zones, {} deny zones for the later comparator",
        STABLE_ZONES.len(),
        DENY_ZONES.len()
    );
    fs::create_dir_all(&directory).with_context(|| format!("create {}", directory.display()))?;
    let mut sets = vec![
        ("vixie", generate_vixie(seed)?),
        ("k8s", generate_k8s(seed)?),
        ("quartz", generate_quartz(seed)?),
        ("dst", generate_dst(seed)?),
        ("accept", generate_accept(seed)),
        ("rare", generate_rare(seed)),
    ];
    let mut total = 0usize;
    for (set, queries) in &mut sets {
        let (count, digest) = write_set(&directory, set, queries)?;
        total += count;
        println!("xtask gen-queries: {set} {count} rows, sha256 {digest}");
    }
    println!("xtask gen-queries: OK ({total} queries, seed {seed})");
    Ok(ExitCode::SUCCESS)
}
