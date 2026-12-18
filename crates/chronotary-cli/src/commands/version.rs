//! The `version` command.

use std::io::Write;

use chronotary_core::{Diagnostic, Diagnostics, ErrorCode};
use serde::Serialize;

use crate::args::Format;
use crate::exit::Outcome;
use crate::render;
use crate::{JIFF_VERSION, TZ_RS_VERSION, build_commit, version_line};

#[derive(Serialize)]
struct VersionDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    jiff: &'static str,
    tz_rs: &'static str,
    tzdb_data: &'static str,
    commit: &'static str,
}

fn version_json() -> Result<String, serde_json::Error> {
    let document = VersionDocument {
        schema: "chronotary/version/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        jiff: JIFF_VERSION,
        tz_rs: TZ_RS_VERSION,
        tzdb_data: tzdb_data::VERSION,
        commit: build_commit(),
    };
    serde_json::to_string(&document)
}

/// Run the `version` command and return its outcome.
pub(crate) fn run(format: Format, out: &mut dyn Write) -> Outcome {
    match format {
        Format::Text => {
            let _ = writeln!(out, "{}", version_line());
            Outcome::ok()
        }
        Format::Json => {
            if let Ok(text) = version_json() {
                let _ = writeln!(out, "{text}");
                Outcome::ok()
            } else {
                let diagnostics = Diagnostics::one(
                    Diagnostic::new(ErrorCode::InternalInvariant)
                        .arg("why", "the version document could not be encoded"),
                );
                let _ = render::write_json_error(&diagnostics, out);
                Outcome::from_diagnostics(&diagnostics)
            }
        }
    }
}
