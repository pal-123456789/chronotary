//! Command-line argument definitions for the `chronotary` binary.

use chronotary_core::PolicySelection;
use chronotary_core::Severity;
use chronotary_core::dialect::{Dialect, Runtime};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

/// Output format for the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Format {
    /// Human-readable text.
    Text,
    /// One JSON document on stdout.
    Json,
    /// SARIF 2.1.0 for `lint` and `scan`.
    Sarif,
    /// GitHub workflow-command annotations for `lint` and `scan`.
    Github,
}

/// The lowest finding severity that makes `lint` or `scan` exit 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum FailOnArg {
    /// Errors only.
    Error,
    /// Warnings and errors.
    Warning,
    /// Notes, warnings and errors.
    Note,
    /// Never fail on findings.
    Never,
}

/// The crontab runtime `scan` uses for crontab sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum CrontabRuntimeArg {
    /// cronie.
    Cronie,
    /// Debian cron.
    Debian,
    /// vixie-cron 4.x.
    #[value(name = "vixie4")]
    Vixie4,
}

impl FailOnArg {
    /// The lowest severity that fails the run; `None` means never.
    pub(crate) fn severity(self) -> Option<Severity> {
        match self {
            Self::Error => Some(Severity::Error),
            Self::Warning => Some(Severity::Warning),
            Self::Note => Some(Severity::Note),
            Self::Never => None,
        }
    }
}

impl CrontabRuntimeArg {
    /// The core runtime for this argument.
    pub(crate) fn runtime(self) -> Runtime {
        match self {
            Self::Cronie => Runtime::Cronie,
            Self::Debian => Runtime::Debian,
            Self::Vixie4 => Runtime::Vixie4,
        }
    }
}

/// When to emit ANSI colour in text diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum ColorChoice {
    /// Colour only on a terminal and without `NO_COLOR`.
    Auto,
    /// Colour unless `NO_COLOR` is set.
    Always,
    /// Never colour.
    Never,
}

/// Which occurrence of a repeated local instant to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum FoldArg {
    /// The first occurrence.
    First,
    /// The second occurrence.
    Second,
}

/// Flags shared by every command.
#[derive(Args, Debug, Clone)]
pub(crate) struct CommonOpts {
    /// Output format.
    #[arg(long, global = true, value_enum, default_value = "text")]
    pub(crate) format: Format,
    /// Colour policy for diagnostics.
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub(crate) color: ColorChoice,
    /// The reference instant (`now` uses `CHRONOTARY_NOW` or the system clock).
    #[arg(long, global = true, value_name = "INSTANT")]
    pub(crate) now: Option<String>,
    /// Skip independent oracle certification of witnesses.
    #[arg(long, global = true)]
    pub(crate) no_certify: bool,
    /// Turn a runtime-dependent answer into E205.
    #[arg(long, global = true)]
    pub(crate) strict: bool,
    /// The anchor for an anchored schedule.
    #[arg(long, global = true, value_name = "INSTANT")]
    pub(crate) anchor: Option<String>,
    /// Which occurrence of an ambiguous local instant to use.
    #[arg(long, global = true, value_enum)]
    pub(crate) fold: Option<FoldArg>,
    /// Print the elapsed wall-clock time on stderr only.
    #[arg(long, global = true)]
    pub(crate) timing: bool,
    /// DST policy row id or `gap=...,fold=...` what-if.
    #[arg(long, global = true, value_name = "POLICY")]
    pub(crate) policy: Option<String>,
    /// Ignore any `.chronotary.toml` file.
    #[arg(long, global = true)]
    pub(crate) no_config: bool,
    /// The validated `--policy` selection, filled before dispatch.
    #[arg(skip)]
    pub(crate) policy_selection: Option<PolicySelection>,
}

/// A dialect name accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum DialectArg {
    /// Vixie/cronie syntax.
    Vixie,
    /// Strict POSIX syntax.
    Posix,
    /// GitHub Actions syntax.
    Gha,
    /// Kubernetes `CronJob` syntax.
    #[value(name = "k8s")]
    K8s,
    /// Kubernetes dialect with the robfig runtime alias.
    Robfig,
    /// Quartz syntax.
    Quartz,
    /// AWS `EventBridge` syntax.
    Aws,
    /// Spring syntax.
    Spring,
    /// systemd syntax.
    Systemd,
}

