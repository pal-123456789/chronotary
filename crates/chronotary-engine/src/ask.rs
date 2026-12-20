//! The one question path shared by the command line and the wasm playground.
//!
//! Every accepted expression is read twice: by core's parser and by the
//! clean-room text oracle. The bridge IR may certify a witness only after the
//! two readings agree; a mismatch is E902, and an unmodelled text is W010.

use chronotary_core::json::{
    AuditFieldOut, AuditOut, DecisionOut, DiffOut as JsonDiffOut, NeverOut as JsonNeverOut,
    PairDecisionOut, RareOut, SideOut as JsonSideOut, WitnessOut as JsonWitnessOut,
};
use chronotary_core::{
    Certification, Certifier, CertifyError, DayCombine, DecideCtx, Diagnostic, Diagnostics,
    Dialect, DowItem, EngineBug, ErrorCode, EvalCtx, Evidence, Limits, Pair, ParseOptions,
    PolicySelection, Runtime, Schedule, Side, Trigger, WarningCode, Weekday, WhyTrace, Witness,
    ZoneRef, ZoneSpec, catchup_transition_in, changeover_bug_in, changeover_warning, decide_eq,
    decide_never, decide_overlap, decide_rare, decide_subset, escape_for_display, parse,
    parse_policy, repeated_start_warning, steps_text, transition_local_date, tz::lookup,
    weekday_forward_bug, why,
};
use chronotary_oracle::text::ODialect;
use chronotary_oracle::{AuditRelation, OCombine, ODom, ODow, OracleSchedule, relate};
use jiff::Timestamp;

use crate::bridge::{OracleCertifier, to_oracle};
use crate::textcheck::{CrossParse, cross_parse};

/// The independent oracle's name and pinned versions.
const ORACLE_NAME: &str = "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)";

/// A decision question. `Rare` is filled in by the rare-decider slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Are the two firing sets equal?
    Eq,
    /// Does the left fire only when the right fires?
    Subset,
    /// Do the two fire at a common instant?
    Overlap,
    /// Does the schedule never fire at or after the domain start?
    Never,
    /// How often does the schedule fire, and what is its longest gap?
    Rare,
}

impl Question {
    /// The lower-case JSON question label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Subset => "subset",
            Self::Overlap => "overlap",
            Self::Never => "never",
            Self::Rare => "rare",
        }
    }
}

/// One side of a decision request, exactly as the CLI or wasm supplies it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideReq {
    /// The schedule text as the user wrote it.
    pub expr: String,
    /// The selected dialect.
    pub dialect: Dialect,
    /// The selected runtime, or the dialect's default when absent.
    pub runtime: Option<Runtime>,
    /// The zone name, or UTC when absent.
    pub tz: Option<String>,
    /// A policy row id or what-if string; not implemented in this slice.
    pub policy: Option<String>,
}

/// One complete decision request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairQuestion {
    /// Which question is asked.
    pub op: Question,
    /// The left-hand or single schedule.
    pub left: SideReq,
    /// The right-hand schedule for the pair questions.
    pub right: Option<SideReq>,
    /// The anchor for an anchored trigger.
    pub anchor: Option<Timestamp>,
    /// Whether the full-cycle audit was requested; not implemented in this slice.
    pub audit: bool,
    /// Whether a runtime-dependent verdict becomes E205 instead of a verdict.
    pub strict: bool,
}

/// Where a certified witness came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertifiedFrom {
    /// The clean-room text parser read the expression the same way as core.
    Text,
    /// The text oracle did not model the expression, so the bridge IR was used.
    Ir,
}

impl CertifiedFrom {
    /// The lower-case JSON value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Ir => "ir",
        }
    }
}

/// The rendered side metadata of a decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideOut {
    /// The schedule text as supplied.
    pub expr: String,
    /// The effective dialect.
    pub dialect: Dialect,
    /// The effective runtime.
    pub runtime: Runtime,
    /// The effective zone; absent means UTC.
    pub zone: ZoneSpec,
}

/// A witness with its certification provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WitnessOut {
    /// The witness instant.
    pub instant: Timestamp,
    /// Whether the left schedule fires at the witness.
    pub left_fires: bool,
    /// Whether the right schedule fires at the witness.
    pub right_fires: bool,
    /// The certifying oracle's name, when certified.
    pub certified_by: Option<&'static str>,
    /// Where the certified reading came from, when certified.
    pub certified_from: Option<CertifiedFrom>,
}

/// The result of a completed 146,097-day audit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditCycle {
    /// The oracle's relation label for the question.
    pub relation_oracle: &'static str,
    /// The number of cycle days on which the firing sets differ.
    pub differing_days: u32,
    /// The first differing cycle day at or after the domain start.
    pub first_differing_day: Option<u32>,
    /// Firings per 400-year cycle, `(left, right)`.
    pub firings_per_400y: (u64, u64),
}

/// The audit outcome attached to one decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditReport {
    /// The oracle recomputed the whole cycle and agreed with the verdict.
    Cycle(AuditCycle),
    /// The question is outside the audited scope; the verdict is unchanged.
    NotApplicable(&'static str),
}

/// The result of one decision request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecideOut {
    /// The question asked.
    pub question: Question,
    /// The left or single side.
    pub left: SideOut,
    /// The right side of a pair question.
    pub right: Option<SideOut>,
    /// The verdict bit: equal/subset/overlap/never.
    pub result: bool,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
    /// The certified witness, when the answer has one.
    pub witness: Option<WitnessOut>,
    /// The first firing for a `never` answer.
    pub first: Option<Timestamp>,
    /// The next firing for a `rare` answer.
    pub next: Option<Timestamp>,
    /// Firings per 400-year cycle for a `rare` answer.
    pub firings_per_400y: Option<u64>,
    /// Longest firing-to-firing distance in days for a `rare` answer.
    pub longest_gap_days: Option<u32>,
    /// Notes attached to the verdict.
    pub notes: Vec<String>,
    /// Warnings that belong with the answer, such as W010.
    pub warnings: Vec<Diagnostic>,
    /// The `--certify-trace` lines for the cross-parse and witness check.
    pub trace: Vec<String>,
    /// The audit outcome when `--audit` was requested.
    pub audit: Option<AuditReport>,
}

impl DecideOut {
    /// Build the `chronotary/decide/v1` document shared by the CLI and wasm.
    pub fn document(&self, chronotary: &str) -> Result<DecisionOut, Diagnostics> {
        let left = json_side(&self.left);
        match self.question {
            Question::Eq | Question::Subset | Question::Overlap => {
                let right = self
                    .right
                    .as_ref()
                    .ok_or_else(|| internal_invariant("a pair question has no right side"))?;
                Ok(DecisionOut::Pair(
                    PairDecisionOut::new(
                        self.question.label(),
                        left,
                        json_side(right),
                        self.result,
                        &self.evidence,
                        self.witness.as_ref().map(json_witness),
                        chronotary,
                    )
                    .with_audit(self.audit.as_ref().map(audit_field)),
                ))
            }
            Question::Never => Ok(DecisionOut::Never(
                JsonNeverOut::new(
                    left,
                    self.result,
                    &self.evidence,
                    self.first.map(|instant| instant.to_string()),
                    chronotary,
                )
                .with_audit(self.audit.as_ref().map(audit_field)),
            )),
            Question::Rare => Ok(DecisionOut::Rare(
                RareOut::new(
                    left,
                    self.result,
                    &self.evidence,
                    self.next.map(|instant| instant.to_string()),
                    self.firings_per_400y,
                    self.longest_gap_days,
                    chronotary,
                )
                .with_audit(self.audit.as_ref().map(audit_field)),
            )),
        }
    }
}

