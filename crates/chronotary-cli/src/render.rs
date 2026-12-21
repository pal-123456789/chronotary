//! Text and JSON rendering shared by the CLI commands.

use anstyle::{AnsiColor, Color, Style};
use chronotary_core::json::ErrorDocument;
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, ExitClass, Severity, Side, char_col};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::args::ColorChoice;

/// How a write to stdout ended.
#[derive(Debug)]
pub(crate) enum OutputFailure {
    /// The reader went away; the command's own exit code still stands.
    BrokenPipe,
    /// Any other output error is E303 / exit 74.
    Other(std::io::Error),
}

/// A stdout writer that remembers the first failure instead of returning it.
pub(crate) struct Out<W: Write> {
    inner: W,
    failure: Option<OutputFailure>,
}

impl<W: Write> Out<W> {
    /// Wrap a writer and start with no recorded failure.
    pub(crate) fn new(inner: W) -> Self {
        Self {
            inner,
            failure: None,
        }
    }

    /// Flush and report the first failure, if any.
    pub(crate) fn finish(mut self) -> Option<OutputFailure> {
        if self.failure.is_none()
            && let Err(error) = self.inner.flush()
        {
            self.failure = Some(classify_error(error));
        }
        self.failure
    }

    fn record(&mut self, error: std::io::Error) {
        if self.failure.is_none() {
            self.failure = Some(classify_error(error));
        }
    }
}

fn classify_error(error: std::io::Error) -> OutputFailure {
    if error.kind() == std::io::ErrorKind::BrokenPipe {
        OutputFailure::BrokenPipe
    } else {
        OutputFailure::Other(error)
    }
}

impl<W: Write> Write for Out<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.failure.is_some() {
            return Ok(buf.len());
        }
        match self.inner.write(buf) {
            Ok(written) => Ok(written),
            Err(error) => {
                let len = buf.len();
                self.record(error);
                Ok(len)
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.failure.is_none()
            && let Err(error) = self.inner.flush()
        {
            self.record(error);
        }
        Ok(())
    }
}