impl DialectArg {
    /// The core dialect and the runtime implied by a dialect alias.
    pub(crate) fn resolve(self) -> (Dialect, Option<Runtime>) {
        match self {
            Self::Vixie => (Dialect::Vixie, None),
            Self::Posix => (Dialect::Posix, None),
            Self::Gha => (Dialect::Gha, None),
            Self::K8s => (Dialect::K8s, None),
            Self::Robfig => (Dialect::K8s, Some(Runtime::Robfig)),
            Self::Quartz => (Dialect::Quartz, None),
            Self::Aws => (Dialect::Aws, None),
            Self::Spring => (Dialect::Spring, None),
            Self::Systemd => (Dialect::Systemd, None),
        }
    }
}

/// A runtime name accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum RuntimeArg {
    /// cronie.
    Cronie,
    /// Debian cron.
    Debian,
    /// vixie-cron 4.x.
    #[value(name = "vixie4")]
    Vixie4,
    /// POSIX cron.
    Posix,
    /// GitHub Actions.
    Gha,
    /// robfig/cron without Kubernetes validation.
    Robfig,
    /// Kubernetes `CronJob`.
    #[value(name = "k8s")]
    K8s,
    /// Quartz.
    Quartz,
    /// `EventBridge` rule.
    #[value(name = "eventbridge-rule")]
    EventbridgeRule,
    /// `EventBridge` Scheduler.
    #[value(name = "eventbridge-scheduler")]
    EventbridgeScheduler,
    /// Spring.
    Spring,
    /// systemd.
    Systemd,
}

impl RuntimeArg {
    /// The core runtime for this argument.
    pub(crate) fn runtime(self) -> Runtime {
        match self {
            Self::Cronie => Runtime::Cronie,
            Self::Debian => Runtime::Debian,
            Self::Vixie4 => Runtime::Vixie4,
            Self::Posix => Runtime::Posix,
            Self::Gha => Runtime::Gha,
            Self::Robfig => Runtime::Robfig,
            Self::K8s => Runtime::K8s,
            Self::Quartz => Runtime::Quartz,
            Self::EventbridgeRule => Runtime::EventbridgeRule,
            Self::EventbridgeScheduler => Runtime::EventbridgeScheduler,
            Self::Spring => Runtime::Spring,
            Self::Systemd => Runtime::Systemd,
        }
    }
}

/// Arguments of the `parse` command.
#[derive(Args, Debug)]
pub(crate) struct ParseArgs {
    /// The schedule expression; use -- before an expression that starts with -.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression (default: the dialect's runtime).
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone used when the expression does not carry its own.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
}

/// Arguments of the `eq` command (two schedules, plus common `--dialect`-family defaults).
#[derive(Args, Debug)]
pub(crate) struct EqArgs {
    /// The left-hand expression.
    #[arg(value_name = "A")]
    pub(crate) left: String,
    /// The right-hand expression.
    #[arg(value_name = "B")]
    pub(crate) right: String,
    /// Dialect of both expressions unless overridden.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of both expressions unless overridden.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of both expressions unless overridden.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Dialect of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_dialect: Option<DialectArg>,
    /// Runtime of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_runtime: Option<RuntimeArg>,
    /// Zone of the left-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) left_tz: Option<String>,
    /// Dialect of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_dialect: Option<DialectArg>,
    /// Runtime of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_runtime: Option<RuntimeArg>,
    /// Zone of the right-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) right_tz: Option<String>,
    /// Domain start for the decision (default: `--now`).
    #[arg(long, value_name = "INSTANT")]
    pub(crate) since: Option<String>,
    /// Print the text-oracle cross-parse trace.
    #[arg(long)]
    pub(crate) certify_trace: bool,
    /// Re-derive the answer over all 146097 days with the independent oracle.
    #[arg(long)]
    pub(crate) audit: bool,
    /// Write a `chronotary/cert/v1` certificate to this file.
    #[arg(long, value_name = "FILE")]
    pub(crate) emit_cert: Option<String>,
}

/// Arguments of the `translate` command.
#[derive(Args, Debug)]
pub(crate) struct TranslateArgs {
    /// The schedule expression.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Source dialect of the expression.
    #[arg(long, value_enum)]
    pub(crate) from: DialectArg,
    /// Target dialect of the translation.
    #[arg(long, value_enum)]
    pub(crate) to: DialectArg,
    /// Runtime of the source expression.
    #[arg(long, value_enum)]
    pub(crate) from_runtime: Option<RuntimeArg>,
    /// Runtime of the target expression.
    #[arg(long, value_enum)]
    pub(crate) to_runtime: Option<RuntimeArg>,
    /// Zone of the source expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Zone of the target expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) to_tz: Option<String>,
}

