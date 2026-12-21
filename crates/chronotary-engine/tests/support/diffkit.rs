//! Shared differential fuzzing kit: a hand-written decoder and the three
//! comparisons used by the fuzz targets and the stable replay test.
//!
//! This file is included with `#[path]` from `fuzz/fuzz_targets/*.rs`, so it may
//! refer only to `chronotary_core`, `chronotary_oracle` and `chronotary_engine`
//! paths; it never uses a crate-relative or parent-module path.

// Each fuzz target includes the whole kit and calls one check; unused siblings are expected.
#![allow(dead_code)]

use std::collections::BTreeSet;

use chronotary_core::{
    Code, DecideCtx, Diagnostics, Dialect, DstNote, ErrorCode, EvalCtx, Evidence, Limits, Pair,
    ParseOptions, Runtime, Schedule, Trigger, YearSpec, ZoneSpec, contains, decide_eq,
    escape_for_display, next_with_reason, parse, prev,
};
use chronotary_engine::{OracleCertifier, Timestamp, cross_parse, oracle_dialect};
use chronotary_oracle::{
    OZone, OracleError, OracleSchedule, fire_set, fires_at, parse_text, relate,
};

/// The maximum expression length the fuzz decoder builds.
const MAX_TEXT: usize = 512;

/// Unix seconds at `2200-01-01T00:00:00Z`, the exclusive end of the instant domain.
const INSTANT_LIMIT: i64 = 84_006 * 86_400;

/// One civil day in seconds.
const DAY: i64 = 86_400;

/// The oracle window for minute-resolution schedules.
const WINDOW_MINUTE: i64 = 8 * DAY;

/// The oracle window for second-resolution schedules.
const WINDOW_SECOND: i64 = 2 * DAY;

/// The fixed domain start used by `decide_eq` for the equivalence check.
const FROM: i64 = 1_797_616_800;

/// The dialects whose grammar the oracle's text parser models.
const DIALECTS: [Dialect; 5] = [
    Dialect::Vixie,
    Dialect::Posix,
    Dialect::Gha,
    Dialect::K8s,
    Dialect::Quartz,
];

/// The zones the decoder can select.
const IANA_ZONES: [&str; 8] = [
    "America/New_York",
    "Europe/London",
    "Australia/Lord_Howe",
    "Asia/Kolkata",
    "Pacific/Chatham",
    "America/Sao_Paulo",
    "Africa/Casablanca",
    "Etc/GMT-14",
];

/// One decoded differential input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffInput {
    /// The core dialect under test.
    pub dialect: Dialect,
    /// The runtime whose default policy row is used.
    pub runtime: Runtime,
    /// The schedule text.
    pub text: String,
    /// The zone the schedule is evaluated in.
    pub zone: ZoneSpec,
    /// Unix seconds in `1970-01-01 ..= 2199-12-31`.
    pub instant: i64,
    /// A mutated second text for the equivalence target.
    pub other: Option<String>,
}

/// The result of one differential comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Core and oracle agree, or the comparison is out of scope.
    Agree,
    /// A documented modelling gap; the string is the exact reason.
    Skip(&'static str),
    /// A real disagreement, escaped for display.
    Mismatch(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Second,
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
}

impl Field {
    fn bounds(self, dialect: Dialect) -> (u8, u8) {
        match self {
            Self::Second | Self::Minute => (0, 59),
            Self::Hour => (0, 23),
            Self::Dom => (1, 31),
            Self::Month => (1, 12),
            Self::Dow if dialect == Dialect::Quartz => (1, 7),
            Self::Dow => (0, 6),
        }
    }
}

struct Rng<'a> {
    bytes: &'a [u8],
    index: usize,
    state: u8,
}

impl<'a> Rng<'a> {
    fn new(bytes: &'a [u8], seed: u8) -> Self {
        Self {
            bytes,
            index: 0,
            state: seed,
        }
    }

