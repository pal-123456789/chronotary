//! Bounded-exhaustive small-scope checks: every short single-field string,
//! every DOM x DOW x month atom combination and the day-set census.
//!
//! Part A enumerates every string of length 1..4 over each field's documented
//! alphabet in each Tier-A dialect. Part B compares core's day set with the
//! oracle over all 146,097 days of the 400-year cycle. Part C groups equal day
//! sets and asks `decide_eq` about each class and its neighbours.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;

use chronotary_core::{
    DecideCtx, Dialect, DomItem, DowItem, DstClass, EvalCtx, ExitClass, Limits, NearestWeekdayBase,
    Pair, ParseOptions, Runtime, Schedule, Severity, Trigger, YearSpec, decide_eq, iter, parse,
};
use chronotary_oracle::cycle_days;
use chronotary_oracle::model::{OCombine, ODom, ODow, OracleSchedule};
use chronotary_oracle::text::{ODialect, parse_text};
use jiff::Timestamp;
use serde::Serialize;

use crate::common::CERTIFIER;
use crate::common::sampling::full_run;

const DEMO: &str = "2026-12-18T18:00:00Z";
const CYCLE_DAYS: usize = 146_097;
const MAX_CROSS_CLASS_PAIRS: u64 = 200;
const NUMERIC: &str = "0123456789*,-/";
const MONTH_LETTERS: &str = "ABCDEFGJLMNOPRSTUVYabcdefgjlmnoprstuvy";
const DAY_LETTERS: &str = "ADEFHIMNORSTUWadefhimnorstuw";

/// One field of a Tier-A expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldKind {
    Second,
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
    Year,
}

/// One Tier-A dialect and the parser/field shape used to enumerate it.
#[derive(Clone, Copy)]
struct DialectSpec {
    name: &'static str,
    core: Dialect,
    runtime: Runtime,
    oracle: ODialect,
    fields: &'static [FieldKind],
    quartz: bool,
}

const STANDARD_FIELDS: &[FieldKind] = &[
    FieldKind::Minute,
    FieldKind::Hour,
    FieldKind::Dom,
    FieldKind::Month,
    FieldKind::Dow,
];
const QUARTZ_FIELDS: &[FieldKind] = &[
    FieldKind::Second,
    FieldKind::Minute,
    FieldKind::Hour,
    FieldKind::Dom,
    FieldKind::Month,
    FieldKind::Dow,
    FieldKind::Year,
];

const DIALECTS: &[DialectSpec] = &[
    DialectSpec {
        name: "vixie",
        core: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle: ODialect::Cronie,
        fields: STANDARD_FIELDS,
        quartz: false,
    },
    DialectSpec {
        name: "posix",
        core: Dialect::Posix,
        runtime: Runtime::Posix,
        oracle: ODialect::Posix,
        fields: STANDARD_FIELDS,
        quartz: false,
    },
    DialectSpec {
        name: "gha",
        core: Dialect::Gha,
        runtime: Runtime::Gha,
        oracle: ODialect::Gha,
        fields: STANDARD_FIELDS,
        quartz: false,
    },
    DialectSpec {
        name: "k8s",
        core: Dialect::K8s,
        runtime: Runtime::K8s,
        oracle: ODialect::K8s,
        fields: STANDARD_FIELDS,
        quartz: false,
    },
    DialectSpec {
        name: "quartz",
        core: Dialect::Quartz,
        runtime: Runtime::Quartz,
        oracle: ODialect::Quartz,
        fields: QUARTZ_FIELDS,
        quartz: true,
    },
];

#[derive(Default)]
struct SmallScopeReport {
    strings_total: u64,
    strings_checked: u64,
    accepted: u64,
    rejected: u64,
    panics: u64,
    set_disagreements: u64,
    set_checks_skipped: u64,
    day_rules: u64,
    day_disagreements: u64,
    census_forms: u64,
    census_classes: u64,
    stability_disagreements: u64,
    refusal_disagreements: u64,
    equal_class_checks: u64,
    equal_class_disagreements: u64,
    cross_class_checks: u64,
    cross_class_disagreements: u64,
    used_full_run: bool,
    failures: Vec<String>,
    census_summary: Vec<String>,
}

#[derive(Serialize)]
struct SmallScopeJson {
    schema: &'static str,
    strings: u64,
    accepted: u64,
    rejected: u64,
    panics: u64,
    set_disagreements: u64,
    set_checks_skipped: u64,
    day_rules: u64,
    days: u64,
    day_disagreements: u64,
    census_forms: u64,
    census_classes: u64,
}

