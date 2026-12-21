//! The `man` command: print a roff man page from the parser definition.

use std::io::Write;

use chronotary_core::ExitClass;
use clap::Command;

use crate::exit::Outcome;

/// The fixed date of the man pages for this version; bumped with the package version.
pub(crate) const MAN_DATE: &str = "2026-12-21";

/// The names of the subcommands that have a man page, in parser order.
pub(crate) fn valid_subcommands(command: &Command) -> Vec<String> {
    command
        .get_subcommands()
        .filter(|sub| sub.get_name() != "help" && !sub.is_hide_set())
        .map(|sub| sub.get_name().to_owned())
        .collect()
}

/// Find a subcommand by name, never returning clap's implicit `help` entry.
fn find_sub<'a>(command: &'a Command, name: &str) -> Option<&'a Command> {
    command
        .get_subcommands()
        .find(|sub| sub.get_name() == name && sub.get_name() != "help" && !sub.is_hide_set())
}

/// Write the page for `sub` (or the top-level page) to `out`.
///
/// An unknown subcommand is a usage error (status 64) with the valid names on
/// `err`; a closed pipe on the first write is success.
pub(crate) fn run(
    sub: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Outcome, std::io::Error> {
    // WHY: the page must not carry the build commit or its version line would
    // change on every commit; the fixed date keeps `mandoc` quiet.
    let command = crate::args::command()
        .version(env!("CARGO_PKG_VERSION"))
        .long_version(None::<&str>);
    let page = match sub {
        None => command,
        Some(name) => {
            let Some(found) = find_sub(&command, name) else {
                let names = valid_subcommands(&command).join(", ");
                writeln!(err, "error: unknown subcommand `{name}`")?;
                writeln!(err, "valid subcommands: {names}")?;
                return Ok(Outcome::of(ExitClass::Usage));
            };
            // WHY: clap 4.6 takes a &'static str for the name; the process
            // prints one page and exits, so leaking this label is bounded.
            let title: &'static str = Box::leak(format!("chronotary-{name}").into_boxed_str());
            found.clone().name(title)
        }
    };
    let mut buffer = Vec::new();
    clap_mangen::Man::new(page)
        .date(MAN_DATE)
        .render(&mut buffer)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    match out.write_all(&buffer) {
        Ok(()) => Ok(Outcome::ok()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(Outcome::ok()),
        Err(error) => Err(error),
    }
}

// Test ids covered here: OD-11.E15, OD-11.T11.
#[cfg(test)]
mod tests {
    use super::*;

    struct ClosedPipe;

    impl Write for ClosedPipe {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "closed pipe",
            ))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A closed pipe on the first write is success, not a panic or E303.
    /// EC-REL-038
    #[test]
    fn t_16_201_man_returns_ok_when_the_first_write_is_a_broken_pipe() {
        let mut out = ClosedPipe;
        let mut err = Vec::new();
        let outcome = run(None, &mut out, &mut err).expect("a closed pipe is success");
        assert_eq!(outcome, Outcome::ok());
        assert!(err.is_empty());
    }

    /// A subcommand page is titled `chronotary-<sub>`, not `<sub>`.
    /// EC-REL-037
    #[test]
    fn t_16_202_man_subcommand_page_is_renamed_before_rendering() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let outcome = run(Some("eq"), &mut out, &mut err).expect("a Vec write cannot fail");
        assert_eq!(outcome, Outcome::ok());
        let text = String::from_utf8(out).expect("the page is UTF-8");
        assert!(text.contains(".TH chronotary-eq 1 2026-12-21"), "{text}");
        assert!(!text.contains(".TH eq "), "{text}");
        assert!(text.contains("chronotary\\-eq \\- "), "{text}");
    }
}