/// One semantic difference request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffQuestion {
    /// The left-hand schedule.
    pub left: SideReq,
    /// The right-hand schedule.
    pub right: SideReq,
    /// Target dialect for synthesis, or the right side's dialect when absent.
    pub to: Option<Dialect>,
}

/// The result of one semantic difference request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffOut {
    /// The left or single side.
    pub left: SideOut,
    /// The right side.
    pub right: SideOut,
    /// The exact difference verdict.
    pub verdict: chronotary_core::DiffVerdict,
    /// Warnings that belong with the answer, such as W010.
    pub warnings: Vec<Diagnostic>,
    /// The cross-parse trace lines.
    pub trace: Vec<String>,
    all_text: bool,
}

impl DiffOut {
    /// Build the `chronotary/diff/v1` document.
    pub fn document(&self, chronotary: &str) -> Result<JsonDiffOut, Diagnostics> {
        let left = JsonSideOut::new(
            &self.left.expr,
            self.left.dialect,
            self.left.runtime,
            &self.left.zone,
        );
        let right = JsonSideOut::new(
            &self.right.expr,
            self.right.dialect,
            self.right.runtime,
            &self.right.zone,
        );
        Ok(JsonDiffOut::from_verdict(
            &self.verdict,
            left,
            right,
            chronotary,
            self.all_text,
        ))
    }

    /// The first difference witness with its certification provenance.
    pub fn first_witness(&self) -> Option<WitnessOut> {
        self.verdict
            .first
            .as_ref()
            .map(|witness| witness_out(witness, self.all_text))
    }
}

/// The oracle id printed in the row source and derivation.
const PIN_ORACLE_ID: &str = "chronotary-oracle";
/// The pinned versions printed in the row derivation.
const PIN_ORACLE_DETAIL: &str = "tz-rs 0.7.3, tzdata 2026f";

/// One pin request: a judge case id, a schedule and the instant to pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinQuestion {
    /// The judge case id (`EC-JDG-nnn`).
    pub id: String,
    /// The schedule to pin.
    pub side: SideReq,
    /// The instant whose firing is pinned.
    pub at: Timestamp,
}

/// The result of a pin request that core and the oracle agree on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinOut {
    /// The judge case id.
    pub id: String,
    /// The schedule text as supplied.
    pub expr: String,
    /// The effective dialect.
    pub dialect: Dialect,
    /// The effective runtime.
    pub runtime: Runtime,
    /// The effective zone label.
    pub tz: String,
    /// The pinned instant.
    pub at: Timestamp,
    /// Whether the schedule fires at the instant.
    pub fired: bool,
    /// The TOML `[[case]]` row, newline-separated without a trailing newline.
    pub row: String,
}

/// Answer one pin request with core `why` and the independent oracle.
///
/// The row is built only when the two agree. Any disagreement is E900, and an
/// oracle that cannot answer (runtime-dependent fold, unmodelled construct)
/// refuses instead of printing a row.
pub fn pin(q: &PinQuestion) -> Result<PinOut, Diagnostics> {
    pin_with_certifier(q, &OracleCertifier)
}

/// Test hook: like [`pin`], but a certifier that flips the oracle answer makes
/// the deliberate disagreement reach the E900 path.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn pin_with_lying_oracle(q: &PinQuestion) -> Result<PinOut, Diagnostics> {
    pin_with_certifier(q, &LyingOracle)
}

#[cfg(debug_assertions)]
struct LyingOracle;

#[cfg(debug_assertions)]
impl Certifier for LyingOracle {
    fn fires_at(
        &self,
        s: &Schedule,
        zone: &ZoneSpec,
        row_id: &str,
        instant: i64,
    ) -> Result<bool, CertifyError> {
        OracleCertifier
            .fires_at(s, zone, row_id, instant)
            .map(|fired| !fired)
    }

    fn explain_at(&self, s: &Schedule, zone: &ZoneSpec, row_id: &str, instant: i64) -> String {
        format!(
            "{} (injected disagreement)",
            OracleCertifier.explain_at(s, zone, row_id, instant)
        )
    }

    fn name(&self) -> &'static str {
        OracleCertifier.name()
    }
}

fn pin_with_certifier(q: &PinQuestion, certifier: &dyn Certifier) -> Result<PinOut, Diagnostics> {
    let parsed = parse_side(&q.side, Side::Left)?;
    let schedule = parsed.schedule;
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())?;
    let trace = why(&schedule, q.at, &ctx)?;
    let zone = ctx.zone().spec().clone();
    let row_id = ctx.row().id;
    let fired = trace.fired;
    match certifier.fires_at(&schedule, &zone, row_id, q.at.as_second()) {
        Ok(oracle_fired) if oracle_fired == fired => {
            let tz = chronotary_core::json::zone_label(&zone);
            let row = pin_row(
                q,
                chronotary_core::json::dialect_label(schedule.dialect),
                chronotary_core::json::runtime_label(schedule.runtime),
                &tz,
                row_id,
                fired,
            );
            Ok(PinOut {
                id: q.id.clone(),
                expr: q.side.expr.clone(),
                dialect: schedule.dialect,
                runtime: schedule.runtime,
                tz,
                at: q.at,
                fired,
                row,
            })
        }
        Ok(oracle_fired) => Err(pin_disagreement(
            q,
            &trace,
            oracle_fired,
            &schedule,
            &zone,
            row_id,
            certifier,
        )),
        Err(CertifyError::RuntimeDependent { row }) => Err(pin_runtime_dependent(row)),
        Err(error) => Err(pin_oracle_unavailable(
            q, &trace, &error, &schedule, &zone, row_id, certifier,
        )),
    }
}

fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04X}", u32::from(other));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn pin_row(
    q: &PinQuestion,
    dialect: &'static str,
    runtime: &'static str,
    tz: &str,
    row_id: &str,
    fired: bool,
) -> String {
    let derivation = format!(
        "{PIN_ORACLE_ID} fires_at = {fired} ({PIN_ORACLE_DETAIL}, row {row_id}); core why agrees"
    );
    [
        "[[case]]".to_string(),
        format!("id = {}", toml_string(&q.id)),
        "op = \"why\"".to_string(),
        format!("expr = {}", toml_string(&q.side.expr)),
        format!("dialect = {}", toml_string(dialect)),
        format!("runtime = {}", toml_string(runtime)),
        format!("tz = {}", toml_string(tz)),
        format!("at = {}", toml_string(&q.at.to_string())),
        format!("expect = {{ fired = {fired} }}"),
        "evidence = \"oracle\"".to_string(),
        format!(
            "source = {}",
            toml_string(&format!("oracle:{PIN_ORACLE_ID}"))
        ),
        format!("derivation = {}", toml_string(&derivation)),
    ]
    .join("\n")
}

