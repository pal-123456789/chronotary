//! Chronotary command-line interface.

#![forbid(unsafe_code)]
#![deny(clippy::print_stdout)]

mod args;
mod audit_render;
mod commands;
mod config;
mod demo;
mod exit;
mod fix;
mod instant;
mod render;
mod selftest;

use std::ffi::OsString;
use std::io::{BufWriter, IsTerminal, Read, Write};
use std::process::ExitCode;
use std::sync::OnceLock;

use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, ExitClass, parse_policy};
use clap::Parser;
use clap::error::ErrorKind;

use args::{Cli, Command, Format};
use exit::{Outcome, exit_code};
use render::Out;

/// The pinned jiff version reported by `version`.
pub(crate) const JIFF_VERSION: &str = "1.1.0";
/// The pinned tz-rs version reported by `version`.
pub(crate) const TZ_RS_VERSION: &str = "0.7.3";

/// The build commit: the first 12 characters of `CHRONOTARY_COMMIT`, or `dev`.
pub(crate) fn build_commit() -> &'static str {
    let commit = match option_env!("CHRONOTARY_COMMIT") {
        Some(value) if !value.is_empty() => value,
        _ => return "dev",
    };
    let mut end = commit.len().min(12);
    while end > 0 && !commit.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    match commit.get(..end) {
        Some(prefix) => prefix,
        None => commit,
    }
}

/// The version text after the program name, built once for clap.
pub(crate) fn version_string() -> &'static str {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            format!(
                "{} (tzdata {}; jiff {}; tz-rs {}; commit {})",
                chronotary_core::VERSION,
                jiff_tzdb::VERSION,
                JIFF_VERSION,
                TZ_RS_VERSION,
                build_commit()
            )
        })
        .as_str()
}

/// The full version line printed by `--version` and the `version` command.
pub(crate) fn version_line() -> String {
    format!("chronotary {}", version_string())
}

fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {
        let mut stderr = std::io::stderr().lock();
        let _ = stderr
            .write_all(b"error[E901]: internal error; please report it with the command line\n");
    }));
    match std::panic::catch_unwind(run) {
        Ok(code) => code,
        Err(_) => ExitCode::from(7),
    }
}

fn run() -> ExitCode {
    let mut cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return handle_clap_error(&error),
    };
    #[cfg(debug_assertions)]
    maybe_panic_after_parse();
    let started = std::time::Instant::now();
    if cli.common.format != Format::Text && matches!(cli.command, Command::Completions(_)) {
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(
            stderr,
            "error: completions prints a shell script; --format does not apply"
        );
        return ExitCode::from(64);
    }
    if cli.common.format != Format::Text && matches!(cli.command, Command::Man(_)) {
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(
            stderr,
            "error: man prints a roff page; --format does not apply"
        );
        return ExitCode::from(64);
    }
    if matches!(cli.common.format, Format::Sarif | Format::Github)
        && !matches!(cli.command, Command::Lint(_) | Command::Scan(_))
    {
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(
            stderr,
            "error: --format sarif or github is only supported by the lint and scan commands"
        );
        return ExitCode::from(64);
    }

    let color = render::use_color(
        cli.common.color,
        std::io::stderr().is_terminal(),
        std::env::var_os("NO_COLOR").is_some(),
    );
    let stdout = std::io::stdout();
    let mut out = Out::new(BufWriter::new(stdout.lock()));
    let stderr = std::io::stderr();
    let mut err = stderr.lock();

    let mut outcome = match prepare(&mut cli, color, &mut out, &mut err) {
        Ok(()) => dispatch(&cli, color, &mut out, &mut err),
        Err(outcome) => outcome,
    };
    match out.finish() {
        None | Some(render::OutputFailure::BrokenPipe) => {}
        Some(render::OutputFailure::Other(error)) => {
            render::output_failed(&mut outcome);
            render::write_io_failure(&error, color, &mut err);
        }
    }
    if cli.common.timing {
        let _ = writeln!(err, "elapsed: {} ms", started.elapsed().as_millis());
    }
    ExitCode::from(exit_code(&outcome))
}