static REPORT: OnceLock<SmallScopeReport> = OnceLock::new();

fn report() -> &'static SmallScopeReport {
    REPORT.get_or_init(|| {
        let mut report = SmallScopeReport {
            used_full_run: full_run(),
            ..SmallScopeReport::default()
        };
        let full = report.used_full_run;
        run_field_strings(&mut report, full);
        run_day_rules(&mut report);
        write_outputs(&report);
        print_summary(&report);
        report
    })
}

fn print_summary(report: &SmallScopeReport) {
    println!(
        "small_scope: {} strings ({} checked), accepted {}, rejected {}, panics {}, set_disagreements {}, set_checks_skipped {}; {} day rules x {} days, day_disagreements {}; census {} forms -> {} classes",
        report.strings_total,
        report.strings_checked,
        report.accepted,
        report.rejected,
        report.panics,
        report.set_disagreements,
        report.set_checks_skipped,
        report.day_rules,
        CYCLE_DAYS,
        report.day_disagreements,
        report.census_forms,
        report.census_classes
    );
    for line in &report.census_summary {
        println!("small_scope census {line}");
    }
}

fn target_dir() -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                crate::common::repo_root().join(path)
            }
        }
        _ => crate::common::repo_root().join("target"),
    }
}

fn failure_path() -> PathBuf {
    target_dir().join("chronotary/small_scope_failures.txt")
}

fn write_outputs(report: &SmallScopeReport) {
    let directory = target_dir().join("chronotary");
    std::fs::create_dir_all(&directory).expect("create target/chronotary");
    let json = SmallScopeJson {
        schema: "chronotary/small-scope/v1",
        strings: report.strings_total,
        accepted: report.accepted,
        rejected: report.rejected,
        panics: report.panics,
        set_disagreements: report.set_disagreements,
        set_checks_skipped: report.set_checks_skipped,
        day_rules: report.day_rules,
        days: CYCLE_DAYS as u64,
        day_disagreements: report.day_disagreements,
        census_forms: report.census_forms,
        census_classes: report.census_classes,
    };
    let mut text = serde_json::to_string_pretty(&json).expect("serialize small-scope result");
    text.push('\n');
    std::fs::write(directory.join("small_scope.json"), text).expect("write small_scope.json");
    let path = failure_path();
    if report.failures.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let mut failures = format!(
        "small_scope failures: {}\nchecked: {} of {} strings; day rules: {}; day disagreements: {}\n",
        report.failures.len(),
        report.strings_checked,
        report.strings_total,
        report.day_rules,
        report.day_disagreements
    );
    for failure in &report.failures {
        failures.push_str(failure);
        failures.push('\n');
    }
    std::fs::write(&path, failures).expect("write small_scope_failures.txt");
}

fn enumerate(alphabet: &[char], max_len: usize, visit: &mut impl FnMut(&str)) {
    fn walk(alphabet: &[char], max_len: usize, buffer: &mut String, visit: &mut impl FnMut(&str)) {
        if !buffer.is_empty() {
            visit(buffer);
        }
        if buffer.len() >= max_len {
            return;
        }
        for &character in alphabet {
            buffer.push(character);
            walk(alphabet, max_len, buffer, visit);
            buffer.pop();
        }
    }
    let mut buffer = String::with_capacity(max_len);
    walk(alphabet, max_len, &mut buffer, visit);
}

fn alphabets_for(spec: &DialectSpec, field: FieldKind) -> Vec<(Vec<char>, usize)> {
    let numeric: Vec<char> = NUMERIC.chars().collect();
    let mut alphabets = Vec::new();
    match field {
        FieldKind::Dom => {
            let mut chars = numeric;
            if spec.quartz {
                chars.extend(['?', 'L', 'W']);
            } else if matches!(spec.core, Dialect::Gha | Dialect::K8s) {
                chars.push('?');
            }
            alphabets.push((chars, 4));
        }
        FieldKind::Dow => {
            let mut chars = numeric;
            if spec.quartz {
                chars.extend(['?', 'L', '#']);
            } else if matches!(spec.core, Dialect::Gha | Dialect::K8s) {
                chars.push('?');
            }
            alphabets.push((chars, 4));
            if !matches!(spec.core, Dialect::Posix) {
                alphabets.push((DAY_LETTERS.chars().collect(), 3));
            }
        }
        FieldKind::Month => {
            alphabets.push((numeric, 4));
            if !matches!(spec.core, Dialect::Posix) {
                alphabets.push((MONTH_LETTERS.chars().collect(), 3));
            }
        }
        FieldKind::Second | FieldKind::Minute | FieldKind::Hour | FieldKind::Year => {
            alphabets.push((numeric, 4));
        }
    }
    alphabets
}

