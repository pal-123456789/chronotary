//! `.chronotary.toml` discovery, validation and application of defaults.
//!
//! The file is searched from the current directory upward and the search stops at
//! the first directory that contains `.git`. CLI flags always win over the file.

use std::ffi::OsString;
use std::path::PathBuf;

use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, escape_for_display};
use clap::ValueEnum;
use serde::Deserialize;

use crate::args::{
    Cli, Command, CrontabRuntimeArg, DialectArg, FailOnArg, LintArgs, RuntimeArg, ScanArgs,
    ScheduleArgs, TranslateArgs,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    defaults: RawDefaults,
    #[serde(default)]
    lint: RawLint,
    #[serde(default)]
    scan: RawScan,
    #[serde(default)]
    gha: RawGha,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDefaults {
    dialect: Option<String>,
    runtime: Option<String>,
    tz: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLint {
    fail_on: Option<String>,
    disable: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScan {
    exclude: Option<Vec<String>>,
    runtime_crontab: Option<String>,
    tz_crontab: Option<String>,
    assume_k8s_zone: Option<String>,
    collision_limit: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGha {
    ghes: Option<String>,
}

/// Validated config values; every field is `None` when the file omits it.
#[derive(Debug, Default)]
pub(crate) struct LoadedConfig {
    dialect: Option<DialectArg>,
    runtime: Option<RuntimeArg>,
    tz: Option<String>,
    lint_fail_on: Option<FailOnArg>,
    lint_disable: Option<Vec<String>>,
    scan_exclude: Option<Vec<String>>,
    scan_runtime_crontab: Option<CrontabRuntimeArg>,
    scan_tz_crontab: Option<String>,
    scan_assume_k8s_zone: Option<String>,
    scan_collision_limit: Option<u32>,
}

fn config_error(detail: impl AsRef<str>) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ConfigInvalid);
    diagnostic.message = format!("invalid config: {}", escape_for_display(detail.as_ref()));
    Diagnostics::one(diagnostic)
}

fn find_file() -> Option<PathBuf> {
    let mut directory = std::env::current_dir().ok()?;
    loop {
        let candidate = directory.join(".chronotary.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        if directory.join(".git").exists() {
            return None;
        }
        let parent = directory.parent()?.to_path_buf();
        if parent == directory {
            return None;
        }
        directory = parent;
    }
}

fn parse_dialect(value: &str) -> Result<DialectArg, Diagnostics> {
    DialectArg::from_str(value.trim(), true)
        .map_err(|_| config_error(format!("defaults.dialect = \"{value}\" is not a dialect")))
}

fn parse_runtime(value: &str) -> Result<RuntimeArg, Diagnostics> {
    RuntimeArg::from_str(value.trim(), true)
        .map_err(|_| config_error(format!("defaults.runtime = \"{value}\" is not a runtime")))
}

fn parse_fail_on(value: &str) -> Result<FailOnArg, Diagnostics> {
    FailOnArg::from_str(value.trim(), true).map_err(|_| {
        config_error(format!(
            "lint.fail_on = \"{value}\" is not error, warning, note or never"
        ))
    })
}

fn parse_crontab_runtime(value: &str) -> Result<CrontabRuntimeArg, Diagnostics> {
    CrontabRuntimeArg::from_str(value.trim(), true).map_err(|_| {
        config_error(format!(
            "scan.runtime_crontab = \"{value}\" is not cronie, debian or vixie4"
        ))
    })
}

fn validate_zone(key: &str, value: &str) -> Result<String, Diagnostics> {
    if chronotary_core::tz::lookup(value).is_err() {
        return Err(config_error(format!(
            "{key} = \"{value}\" is not a known zone"
        )));
    }
    Ok(value.to_string())
}

fn validate_disable(ids: Vec<String>) -> Result<Vec<String>, Diagnostics> {
    let known = chronotary_core::rules();
    for id in &ids {
        let candidate = id.trim();
        if candidate.is_empty()
            || !known
                .iter()
                .any(|rule| rule.id.eq_ignore_ascii_case(candidate))
        {
            return Err(config_error(format!(
                "lint.disable contains unknown rule id \"{id}\""
            )));
        }
    }
    Ok(ids)
}

fn validate(raw: RawConfig) -> Result<LoadedConfig, Diagnostics> {
    let dialect = raw
        .defaults
        .dialect
        .as_deref()
        .map(parse_dialect)
        .transpose()?;
    let runtime = raw
        .defaults
        .runtime
        .as_deref()
        .map(parse_runtime)
        .transpose()?;
    let tz = raw
        .defaults
        .tz
        .as_deref()
        .map(|value| validate_zone("defaults.tz", value))
        .transpose()?;
    let lint_fail_on = raw.lint.fail_on.as_deref().map(parse_fail_on).transpose()?;
    let lint_disable = raw.lint.disable.map(validate_disable).transpose()?;
    let scan_tz_crontab = raw
        .scan
        .tz_crontab
        .as_deref()
        .map(|value| validate_zone("scan.tz_crontab", value))
        .transpose()?;
    let scan_assume_k8s_zone = raw
        .scan
        .assume_k8s_zone
        .as_deref()
        .map(|value| validate_zone("scan.assume_k8s_zone", value))
        .transpose()?;
    let scan_runtime_crontab = raw
        .scan
        .runtime_crontab
        .as_deref()
        .map(parse_crontab_runtime)
        .transpose()?;
    if raw.scan.collision_limit == Some(0) {
        return Err(config_error("scan.collision_limit must be at least 1"));
    }
    if raw.gha.ghes.as_deref() == Some("") {
        return Err(config_error("gha.ghes must not be empty"));
    }
    Ok(LoadedConfig {
        dialect,
        runtime,
        tz,
        lint_fail_on,
        lint_disable,
        scan_exclude: raw.scan.exclude,
        scan_runtime_crontab,
        scan_tz_crontab,
        scan_assume_k8s_zone,
        scan_collision_limit: raw.scan.collision_limit,
    })
}

/// Load and validate `.chronotary.toml` unless `--no-config` was given.
pub(crate) fn load(no_config: bool) -> Result<LoadedConfig, Diagnostics> {
    if no_config {
        return Ok(LoadedConfig::default());
    }
    let Some(path) = find_file() else {
        return Ok(LoadedConfig::default());
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|error| config_error(format!("cannot read {}: {error}", path.display())))?;
    let raw: RawConfig = toml::from_str(&text)
        .map_err(|error| config_error(format!("{}: {error}", path.display())))?;
    validate(raw)
}

fn has_flag(args: &[OsString], name: &str) -> bool {
    let prefix = format!("{name}=");
    args.iter().any(|arg| {
        let text = arg.to_string_lossy();
        text == name || text.starts_with(&prefix)
    })
}

fn apply_schedule(args: &mut ScheduleArgs, config: &LoadedConfig, command_line: &[OsString]) {
    apply_common(
        &mut args.dialect,
        &mut args.runtime,
        &mut args.tz,
        config,
        command_line,
    );
}

fn apply_common(
    dialect: &mut DialectArg,
    runtime: &mut Option<RuntimeArg>,
    tz: &mut Option<String>,
    config: &LoadedConfig,
    command_line: &[OsString],
) {
    if !has_flag(command_line, "--dialect")
        && let Some(value) = config.dialect
    {
        *dialect = value;
    }
    if !has_flag(command_line, "--runtime")
        && let Some(value) = config.runtime
    {
        *runtime = Some(value);
    }
    if !has_flag(command_line, "--tz")
        && let Some(value) = &config.tz
    {
        *tz = Some(value.clone());
    }
}

fn apply_lint(args: &mut LintArgs, config: &LoadedConfig, command_line: &[OsString]) {
    let mut schedule = ScheduleArgs {
        expr: args.expr.clone().unwrap_or_default(),
        dialect: args.dialect,
        runtime: args.runtime,
        tz: args.tz.clone(),
    };
    apply_schedule(&mut schedule, config, command_line);
    args.dialect = schedule.dialect;
    args.runtime = schedule.runtime;
    args.tz = schedule.tz;
    if !has_flag(command_line, "--fail-on")
        && let Some(value) = config.lint_fail_on
    {
        args.fail_on = value;
    }
    if !has_flag(command_line, "--disable")
        && let Some(value) = &config.lint_disable
    {
        args.disable.clone_from(value);
    }
    if !has_flag(command_line, "--runtime-crontab")
        && let Some(value) = config.scan_runtime_crontab
    {
        args.runtime_crontab = value;
    }
    if !has_flag(command_line, "--tz-crontab")
        && let Some(value) = &config.scan_tz_crontab
    {
        args.tz_crontab = Some(value.clone());
    }
    if !has_flag(command_line, "--assume-k8s-zone")
        && let Some(value) = &config.scan_assume_k8s_zone
    {
        args.assume_k8s_zone = Some(value.clone());
    }
    if !has_flag(command_line, "--exclude")
        && let Some(value) = &config.scan_exclude
    {
        args.exclude.clone_from(value);
    }
}

fn apply_scan(args: &mut ScanArgs, config: &LoadedConfig, command_line: &[OsString]) {
    if !has_flag(command_line, "--runtime-crontab")
        && let Some(value) = config.scan_runtime_crontab
    {
        args.runtime_crontab = value;
    }
    if !has_flag(command_line, "--tz-crontab")
        && let Some(value) = &config.scan_tz_crontab
    {
        args.tz_crontab = Some(value.clone());
    }
    if !has_flag(command_line, "--assume-k8s-zone")
        && let Some(value) = &config.scan_assume_k8s_zone
    {
        args.assume_k8s_zone = Some(value.clone());
    }
    if !has_flag(command_line, "--collision-limit")
        && let Some(value) = config.scan_collision_limit
    {
        args.collision_limit = value;
    }
    if !has_flag(command_line, "--exclude")
        && let Some(value) = &config.scan_exclude
    {
        args.exclude.clone_from(value);
    }
}

fn common_fields(
    command: &mut Command,
) -> Option<(
    &mut DialectArg,
    &mut Option<RuntimeArg>,
    &mut Option<String>,
)> {
    match command {
        Command::Parse(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Eq(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Overlap(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Subset(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Never(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Rare(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Explain(args) => Some((
            &mut args.schedule.dialect,
            &mut args.schedule.runtime,
            &mut args.schedule.tz,
        )),
        Command::Why(args) => Some((
            &mut args.schedule.dialect,
            &mut args.schedule.runtime,
            &mut args.schedule.tz,
        )),
        Command::Replay(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Pin(args) => Some((&mut args.dialect, &mut args.runtime, &mut args.tz)),
        Command::Next(args) | Command::Prev(args) => Some((
            &mut args.schedule.dialect,
            &mut args.schedule.runtime,
            &mut args.schedule.tz,
        )),
        Command::List(args) => Some((
            &mut args.schedule.dialect,
            &mut args.schedule.runtime,
            &mut args.schedule.tz,
        )),
        Command::Count(args) => Some((
            &mut args.schedule.dialect,
            &mut args.schedule.runtime,
            &mut args.schedule.tz,
        )),
        _ => None,
    }
}

/// Apply validated config defaults to the parsed command unless a CLI flag wins.
pub(crate) fn apply(cli: &mut Cli, config: &LoadedConfig, command_line: &[OsString]) {
    if let Some((dialect, runtime, tz)) = common_fields(&mut cli.command) {
        apply_common(dialect, runtime, tz, config, command_line);
    }
    match &mut cli.command {
        Command::Lint(args) => apply_lint(args, config, command_line),
        Command::Scan(args) => apply_scan(args, config, command_line),
        Command::Translate(args) => apply_translate(args, config, command_line),
        _ => {}
    }
}

fn apply_translate(args: &mut TranslateArgs, config: &LoadedConfig, command_line: &[OsString]) {
    if !has_flag(command_line, "--tz")
        && let Some(value) = &config.tz
    {
        args.tz = Some(value.clone());
    }
}