/// Whether colour is emitted for this stream.
pub(crate) fn use_color(choice: ColorChoice, is_terminal: bool, no_color: bool) -> bool {
    if no_color {
        return false;
    }
    match choice {
        ColorChoice::Auto => is_terminal,
        ColorChoice::Always => true,
        ColorChoice::Never => false,
    }
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

fn severity_style(severity: Severity) -> Style {
    let color = match severity {
        Severity::Error => AnsiColor::Red,
        Severity::Warning => AnsiColor::Yellow,
        Severity::Note => AnsiColor::Cyan,
    };
    Style::new().bold().fg_color(Some(Color::Ansi(color)))
}

fn write_colored(
    out: &mut dyn Write,
    color: bool,
    style: Style,
    text: &str,
) -> std::io::Result<()> {
    if color {
        write!(out, "{}{}{}", style.render(), text, style.render_reset())
    } else {
        out.write_all(text.as_bytes())
    }
}

/// Render one diagnostic in the caret layout on `out`.
pub(crate) fn render_diagnostic(
    diagnostic: &Diagnostic,
    color: bool,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let style = severity_style(diagnostic.severity);
    let label = severity_label(diagnostic.severity);
    let side = match diagnostic.side {
        Some(Side::Left) => "left: ",
        Some(Side::Right) => "right: ",
        None => "",
    };
    let header = format!(
        "{label}[{}]: {side}{}",
        diagnostic.code.as_str(),
        diagnostic.message
    );
    write_colored(out, color, style, &header)?;
    out.write_all(b"\n")?;

    if let Some(echo) = &diagnostic.echo {
        out.write_all(b"  |\n")?;
        if echo.is_empty() {
            out.write_all(b"1 |\n")?;
        } else {
            writeln!(out, "1 | {echo}")?;
        }
        if let Some(span) = diagnostic.span {
            out.write_all(b"  | ")?;
            let start = char_col(echo, span.start);
            let end = char_col(echo, span.end);
            let indent = usize::try_from(start.saturating_sub(1)).unwrap_or(0);
            let carets = usize::try_from(end.saturating_sub(start).max(1)).unwrap_or(1);
            let marks = format!("{}{}", " ".repeat(indent), "^".repeat(carets));
            write_colored(out, color, style, &marks)?;
            out.write_all(b"\n")?;
        }
    }

    if let Some(hint) = &diagnostic.hint {
        writeln!(out, "  = hint: {hint}")?;
    }
    Ok(())
}

/// Render every diagnostic in order.
pub(crate) fn render_diagnostics(
    diagnostics: &Diagnostics,
    color: bool,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    for diagnostic in &diagnostics.0 {
        render_diagnostic(diagnostic, color, out)?;
    }
    Ok(())
}

/// Write the JSON error object, on stdout, as one JSON document.
pub(crate) fn write_json_error(
    diagnostics: &Diagnostics,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let Some(document) = ErrorDocument::from_diagnostics(diagnostics) else {
        return Ok(());
    };
    let text = serde_json::to_string(&document).map_err(std::io::Error::other)?;
    out.write_all(text.as_bytes())?;
    out.write_all(b"\n")
}

/// Report a stdout failure as E303 on stderr.
pub(crate) fn write_io_failure(error: &std::io::Error, color: bool, out: &mut dyn Write) {
    let mut diagnostic = Diagnostic::new(ErrorCode::OutputFailed);
    diagnostic.message = format!("could not write output: {error}");
    let _ = render_diagnostic(&diagnostic, color, out);
}

/// Report an output failure as E303 on stderr.
pub(crate) fn write_output_failure(error: &WriteError, color: bool, out: &mut dyn Write) {
    let mut diagnostic = Diagnostic::new(ErrorCode::OutputFailed);
    diagnostic.message = format!("could not write output: {error}");
    let _ = render_diagnostic(&diagnostic, color, out);
}

/// Add the output-failure class to an outcome; kept here so main maps one way.
pub(crate) fn output_failed(outcome: &mut crate::exit::Outcome) {
    outcome.push(ExitClass::OutputFailed);
}

/// Why an atomic write did not replace the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WriteError {
    /// The target is a symbolic link; links are never followed or replaced.
    Symlink,
    /// The target is marked read-only; every OS refuses the same way.
    ReadOnly,
    /// The target changed after it was analysed.
    FileChanged,
    /// Any other I/O failure.
    Io(String),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Symlink => formatter.write_str("symlink not followed"),
            Self::ReadOnly => formatter.write_str("read-only"),
            Self::FileChanged => formatter.write_str("file changed while chronotary was fixing it"),
            Self::Io(message) => formatter.write_str(message),
        }
    }
}

/// Write `bytes` to `FILE.chronotary-tmp`, flush it, keep the target's
/// permissions and rename it over `path`.
///
/// `expect_old`, when supplied, is compared with the current bytes after the
/// symlink and read-only checks and before the temporary file is created: a
/// different file is E304 and is left untouched. This is a detection, not a
/// lock; the tiny window between the comparison and the rename is a known
/// limit. On any error the temporary file is removed and the existing `path`
/// keeps its old bytes.
pub(crate) fn write_atomic(
    path: &Path,
    bytes: &[u8],
    expect_old: Option<&[u8]>,
) -> Result<(), WriteError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(WriteError::Io(error.to_string())),
    };
    if let Some(metadata) = &metadata {
        if metadata.file_type().is_symlink() {
            return Err(WriteError::Symlink);
        }
        if metadata.permissions().readonly() {
            return Err(WriteError::ReadOnly);
        }
    }
    if let Some(old) = expect_old {
        if metadata.is_none() {
            return Err(WriteError::FileChanged);
        }
        let current = std::fs::read(path).map_err(|error| WriteError::Io(error.to_string()))?;
        if current != old {
            return Err(WriteError::FileChanged);
        }
    }
    let permissions = metadata.as_ref().map(std::fs::Metadata::permissions);
    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".chronotary-tmp");
    let tmp = PathBuf::from(tmp_name);
    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        if let Some(permissions) = permissions {
            std::fs::set_permissions(&tmp, permissions)?;
        }
        std::fs::rename(&tmp, path)?;
        #[cfg(unix)]
        // WHY: make the rename durable on Unix; a directory fsync failure does not undo
        // a successful rename, so it is deliberately best effort.
        if let Some(parent) = path.parent() {
            if let Ok(handle) = File::open(parent) {
                let _ = handle.sync_all();
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|error| WriteError::Io(error.to_string()))
}