    fn next(&mut self) -> u8 {
        if let Some(byte) = self.bytes.get(self.index) {
            self.index = self.index.saturating_add(1);
            return *byte;
        }
        self.state = self.state.wrapping_mul(31).wrapping_add(17);
        self.state
    }
}

/// Decodes fuzzer bytes into an input, or returns `None` when the input is too short.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<DiffInput> {
    let prefix = bytes.get(..11)?;
    let dialect = *DIALECTS.get(usize::from(prefix[0]) % DIALECTS.len())?;
    let runtimes = dialect.allowed_runtimes();
    let runtime = *runtimes.get(usize::from(prefix[1]) % runtimes.len())?;
    let zone = zone_from(prefix[2], runtime);
    let mut raw = [0_u8; 8];
    raw.copy_from_slice(prefix.get(3..11)?);
    let span = u64::try_from(INSTANT_LIMIT).ok()?;
    let instant = i64::try_from(u64::from_le_bytes(raw) % span).ok()?;
    let seed = prefix[0]
        .wrapping_mul(31)
        .wrapping_add(prefix[1])
        .wrapping_add(prefix[2]);
    let mut rng = Rng::new(bytes.get(11..).unwrap_or(&[]), seed);
    let text = build_text(dialect, &mut rng);
    let other = Some(mutate(&text, &mut rng));
    Some(DiffInput {
        dialect,
        runtime,
        text,
        zone,
        instant,
        other,
    })
}

fn zone_from(byte: u8, runtime: Runtime) -> ZoneSpec {
    if byte.is_multiple_of(9) {
        return ZoneSpec::Utc;
    }
    let name = IANA_ZONES
        .get(usize::from(byte) % IANA_ZONES.len())
        .copied()
        .unwrap_or("UTC");
    // WHY: core has no policy row for POSIX in an IANA zone; the comparison has no
    // oracle row to compare with, so the decoder keeps POSIX in UTC.
    if runtime == Runtime::Posix {
        return ZoneSpec::Utc;
    }
    ZoneSpec::Iana(name.to_string())
}

fn build_text(dialect: Dialect, rng: &mut Rng<'_>) -> String {
    let fields = if dialect == Dialect::Quartz {
        [
            Field::Second,
            Field::Minute,
            Field::Hour,
            Field::Dom,
            Field::Month,
            Field::Dow,
        ]
        .as_slice()
    } else {
        [
            Field::Minute,
            Field::Hour,
            Field::Dom,
            Field::Month,
            Field::Dow,
        ]
        .as_slice()
    };
    let mut parts: Vec<String> = fields
        .iter()
        .map(|field| field_text(dialect, *field, rng))
        .collect();
    if dialect == Dialect::Quartz {
        // Quartz requires exactly one of DOM and DOW to be `?`.
        if rng.next() & 1 == 0 {
            parts[3] = "?".to_string();
            parts[5] = non_question(dialect, Field::Dow, rng);
        } else {
            parts[5] = "?".to_string();
            parts[3] = non_question(dialect, Field::Dom, rng);
        }
    }
    let mut text = parts.join(" ");
    if text.len() > MAX_TEXT {
        text.truncate(MAX_TEXT);
    }
    text
}

fn non_question(dialect: Dialect, field: Field, rng: &mut Rng<'_>) -> String {
    for _ in 0..4 {
        let text = field_text(dialect, field, rng);
        if text != "?" && !text.is_empty() {
            return text;
        }
    }
    "*".to_string()
}

fn field_text(dialect: Dialect, field: Field, rng: &mut Rng<'_>) -> String {
    let count = 1 + usize::from(rng.next() % 3);
    let mut text = String::new();
    for index in 0..count {
        if index > 0 {
            text.push(',');
        }
        text.push_str(&item_text(dialect, field, rng));
        if text.len() > MAX_TEXT {
            text.truncate(MAX_TEXT);
            return text;
        }
    }
    text
}