fn expression(spec: &DialectSpec, field: FieldKind, value: &str) -> (String, usize, usize) {
    let mut parts: Vec<String> = if spec.quartz {
        vec!["*", "*", "*", "?", "*", "*", "*"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    } else {
        vec!["*", "*", "*", "*", "*"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    };
    let index = if spec.quartz {
        match field {
            FieldKind::Second => 0,
            FieldKind::Minute => 1,
            FieldKind::Hour => 2,
            FieldKind::Dom => 3,
            FieldKind::Month => 4,
            FieldKind::Dow => 5,
            FieldKind::Year => 6,
        }
    } else {
        match field {
            FieldKind::Minute => 0,
            FieldKind::Hour => 1,
            FieldKind::Dom => 2,
            FieldKind::Month => 3,
            FieldKind::Dow => 4,
            FieldKind::Second | FieldKind::Year => unreachable!("not a standard field"),
        }
    };
    // Quartz needs exactly one '?' on the two day fields. The other day field
    // is '?' unless the field under test is itself '?'.
    if spec.quartz {
        match field {
            FieldKind::Dom => {
                parts[5].clear();
                parts[5].push_str(if value == "?" { "*" } else { "?" });
            }
            FieldKind::Dow => {
                parts[3].clear();
                parts[3].push_str(if value == "?" { "*" } else { "?" });
            }
            FieldKind::Second
            | FieldKind::Minute
            | FieldKind::Hour
            | FieldKind::Month
            | FieldKind::Year => {}
        }
    }
    parts[index].clear();
    parts[index].push_str(value);
    let expression = parts.join(" ");
    let start: usize = parts[..index].iter().map(|part| part.len() + 1).sum();
    let end = start + value.len();
    (expression, start, end)
}

fn run_field_strings(report: &mut SmallScopeReport, full: bool) {
    let mut index = 0_u64;
    for spec in DIALECTS {
        for &field in spec.fields {
            for (alphabet, max_len) in alphabets_for(spec, field) {
                enumerate(&alphabet, max_len, &mut |value| {
                    let current = index;
                    index += 1;
                    report.strings_total += 1;
                    if !full && !current.is_multiple_of(16) {
                        return;
                    }
                    report.strings_checked += 1;
                    check_one_string(report, spec, field, value);
                });
            }
        }
    }
}

fn parse_options(spec: &DialectSpec) -> ParseOptions {
    ParseOptions {
        dialect: spec.core,
        runtime: Some(spec.runtime),
        zone: None,
        limits: Limits::default(),
    }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one field string is checked for panic, stability, oracle value set and refusal caret in one pass"
)]
fn check_one_string(
    report: &mut SmallScopeReport,
    spec: &DialectSpec,
    field: FieldKind,
    value: &str,
) {
    let (expr, start, end) = expression(spec, field, value);
    let options = parse_options(spec);
    let first = match catch_unwind(AssertUnwindSafe(|| parse(&expr, &options))) {
        Ok(result) => result,
        Err(payload) => {
            report.panics += 1;
            report.failures.push(format!(
                "panic: dialect={} field={field:?} value={value:?} expr={expr:?}: {}",
                spec.name,
                panic_text(payload.as_ref())
            ));
            return;
        }
    };
    let second = match catch_unwind(AssertUnwindSafe(|| parse(&expr, &options))) {
        Ok(result) => result,
        Err(payload) => {
            report.panics += 1;
            report.failures.push(format!(
                "panic (second parse): dialect={} field={field:?} value={value:?} expr={expr:?}: {}",
                spec.name,
                panic_text(payload.as_ref())
            ));
            return;
        }
    };
    if first != second {
        report.stability_disagreements += 1;
        report.failures.push(format!(
            "stability: dialect={} field={field:?} value={value:?} expr={expr:?} parsed differently twice",
            spec.name
        ));
    }
    match &first {
        Ok(schedule) => {
            report.accepted += 1;
            let oracle = match catch_unwind(AssertUnwindSafe(|| parse_text(spec.oracle, &expr))) {
                Ok(Ok(oracle)) => oracle,
                Ok(Err(error)) => {
                    if known_text_oracle_gap(spec, field, value) {
                        report.set_checks_skipped += 1;
                    } else {
                        report.set_disagreements += 1;
                        report.failures.push(format!(
                            "core accepted, oracle rejected: dialect={} field={field:?} value={value:?} expr={expr:?}: {error}",
                            spec.name
                        ));
                    }
                    return;
                }
                Err(payload) => {
                    report.panics += 1;
                    report.failures.push(format!(
                        "oracle panic: dialect={} field={field:?} value={value:?} expr={expr:?}: {}",
                        spec.name,
                        panic_text(payload.as_ref())
                    ));
                    return;
                }
            };
            if let Err(detail) = compare_field(schedule, &oracle, field) {
                report.set_disagreements += 1;
                report.failures.push(format!(
                    "set disagreement: dialect={} field={field:?} value={value:?} expr={expr:?}: {detail}",
                    spec.name
                ));
            }
        }
        Err(diagnostics) => {
            report.rejected += 1;
            check_refusal(report, spec, field, value, &expr, start, end, diagnostics);
        }
    }
}

fn known_text_oracle_gap(spec: &DialectSpec, field: FieldKind, value: &str) -> bool {
    // P2-7 (Quartz specials in the clean-room text parser) is not merged; the
    // text oracle cannot read L/W/#, so those accepted sets are counted as
    // skipped instead of being compared against an unparsed schedule.
    spec.quartz
        && match field {
            FieldKind::Dom => value.bytes().any(|byte| matches!(byte, b'L' | b'W')),
            FieldKind::Dow => value.bytes().any(|byte| matches!(byte, b'L' | b'#')),
            FieldKind::Second
            | FieldKind::Minute
            | FieldKind::Hour
            | FieldKind::Month
            | FieldKind::Year => false,
        }
}

fn is_documented_parse_code(code: &str) -> bool {
    matches!(
        code,
        "E006"
            | "E007"
            | "E008"
            | "E010"
            | "E011"
            | "E012"
            | "E013"
            | "E014"
            | "E015"
            | "E016"
            | "E020"
            | "E021"
            | "E025"
            | "E026"
            | "E027"
            | "E028"
            | "E029"
            | "E030"
            | "E031"
            | "E032"
            | "E040"
            | "E042"
            | "E043"
            | "E044"
            | "E045"
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: the failure line needs the dialect, field, value, expression, field span and diagnostics"
)]
fn check_refusal(
    report: &mut SmallScopeReport,
    spec: &DialectSpec,
    field: FieldKind,
    value: &str,
    expr: &str,
    start: usize,
    end: usize,
    diagnostics: &chronotary_core::Diagnostics,
) {
    let Some(first) = diagnostics.0.first() else {
        report.refusal_disagreements += 1;
        report.failures.push(format!(
            "refusal without a diagnostic: dialect={} field={field:?} value={value:?} expr={expr:?}",
            spec.name
        ));
        return;
    };
    let code = first.code.as_str();
    let code_ok = is_documented_parse_code(code)
        && first.severity == Severity::Error
        && first.code.exit_class() == ExitClass::Parse;
    let span_ok = first.span.is_some_and(|span| {
        let span_start = usize::try_from(span.start).unwrap_or(usize::MAX);
        let span_end = usize::try_from(span.end).unwrap_or(usize::MAX);
        // A zero-length insertion point is inside the field only before its
        // exclusive end; a trailing error that points at the separator is not.
        span_start >= start && span_end <= end && (span_start < span_end || span_start < end)
    });
    if !code_ok || !span_ok {
        report.refusal_disagreements += 1;
        report.failures.push(format!(
            "refusal code/caret: dialect={} field={field:?} value={value:?} expr={expr:?} code={code} span={:?} field={start}..{end}",
            spec.name, first.span
        ));
    }
}

fn calendar(schedule: &Schedule) -> Result<&chronotary_core::CalendarSpec, String> {
    match &schedule.trigger {
        Trigger::Calendar(calendar) => Ok(calendar),
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => {
            Err("not a calendar trigger".to_owned())
        }
    }
}

fn compare_field(
    schedule: &Schedule,
    oracle: &OracleSchedule,
    field: FieldKind,
) -> Result<(), String> {
    let calendar = calendar(schedule)?;
    match field {
        FieldKind::Second => compare_values(
            "seconds",
            &calendar.seconds.iter().collect::<Vec<_>>(),
            &oracle.seconds,
        ),
        FieldKind::Minute => compare_values(
            "minutes",
            &calendar.minutes.iter().collect::<Vec<_>>(),
            &oracle.minutes,
        ),
        FieldKind::Hour => compare_values(
            "hours",
            &calendar.hours.iter().collect::<Vec<_>>(),
            &oracle.hours,
        ),
        FieldKind::Month => compare_values(
            "months",
            &calendar.months.iter().collect::<Vec<_>>(),
            &oracle.months,
        ),
        FieldKind::Dom => compare_values(
            "dom",
            &dom_descriptors(&calendar.day.dom),
            &oracle
                .dom
                .iter()
                .copied()
                .map(odom_label)
                .collect::<Vec<_>>(),
        ),
        FieldKind::Dow => compare_values(
            "dow",
            &dow_descriptors(&calendar.day.dow),
            &oracle
                .dow
                .iter()
                .copied()
                .map(odow_label)
                .collect::<Vec<_>>(),
        ),
        FieldKind::Year => {
            let core_years = match &calendar.years {
                YearSpec::Any => None,
                YearSpec::Set(years) => Some(years.clone()),
            };
            if core_years == oracle.years {
                Ok(())
            } else {
                Err(format!(
                    "years differ: core={core_years:?} oracle={:?}",
                    oracle.years
                ))
            }
        }
    }
}

fn compare_values<T: PartialEq + std::fmt::Debug>(
    name: &str,
    core: &[T],
    oracle: &[T],
) -> Result<(), String> {
    if core == oracle {
        Ok(())
    } else {
        Err(format!("{name} differ: core={core:?} oracle={oracle:?}"))
    }
}

fn dom_descriptors(items: &[DomItem]) -> Vec<String> {
    let mut labels = Vec::new();
    for item in items {
        match item {
            DomItem::Days(bits) => labels.extend(bits.iter().map(|day| format!("D{day:03}"))),
            DomItem::Last { offset } => labels.push(format!("L{offset:03}")),
            DomItem::NearestWeekday(base) => labels.push(match base {
                NearestWeekdayBase::Day(day) => format!("W{day:03}"),
                NearestWeekdayBase::DayNoGuard(day) => format!("NW{day:03}"),
                NearestWeekdayBase::LastMinus(offset) => format!("LW{offset:03}"),
            }),
        }
    }
    labels.sort();
    labels
}

fn dow_descriptors(items: &[DowItem]) -> Vec<String> {
    let mut labels = Vec::new();
    for item in items {
        match item {
            DowItem::Days(bits) => labels.extend(bits.iter().map(|day| format!("D{day:03}"))),
            DowItem::Last(weekday) => labels.push(format!("L{:03}", weekday.number())),
            DowItem::Nth(weekday, nth) => {
                labels.push(format!("N{:03}#{nth:03}", weekday.number()));
            }
        }
    }
    labels.sort();
    labels
}

fn odom_label(item: ODom) -> String {
    match item {
        ODom::Day(day) => format!("D{day:03}"),
        ODom::Last(offset) => format!("L{offset:03}"),
        ODom::NearestWeekday(day) => format!("W{day:03}"),
        ODom::NearestWeekdayLastMinus(offset) => format!("LW{offset:03}"),
    }
}

fn odow_label(item: ODow) -> String {
    match item {
        ODow::Day(day) => format!("D{day:03}"),
        ODow::Last(day) => format!("L{day:03}"),
        ODow::Nth(day, nth) => format!("N{day:03}#{nth:03}"),
    }
}

struct DayRule {
    expression: String,
    schedule: Schedule,
}

fn dom_atoms(quartz: bool, posix: bool) -> Vec<&'static str> {
    let mut atoms = vec!["*", "1", "15", "29", "31", "1-7", "*/2", "1,15"];
    if posix {
        atoms.retain(|atom| *atom != "*/2");
    }
    if quartz {
        atoms.extend(["L", "15W", "?"]);
    }
    atoms
}