fn pin_disagreement(
    q: &PinQuestion,
    trace: &WhyTrace,
    oracle_fired: bool,
    schedule: &Schedule,
    zone: &ZoneSpec,
    row_id: &str,
    certifier: &dyn Certifier,
) -> Diagnostics {
    let at = q.at;
    let message = format!(
        "internal model mismatch at {at}: the oracle disagrees with core why\n\
         core why: fired={}; {}\n\
         oracle: fires_at={oracle_fired}; {}",
        trace.fired,
        steps_text(trace),
        certifier.explain_at(schedule, zone, row_id, at.as_second()),
    );
    let mut diagnostic = Diagnostic::new(ErrorCode::InternalModelMismatch);
    diagnostic.message = message;
    diagnostic.hint =
        Some("do not append this row; please report the expression and instant".to_string());
    Diagnostics::one(diagnostic)
}

fn pin_oracle_unavailable(
    q: &PinQuestion,
    trace: &WhyTrace,
    error: &CertifyError,
    schedule: &Schedule,
    zone: &ZoneSpec,
    row_id: &str,
    certifier: &dyn Certifier,
) -> Diagnostics {
    let at = q.at;
    let message = format!(
        "internal model mismatch at {at}: the oracle cannot check this schedule ({error})\n\
         core why: fired={}; {}\n\
         oracle: fires_at unavailable; {}",
        trace.fired,
        steps_text(trace),
        certifier.explain_at(schedule, zone, row_id, at.as_second()),
    );
    let mut diagnostic = Diagnostic::new(ErrorCode::InternalModelMismatch);
    diagnostic.message = message;
    diagnostic.hint =
        Some("do not append this row; pin prints a row only when the oracle agrees".to_string());
    Diagnostics::one(diagnostic)
}

fn pin_runtime_dependent(row: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::QuestionRuntimeDependent);
    diagnostic.message = format!("the oracle leaves this instant to the runtime (row {row})");
    diagnostic.hint = Some(
        "pin prints a row only when core and the oracle agree; this instant has no single answer"
            .to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn audit_field(report: &AuditReport) -> AuditFieldOut {
    match report {
        AuditReport::Cycle(cycle) => AuditFieldOut::Applicable(AuditOut::new(
            cycle.differing_days,
            cycle.first_differing_day,
            cycle.firings_per_400y,
            cycle.relation_oracle,
            ORACLE_NAME,
        )),
        AuditReport::NotApplicable(reason) => AuditFieldOut::NotApplicable {
            not_applicable: reason,
        },
    }
}

fn json_side(side: &SideOut) -> JsonSideOut {
    JsonSideOut::new(&side.expr, side.dialect, side.runtime, &side.zone)
}

fn json_witness(witness: &WitnessOut) -> JsonWitnessOut {
    JsonWitnessOut::new(
        witness.instant.to_string(),
        witness.left_fires,
        witness.right_fires,
        witness.certified_by,
        witness.certified_from.map(CertifiedFrom::as_str),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Text,
    Ir,
}

#[derive(Debug)]
struct SideCheck {
    source: Source,
    warnings: Vec<Diagnostic>,
    trace: String,
}

/// The clean-room text parser dialect for a core dialect and runtime, when it models one.
pub fn oracle_dialect(dialect: Dialect, runtime: Runtime) -> Option<ODialect> {
    if matches!((dialect, runtime), (Dialect::Vixie, Runtime::Cronie)) {
        return Some(ODialect::Cronie);
    }
    if matches!(
        (dialect, runtime),
        (Dialect::Vixie | Dialect::Posix, Runtime::Posix)
    ) {
        return Some(ODialect::Posix);
    }
    if matches!((dialect, runtime), (Dialect::Gha, Runtime::Gha)) {
        return Some(ODialect::Gha);
    }
    if matches!(
        (dialect, runtime),
        (Dialect::K8s, Runtime::K8s | Runtime::Robfig)
    ) {
        return Some(ODialect::K8s);
    }
    if matches!((dialect, runtime), (Dialect::Quartz, Runtime::Quartz)) {
        return Some(ODialect::Quartz);
    }
    if matches!(
        (dialect, runtime),
        (Dialect::Vixie, Runtime::Debian | Runtime::Vixie4)
    ) {
        return Some(ODialect::Vixie);
    }
    None
}

fn internal_invariant(why: &str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why))
}

fn tag_diagnostics(mut diagnostics: Diagnostics, side: Side, expr: &str) -> Diagnostics {
    for diagnostic in &mut diagnostics.0 {
        diagnostic.side = Some(side);
        if diagnostic.echo.is_none() {
            diagnostic.echo = Some(escape_for_display(expr).into_owned());
        }
    }
    diagnostics
}

fn side_label(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

struct ParsedSide {
    schedule: Schedule,
    policy: Option<PolicySelection>,
}

fn parse_side(req: &SideReq, side: Side) -> Result<ParsedSide, Diagnostics> {
    let policy = match &req.policy {
        Some(text) => Some(parse_policy(text).map_err(Diagnostics::one)?),
        None => None,
    };
    let runtime = req.runtime.unwrap_or_else(|| req.dialect.default_runtime());
    let zone = match &req.tz {
        Some(text) => match lookup(text) {
            Ok((zone, _warnings)) => Some(zone.spec().clone()),
            Err(diagnostic) => {
                return Err(tag_diagnostics(
                    Diagnostics::one(diagnostic),
                    side,
                    &req.expr,
                ));
            }
        },
        None => None,
    };
    let schedule = parse(
        &req.expr,
        &ParseOptions {
            dialect: req.dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .map_err(|diagnostics| tag_diagnostics(diagnostics, side, &req.expr))?;
    Ok(ParsedSide { schedule, policy })
}

fn unparsed_warning(side: Side, expr: &str, reason: &str) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(WarningCode::OracleTextUnparsed)
        .side(side)
        .echo(expr);
    diagnostic.hint = Some(format!(
        "oracle rejected the text: {}",
        escape_for_display(reason)
    ));
    diagnostic
}

fn mismatch_diagnostic(
    side: Side,
    expr: &str,
    bridge: &OracleSchedule,
    text: &OracleSchedule,
) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ParseModelMismatch);
    diagnostic.message = format!(
        "parse model mismatch: {} expression \"{}\": bridge IR {} != text IR {}",
        side_label(side),
        escape_for_display(expr),
        escape_for_display(&describe_schedule(bridge)),
        escape_for_display(&describe_schedule(text)),
    );
    diagnostic.side = Some(side);
    diagnostic.echo = Some(escape_for_display(expr).into_owned());
    diagnostic.hint = Some("please report: both field sets are printed above".to_string());
    Diagnostics::one(diagnostic)
}