fn item_text(dialect: Dialect, field: Field, rng: &mut Rng<'_>) -> String {
    let (lo, hi) = field.bounds(dialect);
    let span = u16::from(hi.saturating_sub(lo)).saturating_add(1);
    let number = |rng: &mut Rng<'_>| -> u8 {
        let offset = u16::from(rng.next()) % span;
        u8::try_from(u16::from(lo).saturating_add(offset)).unwrap_or(lo)
    };
    let roll = rng.next();
    if roll.is_multiple_of(16) {
        let raw = rng.next();
        return char::from(raw.clamp(0x21, 0x7e)).to_string();
    }
    match roll % 9 {
        0 => "*".to_string(),
        1 => "?".to_string(),
        3 => format!("{}-{}", number(rng), number(rng)),
        4 => {
            let step = 1 + rng.next() % 7;
            format!("*/{step}")
        }
        5 => name_text(dialect, field, rng).unwrap_or_else(|| number(rng).to_string()),
        6 if dialect == Dialect::Quartz && field == Field::Dow => {
            format!("{}#{}", number(rng).clamp(1, 7), 1 + rng.next() % 5)
        }
        6 if dialect == Dialect::Quartz && field == Field::Dom => {
            if rng.next() & 1 == 0 {
                "L".to_string()
            } else {
                format!("{}W", number(rng))
            }
        }
        2 | 6 => number(rng).to_string(),
        7 => {
            let step = 1 + rng.next() % 7;
            format!("{}/{step}", number(rng))
        }
        _ => {
            let step = 1 + rng.next() % 7;
            format!("{}-{}/{step}", number(rng), number(rng))
        }
    }
}

fn name_text(dialect: Dialect, field: Field, rng: &mut Rng<'_>) -> Option<String> {
    if dialect == Dialect::Posix {
        return None;
    }
    match field {
        Field::Month => {
            const NAMES: [&str; 12] = [
                "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
            ];
            let name = *NAMES.get(usize::from(rng.next()) % NAMES.len())?;
            Some(name.to_string())
        }
        Field::Dow => {
            const NAMES: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
            let name = *NAMES.get(usize::from(rng.next()) % NAMES.len())?;
            Some(name.to_string())
        }
        _ => None,
    }
}

fn mutate(text: &str, rng: &mut Rng<'_>) -> String {
    let options: [(&str, &str); 4] = [
        ("*/15", "0,15,30,45"),
        ("0,15,30,45", "*/15"),
        ("SUN", "0"),
        ("MON", "1"),
    ];
    for (from, to) in options {
        if let Some(position) = text.find(from) {
            let mut changed = String::with_capacity(text.len() + 8);
            changed.push_str(text.get(..position).unwrap_or(""));
            changed.push_str(to);
            changed.push_str(
                text.get(position.saturating_add(from.len())..)
                    .unwrap_or(""),
            );
            if changed != text {
                if changed.len() > MAX_TEXT {
                    changed.truncate(MAX_TEXT);
                }
                return changed;
            }
        }
    }
    let tokens = ["*", "0", "1-2", "*/2", "?"];
    let token = tokens
        .get(usize::from(rng.next()) % tokens.len())
        .copied()
        .unwrap_or("0");
    let mut fields: Vec<&str> = text.split_whitespace().collect();
    if fields.is_empty() {
        return token.to_string();
    }
    let index = usize::from(rng.next()) % fields.len();
    if let Some(slot) = fields.get_mut(index) {
        *slot = token;
    }
    let mut changed = fields.join(" ");
    if changed == text {
        changed.push(' ');
        changed.push_str(token);
    }
    if changed.len() > MAX_TEXT {
        changed.truncate(MAX_TEXT);
    }
    changed
}

fn options(input: &DiffInput) -> ParseOptions {
    ParseOptions {
        dialect: input.dialect,
        runtime: Some(input.runtime),
        zone: Some(input.zone.clone()),
        limits: Limits::default(),
    }
}