fn dow_atoms(spec: &DialectSpec) -> Vec<&'static str> {
    let sun = if matches!(spec.core, Dialect::Posix) {
        "0"
    } else {
        "SUN"
    };
    let mut atoms = vec!["*", sun, "1", "1-5", "*/2", "1,3,5"];
    if matches!(spec.core, Dialect::Posix) {
        atoms.retain(|atom| *atom != "*/2");
    }
    if matches!(spec.core, Dialect::Vixie) {
        atoms.push("7");
    }
    if spec.quartz {
        atoms.extend(["5#3", "6L", "?"]);
    }
    if matches!(spec.core, Dialect::K8s) {
        atoms.push("?");
    }
    atoms
}

fn month_atoms(posix: bool) -> Vec<&'static str> {
    let mut atoms = vec!["*", "2", "2,4", "*/3", "12", "9-11"];
    if posix {
        atoms.retain(|atom| *atom != "*/3");
    }
    atoms
}

fn day_rule_expressions(spec: &DialectSpec) -> Vec<String> {
    let dom_choices = dom_atoms(spec.quartz, matches!(spec.core, Dialect::Posix));
    let weekday_choices = dow_atoms(spec);
    let months = month_atoms(matches!(spec.core, Dialect::Posix));
    let mut expressions = Vec::new();
    for month in &months {
        for dom in &dom_choices {
            for dow in &weekday_choices {
                if spec.quartz && ((*dom == "?") == (*dow == "?")) {
                    continue;
                }
                expressions.push(if spec.quartz {
                    format!("0 0 0 {dom} {month} {dow}")
                } else {
                    format!("0 0 {dom} {month} {dow}")
                });
            }
        }
    }
    expressions
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the day-rule pass parses, compares bits and builds the census for every Tier-A dialect in one streamed loop"
)]
fn run_day_rules(report: &mut SmallScopeReport) {
    let demo = DEMO.parse::<Timestamp>().expect("demo timestamp");
    let mut forms = 0_u64;
    for spec in DIALECTS {
        let expressions = day_rule_expressions(spec);
        let mut rules: Vec<DayRule> = Vec::new();
        let mut classes: BTreeMap<Vec<u64>, Vec<usize>> = BTreeMap::new();
        for expression in &expressions {
            report.day_rules += 1;
            let options = parse_options(spec);
            let schedule = match parse(expression, &options) {
                Ok(schedule) => schedule,
                Err(diagnostics) => {
                    report.day_disagreements += 1;
                    report.failures.push(format!(
                        "day rule refused: dialect={} expr={expression:?}: {}",
                        spec.name,
                        diagnostics.0[0].code.as_str()
                    ));
                    continue;
                }
            };
            let bits = match core_day_bits(&schedule) {
                Ok(bits) => bits,
                Err(detail) => {
                    report.day_disagreements += 1;
                    report.failures.push(format!(
                        "day set unavailable: dialect={} expr={expression:?}: {detail}",
                        spec.name
                    ));
                    continue;
                }
            };
            let oracle = match parse_text(spec.oracle, expression) {
                Ok(oracle) => oracle,
                Err(_error) if has_quartz_special(spec, expression) => {
                    let Some(oracle) = oracle_schedule_from_core(&schedule) else {
                        report.day_disagreements += 1;
                        report.failures.push(format!(
                            "day rule conversion failed: dialect={} expr={expression:?}",
                            spec.name
                        ));
                        continue;
                    };
                    oracle
                }
                Err(error) => {
                    report.day_disagreements += 1;
                    report.failures.push(format!(
                        "day rule oracle rejected: dialect={} expr={expression:?}: {error}",
                        spec.name
                    ));
                    continue;
                }
            };
            let oracle_bits = cycle_days(&oracle);
            if bits != oracle_bits {
                report.day_disagreements += 1;
                report.failures.push(format!(
                    "day rule disagreement: dialect={} expr={expression:?} first_diff_day={:?}",
                    spec.name,
                    first_differing_day(&bits, &oracle_bits)
                ));
            }
            let index = rules.len();
            classes.entry(bits).or_default().push(index);
            rules.push(DayRule {
                expression: expression.clone(),
                schedule,
            });
        }
        let class_count = classes.len() as u64;
        forms += rules.len() as u64;
        report.census_classes += class_count;
        report.census_summary.push(format!(
            "{}: {} forms -> {} distinct day sets",
            spec.name,
            rules.len(),
            class_count
        ));
        check_equal_classes(report, &rules, &classes, demo);
        check_cross_classes(report, &rules, &classes, demo);
    }
    report.census_forms = forms;
}