fn set_text(values: &[u8]) -> String {
    if values.is_empty() {
        return "{}".to_string();
    }
    let mut parts = Vec::new();
    let mut start = values[0];
    let mut previous = start;
    for &value in values.iter().skip(1) {
        if value == previous.saturating_add(1) {
            previous = value;
            continue;
        }
        parts.push(range_text(start, previous));
        start = value;
        previous = value;
    }
    parts.push(range_text(start, previous));
    format!("{{{}}}", parts.join(","))
}

fn range_text(start: u8, end: u8) -> String {
    if start == end {
        start.to_string()
    } else {
        format!("{start}..{end}")
    }
}

fn dom_text(dom: &[ODom]) -> String {
    if dom.is_empty() {
        return "{}".to_string();
    }
    if dom.len() == 31 && dom.iter().copied().eq((1..=31).map(ODom::Day)) {
        return "*".to_string();
    }
    let days: Vec<u8> = dom
        .iter()
        .filter_map(|item| match item {
            ODom::Day(day) => Some(*day),
            ODom::Last(_) | ODom::NearestWeekday(_) | ODom::NearestWeekdayLastMinus(_) => None,
        })
        .collect();
    if days.len() == dom.len() {
        set_text(&days)
    } else {
        format!("{dom:?}")
    }
}

fn dow_text(dow: &[ODow]) -> String {
    if dow.is_empty() {
        return "{}".to_string();
    }
    if dow.len() == 7 && dow.iter().copied().eq((1..=7).map(ODow::Day)) {
        return "*".to_string();
    }
    let days: Vec<u8> = dow
        .iter()
        .filter_map(|item| match item {
            ODow::Day(day) => Some(*day),
            ODow::Last(_) | ODow::Nth(_, _) => None,
        })
        .collect();
    if days.len() == dow.len() {
        set_text(&days)
    } else {
        format!("{dow:?}")
    }
}

fn describe_schedule(schedule: &OracleSchedule) -> String {
    let years = match &schedule.years {
        Some(years) => {
            let text = years
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{text}}}")
        }
        None => "*".to_string(),
    };
    format!(
        "seconds={} minutes={} hours={} months={} dom={} dow={} combine={:?} years={} wildcard_class={}",
        set_text(&schedule.seconds),
        set_text(&schedule.minutes),
        set_text(&schedule.hours),
        set_text(&schedule.months),
        dom_text(&schedule.dom),
        dow_text(&schedule.dow),
        schedule.combine,
        years,
        schedule.wildcard_class,
    )
}

fn check_side(
    req: &SideReq,
    side: Side,
    schedule: &Schedule,
    runtime: Runtime,
) -> Result<SideCheck, Diagnostics> {
    let Some(oracle_dialect) = oracle_dialect(req.dialect, runtime) else {
        let reason = "dialect not modelled by the text oracle";
        return Ok(SideCheck {
            source: Source::Ir,
            warnings: vec![unparsed_warning(side, &req.expr, reason)],
            trace: format!(
                "oracle parsed from text: {}: rejected ({reason}); bridge IR used",
                side_label(side)
            ),
        });
    };
    match cross_parse(&req.expr, oracle_dialect, schedule) {
        CrossParse::Agree => {
            let description = to_oracle(schedule).map_or_else(
                |_| "unavailable".to_string(),
                |value| describe_schedule(&value),
            );
            Ok(SideCheck {
                source: Source::Text,
                warnings: Vec::new(),
                trace: format!(
                    "oracle parsed from text: {}: {description}; bridge IR agrees",
                    side_label(side)
                ),
            })
        }
        CrossParse::OracleRejected(reason) => Ok(SideCheck {
            source: Source::Ir,
            warnings: vec![unparsed_warning(side, &req.expr, reason)],
            trace: format!(
                "oracle parsed from text: {}: rejected ({reason}); bridge IR used",
                side_label(side)
            ),
        }),
        CrossParse::Mismatch { bridge, text } => {
            Err(mismatch_diagnostic(side, &req.expr, &bridge, &text))
        }
    }
}

fn side_out(req: &SideReq, schedule: &Schedule) -> SideOut {
    SideOut {
        expr: req.expr.clone(),
        dialect: schedule.dialect,
        runtime: schedule.runtime,
        zone: schedule.zone.clone().unwrap_or(ZoneSpec::Utc),
    }
}

fn witness_out(witness: &Witness, all_text: bool) -> WitnessOut {
    let (certified_by, certified_from) = match &witness.certified {
        Certification::Certified { oracle } => (
            Some(*oracle),
            Some(if all_text {
                CertifiedFrom::Text
            } else {
                CertifiedFrom::Ir
            }),
        ),
        Certification::NotCertified => (None, None),
    };
    WitnessOut {
        instant: witness.instant,
        left_fires: witness.left_fires,
        right_fires: witness.right_fires,
        certified_by,
        certified_from,
    }
}

fn trace_witness(trace: &mut Vec<String>, witness: Option<&WitnessOut>) {
    if let Some(witness) = witness {
        trace.push(format!(
            "witness re-evaluated: left fires={}, right fires={}",
            witness.left_fires, witness.right_fires
        ));
    }
}

struct VerdictParts {
    result: bool,
    evidence: Evidence,
    witness: Option<Witness>,
    first: Option<Timestamp>,
    next: Option<Timestamp>,
    firings_per_400y: Option<u64>,
    longest_gap_days: Option<u32>,
    notes: Vec<String>,
}

fn schedule_zone_ref(schedule: &Schedule) -> Option<ZoneRef> {
    match &schedule.zone {
        Some(ZoneSpec::Iana(name)) => lookup(name).ok().map(|(zone, _warnings)| zone),
        Some(ZoneSpec::Utc) | None => Some(ZoneRef::utc()),
        Some(ZoneSpec::Fixed { .. }) => None,
    }
}

fn schedule_zone_name(schedule: &Schedule) -> String {
    match &schedule.zone {
        Some(ZoneSpec::Iana(name)) => name.clone(),
        Some(ZoneSpec::Fixed { offset_seconds }) => format!("fixed({offset_seconds})"),
        Some(ZoneSpec::Utc) | None => "UTC".to_string(),
    }
}

fn w011_for_decision(schedule: &Schedule, from: Timestamp) -> Option<Diagnostic> {
    let zone_name = schedule_zone_name(schedule);
    if schedule.runtime == Runtime::Quartz && weekday_forward_bug(schedule) {
        return Some(changeover_warning(
            EngineBug::QuartzWeekdayForward,
            &zone_name,
            "",
        ));
    }
    let row_id = match schedule.runtime {
        Runtime::K8s | Runtime::Robfig => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::Cronie
        | Runtime::Debian
        | Runtime::Vixie4
        | Runtime::Posix
        | Runtime::Gha
        | Runtime::EventbridgeRule
        | Runtime::EventbridgeScheduler
        | Runtime::Spring
        | Runtime::Systemd => return None,
    };
    let zone = schedule_zone_ref(schedule)?;
    let from_seconds = from.as_second();
    let to_seconds = from_seconds.saturating_add(400 * 366 * 86_400);
    let (bug, transition) = changeover_bug_in(&zone, row_id, from_seconds, to_seconds)?;
    Some(changeover_warning(
        bug,
        zone.name(),
        &transition_local_date(&transition),
    ))
}