enum OracleFailure {
    Unsupported,
    Rejected(&'static str),
}

fn oracle_parse(input: &DiffInput, text: &str) -> Result<OracleSchedule, OracleFailure> {
    let Some(dialect) = oracle_dialect(input.dialect, input.runtime) else {
        return Err(OracleFailure::Unsupported);
    };
    parse_text(dialect, text).map_err(|error| match error {
        OracleError::ParseRejected(reason) | OracleError::Unsupported(reason) => {
            OracleFailure::Rejected(reason)
        }
        _ => OracleFailure::Unsupported,
    })
}

fn is_limit(diagnostics: &Diagnostics) -> bool {
    diagnostics.0.first().is_some_and(|diagnostic| {
        matches!(
            diagnostic.code,
            Code::E(ErrorCode::InputTooLong | ErrorCode::TooManyItems | ErrorCode::SearchBudget)
        )
    })
}

fn is_unmodelled(reason: &'static str) -> bool {
    // WHY: these are the oracle's documented text-parser gaps (MOD-00 5.7).
    // A blanket skip on every ParseRejected would hide the parse bugs this target hunts.
    matches!(reason, "macro" | "prefix")
}

fn is_random(schedule: &Schedule) -> bool {
    matches!(&schedule.trigger, Trigger::Calendar(calendar) if calendar.nondeterministic)
}

fn mismatch(detail: impl AsRef<str>) -> Outcome {
    Outcome::Mismatch(escape_for_display(detail.as_ref()).into_owned())
}

fn parse_side(input: &DiffInput, text: &str) -> Result<(Schedule, OracleSchedule), Outcome> {
    let core = parse(text, &options(input));
    if let Err(diagnostics) = &core
        && is_limit(diagnostics)
    {
        return Err(Outcome::Skip("core limit"));
    }
    match (core, oracle_parse(input, text)) {
        (Ok(schedule), Ok(oracle)) => Ok((schedule, oracle)),
        (Err(_), Err(_)) => Err(Outcome::Agree),
        (Err(diagnostics), Ok(_)) => Err(mismatch(format!(
            "core rejected but the oracle accepted: {}",
            first_message(&diagnostics)
        ))),
        (Ok(_), Err(OracleFailure::Unsupported)) => Err(Outcome::Skip("oracle unmodelled")),
        (Ok(schedule), Err(OracleFailure::Rejected(reason))) => {
            // WHY: the oracle has no syntax for cronie's random `~` by design, and the
            // product refuses to decide such schedules (E200). Found by the diff_eq fuzzer.
            // WHY: Debian accepts a reversed range as an empty field (CIT-DEBIAN-02,
            // T-03-027); the oracle's grammar has no Debian quirks. Found by diff_parse.
            let debian_range = input.runtime == Runtime::Debian && reason == "range";
            if is_unmodelled(reason) || is_random(&schedule) || debian_range {
                Err(Outcome::Skip("oracle unmodelled"))
            } else {
                Err(mismatch(format!(
                    "core accepted but the oracle rejected ({reason})"
                )))
            }
        }
    }
}

fn first_message(diagnostics: &Diagnostics) -> String {
    diagnostics.0.first().map_or_else(
        || "no diagnostic".to_string(),
        |diagnostic| diagnostic.message.clone(),
    )
}

/// Compares core's parse with the oracle's clean-room text parse.
#[must_use]
pub fn check_parse(input: &DiffInput) -> Outcome {
    match parse_side(input, &input.text) {
        Ok((schedule, _oracle)) => {
            let Some(dialect) = oracle_dialect(input.dialect, input.runtime) else {
                return Outcome::Skip("oracle unmodelled");
            };
            match cross_parse(&input.text, dialect, &schedule) {
                chronotary_engine::CrossParse::Agree => Outcome::Agree,
                chronotary_engine::CrossParse::OracleRejected(_) => {
                    Outcome::Skip("oracle unmodelled")
                }
                chronotary_engine::CrossParse::Mismatch { .. } => {
                    mismatch("the bridge and the text parser disagree")
                }
            }
        }
        Err(outcome) => outcome,
    }
}

/// Compares core's next and previous answers with the oracle's fire sets.
#[must_use]
pub fn check_next(input: &DiffInput) -> Outcome {
    check_next_with(input, &core_next)
}

/// The same check with an injectable `next` function, so the checker can be shown to fail.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn check_next_with(
    input: &DiffInput,
    next: &dyn Fn(&Schedule, Timestamp) -> Option<Timestamp>,
) -> Outcome {
    let (schedule, oracle_schedule) = match parse_side(input, &input.text) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let Some(row) = row_id(&input.zone, input.runtime) else {
        return Outcome::Skip("rd");
    };
    let zone = oracle_zone(&input.zone);
    let Ok(instant) = Timestamp::from_second(input.instant) else {
        return Outcome::Skip("range");
    };
    let Ok(ctx) = EvalCtx::for_schedule(&schedule, None, None, Limits::default()) else {
        return Outcome::Skip("rd");
    };
    for probe in probes(input) {
        if core_runtime_dependent(&schedule, probe) {
            return Outcome::Skip("rd");
        }
        let Ok(probe_ts) = Timestamp::from_second(probe) else {
            continue;
        };
        let oracle_fires = match fires_at(&oracle_schedule, &zone, row, probe) {
            Ok(value) => value,
            Err(OracleError::RuntimeDependent(_)) => return Outcome::Skip("rd"),
            Err(error) => return mismatch(format!("oracle error at {probe}: {error}")),
        };
        let core_fires = match contains(&schedule, probe_ts, &ctx) {
            Ok(value) => value,
            Err(diagnostics) => {
                return if is_runtime_dependent(&diagnostics) {
                    Outcome::Skip("rd")
                } else {
                    mismatch(format!(
                        "core contains failed at {probe}: {}",
                        first_message(&diagnostics)
                    ))
                };
            }
        };
        if core_fires != oracle_fires {
            return mismatch(format!(
                "point {probe}: core contains={core_fires}, oracle fires_at={oracle_fires}"
            ));
        }
    }
    let window = window_seconds(&schedule);
    let next_instant = next(&schedule, instant).map(Timestamp::as_second);
    if let Some(value) = next_instant
        && value <= input.instant
    {
        return mismatch(format!(
            "next {value} is not strictly after {}",
            input.instant
        ));
    }
    let within = next_instant.is_some_and(|value| value <= input.instant.saturating_add(window));
    if within {
        let Some(value) = next_instant else {
            return mismatch("next is missing inside the window");
        };
        let Ok(set) = oracle_set(
            &oracle_schedule,
            &zone,
            row,
            input.instant.saturating_add(1),
            value.saturating_add(1),
        ) else {
            return Outcome::Skip("rd");
        };
        let expected: BTreeSet<i64> = [value].into_iter().collect();
        if set != expected {
            return mismatch(format!("next {value}: oracle fire set is {set:?}"));
        }
    } else {
        let Ok(set) = oracle_set(
            &oracle_schedule,
            &zone,
            row,
            input.instant.saturating_add(1),
            input.instant.saturating_add(window),
        ) else {
            return Outcome::Skip("rd");
        };
        if !set.is_empty() {
            return mismatch(format!(
                "next is beyond the window but the oracle fires at {set:?}"
            ));
        }
        if let Some(value) = next_instant {
            let fires = match fires_at(&oracle_schedule, &zone, row, value) {
                Ok(value) => value,
                Err(OracleError::RuntimeDependent(_)) => return Outcome::Skip("rd"),
                Err(error) => return mismatch(format!("oracle error at {value}: {error}")),
            };
            if !fires {
                return mismatch(format!("next {value}: the oracle does not fire there"));
            }
        }
    }
    let previous = core_prev(&schedule, instant).map(Timestamp::as_second);
    if let Some(value) = previous
        && value >= input.instant
    {
        return mismatch(format!(
            "prev {value} is not strictly before {}",
            input.instant
        ));
    }
    let prev_within = previous.is_some_and(|value| value >= input.instant.saturating_sub(window));
    if prev_within {
        let Some(value) = previous else {
            return mismatch("prev is missing inside the window");
        };
        let Ok(set) = oracle_set(&oracle_schedule, &zone, row, value, input.instant) else {
            return Outcome::Skip("rd");
        };
        let expected: BTreeSet<i64> = [value].into_iter().collect();
        if set != expected {
            return mismatch(format!("prev {value}: oracle fire set is {set:?}"));
        }
    } else {
        // WHY: core's span starts at 1970-01-01T00:00Z (A-52 Q-09: prev before it is
        // SpanExhausted), so oracle firings before the epoch are outside the question.
        let Ok(set) = oracle_set(
            &oracle_schedule,
            &zone,
            row,
            input.instant.saturating_sub(window).max(0),
            input.instant,
        ) else {
            return Outcome::Skip("rd");
        };
        if !set.is_empty() {
            return mismatch(format!(
                "prev is beyond the window but the oracle fires at {set:?}"
            ));
        }
        if let Some(value) = previous {
            let fires = match fires_at(&oracle_schedule, &zone, row, value) {
                Ok(value) => value,
                Err(OracleError::RuntimeDependent(_)) => return Outcome::Skip("rd"),
                Err(error) => return mismatch(format!("oracle error at {value}: {error}")),
            };
            if !fires {
                return mismatch(format!("prev {value}: the oracle does not fire there"));
            }
        }
    }
    Outcome::Agree
}