// Test ids covered here: T-01-074.
#[cfg(test)]
mod tests {
    use super::*;
    use chronotary_core::span::Span;
    use clap::ValueEnum;
    use std::io;

    fn out_of_range() -> Diagnostic {
        Diagnostic::new(ErrorCode::OutOfRange)
            .arg("field", "minute")
            .arg("value", "60")
            .arg("lo", "0")
            .arg("hi", "59")
            .span(Span { start: 0, end: 2 })
            .hint("minute allows 0-59")
            .echo("60 * * * *")
    }

    #[test]
    fn t_01_074_renderer_prefixes_side_and_echoes_the_right_hand_expression() {
        let diagnostic = out_of_range().side(Side::Right);
        let mut buffer = Vec::new();
        render_diagnostic(&diagnostic, false, &mut buffer).expect("a Vec write cannot fail");
        let text = String::from_utf8(buffer).expect("the renderer writes UTF-8");
        assert!(text.starts_with("error[E010]: right: "));
        assert!(text.contains("1 | 60 * * * *\n"));
        assert!(text.contains("  | ^^\n"));
        assert!(text.contains("  = hint: minute allows 0-59\n"));
    }

    #[test]
    fn t_01_074_renderer_never_prints_raw_control_characters() {
        let diagnostic = Diagnostic::new(ErrorCode::ControlChar)
            .arg("char", "\u{1b}")
            .arg("byte", "0")
            .span(Span { start: 0, end: 1 })
            .echo("\u{1b}[31m0 * * * *");
        let mut buffer = Vec::new();
        render_diagnostic(&diagnostic, false, &mut buffer).expect("a Vec write cannot fail");
        assert!(
            buffer
                .iter()
                .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte)),
            "rendered bytes must be printable ASCII: {buffer:?}"
        );
        let text = String::from_utf8(buffer).expect("the renderer writes UTF-8");
        assert!(text.contains("\\u{1b}[31m0 * * * *"));
    }

    #[test]
    fn t_01_074_renderer_colours_only_when_asked() {
        let diagnostic = out_of_range();
        let mut plain = Vec::new();
        render_diagnostic(&diagnostic, false, &mut plain).expect("a Vec write cannot fail");
        assert!(!plain.contains(&0x1b));
        let mut coloured = Vec::new();
        render_diagnostic(&diagnostic, true, &mut coloured).expect("a Vec write cannot fail");
        assert!(coloured.contains(&0x1b));
    }

    #[test]
    fn t_01_074_colour_choice_honours_no_color_and_non_tty() {
        assert!(use_color(ColorChoice::Auto, true, false));
        assert!(!use_color(ColorChoice::Auto, false, false));
        assert!(use_color(ColorChoice::Always, false, false));
        assert!(!use_color(ColorChoice::Always, true, true));
        assert!(!use_color(ColorChoice::Never, true, false));
        assert!(!use_color(ColorChoice::Auto, true, true));
        assert_eq!(ColorChoice::value_variants().len(), 3);
    }

    #[test]
    fn t_16_109_json_error_is_one_document_with_span_and_echo() {
        let diagnostics = Diagnostics::one(out_of_range());
        let mut buffer = Vec::new();
        write_json_error(&diagnostics, &mut buffer).expect("a Vec write cannot fail");
        let value: serde_json::Value =
            serde_json::from_slice(&buffer).expect("the error document must be JSON");
        let error = value.get("error").expect("the document has an error key");
        assert_eq!(error["code"], "E010");
        assert_eq!(error["name"], "OUT_OF_RANGE");
        assert_eq!(error["severity"], "error");
        assert_eq!(error["span"]["start"], 0);
        assert_eq!(error["span"]["end"], 2);
        assert_eq!(error["span"]["col_char"], 1);
        assert_eq!(error["span"]["col_utf16"], 1);
        assert_eq!(error["echo"], "60 * * * *");
        assert_eq!(error["hint"], "minute allows 0-59");
        assert!(buffer.ends_with(b"\n"));
    }

    #[test]
    fn t_01_074_zone_error_without_echo_has_no_caret_block() {
        let diagnostic = Diagnostic::new(ErrorCode::BadZone).arg("zone", "Mars/Base");
        let mut buffer = Vec::new();
        render_diagnostic(&diagnostic, false, &mut buffer).expect("a Vec write cannot fail");
        let text = String::from_utf8(buffer).expect("the renderer writes UTF-8");
        assert!(text.starts_with("error[E100]: "));
        assert!(!text.contains("  |"));
    }

    struct FailingWriter {
        kind: io::ErrorKind,
    }

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(self.kind, "simulated failure"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn stdout_writer_classifies_broken_pipe_and_other_failures() {
        let mut broken = Out::new(FailingWriter {
            kind: io::ErrorKind::BrokenPipe,
        });
        broken.write_all(b"x").expect("Out swallows write errors");
        assert!(matches!(broken.finish(), Some(OutputFailure::BrokenPipe)));

        let mut other = Out::new(FailingWriter {
            kind: io::ErrorKind::PermissionDenied,
        });
        other.write_all(b"x").expect("Out swallows write errors");
        assert!(matches!(other.finish(), Some(OutputFailure::Other(_))));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "chronotary-writer-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("temp dir");
        root
    }

    fn temp_leftovers(dir: &Path) -> bool {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".chronotary-tmp")
            })
        })
    }

    /// T-16-124 family: a successful write replaces the file and leaves no temp.
    #[test]
    fn t_01_008_write_atomic_replaces_the_target_without_a_temp_leftover() {
        let dir = temp_dir("ok");
        let path = dir.join("file.txt");
        std::fs::write(&path, b"old").expect("seed");
        write_atomic(&path, b"new", Some(b"old")).expect("write succeeds");
        assert_eq!(std::fs::read(&path).expect("read"), b"new");
        assert!(!temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// OD-01.E13: a changed source is E304 and the other writer's bytes stay.
    #[test]
    fn t_01_008_write_atomic_detects_a_concurrent_edit() {
        let dir = temp_dir("changed");
        let path = dir.join("file.txt");
        std::fs::write(&path, b"other writer").expect("seed");
        assert_eq!(
            write_atomic(&path, b"new", Some(b"old")),
            Err(WriteError::FileChanged)
        );
        assert_eq!(std::fs::read(&path).expect("read"), b"other writer");
        assert!(!temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// OD-01.E12: a read-only target is refused before any temp file is made.
    #[test]
    #[allow(
        clippy::permissions_set_readonly_false,
        reason = "the test restores the seeded temp file before removing it"
    )]
    fn t_01_008_write_atomic_refuses_a_read_only_target() {
        let dir = temp_dir("readonly");
        let path = dir.join("file.txt");
        std::fs::write(&path, b"old").expect("seed");
        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).expect("read-only");
        let result = write_atomic(&path, b"new", Some(b"old"));
        let mut restore = std::fs::metadata(&path).expect("metadata").permissions();
        restore.set_readonly(false);
        let _ = std::fs::set_permissions(&path, restore);
        assert_eq!(result, Err(WriteError::ReadOnly));
        assert_eq!(std::fs::read(&path).expect("read"), b"old");
        assert!(!temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// OD-01.E14: a symbolic link target is skipped, never followed.
    #[cfg(unix)]
    #[test]
    fn t_01_008_write_atomic_skips_a_symlink_target() {
        let dir = temp_dir("symlink");
        let target = dir.join("target.txt");
        let link = dir.join("link.txt");
        std::fs::write(&target, b"old").expect("seed");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        assert_eq!(
            write_atomic(&link, b"new", Some(b"old")),
            Err(WriteError::Symlink)
        );
        assert_eq!(std::fs::read(&target).expect("read"), b"old");
        assert!(!temp_leftovers(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