fn w012_for_decision(
    schedule: &Schedule,
    from: Timestamp,
    to: Timestamp,
    side: Side,
) -> Option<Diagnostic> {
    if schedule.runtime != Runtime::Cronie {
        return None;
    }
    if !matches!(schedule.zone, Some(ZoneSpec::Iana(_))) {
        return None;
    }
    let zone = schedule_zone_ref(schedule)?;
    let from_seconds = from.as_second();
    let to_seconds = to.as_second();
    let (transition, _starts) =
        catchup_transition_in(&zone, schedule, from_seconds, to_seconds.saturating_add(1))?;
    repeated_start_warning(schedule, &transition, Some(side))
}

fn decision_warnings(
    left: &Schedule,
    right: Option<&Schedule>,
    from: Timestamp,
    parts: &VerdictParts,
) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    if let Some(warning) = w011_for_decision(left, from) {
        warnings.push(warning);
    } else if let Some(right) = right
        && let Some(warning) = w011_for_decision(right, from)
    {
        warnings.push(warning);
    }
    let end = parts
        .witness
        .as_ref()
        .map(|witness| witness.instant)
        .or(parts.first)
        .or(parts.next);
    if let Some(end) = end {
        if let Some(warning) = w012_for_decision(left, from, end, Side::Left) {
            warnings.push(warning);
        }
        if let Some(right) = right
            && let Some(warning) = w012_for_decision(right, from, end, Side::Right)
        {
            warnings.push(warning);
        }
    }
    warnings
}

fn validate_question(q: &PairQuestion) -> Result<(), Diagnostics> {
    let needs_right = matches!(q.op, Question::Eq | Question::Subset | Question::Overlap);
    if needs_right && q.right.is_none() {
        return Err(internal_invariant("this question needs a right side"));
    }
    if !needs_right && q.right.is_some() {
        return Err(internal_invariant("this question takes no right side"));
    }
    Ok(())
}

struct ParsedSides {
    left: Schedule,
    right: Option<Schedule>,
    left_check: SideCheck,
    right_check: Option<SideCheck>,
    left_policy: Option<PolicySelection>,
    right_policy: Option<PolicySelection>,
}

fn parse_sides(q: &PairQuestion, shift_left: bool) -> Result<ParsedSides, Diagnostics> {
    let left = parse_side(&q.left, Side::Left)?;
    let mut left_schedule = left.schedule;
    if shift_left {
        shift_left_schedule(&mut left_schedule);
    }
    let left_runtime = q
        .left
        .runtime
        .unwrap_or_else(|| q.left.dialect.default_runtime());
    let left_check = check_side(&q.left, Side::Left, &left_schedule, left_runtime)?;
    let right = match &q.right {
        Some(req) => {
            let parsed = parse_side(req, Side::Right)?;
            let runtime = req.runtime.unwrap_or_else(|| req.dialect.default_runtime());
            let check = check_side(req, Side::Right, &parsed.schedule, runtime)?;
            Some((parsed.schedule, check, parsed.policy))
        }
        None => None,
    };
    Ok(match right {
        Some((schedule, check, policy)) => ParsedSides {
            left: left_schedule,
            right: Some(schedule),
            left_check,
            right_check: Some(check),
            left_policy: left.policy,
            right_policy: policy,
        },
        None => ParsedSides {
            left: left_schedule,
            right: None,
            left_check,
            right_check: None,
            left_policy: left.policy,
            right_policy: None,
        },
    })
}

fn evaluate(
    q: &PairQuestion,
    left: &Schedule,
    right: Option<&Schedule>,
    ctx: &DecideCtx<'_>,
) -> Result<VerdictParts, Diagnostics> {
    match q.op {
        Question::Eq => {
            let right = right.ok_or_else(|| internal_invariant("eq needs a right side"))?;
            let verdict = decide_eq(left, right, ctx)?;
            Ok(VerdictParts {
                result: verdict.equal,
                evidence: verdict.evidence,
                witness: verdict.witness,
                first: None,
                next: None,
                firings_per_400y: None,
                longest_gap_days: None,
                notes: verdict.notes,
            })
        }
        Question::Subset => {
            let right = right.ok_or_else(|| internal_invariant("subset needs a right side"))?;
            let verdict = decide_subset(left, right, ctx)?;
            Ok(VerdictParts {
                result: verdict.subset,
                evidence: verdict.evidence,
                witness: verdict.witness,
                first: None,
                next: None,
                firings_per_400y: None,
                longest_gap_days: None,
                notes: verdict.notes,
            })
        }
        Question::Overlap => {
            let right = right.ok_or_else(|| internal_invariant("overlap needs a right side"))?;
            let verdict = decide_overlap(left, right, ctx)?;
            Ok(VerdictParts {
                result: verdict.overlap,
                evidence: verdict.evidence,
                witness: verdict.first_common,
                first: None,
                next: None,
                firings_per_400y: None,
                longest_gap_days: None,
                notes: verdict.notes,
            })
        }
        Question::Never => {
            let verdict = decide_never(left, ctx)?;
            Ok(VerdictParts {
                result: verdict.never,
                evidence: verdict.evidence,
                witness: None,
                first: verdict.first,
                next: None,
                firings_per_400y: None,
                longest_gap_days: None,
                notes: Vec::new(),
            })
        }
        Question::Rare => evaluate_rare(left, ctx),
    }
}

fn evaluate_rare(left: &Schedule, ctx: &DecideCtx<'_>) -> Result<VerdictParts, Diagnostics> {
    let verdict = decide_rare(left, ctx)?;
    Ok(VerdictParts {
        result: verdict.firings_per_400y < 12 || verdict.longest_gap_days > 366,
        evidence: verdict.evidence,
        witness: None,
        first: None,
        next: verdict.next,
        firings_per_400y: Some(verdict.firings_per_400y),
        longest_gap_days: Some(verdict.longest_gap_days),
        notes: Vec::new(),
    })
}

/// Answers one decision question with cross-parsed text and a certified witness.
///
/// `now` is the domain start (the CLI passes `--since` when present, else
/// `--now`). With `certify` false the witness is left uncertified.
pub fn decide(q: &PairQuestion, now: Timestamp, certify: bool) -> Result<DecideOut, Diagnostics> {
    decide_inner(q, now, certify, false, false)
}

/// Test hook: like [`decide`], but shifts the left bridge day rule before the
/// cross-parse so the deliberate mismatch reaches the E902 path.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn decide_with_shifted_bridge(
    q: &PairQuestion,
    now: Timestamp,
    certify: bool,
) -> Result<DecideOut, Diagnostics> {
    decide_inner(q, now, certify, true, false)
}