/// Arguments of the `diff` command.
#[derive(Args, Debug)]
pub(crate) struct DiffArgs {
    /// The left-hand expression.
    #[arg(value_name = "A")]
    pub(crate) left: String,
    /// The right-hand expression.
    #[arg(value_name = "B")]
    pub(crate) right: String,
    /// Dialect of both expressions unless overridden.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of both expressions unless overridden.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of both expressions unless overridden.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Dialect of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_dialect: Option<DialectArg>,
    /// Runtime of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_runtime: Option<RuntimeArg>,
    /// Zone of the left-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) left_tz: Option<String>,
    /// Dialect of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_dialect: Option<DialectArg>,
    /// Runtime of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_runtime: Option<RuntimeArg>,
    /// Zone of the right-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) right_tz: Option<String>,
    /// Target dialect for synthesis (default: the right side's dialect).
    #[arg(long, value_enum)]
    pub(crate) to: Option<DialectArg>,
}

/// A shell whose completion script `completions` can print.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum ShellArg {
    /// Bourne Again shell.
    Bash,
    /// Z shell.
    Zsh,
    /// Friendly Interactive shell.
    Fish,
    /// PowerShell.
    Powershell,
}

/// Arguments of the `completions` command.
#[derive(Args, Debug)]
pub(crate) struct CompletionsArgs {
    /// The shell to write a completion script for.
    #[arg(value_enum)]
    pub(crate) shell: ShellArg,
}

/// Arguments of the `man` command.
#[derive(Args, Debug)]
pub(crate) struct ManArgs {
    /// The subcommand to describe; omit for the chronotary(1) page.
    #[arg(value_name = "SUBCOMMAND")]
    pub(crate) sub: Option<String>,
}

/// Arguments of the `pin` command.
#[derive(Args, Debug)]
pub(crate) struct PinArgs {
    /// The schedule expression.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// The instant to pin; it must carry Z or an offset.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) at: String,
    /// The judge case id: EC-JDG- followed by exactly 3 digits.
    #[arg(long, value_name = "ID", value_parser = parse_judge_id)]
    pub(crate) id: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of the expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
}

/// Validate a judge case id: `EC-JDG-` plus exactly three digits.
fn parse_judge_id(text: &str) -> Result<String, String> {
    let Some(digits) = text.strip_prefix("EC-JDG-") else {
        return Err("id must be EC-JDG- followed by exactly 3 digits".to_string());
    };
    if digits.len() == 3 && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(text.to_string())
    } else {
        Err("id must be EC-JDG- followed by exactly 3 digits".to_string())
    }
}

