//! Mapping from command outcomes to process exit codes.
//!
//! The ordering is the one contract every script can rely on: when several
//! conditions apply in one invocation, the highest-precedence class wins.

use chronotary_core::{Diagnostics, ExitClass};

/// The exit classes produced by one command invocation, in the order they arose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    classes: Vec<ExitClass>,
}

impl Outcome {
    /// A successful outcome with no findings.
    pub(crate) fn ok() -> Self {
        Self::default()
    }

    /// An outcome with one exit class.
    pub(crate) fn of(class: ExitClass) -> Self {
        Self {
            classes: vec![class],
        }
    }

    /// Add one exit class to this outcome.
    pub(crate) fn push(&mut self, class: ExitClass) {
        self.classes.push(class);
    }

    /// Collect the exit classes of every diagnostic in order.
    pub(crate) fn from_diagnostics(diagnostics: &Diagnostics) -> Self {
        let mut outcome = Self::default();
        for diagnostic in &diagnostics.0 {
            outcome.push(diagnostic.code.exit_class());
        }
        outcome
    }
}

/// Precedence of an exit class; higher wins.
fn rank(class: ExitClass) -> u8 {
    match class {
        ExitClass::Usage => 100,
        ExitClass::InternalMismatch => 90,
        ExitClass::OutputFailed => 80,
        ExitClass::InputLimit => 70,
        ExitClass::NoInput => 60,
        ExitClass::Parse | ExitClass::BadZone | ExitClass::BadInstant => 50,
        ExitClass::Undecided => 40,
        ExitClass::Refused => 30,
        ExitClass::NeverFires => 20,
        ExitClass::Finding => 10,
        ExitClass::Ok => 0,
    }
}

/// The process exit code for an outcome.
///
/// Precedence: 7 > 74 > 6 > 66 > 2/4/5 > 9 > 1 > 0. Among 2/4/5 the first
/// diagnostic in the list decides, as the diagnostics contract requires.
pub(crate) fn exit_code(outcome: &Outcome) -> u8 {
    let mut best: Option<(u8, u8)> = None;
    for &class in &outcome.classes {
        let class_rank = rank(class);
        let code = class as u8;
        match best {
            Some((best_rank, _)) if best_rank >= class_rank => {}
            _ => best = Some((class_rank, code)),
        }
    }
    best.map_or(0, |(_, code)| code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(classes: &[ExitClass]) -> Outcome {
        let mut outcome = Outcome::default();
        for &class in classes {
            outcome.push(class);
        }
        outcome
    }

    #[test]
    fn exit_code_maps_runtime_dependent_to_undecided_nine() {
        assert_eq!(exit_code(&Outcome::of(ExitClass::Undecided)), 9);
    }

    #[test]
    fn exit_code_follows_the_contract_precedence() {
        assert_eq!(
            exit_code(&outcome(&[ExitClass::Finding, ExitClass::Undecided])),
            9
        );
        assert_eq!(
            exit_code(&outcome(&[ExitClass::Finding, ExitClass::Parse])),
            2
        );
        assert_eq!(
            exit_code(&outcome(&[ExitClass::Parse, ExitClass::NoInput])),
            66
        );
        assert_eq!(
            exit_code(&outcome(&[ExitClass::NoInput, ExitClass::InputLimit])),
            6
        );
        assert_eq!(
            exit_code(&outcome(&[ExitClass::InputLimit, ExitClass::OutputFailed])),
            74
        );
        assert_eq!(
            exit_code(&outcome(&[
                ExitClass::OutputFailed,
                ExitClass::InternalMismatch
            ])),
            7
        );
        assert_eq!(exit_code(&outcome(&[ExitClass::Finding, ExitClass::Ok])), 1);
        assert_eq!(exit_code(&Outcome::ok()), 0);
    }

    #[test]
    fn exit_code_keeps_the_first_argument_class_among_two_four_five() {
        assert_eq!(
            exit_code(&outcome(&[
                ExitClass::BadInstant,
                ExitClass::BadZone,
                ExitClass::Parse
            ])),
            5
        );
    }

    #[test]
    fn exit_code_carries_the_remaining_single_purpose_classes() {
        assert_eq!(exit_code(&Outcome::of(ExitClass::NeverFires)), 3);
        assert_eq!(exit_code(&Outcome::of(ExitClass::Refused)), 8);
        assert_eq!(exit_code(&Outcome::of(ExitClass::Usage)), 64);
        assert_eq!(exit_code(&Outcome::of(ExitClass::NoInput)), 66);
        assert_eq!(exit_code(&Outcome::of(ExitClass::OutputFailed)), 74);
    }

    #[test]
    fn exit_code_uses_the_first_diagnostic_class() {
        let diagnostics = Diagnostics(vec![
            chronotary_core::Diagnostic::new(chronotary_core::ErrorCode::WindowReversed),
            chronotary_core::Diagnostic::new(chronotary_core::ErrorCode::BadZone),
        ]);
        assert_eq!(exit_code(&Outcome::from_diagnostics(&diagnostics)), 5);
    }
}