/// Test hook: like [`decide`], but corrupts the oracle relation so an audit
/// mismatch reaches the E903 path.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn decide_with_corrupt_audit(
    q: &PairQuestion,
    now: Timestamp,
    certify: bool,
) -> Result<DecideOut, Diagnostics> {
    decide_inner(q, now, certify, false, true)
}

fn side_checks(left: SideCheck, right: Option<SideCheck>) -> (Vec<Diagnostic>, Vec<String>, bool) {
    let mut warnings = left.warnings;
    let mut trace = vec![left.trace];
    let mut all_text = left.source == Source::Text;
    if let Some(check) = right {
        warnings.extend(check.warnings);
        trace.push(check.trace);
        all_text = all_text && check.source == Source::Text;
    }
    (warnings, trace, all_text)
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one question path keeps the audit report, policy notes and verdict together"
)]
fn decide_inner(
    q: &PairQuestion,
    now: Timestamp,
    certify: bool,
    shift_left: bool,
    corrupt_audit: bool,
) -> Result<DecideOut, Diagnostics> {
    validate_question(q)?;
    let parsed = parse_sides(q, shift_left)?;
    let ParsedSides {
        left: left_schedule,
        right: right_schedule,
        left_check,
        right_check,
        left_policy,
        right_policy,
    } = parsed;
    let (mut warnings, mut trace, all_text) = side_checks(left_check, right_check);
    let certifier = OracleCertifier;
    let ctx = DecideCtx {
        from: now,
        certifier: if certify { Some(&certifier) } else { None },
        limits: Limits::default(),
        policies: Pair {
            left: left_policy.as_ref().map(PolicySelection::row),
            right: right_policy.as_ref().map(PolicySelection::row),
        },
        anchor: q.anchor,
    };
    let parts = evaluate(q, &left_schedule, right_schedule.as_ref(), &ctx)?;
    warnings.extend(decision_warnings(
        &left_schedule,
        right_schedule.as_ref(),
        now,
        &parts,
    ));
    let audit = attach_audit(
        q,
        &left_schedule,
        right_schedule.as_ref(),
        now,
        &parts,
        corrupt_audit,
        &mut warnings,
    )?;
    strict_refusal(q, &parts, &warnings)?;
    let witness = parts.witness.map(|value| witness_out(&value, all_text));
    trace_witness(&mut trace, witness.as_ref());
    let mut notes = parts.notes;
    if let Some(note) = left_policy
        .as_ref()
        .or(right_policy.as_ref())
        .and_then(PolicySelection::note)
    {
        notes.push(note);
    }
    Ok(DecideOut {
        question: q.op,
        left: side_out(&q.left, &left_schedule),
        right: right_schedule
            .as_ref()
            .zip(q.right.as_ref())
            .map(|(schedule, req)| side_out(req, schedule)),
        result: parts.result,
        evidence: parts.evidence,
        witness,
        first: parts.first,
        next: parts.next,
        firings_per_400y: parts.firings_per_400y,
        longest_gap_days: parts.longest_gap_days,
        notes,
        warnings,
        trace,
        audit,
    })
}

fn attach_audit(
    q: &PairQuestion,
    left: &Schedule,
    right: Option<&Schedule>,
    now: Timestamp,
    parts: &VerdictParts,
    corrupt: bool,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Option<AuditReport>, Diagnostics> {
    if !q.audit {
        return Ok(None);
    }
    let report = audit_decision(q, left, right, now, parts, corrupt)?;
    if let AuditReport::NotApplicable(reason) = report {
        warnings.push(not_applicable_warning(reason));
    }
    Ok(Some(report))
}

fn strict_refusal(
    q: &PairQuestion,
    parts: &VerdictParts,
    warnings: &[Diagnostic],
) -> Result<(), Diagnostics> {
    if q.strict
        && (matches!(parts.evidence, Evidence::RuntimeDependent { .. })
            || warnings
                .iter()
                .any(|warning| warning.code == WarningCode::EngineChangeoverBug.into()))
    {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::QuestionRuntimeDependent,
        )));
    }
    Ok(())
}

fn not_applicable_warning(reason: &'static str) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(WarningCode::AuditNotApplicable);
    diagnostic.message = format!("{reason}: not audited");
    diagnostic.hint = Some(
        "the audit covers UTC or one shared fixed offset, without a year field or anchor; the verdict and exit code are unchanged"
            .to_string(),
    );
    diagnostic
}

fn audit_decision(
    q: &PairQuestion,
    left: &Schedule,
    right: Option<&Schedule>,
    from: Timestamp,
    parts: &VerdictParts,
    corrupt: bool,
) -> Result<AuditReport, Diagnostics> {
    if let Some(reason) = audit_not_applicable(q, left, right) {
        return Ok(AuditReport::NotApplicable(reason));
    }
    let offset = shared_offset(left, right);
    let left_oracle = audit_oracle(left, "left")?;
    let from_local = from.as_second().saturating_add(i64::from(offset));
    let relation = match q.op {
        Question::Eq | Question::Subset | Question::Overlap => {
            let right =
                right.ok_or_else(|| internal_invariant("this pair question has no right side"))?;
            let right_oracle = audit_oracle(right, "right")?;
            relate(&left_oracle, &right_oracle, from_local)
        }
        Question::Never | Question::Rare => relate(&left_oracle, &empty_oracle(), from_local),
    };
    let cycle = audit_cycle(q.op, &relation, parts, offset, corrupt)?;
    Ok(AuditReport::Cycle(cycle))
}

fn audit_not_applicable(
    q: &PairQuestion,
    left: &Schedule,
    right: Option<&Schedule>,
) -> Option<&'static str> {
    if q.anchor.is_some() {
        return Some("anchored");
    }
    let schedules = std::iter::once(left).chain(right);
    if schedules.clone().any(Schedule::has_year_restriction) {
        return Some("year-field");
    }
    if schedules
        .clone()
        .any(|schedule| !matches!(schedule.trigger, Trigger::Calendar(_)))
    {
        return Some("anchored");
    }
    let mut offsets = Vec::new();
    for schedule in schedules {
        match &schedule.zone {
            Some(ZoneSpec::Iana(_)) => return Some("zoned"),
            Some(ZoneSpec::Fixed { offset_seconds }) => offsets.push(*offset_seconds),
            Some(ZoneSpec::Utc) | None => offsets.push(0),
        }
    }
    let first = offsets.first().copied().unwrap_or(0);
    if offsets.iter().any(|offset| *offset != first) {
        return Some("mixed-offset");
    }
    None
}

fn shared_offset(left: &Schedule, right: Option<&Schedule>) -> i32 {
    let mut offset = 0;
    for schedule in std::iter::once(left).chain(right) {
        if let Some(ZoneSpec::Fixed { offset_seconds }) = &schedule.zone {
            offset = *offset_seconds;
        }
    }
    offset
}

