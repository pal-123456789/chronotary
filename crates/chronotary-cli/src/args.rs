//! Command-line argument definitions for the `chronotary` binary.

use chronotary_core::dialect::{Dialect, Runtime};
use clap::{Args, Parser, Subcommand, ValueEnum};

/// Output format for the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Format {
    /// Human-readable text.
    Text,
    /// One JSON document on stdout.
    Json,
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

/// Flags shared by every command.
#[derive(Args, Debug, Clone)]
pub(crate) struct CommonOpts {
    /// Output format.
    #[arg(long, global = true, value_enum, default_value = "text")]
    pub(crate) format: Format,
    /// Colour policy for diagnostics.
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub(crate) color: ColorChoice,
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

/// The `chronotary` command tree.
#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Parse an expression and show its canonical form and IR.
    Parse(ParseArgs),
    /// Print the version line and the pinned versions.
    Version,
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
