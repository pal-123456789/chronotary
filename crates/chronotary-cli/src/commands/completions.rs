//! The `completions` command: print a shell completion script from the parser definition.

use std::io::Write;

use crate::args::ShellArg;
use crate::exit::Outcome;

/// Write a completion script for `shell` to `out`.
///
/// The script is rendered into memory first: `clap_complete` panics when its
/// writer fails, so the CLI applies its closed-pipe rule to the finished bytes.
pub(crate) fn run(shell: ShellArg, out: &mut dyn Write) -> Result<Outcome, std::io::Error> {
    let mut command = crate::args::command();
    let generator = match shell {
        ShellArg::Bash => clap_complete::Shell::Bash,
        ShellArg::Zsh => clap_complete::Shell::Zsh,
        ShellArg::Fish => clap_complete::Shell::Fish,
        ShellArg::Powershell => clap_complete::Shell::PowerShell,
    };
    // WHY: the script always names the binary; argv[0] may be chronotary.exe.
    let mut buffer = Vec::new();
    clap_complete::generate(generator, &mut command, "chronotary", &mut buffer);
    write_or_closed_pipe(out, &buffer)
}

/// Write finished bytes, treating a closed pipe as success.
fn write_or_closed_pipe(out: &mut dyn Write, bytes: &[u8]) -> Result<Outcome, std::io::Error> {
    match out.write_all(bytes) {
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
    /// EC-REL-025
    /// EC-REL-038
    #[test]
    fn t_16_200_completions_returns_ok_when_the_first_write_is_a_broken_pipe() {
        let mut out = ClosedPipe;
        let outcome = run(ShellArg::Bash, &mut out).expect("a closed pipe is success");
        assert_eq!(outcome, Outcome::ok());
    }
}