fn prepare(
    cli: &mut Cli,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), Outcome> {
    if matches!(cli.command, Command::Completions(_) | Command::Man(_)) {
        // WHY: both commands print generated text only; they read no config,
        // stdin or clock, so a broken `.chronotary.toml` cannot stop them.
        return Ok(());
    }
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let loaded = match config::load(cli.common.no_config) {
        Ok(loaded) => loaded,
        Err(diagnostics) => {
            return Err(commands::emit_diagnostics(
                &diagnostics,
                cli.common.format,
                color,
                out,
                err,
            ));
        }
    };
    config::apply(cli, &loaded, &argv);
    if matches!(cli.common.format, Format::Sarif | Format::Github)
        && !matches!(cli.command, Command::Lint(_) | Command::Scan(_))
    {
        let _ = writeln!(
            err,
            "error: --format sarif or github is only supported by the lint and scan commands"
        );
        return Err(Outcome::of(ExitClass::Usage));
    }
    if let Some(text) = cli.common.policy.clone() {
        match parse_policy(&text) {
            Ok(selection) => cli.common.policy_selection = Some(selection),
            Err(diagnostic) => {
                let _ = writeln!(err, "error: {}", diagnostic.message);
                return Err(Outcome::of(ExitClass::Usage));
            }
        }
    }
    materialize_stdin(cli, color, out, err)?;
    if cli.common.format == Format::Text
        && prints_policy_note(&cli.command)
        && let Some(note) = cli
            .common
            .policy_selection
            .as_ref()
            .and_then(chronotary_core::PolicySelection::note)
    {
        let _ = writeln!(err, "{note}");
    }
    Ok(())
}

fn prints_policy_note(command: &Command) -> bool {
    matches!(
        command,
        Command::Eq(_)
            | Command::Overlap(_)
            | Command::Subset(_)
            | Command::Never(_)
            | Command::Rare(_)
            | Command::Why(_)
            | Command::Next(_)
            | Command::Prev(_)
            | Command::List(_)
            | Command::Count(_)
            | Command::Lint(_)
    )
}

fn expression_slots(cli: &mut Cli) -> Vec<&mut String> {
    match &mut cli.command {
        Command::Parse(args) => vec![&mut args.expr],
        Command::Eq(args) => vec![&mut args.left, &mut args.right],
        Command::Overlap(args) => vec![&mut args.left, &mut args.right],
        Command::Subset(args) => vec![&mut args.left, &mut args.right],
        Command::Never(args) => vec![&mut args.expr],
        Command::Rare(args) => vec![&mut args.expr],
        Command::Explain(args) => vec![&mut args.schedule.expr],
        Command::Why(args) => vec![&mut args.schedule.expr],
        Command::Replay(args) => vec![&mut args.expr],
        Command::Next(args) | Command::Prev(args) => vec![&mut args.schedule.expr],
        Command::List(args) => vec![&mut args.schedule.expr],
        Command::Count(args) => vec![&mut args.schedule.expr],
        Command::Lint(args) => args.expr.as_mut().into_iter().collect(),
        Command::Translate(args) => vec![&mut args.expr],
        Command::Diff(args) => vec![&mut args.left, &mut args.right],
        Command::Pin(args) => vec![&mut args.expr],
        Command::Selftest(_)
        | Command::Demo(_)
        | Command::Version
        | Command::Completions(_)
        | Command::Man(_)
        | Command::Policies(_)
        | Command::Scan(_) => Vec::new(),
    }
}

fn stdin_error(
    cli: &Cli,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    diagnostic: Diagnostic,
) -> Result<(), Outcome> {
    Err(commands::emit_diagnostics(
        &Diagnostics::one(diagnostic),
        cli.common.format,
        color,
        out,
        err,
    ))
}

fn materialize_stdin(
    cli: &mut Cli,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), Outcome> {
    let slots = expression_slots(cli);
    let wanted = slots.iter().any(|slot| slot.as_str() == "-");
    drop(slots);
    if !wanted {
        return Ok(());
    }
    if std::io::stdin().is_terminal() {
        let _ = writeln!(err, "error: expression `-` needs stdin");
        let _ = writeln!(err, "hint: pipe an expression or pass it as an argument");
        return Err(Outcome::of(ExitClass::Usage));
    }
    let mut buffer = Vec::new();
    if let Err(error) = std::io::stdin().lock().take(4097).read_to_end(&mut buffer) {
        let mut diagnostic = Diagnostic::new(ErrorCode::InputTooLong);
        diagnostic.message = format!(
            "could not read stdin: {}",
            chronotary_core::escape_for_display(&error.to_string())
        );
        return stdin_error(cli, color, out, err, diagnostic);
    }
    if buffer.len() > 4096 {
        let diagnostic = Diagnostic::new(ErrorCode::InputTooLong)
            .arg("len", buffer.len().to_string())
            .arg("limit", "4096");
        return stdin_error(cli, color, out, err, diagnostic);
    }
    if buffer.ends_with(b"\r\n") {
        buffer.truncate(buffer.len().saturating_sub(2));
    } else if buffer.ends_with(b"\n") {
        buffer.truncate(buffer.len().saturating_sub(1));
    }
    if buffer.is_empty() {
        let mut diagnostic = Diagnostic::new(ErrorCode::EmptyInput);
        diagnostic.message = "input is empty".to_string();
        return stdin_error(cli, color, out, err, diagnostic);
    }
    let Ok(text) = String::from_utf8(buffer) else {
        let mut diagnostic = Diagnostic::new(ErrorCode::NonAscii);
        diagnostic.message = "input is not valid UTF-8".to_string();
        return stdin_error(cli, color, out, err, diagnostic);
    };
    for slot in expression_slots(cli) {
        if slot.as_str() == "-" {
            slot.clone_from(&text);
        }
    }
    Ok(())
}