/// Core's next firing after `at`, as the default seam implementation.
#[must_use]
pub fn core_next(schedule: &Schedule, at: Timestamp) -> Option<Timestamp> {
    let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default()).ok()?;
    chronotary_core::next(schedule, at, &ctx)
        .ok()
        .flatten()
        .map(|occurrence| occurrence.instant)
}

fn core_prev(schedule: &Schedule, at: Timestamp) -> Option<Timestamp> {
    let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default()).ok()?;
    prev(schedule, at, &ctx)
        .ok()
        .flatten()
        .map(|occurrence| occurrence.instant)
}

fn oracle_set(
    schedule: &OracleSchedule,
    zone: &OZone,
    row: &str,
    from: i64,
    to: i64,
) -> Result<BTreeSet<i64>, OracleError> {
    fire_set(schedule, zone, row, from, to)
}

fn is_runtime_dependent(diagnostics: &Diagnostics) -> bool {
    diagnostics.0.first().is_some_and(|diagnostic| {
        matches!(
            diagnostic.code,
            Code::E(ErrorCode::QuestionRuntimeDependent)
        )
    })
}

fn core_runtime_dependent(schedule: &Schedule, at: i64) -> bool {
    let Ok(ctx) = EvalCtx::for_schedule(schedule, None, None, Limits::default()) else {
        return false;
    };
    let Ok(instant) = Timestamp::from_second(at) else {
        return false;
    };
    match next_with_reason(schedule, instant, &ctx) {
        Ok(Ok(occurrence)) => matches!(occurrence.dst_note, Some(DstNote::RuntimeDependent { .. })),
        Err(diagnostics) => is_runtime_dependent(&diagnostics),
        Ok(Err(_)) => false,
    }
}