/// Arguments of the `lint` command.
#[derive(Args, Debug)]
pub(crate) struct LintArgs {
    /// The schedule expression; use -- before an expression that starts with -.
    #[arg(value_name = "EXPR", conflicts_with = "path")]
    pub(crate) expr: Option<String>,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression (default: the dialect's runtime).
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone used when the expression does not carry its own.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Print the proven rewrite or refusal; path mode rewrites files in place.
    #[arg(long)]
    pub(crate) fix: bool,
    /// Path mode only: prove everything, print a unified diff, write nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// File or directory to fix; requires --fix.
    #[arg(long, value_name = "PATH")]
    pub(crate) path: Option<String>,
    /// Require the candidate to be equal under every runtime of the portability set.
    #[arg(long)]
    pub(crate) portable: bool,
    /// Runtime used for crontab files in path mode.
    #[arg(long, value_enum, default_value = "cronie")]
    pub(crate) runtime_crontab: CrontabRuntimeArg,
    /// Default zone for crontab files without `CRON_TZ` in path mode.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz_crontab: Option<String>,
    /// Default zone for Kubernetes `CronJobs` without `timeZone` in path mode.
    #[arg(long, value_name = "ZONE")]
    pub(crate) assume_k8s_zone: Option<String>,
    /// Glob patterns to exclude in path mode.
    #[arg(long, value_name = "GLOB")]
    pub(crate) exclude: Vec<String>,
    /// Lowest finding severity that makes the command exit 1.
    #[arg(long, value_enum, default_value = "warning")]
    pub(crate) fail_on: FailOnArg,
    /// Only run these rules (comma-separated ids, e.g. CP001,CP003).
    #[arg(long, value_name = "L", value_delimiter = ',')]
    pub(crate) rules: Vec<String>,
    /// Skip these rules (comma-separated ids, e.g. CP008).
    #[arg(long, value_name = "L", value_delimiter = ',')]
    pub(crate) disable: Vec<String>,
}

/// Arguments of the `scan` command.
#[derive(Args, Debug)]
pub(crate) struct ScanArgs {
    /// Repository, file, or paths to scan (default: the current directory).
    #[arg(value_name = "PATH", num_args = 0..)]
    pub(crate) paths: Vec<std::path::PathBuf>,
    /// Write the report atomically to this file instead of stdout.
    #[arg(long, value_name = "FILE")]
    pub(crate) output: Option<String>,
    /// Lowest finding severity that makes the command exit 1.
    #[arg(long, value_enum, default_value = "warning")]
    pub(crate) fail_on: FailOnArg,
    /// Runtime used for crontab files.
    #[arg(long, value_enum, default_value = "cronie")]
    pub(crate) runtime_crontab: CrontabRuntimeArg,
    /// Default zone for crontab files without `CRON_TZ`.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz_crontab: Option<String>,
    /// Zone assumed for Kubernetes `CronJob` manifests without `spec.timeZone`.
    #[arg(long, value_name = "ZONE")]
    pub(crate) assume_k8s_zone: Option<String>,
    /// Maximum schedules per file for collision analysis.
    #[arg(long, value_name = "N", default_value_t = 200)]
    pub(crate) collision_limit: u32,
    /// Glob pattern to exclude (repeatable).
    #[arg(long, value_name = "GLOB", action = clap::ArgAction::Append)]
    pub(crate) exclude: Vec<String>,
}

/// Arguments of the `demo` command.
#[derive(Args, Debug)]
pub(crate) struct DemoArgs {
    /// Wait for Enter between beats.
    #[arg(long)]
    pub(crate) pause: bool,
}

/// Arguments of the `never` command.
#[derive(Args, Debug)]
pub(crate) struct NeverArgs {
    /// The schedule expression.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of the expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Print the text-oracle cross-parse trace.
    #[arg(long)]
    pub(crate) certify_trace: bool,
    /// Re-derive the answer over all 146097 days with the independent oracle.
    #[arg(long)]
    pub(crate) audit: bool,
    /// Write a `chronotary/cert/v1` certificate to this file.
    #[arg(long, value_name = "FILE")]
    pub(crate) emit_cert: Option<String>,
}

/// Arguments of the `explain` command.
#[derive(Args, Debug)]
pub(crate) struct ExplainArgs {
    #[command(flatten)]
    pub(crate) schedule: ScheduleArgs,
    /// Number of next firings to print (default 5, at most 1000).
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u64).range(0..=1000))]
    pub(crate) next: u64,
}

/// Arguments of the `why` command.
#[derive(Args, Debug)]
pub(crate) struct WhyArgs {
    #[command(flatten)]
    pub(crate) schedule: ScheduleArgs,
    /// The instant to explain; it must carry Z or an offset.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) at: String,
}

/// Arguments of the `replay` command.
#[derive(Args, Debug)]
pub(crate) struct ReplayArgs {
    /// The schedule expression.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// The zone whose transition is replayed.
    #[arg(long, value_name = "ZONE", required = true)]
    pub(crate) tz: Option<String>,
    /// Comma-separated runtime aliases or policy row ids.
    #[arg(
        long,
        value_name = "LIST",
        default_value = "cronie.sys,k8s,gha-tz,quartz"
    )]
    pub(crate) runtimes: String,
    /// `next` or a local date `YYYY-MM-DD`.
    #[arg(long, value_name = "AROUND", default_value = "next")]
    pub(crate) around: String,
}

/// Arguments of the `selftest` command.
#[derive(Args, Debug)]
pub(crate) struct SelftestArgs {
    /// Number of differential checks.
    #[arg(long, value_name = "N")]
    pub(crate) checks: Option<usize>,
    /// Differential seed.
    #[arg(long, value_name = "N")]
    pub(crate) seed: Option<u64>,
    /// Also run the 80 hostile rows of the plan.
    #[arg(long)]
    pub(crate) hostile: bool,
}

/// Arguments of the `policies` command.
#[derive(Args, Debug)]
pub(crate) struct PoliciesArgs {
    /// Show only rows for this runtime.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
}

/// Arguments shared by schedule commands.
#[derive(Args, Debug, Clone)]
pub(crate) struct ScheduleArgs {
    /// The schedule expression; use -- before an expression that starts with -.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression (default: the dialect's runtime).
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone used when the expression does not carry its own.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
}