fn has_quartz_special(spec: &DialectSpec, expression: &str) -> bool {
    if !spec.quartz {
        return false;
    }
    let fields: Vec<&str> = expression.split_whitespace().collect();
    let Some(dom) = fields.get(3) else {
        return false;
    };
    let Some(dow) = fields.get(5) else {
        return false;
    };
    dom.bytes().any(|byte| matches!(byte, b'L' | b'W' | b'#'))
        || dow.bytes().any(|byte| matches!(byte, b'L' | b'W' | b'#'))
}

fn oracle_schedule_from_core(schedule: &Schedule) -> Option<OracleSchedule> {
    let calendar = calendar(schedule).ok()?;
    let dom = calendar
        .day
        .dom
        .iter()
        .flat_map(|item| match item {
            DomItem::Days(bits) => bits.iter().map(ODom::Day).collect::<Vec<_>>(),
            DomItem::Last { offset } => vec![ODom::Last(*offset)],
            DomItem::NearestWeekday(base) => vec![match base {
                // DayNoGuard is Spring-only; the Tier-A dialects enumerated here never produce it.
                NearestWeekdayBase::Day(day) | NearestWeekdayBase::DayNoGuard(day) => {
                    ODom::NearestWeekday(*day)
                }
                NearestWeekdayBase::LastMinus(offset) => ODom::NearestWeekdayLastMinus(*offset),
            }],
        })
        .collect();
    let dow = calendar
        .day
        .dow
        .iter()
        .flat_map(|item| match item {
            DowItem::Days(bits) => bits.iter().map(ODow::Day).collect::<Vec<_>>(),
            DowItem::Last(weekday) => vec![ODow::Last(weekday.number())],
            DowItem::Nth(weekday, nth) => vec![ODow::Nth(weekday.number(), *nth)],
        })
        .collect();
    let years = match &calendar.years {
        YearSpec::Any => None,
        YearSpec::Set(years) => Some(years.clone()),
    };
    Some(OracleSchedule {
        seconds: calendar.seconds.iter().collect(),
        minutes: calendar.minutes.iter().collect(),
        hours: calendar.hours.iter().collect(),
        months: calendar.months.iter().collect(),
        dom,
        dow,
        combine: match calendar.day.combine {
            chronotary_core::DayCombine::Or => OCombine::Or,
            chronotary_core::DayCombine::And => OCombine::And,
            chronotary_core::DayCombine::DomOnly => OCombine::DomOnly,
            chronotary_core::DayCombine::DowOnly => OCombine::DowOnly,
        },
        years,
        wildcard_class: schedule.flags.dst_class() == DstClass::Wildcard,
    })
}