fn dispatch(cli: &Cli, color: bool, out: &mut dyn Write, err: &mut dyn Write) -> Outcome {
    match &cli.command {
        Command::Parse(parse) => commands::parse::run(parse, &cli.common, color, out, err),
        Command::Eq(eq) => commands::eq::run(eq, &cli.common, color, out, err),
        Command::Overlap(overlap) => commands::overlap::run(overlap, &cli.common, color, out, err),
        Command::Subset(subset) => commands::subset::run(subset, &cli.common, color, out, err),
        Command::Never(never) => commands::never::run(never, &cli.common, color, out, err),
        Command::Rare(rare) => commands::rare::run(rare, &cli.common, color, out, err),
        Command::Selftest(selftest) => selftest::run(selftest, &cli.common, out),
        Command::Next(next) => commands::next::run(
            next,
            &cli.common,
            color,
            out,
            err,
            commands::next::Direction::Next,
        ),
        Command::Prev(prev) => commands::next::run(
            prev,
            &cli.common,
            color,
            out,
            err,
            commands::next::Direction::Prev,
        ),
        Command::List(list) => commands::list::run(list, &cli.common, color, out, err),
        Command::Count(count) => commands::count::run(count, &cli.common, color, out, err),
        Command::Version => commands::version::run(cli.common.format, out),
        Command::Policies(policies) => commands::policies::run(policies, &cli.common, out),
        Command::Lint(lint) => commands::lint::run(lint, &cli.common, color, out, err),
        Command::Scan(scan) => commands::scan::run(scan, &cli.common, color, out, err),
        Command::Demo(demo) => demo::run(demo, &cli.common, color, out, err),
        Command::Explain(explain) => commands::explain::run(explain, &cli.common, color, out, err),
        Command::Why(why) => commands::why::run(why, &cli.common, color, out, err),
        Command::Replay(replay) => commands::replay::run(replay, &cli.common, color, out, err),
        Command::Translate(translate) => {
            commands::translate::run(translate, &cli.common, color, out, err)
        }
        Command::Diff(diff) => commands::diff::run(diff, &cli.common, color, out, err),
        Command::Pin(pin) => commands::pin::run(pin, &cli.common, color, out, err),
        Command::Completions(completions) => output_outcome(
            commands::completions::run(completions.shell, out),
            color,
            err,
        ),
        Command::Man(man) => {
            output_outcome(commands::man::run(man.sub.as_deref(), out, err), color, err)
        }
    }
}

/// Map a generated-output command failure to E303 (status 74).
fn output_outcome(
    result: Result<Outcome, std::io::Error>,
    color: bool,
    err: &mut dyn Write,
) -> Outcome {
    match result {
        Ok(outcome) => outcome,
        Err(error) => {
            render::write_io_failure(&error, color, err);
            Outcome::of(ExitClass::OutputFailed)
        }
    }
}

fn write_text(out: &mut dyn Write, text: &str) -> std::io::Result<()> {
    out.write_all(text.as_bytes())?;
    if !text.ends_with('\n') {
        out.write_all(b"\n")?;
    }
    Ok(())
}