fn audit_oracle(schedule: &Schedule, side: &str) -> Result<OracleSchedule, Diagnostics> {
    to_oracle(schedule).map_err(|error| {
        let mut diagnostic = Diagnostic::new(ErrorCode::InternalInvariant);
        diagnostic.message = format!("audit bridge failed for {side}: {error}");
        Diagnostics::one(diagnostic)
    })
}

fn empty_oracle() -> OracleSchedule {
    OracleSchedule {
        seconds: vec![0],
        minutes: vec![0],
        hours: vec![0],
        months: (1..=12).collect(),
        dom: Vec::new(),
        dow: Vec::new(),
        combine: OCombine::DomOnly,
        years: None,
        wildcard_class: false,
    }
}

fn audit_cycle(
    op: Question,
    relation: &AuditRelation,
    parts: &VerdictParts,
    offset: i32,
    corrupt: bool,
) -> Result<AuditCycle, Diagnostics> {
    let (left_count, right_count) = relation.firings_per_400y;
    let days = audit_day_text(relation.first_differing_day);
    let counts =
        format!("firings left {left_count}, right {right_count}; first differing day {days}");
    let label = match op {
        Question::Eq => audit_eq(relation, parts, offset, corrupt, &counts)?,
        Question::Subset => audit_subset(relation, parts, corrupt, &counts)?,
        Question::Overlap => audit_overlap(relation, parts, corrupt, &counts)?,
        Question::Never => audit_never(relation, parts, corrupt, &counts)?,
        Question::Rare => audit_rare(relation, parts, corrupt, &days)?,
    };
    Ok(AuditCycle {
        relation_oracle: label,
        differing_days: relation.differing_days,
        first_differing_day: relation.first_differing_day,
        firings_per_400y: relation.firings_per_400y,
    })
}

fn audit_eq(
    relation: &AuditRelation,
    parts: &VerdictParts,
    offset: i32,
    corrupt: bool,
    counts: &str,
) -> Result<&'static str, Diagnostics> {
    let oracle = relation.equal ^ corrupt;
    let label = if oracle { "equal" } else { "not_equal" };
    let core = if parts.result { "equal" } else { "not_equal" };
    if oracle != parts.result {
        return Err(audit_mismatch(&format!(
            "core verdict {core}, oracle relation {label}; {counts}"
        )));
    }
    if !oracle && let Some(witness) = &parts.witness {
        let witness_day = local_cycle_day(witness.instant.as_second(), offset);
        if relation.first_differing_day != Some(witness_day) {
            return Err(audit_mismatch(&format!(
                "first differing day {} is not the witness day {}",
                audit_day_text(relation.first_differing_day),
                audit_day_text(Some(witness_day))
            )));
        }
    }
    Ok(label)
}

fn audit_subset(
    relation: &AuditRelation,
    parts: &VerdictParts,
    corrupt: bool,
    counts: &str,
) -> Result<&'static str, Diagnostics> {
    let oracle = relation.a_subset_b ^ corrupt;
    let label = if oracle { "subset" } else { "not_subset" };
    let core = if parts.result { "subset" } else { "not_subset" };
    if oracle != parts.result {
        return Err(audit_mismatch(&format!(
            "core verdict {core}, oracle relation {label}; {counts}"
        )));
    }
    Ok(label)
}

fn audit_overlap(
    relation: &AuditRelation,
    parts: &VerdictParts,
    corrupt: bool,
    counts: &str,
) -> Result<&'static str, Diagnostics> {
    let oracle = relation.overlap ^ corrupt;
    let label = if oracle { "overlap" } else { "no_overlap" };
    let core = if parts.result {
        "overlap"
    } else {
        "no_overlap"
    };
    if oracle != parts.result {
        return Err(audit_mismatch(&format!(
            "core verdict {core}, oracle relation {label}; {counts}"
        )));
    }
    Ok(label)
}

fn audit_never(
    relation: &AuditRelation,
    parts: &VerdictParts,
    corrupt: bool,
    counts: &str,
) -> Result<&'static str, Diagnostics> {
    let oracle = (relation.firings_per_400y.0 == 0) ^ corrupt;
    let label = if oracle { "never" } else { "fires" };
    let core = if parts.result { "never" } else { "fires" };
    if oracle != parts.result {
        return Err(audit_mismatch(&format!(
            "core verdict {core}, oracle relation {label}; {counts}"
        )));
    }
    Ok(label)
}

fn audit_rare(
    relation: &AuditRelation,
    parts: &VerdictParts,
    corrupt: bool,
    days: &str,
) -> Result<&'static str, Diagnostics> {
    let left_count = relation.firings_per_400y.0;
    let Some(core_count) = parts.firings_per_400y else {
        return Err(internal_invariant("a rare answer has no firings count"));
    };
    if core_count != left_count {
        return Err(audit_mismatch(&format!(
            "core firings per 400 years {core_count}, oracle {left_count}; first differing day {days}"
        )));
    }
    let oracle_rare = (left_count < 12) ^ corrupt;
    let label = if oracle_rare { "rare" } else { "not_rare" };
    if oracle_rare && !parts.result {
        return Err(audit_mismatch(&format!(
            "core verdict not_rare but oracle count {left_count} is rare; first differing day {days}"
        )));
    }
    Ok(label)
}