fn core_day_bits(schedule: &Schedule) -> Result<Vec<u64>, String> {
    let context = EvalCtx::for_schedule(schedule, None, None, Limits::default())
        .map_err(|diagnostics| format!("eval context: {}", diagnostics.0[0].code.as_str()))?;
    let start = Timestamp::from_second(0).map_err(|error| error.to_string())?;
    let end_second = i64::try_from(CYCLE_DAYS).unwrap_or(i64::MAX) * 86_400;
    let mut bits = vec![0_u64; CYCLE_DAYS.div_ceil(64)];
    for occurrence in iter(schedule, start, &context)
        .map_err(|diagnostics| format!("occurrence iterator: {}", diagnostics.0[0].code.as_str()))?
    {
        let second = occurrence.instant.as_second();
        if second >= end_second {
            break;
        }
        let day = second.div_euclid(86_400);
        if !(0..i64::try_from(CYCLE_DAYS).unwrap_or(i64::MAX)).contains(&day) {
            return Err(format!("occurrence outside the cycle: day {day}"));
        }
        let index = usize::try_from(day).map_err(|error| error.to_string())?;
        bits[index / 64] |= 1_u64 << (index % 64);
    }
    Ok(bits)
}

fn first_differing_day(core: &[u64], oracle: &[u64]) -> Option<usize> {
    for day in 0..CYCLE_DAYS {
        let core_bit = core
            .get(day / 64)
            .is_some_and(|word| word & (1_u64 << (day % 64)) != 0);
        let oracle_bit = oracle
            .get(day / 64)
            .is_some_and(|word| word & (1_u64 << (day % 64)) != 0);
        if core_bit != oracle_bit {
            return Some(day);
        }
    }
    None
}