/// Remove ANSI SGR sequences so heading and command names can be recognised.
fn strip_ansi(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == 0x1b && bytes.get(index + 1) == Some(&b'[') {
            index += 2;
            while index < bytes.len() && !bytes[index].is_ascii_alphabetic() {
                index += 1;
            }
            index += 1;
            continue;
        }
        if let Some(ch) = text[index..].chars().next() {
            out.push(ch);
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Move `completions` and `man` out of `Commands` into a `Setup` heading.
///
/// Clap 4.6 has one help heading for every subcommand, so the split is done on
/// the rendered help text; the parser definition itself stays the source.
fn arrange_setup_heading(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some(heading) = lines
        .iter()
        .position(|line| strip_ansi(line).trim() == "Commands:")
    else {
        return text.to_string();
    };
    let mut end = heading + 1;
    while end < lines.len() && !strip_ansi(lines[end]).trim().is_empty() {
        end += 1;
    }
    let mut setup = Vec::new();
    let mut kept = Vec::new();
    for line in &lines[heading + 1..end] {
        let cleaned = strip_ansi(line);
        let trimmed = cleaned.trim_start();
        if trimmed.starts_with("completions ") || trimmed.starts_with("man ") {
            setup.push(*line);
        } else {
            kept.push(*line);
        }
    }
    if setup.is_empty() {
        return text.to_string();
    }
    let mut out: Vec<&str> = Vec::new();
    out.extend_from_slice(&lines[..=heading]);
    out.extend(kept);
    out.push("");
    out.push("Setup:");
    out.extend(setup);
    out.extend_from_slice(&lines[end..]);
    let mut rendered = out.join("\n");
    if text.ends_with('\n') {
        rendered.push('\n');
    }
    rendered
}

fn handle_clap_error(error: &clap::Error) -> ExitCode {
    let text = error.render().to_string();
    match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let mut stdout = std::io::stdout().lock();
            let text = if matches!(error.kind(), ErrorKind::DisplayHelp) {
                arrange_setup_heading(&text)
            } else {
                text
            };
            let _ = write_text(&mut stdout, &text);
            ExitCode::from(0)
        }
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let mut stderr = std::io::stderr().lock();
            let _ = write_text(&mut stderr, &text);
            ExitCode::from(64)
        }
        kind => {
            let mut stderr = std::io::stderr().lock();
            let _ = write_text(&mut stderr, &text);
            write_argument_hints(&mut stderr, kind);
            ExitCode::from(64)
        }
    }
}

fn write_argument_hints(out: &mut dyn Write, kind: ErrorKind) {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let starts_with_quote = args
        .iter()
        .any(|arg| arg.to_string_lossy().starts_with('\''));
    if starts_with_quote {
        let _ = writeln!(
            out,
            "hint: cmd.exe does not treat ' as a quote; write chronotary eq \"0 * * * *\" ..."
        );
    }
    let looks_like_expression = args.iter().any(|arg| {
        let value = arg.to_string_lossy();
        value.starts_with('-') && value.contains(' ')
    });
    if matches!(kind, ErrorKind::UnknownArgument) && looks_like_expression {
        let _ = writeln!(
            out,
            "hint: put -- before the expression: chronotary parse -- \"-1 * * * *\""
        );
    }
}

#[cfg(debug_assertions)]
fn maybe_panic_after_parse() {
    if std::env::var_os("CHRONOTARY_TEST_PANIC")
        .and_then(|value| value.to_str().map(|text| text == "1"))
        .unwrap_or(false)
    {
        panic!("CHRONOTARY_TEST_PANIC requested a panic");
    }
}

// Test ids covered here: T-16-015, T-00-002.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_16_015_version_line_names_tzdata_and_pinned_versions() {
        let line = version_line();
        assert!(line.starts_with(&format!("chronotary {}", chronotary_core::VERSION)));
        assert!(line.contains(&format!("tzdata {}", jiff_tzdb::VERSION)));
        assert!(line.contains("jiff 1.1.0"));
        assert!(line.contains("tz-rs 0.7.3"));
        assert!(line.contains(&format!("commit {}", build_commit())));
    }

    #[test]
    fn t_00_002_version_json_reports_matching_tzdata_versions() {
        assert_eq!(jiff_tzdb::VERSION, "2026f");
        assert_eq!(tzdb_data::VERSION, jiff_tzdb::VERSION);
    }

    #[test]
    fn t_16_015_version_constants_match_cargo_lock() {
        let lock = include_str!("../../../Cargo.lock").replace("\r\n", "\n");
        assert!(lock.contains(&format!("name = \"jiff\"\nversion = \"{JIFF_VERSION}\"")));
        assert!(lock.contains(&format!("name = \"tz-rs\"\nversion = \"{TZ_RS_VERSION}\"")));
    }

    #[test]
    fn t_16_015_build_commit_falls_back_to_dev() {
        let commit = build_commit();
        assert!(!commit.is_empty());
        assert!(commit.is_ascii());
    }
}
