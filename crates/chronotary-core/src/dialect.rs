//! Dialect and runtime selection.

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
    /// Debian cron (STRETCH ST-4).
    Debian,
    /// vixie-cron 4.x (STRETCH ST-4).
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

const VIXIE_RUNTIMES: &[Runtime] = &[Runtime::Cronie];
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