fn decide_context(from: Timestamp) -> DecideCtx<'static> {
    DecideCtx {
        from,
        certifier: Some(&CERTIFIER),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    }
}

fn check_equal_classes(
    report: &mut SmallScopeReport,
    rules: &[DayRule],
    classes: &BTreeMap<Vec<u64>, Vec<usize>>,
    demo: Timestamp,
) {
    for members in classes.values() {
        if members.len() < 2 {
            continue;
        }
        let first = &rules[members[0]].schedule;
        for &member in &members[1..] {
            report.equal_class_checks += 1;
            match decide_eq(first, &rules[member].schedule, &decide_context(demo)) {
                Ok(verdict) if verdict.equal => {}
                Ok(_) => {
                    report.equal_class_disagreements += 1;
                    report.failures.push(format!(
                        "census equal class: {} vs {} not decided equal",
                        rules[members[0]].expression, rules[member].expression
                    ));
                }
                Err(diagnostics) => {
                    report.equal_class_disagreements += 1;
                    report.failures.push(format!(
                        "census equal class: {} vs {} errored: {}",
                        rules[members[0]].expression,
                        rules[member].expression,
                        diagnostics.0[0].code.as_str()
                    ));
                }
            }
        }
    }
}

fn check_cross_classes(
    report: &mut SmallScopeReport,
    rules: &[DayRule],
    classes: &BTreeMap<Vec<u64>, Vec<usize>>,
    demo: Timestamp,
) {
    let representatives: Vec<&DayRule> =
        classes.values().map(|members| &rules[members[0]]).collect();
    for pair in representatives.windows(2) {
        if report.cross_class_checks >= MAX_CROSS_CLASS_PAIRS {
            break;
        }
        report.cross_class_checks += 1;
        match decide_eq(&pair[0].schedule, &pair[1].schedule, &decide_context(demo)) {
            Ok(verdict) if !verdict.equal && verdict.witness.is_some() => {}
            Ok(verdict) if !verdict.equal => {
                report.cross_class_disagreements += 1;
                report.failures.push(format!(
                    "census cross class without witness: {} vs {}",
                    pair[0].expression, pair[1].expression
                ));
            }
            Ok(_) => {
                report.cross_class_disagreements += 1;
                report.failures.push(format!(
                    "census cross class decided equal: {} vs {}",
                    pair[0].expression, pair[1].expression
                ));
            }
            Err(diagnostics) => {
                report.cross_class_disagreements += 1;
                report.failures.push(format!(
                    "census cross class errored: {} vs {}: {}",
                    pair[0].expression,
                    pair[1].expression,
                    diagnostics.0[0].code.as_str()
                ));
            }
        }
    }
}

