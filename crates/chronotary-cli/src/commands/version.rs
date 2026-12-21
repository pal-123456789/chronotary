//! The `version` command.

use std::io::Write;

use chronotary_core::json::VersionOut;
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode};

use crate::args::Format;
use crate::exit::Outcome;
use crate::render;
use crate::{JIFF_VERSION, TZ_RS_VERSION, build_commit, version_line};

fn version_json() -> Result<String, serde_json::Error> {
    let document = VersionOut::new(
        env!("CARGO_PKG_VERSION"),
        JIFF_VERSION,
        TZ_RS_VERSION,
        tzdb_data::VERSION,
        build_commit(),
    );
    serde_json::to_string(&document)
}

/// Run the `version` command and return its outcome.
pub(crate) fn run(format: Format, out: &mut dyn Write) -> Outcome {
    match format {
        Format::Text => {
            let _ = writeln!(out, "{}", version_line());
            Outcome::ok()
        }
        Format::Json | Format::Sarif | Format::Github => {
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
