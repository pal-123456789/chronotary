//! Dialect and runtime selection, plus the public `parse` dispatch.

use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::Schedule;
use crate::limits::Limits;
use crate::precheck::precheck;
use crate::tz::ZoneSpec;

/// What text grammar to parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "kebab-case")
)]
pub enum Dialect {
    /// Vixie/cronie crontab syntax.
    Vixie,
    /// Strict POSIX crontab syntax.
    Posix,
    /// GitHub Actions schedule syntax.
    Gha,
    /// Kubernetes `CronJob` syntax.
    K8s,
    /// Quartz scheduler syntax.
    Quartz,
    /// AWS `EventBridge` (STRETCH ST-3).
    Aws,
    /// Spring (STRETCH ST-6).
    Spring,
    /// systemd `OnCalendar` (STRETCH ST-7).
    Systemd,
}

/// Which program will run the schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "kebab-case")
)]
pub enum Runtime {
    /// cronie.
    Cronie,
    /// Debian cron.
    Debian,
    /// vixie-cron 4.x.
    Vixie4,
    /// POSIX cron.
    Posix,
    /// GitHub Actions.
    Gha,
    /// robfig/cron v3 without Kubernetes validation.
    Robfig,
    /// Kubernetes `CronJob`.
    K8s,
    /// Quartz 2.5.2.
    Quartz,
    /// `EventBridge` rule (STRETCH ST-3).
    EventbridgeRule,
    /// `EventBridge` Scheduler (STRETCH ST-3).
    EventbridgeScheduler,
    /// Spring (STRETCH ST-6).
    Spring,
    /// systemd (STRETCH ST-7).
    Systemd,
}

const VIXIE_RUNTIMES: &[Runtime] = &[Runtime::Cronie, Runtime::Debian, Runtime::Vixie4];
const POSIX_RUNTIMES: &[Runtime] = &[Runtime::Posix];
const GHA_RUNTIMES: &[Runtime] = &[Runtime::Gha];
const K8S_RUNTIMES: &[Runtime] = &[Runtime::Robfig, Runtime::K8s];
const QUARTZ_RUNTIMES: &[Runtime] = &[Runtime::Quartz];
const AWS_RUNTIMES: &[Runtime] = &[Runtime::EventbridgeRule, Runtime::EventbridgeScheduler];
const SPRING_RUNTIMES: &[Runtime] = &[Runtime::Spring];
const SYSTEMD_RUNTIMES: &[Runtime] = &[Runtime::Systemd];

impl Dialect {
    /// The runtime used when no runtime is specified explicitly.
    pub fn default_runtime(self) -> Runtime {
        match self {
            Self::Vixie => Runtime::Cronie,
            Self::Posix => Runtime::Posix,
            Self::Gha => Runtime::Gha,
            Self::K8s => Runtime::K8s,
            Self::Quartz => Runtime::Quartz,
            Self::Aws => Runtime::EventbridgeScheduler,
            Self::Spring => Runtime::Spring,
            Self::Systemd => Runtime::Systemd,
        }
    }

    /// The runtimes available for this dialect in the shipped build.
    pub fn allowed_runtimes(self) -> &'static [Runtime] {
        match self {
            Self::Vixie => VIXIE_RUNTIMES,
            Self::Posix => POSIX_RUNTIMES,
            Self::Gha => GHA_RUNTIMES,
            Self::K8s => K8S_RUNTIMES,
            Self::Quartz => QUARTZ_RUNTIMES,
            Self::Aws => AWS_RUNTIMES,
            Self::Spring => SPRING_RUNTIMES,
            Self::Systemd => SYSTEMD_RUNTIMES,
        }
    }
}

/// The lowercase name of a dialect used in messages and JSON.
pub(crate) fn dialect_name(dialect: Dialect) -> &'static str {
    match dialect {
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

/// The lowercase name of a runtime used in messages and JSON.
pub(crate) fn runtime_name(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Cronie => "cronie",
        Runtime::Debian => "debian",
        Runtime::Vixie4 => "vixie4",
        Runtime::Posix => "posix",
        Runtime::Gha => "gha",
        Runtime::Robfig => "robfig",
        Runtime::K8s => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeRule => "eventbridge-rule",
        Runtime::EventbridgeScheduler => "eventbridge-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    }
}

/// Options for one parse.
#[derive(Clone, Debug)]
pub struct ParseOptions {
    /// The dialect to parse as.
    pub dialect: Dialect,
    /// The runtime; `None` selects the dialect's default.
    pub runtime: Option<Runtime>,
    /// An explicit zone from `--tz` or a scanner field.
    pub zone: Option<ZoneSpec>,
    /// Effective limits.
    pub limits: Limits,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            dialect: Dialect::Vixie,
            runtime: None,
            zone: None,
            limits: Limits::default(),
        }
    }
}

/// Parse one expression into the shared IR.
pub fn parse(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    precheck(input, opts.dialect, &opts.limits)?;
    let runtime = opts
        .runtime
        .unwrap_or_else(|| opts.dialect.default_runtime());
    if !opts.dialect.allowed_runtimes().contains(&runtime) {
        let hint = format!(
            "runtime must be one of: {}",
            opts.dialect
                .allowed_runtimes()
                .iter()
                .map(|allowed| runtime_name(*allowed))
                .collect::<Vec<_>>()
                .join(", ")
        );
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::RuntimeNotAllowed).hint(hint),
        ));
    }
    match opts.dialect {
        Dialect::Vixie => crate::dialect_vixie::parse_vixie(input, opts),
        Dialect::Posix => crate::dialect_vixie::parse_posix(input, opts),
        Dialect::Gha => crate::dialect_gha::parse_gha(input, opts),
        Dialect::Quartz => crate::dialect_quartz::parse_quartz(input, opts),
        Dialect::K8s => crate::dialect_k8s::parse_k8s(input, opts, runtime == Runtime::K8s),
        Dialect::Systemd => crate::dialect_systemd::parse_systemd(input, opts),
        Dialect::Aws => crate::dialect_aws::parse_aws(input, opts),
        Dialect::Spring => Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::DialectNotEnabled,
        ))),
    }
}