/// Arguments of the `next` and `prev` commands.
#[derive(Args, Debug)]
pub(crate) struct OccurrenceArgs {
    #[command(flatten)]
    pub(crate) schedule: ScheduleArgs,
    /// Number of occurrences to print.
    #[arg(long, default_value_t = 1)]
    pub(crate) count: u64,
}

/// Arguments of the `list` command.
#[derive(Args, Debug)]
pub(crate) struct ListArgs {
    #[command(flatten)]
    pub(crate) schedule: ScheduleArgs,
    /// Start of the half-open window.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) from: Option<String>,
    /// End of the half-open window.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) to: Option<String>,
    /// Maximum number of occurrences to print.
    #[arg(long, value_name = "N")]
    pub(crate) count: Option<u64>,
}

/// Arguments of the `count` command.
#[derive(Args, Debug)]
pub(crate) struct CountArgs {
    #[command(flatten)]
    pub(crate) schedule: ScheduleArgs,
    /// Start of the half-open window.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) from: String,
    /// End of the half-open window.
    #[arg(long, value_name = "INSTANT")]
    pub(crate) to: String,
}

/// Arguments of the `overlap` command.
#[derive(Args, Debug)]
pub(crate) struct OverlapArgs {
    /// The left-hand expression.
    #[arg(value_name = "A")]
    pub(crate) left: String,
    /// The right-hand expression.
    #[arg(value_name = "B")]
    pub(crate) right: String,
    /// Dialect of both expressions unless overridden.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of both expressions unless overridden.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of both expressions unless overridden.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Dialect of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_dialect: Option<DialectArg>,
    /// Runtime of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_runtime: Option<RuntimeArg>,
    /// Zone of the left-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) left_tz: Option<String>,
    /// Dialect of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_dialect: Option<DialectArg>,
    /// Runtime of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_runtime: Option<RuntimeArg>,
    /// Zone of the right-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) right_tz: Option<String>,
    /// Domain start for the decision (default: `--now`).
    #[arg(long, value_name = "INSTANT")]
    pub(crate) since: Option<String>,
    /// Print the text-oracle cross-parse trace.
    #[arg(long)]
    pub(crate) certify_trace: bool,
    /// Exit 1 when the schedules overlap.
    #[arg(long)]
    pub(crate) fail_on_overlap: bool,
    /// Re-derive the answer over all 146097 days with the independent oracle.
    #[arg(long)]
    pub(crate) audit: bool,
}

/// Arguments of the `subset` command.
#[derive(Args, Debug)]
pub(crate) struct SubsetArgs {
    /// The left-hand expression.
    #[arg(value_name = "A")]
    pub(crate) left: String,
    /// The right-hand expression.
    #[arg(value_name = "B")]
    pub(crate) right: String,
    /// Dialect of both expressions unless overridden.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of both expressions unless overridden.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of both expressions unless overridden.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Dialect of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_dialect: Option<DialectArg>,
    /// Runtime of the left-hand expression.
    #[arg(long, value_enum)]
    pub(crate) left_runtime: Option<RuntimeArg>,
    /// Zone of the left-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) left_tz: Option<String>,
    /// Dialect of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_dialect: Option<DialectArg>,
    /// Runtime of the right-hand expression.
    #[arg(long, value_enum)]
    pub(crate) right_runtime: Option<RuntimeArg>,
    /// Zone of the right-hand expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) right_tz: Option<String>,
    /// Domain start for the decision (default: `--now`).
    #[arg(long, value_name = "INSTANT")]
    pub(crate) since: Option<String>,
    /// Print the text-oracle cross-parse trace.
    #[arg(long)]
    pub(crate) certify_trace: bool,
    /// Re-derive the answer over all 146097 days with the independent oracle.
    #[arg(long)]
    pub(crate) audit: bool,
    /// Write a `chronotary/cert/v1` certificate to this file.
    #[arg(long, value_name = "FILE")]
    pub(crate) emit_cert: Option<String>,
}

/// Arguments of the `rare` command.
#[derive(Args, Debug)]
pub(crate) struct RareArgs {
    /// The schedule expression.
    #[arg(value_name = "EXPR")]
    pub(crate) expr: String,
    /// Dialect of the expression.
    #[arg(long, value_enum, default_value = "vixie")]
    pub(crate) dialect: DialectArg,
    /// Runtime of the expression.
    #[arg(long, value_enum)]
    pub(crate) runtime: Option<RuntimeArg>,
    /// Zone of the expression.
    #[arg(long, value_name = "ZONE")]
    pub(crate) tz: Option<String>,
    /// Print the text-oracle cross-parse trace.
    #[arg(long)]
    pub(crate) certify_trace: bool,
    /// Re-derive the answer over all 146097 days with the independent oracle.
    #[arg(long)]
    pub(crate) audit: bool,
}