fn window_seconds(schedule: &Schedule) -> i64 {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return WINDOW_SECOND;
    };
    let seconds: Vec<u8> = calendar.seconds.iter().collect();
    if seconds == [0] {
        WINDOW_MINUTE
    } else {
        WINDOW_SECOND
    }
}

fn probes(input: &DiffInput) -> Vec<i64> {
    let mut out = Vec::with_capacity(16);
    out.push(input.instant);
    out.push(input.instant.saturating_sub(1));
    out.push(input.instant.saturating_add(1));
    out.extend(
        transition_probes(&input.zone, input.instant)
            .into_iter()
            .take(8),
    );
    let seed = hash(input);
    for index in 0..5 {
        let offset = i64::from(u8::try_from((seed >> (index * 8)) & 0xff).unwrap_or(0));
        out.push(input.instant.saturating_add(offset.saturating_mul(3_600)));
    }
    let mut step = 1_i64;
    while out.len() < 16 {
        out.push(input.instant.saturating_add(step.saturating_mul(DAY)));
        step = step.saturating_add(1);
    }
    out.truncate(16);
    out.into_iter()
        .map(|value| value.clamp(0, INSTANT_LIMIT.saturating_sub(1)))
        .collect()
}

fn hash(input: &DiffInput) -> u64 {
    let mut value: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.text.bytes().chain(input.dialect_name().bytes()) {
        value ^= u64::from(byte);
        value = value.wrapping_mul(0x0000_0100_0000_01b3);
    }
    value ^ u64::try_from(input.instant).unwrap_or(0)
}