fn audit_mismatch(message: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::AuditMismatch);
    diagnostic.message = format!("audit mismatch: {message}");
    diagnostic.hint = Some(
        "please report: both relations and the first differing day are printed above".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn audit_day_text(day: Option<u32>) -> String {
    match day {
        Some(day) => {
            let (year, month, date) = chronotary_oracle::civil::civil(i64::from(day));
            format!("{year:04}-{month:02}-{date:02} (cycle day {day})")
        }
        None => "none".to_string(),
    }
}

fn local_cycle_day(seconds: i64, offset: i32) -> u32 {
    let local = seconds.saturating_add(i64::from(offset));
    let day = local.div_euclid(86_400).rem_euclid(146_097);
    u32::try_from(day).unwrap_or(0)
}

/// Answer one semantic difference question over UTC or a shared fixed offset.
///
/// Both expressions are cross-parsed exactly as a decision question is. A
/// zoned side or two different fixed offsets is E206 from core.
pub fn diff(q: &DiffQuestion, now: Timestamp, certify: bool) -> Result<DiffOut, Diagnostics> {
    let left = parse_side(&q.left, Side::Left)?;
    let right = parse_side(&q.right, Side::Right)?;
    let left_runtime = q
        .left
        .runtime
        .unwrap_or_else(|| q.left.dialect.default_runtime());
    let right_runtime = q
        .right
        .runtime
        .unwrap_or_else(|| q.right.dialect.default_runtime());
    let left_check = check_side(&q.left, Side::Left, &left.schedule, left_runtime)?;
    let right_check = check_side(&q.right, Side::Right, &right.schedule, right_runtime)?;
    let (warnings, trace, all_text) = side_checks(left_check, Some(right_check));
    let certifier = OracleCertifier;
    let ctx = DecideCtx {
        from: now,
        certifier: if certify { Some(&certifier) } else { None },
        limits: Limits::default(),
        policies: Pair {
            left: left.policy.as_ref().map(PolicySelection::row),
            right: right.policy.as_ref().map(PolicySelection::row),
        },
        anchor: None,
    };
    let verdict = chronotary_core::diff(&left.schedule, &right.schedule, q.to, &ctx)?;
    Ok(DiffOut {
        left: side_out(&q.left, &left.schedule),
        right: side_out(&q.right, &right.schedule),
        verdict,
        warnings,
        trace,
        all_text,
    })
}

/// Explain one schedule in English, with its first traps and next N firings.
///
/// The expression is parsed exactly as the decision commands parse it, and the
/// core explainer runs with the runtime's default DST row.
pub fn explain(
    req: &SideReq,
    now: Timestamp,
    n: usize,
) -> Result<chronotary_core::json::ExplainOut, Diagnostics> {
    let parsed = parse_side(req, Side::Left)?;
    let schedule = parsed.schedule;
    let policy = parsed.policy;
    let ctx = chronotary_core::EvalCtx::for_schedule(
        &schedule,
        policy.as_ref().map(PolicySelection::row),
        None,
        Limits::default(),
    )?;
    let mut explanation = chronotary_core::explain(&schedule, &ctx, now, n)?;
    if let Some(note) = policy.as_ref().and_then(PolicySelection::note) {
        explanation.notes.push(note);
    }
    Ok(chronotary_core::json::ExplainOut::from_explanation(
        &explanation,
        env!("CARGO_PKG_VERSION"),
    ))
}

fn shift_left_schedule(schedule: &mut Schedule) {
    if let Trigger::Calendar(calendar) = &mut schedule.trigger {
        calendar.day.combine = DayCombine::DowOnly;
        calendar.day.dom = Vec::new();
        calendar.day.dow = vec![DowItem::Last(Weekday::Tue)];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(expr: &str) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    fn request(expr: &str) -> SideReq {
        SideReq {
            expr: expr.to_string(),
            dialect: Dialect::Vixie,
            runtime: Some(Runtime::Cronie),
            tz: None,
            policy: None,
        }
    }

    /// A shifted bridge schedule must surface as E902, never as an answer.
    #[test]
    fn a_bridge_mismatch_is_e902() {
        let shifted = schedule("0 0 * * 2");
        let error = check_side(&request("0 0 * * 1"), Side::Left, &shifted, Runtime::Cronie)
            .expect_err("a mismatch must be an error");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::ParseModelMismatch.into());
        assert_eq!(
            diagnostic.code.exit_class(),
            chronotary_core::ExitClass::InternalMismatch
        );
        assert!(diagnostic.message.contains("bridge IR"));
        assert!(diagnostic.message.contains("text IR"));
    }

    fn pin_question(
        expr: &str,
        dialect: Dialect,
        runtime: Runtime,
        tz: &str,
        at: &str,
    ) -> PinQuestion {
        PinQuestion {
            id: "EC-JDG-001".to_string(),
            side: SideReq {
                expr: expr.to_string(),
                dialect,
                runtime: Some(runtime),
                tz: Some(tz.to_string()),
                policy: None,
            },
            at: at.parse().expect("pin instant"),
        }
    }

    /// The first worked pin prints the documented row byte for byte.
    #[test]
    fn pin_prints_the_worked_row() {
        let q = pin_question(
            "0 9 * * 1-5",
            Dialect::Vixie,
            Runtime::Cronie,
            "America/New_York",
            "2027-01-04T14:00:00Z",
        );
        let out = pin(&q).expect("the worked pin must agree");
        assert!(out.fired);
        assert_eq!(
            out.row,
            "[[case]]\n\
             id = \"EC-JDG-001\"\n\
             op = \"why\"\n\
             expr = \"0 9 * * 1-5\"\n\
             dialect = \"vixie\"\n\
             runtime = \"cronie\"\n\
             tz = \"America/New_York\"\n\
             at = \"2027-01-04T14:00:00Z\"\n\
             expect = { fired = true }\n\
             evidence = \"oracle\"\n\
             source = \"oracle:chronotary-oracle\"\n\
             derivation = \"chronotary-oracle fires_at = true (tz-rs 0.7.3, tzdata 2026f, row cronie.sys); core why agrees\""
        );
    }

    struct AlwaysFalse;

    impl Certifier for AlwaysFalse {
        fn fires_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> Result<bool, CertifyError> {
            Ok(false)
        }

        fn explain_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> String {
            "oracle says no".to_string()
        }

        fn name(&self) -> &'static str {
            "always-false"
        }
    }

    /// A certifier that disagrees with core `why` makes pin return E900 with both traces.
    #[test]
    fn pin_disagreement_is_e900_with_both_traces() {
        let q = pin_question(
            "0 9 * * 1-5",
            Dialect::Vixie,
            Runtime::Cronie,
            "America/New_York",
            "2027-01-04T14:00:00Z",
        );
        let error = pin_with_certifier(&q, &AlwaysFalse).expect_err("a disagreement must be E900");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::InternalModelMismatch.into());
        assert_eq!(
            diagnostic.code.exit_class(),
            chronotary_core::ExitClass::InternalMismatch
        );
        assert!(diagnostic.message.contains("core why: fired=true"));
        assert!(diagnostic.message.contains("oracle: fires_at=false"));
        assert!(diagnostic.message.contains("oracle says no"));
    }

    /// A runtime-dependent fold is E205, never a printed row.
    #[test]
    fn pin_runtime_dependent_fold_is_e205() {
        let q = pin_question(
            "30 1 * * *",
            Dialect::Gha,
            Runtime::Gha,
            "America/New_York",
            "2027-11-07T05:30:00Z",
        );
        let error = pin(&q).expect_err("the GHA fold is runtime-dependent");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::QuestionRuntimeDependent.into());
        assert_eq!(
            diagnostic.code.exit_class(),
            chronotary_core::ExitClass::Refused
        );
    }

    /// An unmodelled text must be W010 and fall back to the bridge IR.
    #[test]
    fn an_unparsed_text_is_w010_and_ir() {
        let accepted = parse(
            "CRON_TZ=UTC 0 * * * *",
            &ParseOptions {
                dialect: Dialect::K8s,
                runtime: Some(Runtime::K8s),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("the K8s prefix parses in core");
        let check = check_side(
            &SideReq {
                expr: "CRON_TZ=UTC 0 * * * *".to_string(),
                dialect: Dialect::K8s,
                runtime: Some(Runtime::K8s),
                tz: None,
                policy: None,
            },
            Side::Left,
            &accepted,
            Runtime::K8s,
        )
        .expect("a rejection is not a mismatch");
        assert_eq!(check.source, Source::Ir);
        assert_eq!(check.warnings.len(), 1);
        assert_eq!(
            check.warnings[0].code,
            WarningCode::OracleTextUnparsed.into()
        );
    }
}