/// The `chronotary` command tree.
#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Parse an expression and show its canonical form and IR.
    Parse(ParseArgs),
    /// Decide whether two schedules have the same firing set.
    Eq(EqArgs),
    /// Decide whether two schedules ever fire at the same instant.
    Overlap(OverlapArgs),
    /// Decide whether the left schedule fires only when the right one fires.
    Subset(SubsetArgs),
    /// Decide whether a schedule ever fires at or after now.
    Never(NeverArgs),
    /// Report how often a schedule fires and its longest gap.
    Rare(RareArgs),
    /// Prove the install works: judge cases, oracle differential and witnesses.
    Selftest(SelftestArgs),
    /// Print the next occurrences after --now.
    Next(OccurrenceArgs),
    /// Print the previous occurrences before --now.
    Prev(OccurrenceArgs),
    /// Print all occurrences in a window.
    List(ListArgs),
    /// Count the occurrences in a window.
    Count(CountArgs),
    /// Print the version line and the pinned versions.
    Version,
    /// Print a shell completion script.
    Completions(CompletionsArgs),
    /// Print the roff man page for the tool or one subcommand.
    Man(ManArgs),
    /// Print the DST policy table with citations.
    Policies(PoliciesArgs),
    /// Lint one schedule for risky constructs.
    Lint(LintArgs),
    /// Scan a repository for cron schedules and report findings.
    Scan(ScanArgs),
    /// Take a guided tour of the main commands on a fixed clock.
    Demo(DemoArgs),
    /// Explain a schedule in English with traps and next firings.
    Explain(ExplainArgs),
    /// Explain why a schedule did or did not fire at an instant.
    Why(WhyArgs),
    /// Show one schedule through a DST transition under several runtimes.
    Replay(ReplayArgs),
    /// Translate a schedule to another dialect, proving it equal or refusing.
    Translate(TranslateArgs),
    /// Show exactly where two schedules differ and write each part back as cron.
    Diff(DiffArgs),
    /// Print one judge fixture row when core and the independent oracle agree.
    Pin(PinArgs),
}

/// The top-level command line.
#[derive(Parser, Debug)]
#[command(
    name = "chronotary",
    bin_name = "chronotary",
    version = crate::version_string(),
    about = "Answers exact questions about cron schedules",
    arg_required_else_help = true,
    propagate_version = true,
    disable_help_subcommand = true
)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub(crate) common: CommonOpts,
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// The single parser definition that completions, man pages and parsing share.
pub(crate) fn command() -> clap::Command {
    Cli::command()
}

// Test ids covered here: T-16-002.
#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn t_16_002_parse_defaults_to_vixie_without_runtime() {
        let cli = Cli::try_parse_from(["chronotary", "parse", "* * * * *"])
            .expect("parse arguments must be accepted");
        assert_eq!(cli.common.format, Format::Text);
        assert_eq!(cli.common.color, ColorChoice::Auto);
        let Command::Parse(args) = cli.command else {
            panic!("expected the parse command");
        };
        assert_eq!(args.dialect, DialectArg::Vixie);
        assert!(args.runtime.is_none());
        assert!(args.tz.is_none());
    }

    #[test]
    fn t_16_002_global_format_can_follow_the_subcommand() {
        let cli = Cli::try_parse_from(["chronotary", "version", "--format", "json"])
            .expect("version --format json must be accepted");
        assert_eq!(cli.common.format, Format::Json);
    }

    #[test]
    fn t_16_002_robfig_dialect_implies_the_robfig_runtime() {
        let cli = Cli::try_parse_from(["chronotary", "parse", "--dialect", "robfig", "* * * * *"])
            .expect("robfig must be accepted");
        let Command::Parse(args) = cli.command else {
            panic!("expected the parse command");
        };
        assert_eq!(
            args.dialect.resolve(),
            (Dialect::K8s, Some(Runtime::Robfig))
        );
    }

    #[test]
    fn t_16_002_unknown_flag_is_an_argument_error() {
        let error = Cli::try_parse_from(["chronotary", "--bogus-flag"])
            .expect_err("an unknown flag must be rejected");
        assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