fn failure_hint(report: &SmallScopeReport) -> String {
    format!(
        "{} failure(s); details in {}",
        report.failures.len(),
        failure_path().display()
    )
}

/// T-18-130 / EC-TST-016: every short single-field string parses without a panic.
#[test]
fn t_18_130_small_scope_field_strings_never_panic() {
    let report = report();
    assert_eq!(
        report.panics,
        0,
        "small_scope saw {} panic(s): {}",
        report.panics,
        failure_hint(report)
    );
    assert_eq!(
        report.accepted + report.rejected + report.panics,
        report.strings_checked,
        "string accounting mismatch: {}",
        failure_hint(report)
    );
}

/// T-18-131: parsing the same single-field string twice returns the same result.
#[test]
fn t_18_131_small_scope_parse_is_stable() {
    let report = report();
    assert_eq!(
        report.stability_disagreements,
        0,
        "small_scope saw {} unstable parse(s): {}",
        report.stability_disagreements,
        failure_hint(report)
    );
}

/// T-18-132 / EC-TST-016: every refusal has a documented code and a caret inside the field.
#[test]
fn t_18_132_small_scope_refusals_have_carets() {
    let report = report();
    assert_eq!(
        report.refusal_disagreements,
        0,
        "small_scope saw {} bad refusal code/caret(s): {}",
        report.refusal_disagreements,
        failure_hint(report)
    );
}

/// T-18-133 / EC-TST-017: every valid day rule matches the oracle on all 146,097 days.
#[test]
fn t_18_133_day_rule_combinations_match_oracle() {
    let report = report();
    assert_eq!(
        report.day_disagreements,
        0,
        "small_scope saw {} day-rule disagreement(s): {}",
        report.day_disagreements,
        failure_hint(report)
    );
    assert_eq!(CYCLE_DAYS, 146_097);
    assert_eq!(report.census_forms, report.day_rules);
}

/// T-18-134 / EC-TST-018: equal day-set classes are decided equal by `decide_eq`.
#[test]
fn t_18_134_equal_day_set_census() {
    let report = report();
    assert_eq!(
        report.equal_class_disagreements,
        0,
        "small_scope saw {} equal-class disagreement(s): {}",
        report.equal_class_disagreements,
        failure_hint(report)
    );
    assert!(report.equal_class_checks > 0);
    assert!(report.census_classes > 0);
}

/// T-18-135: adjacent distinct day-set classes are decided not equal with a witness.
#[test]
fn t_18_135_census_cross_class_pairs_are_not_equal() {
    let report = report();
    assert_eq!(
        report.cross_class_disagreements,
        0,
        "small_scope saw {} cross-class disagreement(s): {}",
        report.cross_class_disagreements,
        failure_hint(report)
    );
    assert!(report.cross_class_checks > 0);
}

/// T-18-136: the deterministic 1-in-16 debug stripe runs through `full_run()`.
#[test]
fn t_18_136_small_scope_runs_through_full_run() {
    let report = report();
    let full = full_run();
    assert_eq!(report.used_full_run, full);
    if full {
        assert_eq!(report.strings_checked, report.strings_total);
    } else {
        assert_eq!(
            report.strings_checked,
            report.strings_total.div_ceil(16),
            "debug stripe must select index % 16 == 0"
        );
        assert!(report.strings_checked < report.strings_total);
    }
    assert!(report.strings_total > 0);
}