impl DiffInput {
    fn dialect_name(&self) -> &'static str {
        match self.dialect {
            Dialect::Vixie => "vixie",
            Dialect::Posix => "posix",
            Dialect::Gha => "gha",
            Dialect::K8s => "k8s",
            Dialect::Quartz => "quartz",
            Dialect::Aws => "aws",
            Dialect::Spring => "spring",
            Dialect::Systemd => "systemd",
        }
    }
}

fn transition_probes(zone: &ZoneSpec, instant: i64) -> Vec<i64> {
    let ZoneSpec::Iana(name) = zone else {
        return Vec::new();
    };
    let Ok((zone_ref, _)) = chronotary_core::tz::lookup(name) else {
        return Vec::new();
    };
    let mut cache = chronotary_core::TransitionCache::new(&zone_ref);
    let from = instant.saturating_sub(3 * 365 * DAY);
    let to = instant.saturating_add(3 * 365 * DAY);
    if cache.ensure(&zone_ref, from, to).is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for transition in cache.in_range(instant, to).iter().take(4) {
        out.push(transition.at.saturating_sub(1));
        out.push(transition.at.saturating_add(1));
    }
    out
}

fn row_id(zone: &ZoneSpec, runtime: Runtime) -> Option<&'static str> {
    if matches!(zone, ZoneSpec::Utc | ZoneSpec::Fixed { .. }) {
        return Some("utc");
    }
    match runtime {
        Runtime::Cronie => Some("cronie.sys"),
        Runtime::Debian => Some("debian.sys"),
        Runtime::Vixie4 => Some("vixie4.sys"),
        Runtime::Posix => None,
        Runtime::Gha => Some("gha-tz"),
        Runtime::K8s | Runtime::Robfig => Some("k8s"),
        Runtime::Quartz => Some("quartz"),
        Runtime::EventbridgeRule => Some("utc"),
        Runtime::EventbridgeScheduler => Some("eb-scheduler"),
        Runtime::Spring => Some("spring"),
        Runtime::Systemd => Some("systemd"),
    }
}

fn oracle_zone(zone: &ZoneSpec) -> OZone {
    match zone {
        ZoneSpec::Utc => OZone::Utc,
        ZoneSpec::Fixed { offset_seconds } => OZone::Fixed(*offset_seconds),
        ZoneSpec::Iana(name) => OZone::Iana(name.clone()),
    }
}

