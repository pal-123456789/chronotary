//! The `pin` command: one judge fixture row, printed only when core and the oracle agree.

use std::io::Write;

use chronotary_core::Diagnostics;
use chronotary_engine::ask::{PinOut, PinQuestion};
use serde::Serialize;

use crate::args::{CommonOpts, Format, PinArgs};
use crate::commands::{report_diagnostics, side_request};
use crate::exit::Outcome;

/// Run the `pin` command and return its outcome.
pub(crate) fn run(
    args: &PinArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let at = match crate::instant::parse_offset_instant(&args.at) {
        Ok(at) => at,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let request = PinQuestion {
        id: args.id.clone(),
        side: side_request(
            &args.expr,
            args.dialect,
            args.runtime,
            args.tz.as_deref(),
            None,
        ),
        at,
    };
    let outcome = match ask_pin(&request) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif | Format::Github => write_json(&outcome, out),
        Format::Text => {
            let _ = writeln!(out, "{}", outcome.row);
        }
    }
    Outcome::ok()
}

/// Ask the engine; the debug-only trigger flips the oracle for the E900 test.
fn ask_pin(request: &PinQuestion) -> Result<PinOut, Diagnostics> {
    #[cfg(debug_assertions)]
    if std::env::var_os("CHRONOTARY_TEST_PIN_SHIFT").is_some() {
        return chronotary_engine::ask::pin_with_lying_oracle(request);
    }
    chronotary_engine::ask::pin(request)
}

#[derive(Serialize)]
struct PinDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    command: String,
    row: &'a str,
    agree: bool,
}

fn write_json(outcome: &PinOut, out: &mut dyn Write) {
    let document = PinDocument {
        schema: "chronotary/pin/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        command: command_line(&outcome.expr),
        row: &outcome.row,
        agree: true,
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

/// Global flags that take a value, used to find the positional expression.
const VALUE_FLAGS: [&str; 11] = [
    "--at",
    "--id",
    "--dialect",
    "--runtime",
    "--tz",
    "--format",
    "--color",
    "--now",
    "--anchor",
    "--fold",
    "--policy",
];

fn escape_shell_double(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Rebuild the command line as given, with the expression double-quoted.
fn command_line(fallback_expr: &str) -> String {
    let raw: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let start = raw
        .iter()
        .position(|argument| argument == "pin")
        .map_or(0, |index| index + 1);
    let mut parts = vec!["pin".to_string()];
    let mut index = start;
    let mut saw_expression = false;
    let mut after_separator = false;
    while index < raw.len() {
        let token = &raw[index];
        let positional = !token.starts_with('-') || token == "-";
        if !saw_expression && (after_separator || positional) {
            parts.push(format!("\"{}\"", escape_shell_double(token)));
            saw_expression = true;
            after_separator = false;
            index += 1;
            continue;
        }
        if token == "--" && !after_separator {
            after_separator = true;
            parts.push(token.clone());
            index += 1;
            continue;
        }
        if token.starts_with("--") && !token.contains('=') && VALUE_FLAGS.contains(&token.as_str())
        {
            parts.push(token.clone());
            if let Some(value) = raw.get(index + 1) {
                parts.push(value.clone());
                index += 2;
                continue;
            }
        }
        parts.push(token.clone());
        index += 1;
    }
    if !saw_expression {
        parts.push(format!("\"{}\"", escape_shell_double(fallback_expr)));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_escapes_only_backslash_and_double_quote() {
        assert_eq!(escape_shell_double("0 9 * * 1-5"), "0 9 * * 1-5");
        assert_eq!(escape_shell_double("a\"b\\c"), "a\\\"b\\\\c");
    }
}