/// Compares core's equality verdict with the oracle's full-cycle audit and witness.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn check_eq(input: &DiffInput) -> Outcome {
    if !matches!(input.zone, ZoneSpec::Utc | ZoneSpec::Fixed { .. }) {
        return Outcome::Skip("eq zone");
    }
    let Some(other) = input.other.as_deref() else {
        return Outcome::Skip("eq other");
    };
    let left = parse_side(input, &input.text);
    let right = parse_side(input, other);
    let (left_schedule, right_schedule) = match (left, right) {
        (Ok((left, _)), Ok((right, _))) => (left, right),
        (Err(Outcome::Skip(reason)), _) | (_, Err(Outcome::Skip(reason))) => {
            return Outcome::Skip(reason);
        }
        (Err(mismatched @ Outcome::Mismatch(_)), _)
        | (_, Err(mismatched @ Outcome::Mismatch(_))) => return mismatched,
        // Both parsers reject one side, so there is no equality question to compare.
        (Err(Outcome::Agree) | Ok(_), Err(Outcome::Agree)) | (Err(Outcome::Agree), Ok(_)) => {
            return Outcome::Agree;
        }
    };
    if has_year(&left_schedule) || has_year(&right_schedule) {
        return Outcome::Skip("year field");
    }
    let (Ok(oracle_left), Ok(oracle_right)) = (
        chronotary_engine::to_oracle(&left_schedule),
        chronotary_engine::to_oracle(&right_schedule),
    ) else {
        return Outcome::Skip("oracle unmodelled");
    };
    let from = Timestamp::from_second(FROM).unwrap_or_default();
    let ctx = DecideCtx {
        from,
        certifier: Some(&OracleCertifier),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict = match decide_eq(&left_schedule, &right_schedule, &ctx) {
        Ok(verdict) => verdict,
        Err(diagnostics) => {
            return if is_runtime_dependent(&diagnostics) {
                Outcome::Skip("rd")
            } else {
                mismatch(format!("decide_eq failed: {}", first_message(&diagnostics)))
            };
        }
    };
    if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        return Outcome::Skip("rd");
    }
    let relation = relate(&oracle_left, &oracle_right, FROM);
    if verdict.equal != relation.equal {
        return mismatch(format!(
            "core says equal={}, oracle audit says equal={}",
            verdict.equal, relation.equal
        ));
    }
    if verdict.equal {
        return Outcome::Agree;
    }
    let Some(witness) = verdict.witness else {
        return mismatch("core says not equal but produced no witness");
    };
    let instant = witness.instant.as_second();
    if instant < FROM {
        return mismatch(format!("witness {instant} is before the domain start"));
    }
    let zone = oracle_zone(&input.zone);
    let left_fires = match fires_at(&oracle_left, &zone, "utc", instant) {
        Ok(value) => value,
        Err(OracleError::RuntimeDependent(_)) => return Outcome::Skip("rd"),
        Err(error) => return mismatch(format!("oracle error at the witness: {error}")),
    };
    let right_fires = match fires_at(&oracle_right, &zone, "utc", instant) {
        Ok(value) => value,
        Err(OracleError::RuntimeDependent(_)) => return Outcome::Skip("rd"),
        Err(error) => return mismatch(format!("oracle error at the witness: {error}")),
    };
    if left_fires == right_fires {
        return mismatch(format!(
            "witness {instant}: the oracle has left={left_fires}, right={right_fires}"
        ));
    }
    let end = instant.min(FROM.saturating_add(WINDOW_MINUTE));
    if FROM < end {
        let Ok(left_set) = oracle_set(&oracle_left, &zone, "utc", FROM, end) else {
            return Outcome::Skip("rd");
        };
        let Ok(right_set) = oracle_set(&oracle_right, &zone, "utc", FROM, end) else {
            return Outcome::Skip("rd");
        };
        if left_set
            .symmetric_difference(&right_set)
            .any(|value| *value < instant)
        {
            return mismatch(format!(
                "the oracle differs before the witness at {instant}"
            ));
        }
    }
    Outcome::Agree
}

fn has_year(schedule: &Schedule) -> bool {
    matches!(
        &schedule.trigger,
        Trigger::Calendar(calendar) if !matches!(&calendar.years, YearSpec::Any)
    )
}
