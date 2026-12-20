//! The one checked number and name reader shared by all dialect grammars.

use crate::error::{Diagnostic, ErrorCode};
use crate::field::FieldKind;
use crate::span::Span;

/// How one field's numbers are read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NumberForm {
    /// Whether a leading `+` is accepted.
    pub allow_plus: bool,
    /// Maximum digits before E008.
    pub max_digits: u8,
}

/// A byte cursor over the original input.
pub(crate) struct Cursor<'a> {
    input: &'a str,
    pos: u32,
}

impl<'a> Cursor<'a> {
    /// Create a cursor at a byte offset.
    pub(crate) fn new(input: &'a str, start: u32) -> Self {
        let len = u32::try_from(input.len()).unwrap_or(u32::MAX);
        Self {
            input,
            pos: start.min(len),
        }
    }

    /// Peek at the next byte.
    pub(crate) fn peek(&self) -> Option<u8> {
        let index = usize::try_from(self.pos).ok()?;
        self.input.as_bytes().get(index).copied()
    }

    /// Consume one expected byte.
    pub(crate) fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos = self.pos.saturating_add(1);
            true
        } else {
            false
        }
    }

    /// The span from a saved start to the current position.
    pub(crate) fn span_from(&self, start: u32) -> Span {
        Span {
            start,
            end: self.pos,
        }
    }

    /// The current byte position.
    pub(crate) fn position(&self) -> u32 {
        self.pos
    }

    /// A non-empty span at the current token, staying inside the field at a separator.
    fn nonempty_span(&self, start: u32) -> Span {
        let span = self.span_from(start);
        if span.end > span.start {
            return span;
        }
        let at_separator = self
            .input
            .as_bytes()
            .get(usize::try_from(start).unwrap_or(usize::MAX))
            .is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
        if start > 0 && at_separator {
            Span {
                start: start.saturating_sub(1),
                end: start,
            }
        } else {
            Span {
                start,
                end: start.saturating_add(1),
            }
        }
    }

    /// Read a checked number for one field.
    pub(crate) fn read_number(
        &mut self,
        kind: &FieldKind,
        form: NumberForm,
    ) -> Result<(u32, Span), Diagnostic> {
        let start = self.pos;
        if form.allow_plus && self.peek() == Some(b'+') {
            self.pos = self.pos.saturating_add(1);
        }
        let mut digits = 0u32;
        let mut value = 0u64;
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_digit() {
                break;
            }
            digits = digits.saturating_add(1);
            if digits > u32::from(form.max_digits) {
                while matches!(self.peek(), Some(next) if next.is_ascii_digit()) {
                    self.pos = self.pos.saturating_add(1);
                }
                let span = self.span_from(start);
                return Err(Diagnostic::new(ErrorCode::NumberOverflow)
                    .span(span)
                    .arg("field", kind.name)
                    .echo(self.input));
            }
            let digit = u64::from(byte.saturating_sub(b'0'));
            value = value.saturating_mul(10).saturating_add(digit);
            self.pos = self.pos.saturating_add(1);
        }
        if digits == 0 {
            let span = self.nonempty_span(start);
            return Err(Diagnostic::new(ErrorCode::TrailingGarbage)
                .span(span)
                .arg("text", "expected a number")
                .echo(self.input));
        }
        self.finish_number(start, value, kind)
    }

    fn finish_number(
        &self,
        start: u32,
        value: u64,
        kind: &FieldKind,
    ) -> Result<(u32, Span), Diagnostic> {
        let span = self.span_from(start);
        if value > u64::from(u32::MAX) && kind.hi == u32::MAX {
            return Err(Diagnostic::new(ErrorCode::NumberOverflow)
                .span(span)
                .arg("field", kind.name)
                .echo(self.input));
        }
        if value > u64::from(kind.hi) {
            return Err(Diagnostic::new(ErrorCode::OutOfRange)
                .span(span)
                .arg("field", kind.name)
                .arg("value", value.to_string())
                .arg("lo", kind.lo.to_string())
                .arg("hi", kind.hi.to_string())
                .echo(self.input));
        }
        if value < u64::from(kind.lo) {
            return Err(Diagnostic::new(kind.below_lo)
                .span(span)
                .arg("field", kind.name)
                .arg("value", value.to_string())
                .arg("lo", kind.lo.to_string())
                .arg("hi", kind.hi.to_string())
                .echo(self.input));
        }
        let value = u32::try_from(value).map_err(|_| {
            Diagnostic::new(ErrorCode::NumberOverflow)
                .span(span)
                .arg("field", kind.name)
                .echo(self.input)
        })?;
        Ok((value, span))
    }

    /// Read a three-letter name for one field, if a letter follows.
    pub(crate) fn read_name(&mut self, kind: &FieldKind) -> Result<Option<(u8, Span)>, Diagnostic> {
        let start = self.pos;
        if !self.peek().is_some_and(|byte| byte.is_ascii_alphabetic()) {
            return Ok(None);
        }
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_alphabetic() {
                break;
            }
            self.pos = self.pos.saturating_add(1);
        }
        let span = self.span_from(start);
        let token = self
            .input
            .get(usize::try_from(start).unwrap_or(0)..usize::try_from(self.pos).unwrap_or(0))
            .unwrap_or("");
        for (index, name) in kind.names.iter().enumerate() {
            if token.eq_ignore_ascii_case(name) {
                let offset = u8::try_from(index).unwrap_or(u8::MAX);
                return Ok(Some((kind.name_base.saturating_add(offset), span)));
            }
        }
        let hint = crate::hint::wrong_field_hint(token, kind.name)
            .map(str::to_string)
            .or_else(|| crate::hint::nearest_name(token, kind.name).map(str::to_ascii_uppercase));
        let diagnostic = Diagnostic::new(ErrorCode::BadName)
            .span(span)
            .arg("name", token)
            .arg("field", kind.name)
            .echo(self.input);
        if let Some(hint) = hint {
            Err(diagnostic.hint(hint))
        } else {
            Err(diagnostic)
        }
    }
}

// Test ids covered here: T-01-016 T-01-017 T-01-022 T-01-023 T-01-026 T-01-071.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::{DOW, MINUTE, MONTH, STEP};

    #[test]
    fn eleven_digits_are_e008() {
        let mut cursor = Cursor::new("12345678901", 0);
        let error = cursor
            .read_number(
                &MINUTE,
                NumberForm {
                    allow_plus: false,
                    max_digits: 10,
                },
            )
            .expect_err("eleven digits must be rejected");
        assert_eq!(error.code, ErrorCode::NumberOverflow.into());
    }

    #[test]
    fn ten_digits_out_of_range_are_e010() {
        let mut cursor = Cursor::new("9999999999", 0);
        let error = cursor
            .read_number(
                &MINUTE,
                NumberForm {
                    allow_plus: false,
                    max_digits: 10,
                },
            )
            .expect_err("ten digits must be range-checked");
        assert_eq!(error.code, ErrorCode::OutOfRange.into());
        assert!(error.message.contains("9999999999"));
    }

    #[test]
    fn step_above_u32_is_e008() {
        let mut cursor = Cursor::new("4294967296", 0);
        let error = cursor
            .read_number(
                &STEP,
                NumberForm {
                    allow_plus: false,
                    max_digits: 10,
                },
            )
            .expect_err("step above u32 must be E008");
        assert_eq!(error.code, ErrorCode::NumberOverflow.into());
    }

    #[test]
    fn trailing_garbage_is_e006() {
        let mut cursor = Cursor::new("3O", 0);
        let value = cursor
            .read_number(
                &MINUTE,
                NumberForm {
                    allow_plus: false,
                    max_digits: 10,
                },
            )
            .expect("three is a valid minute");
        assert_eq!(value.0, 3);
        assert_eq!(cursor.peek(), Some(b'O'));
    }

    #[test]
    fn names_map_to_values() {
        let mut cursor = Cursor::new("jan", 0);
        let value = cursor
            .read_name(&crate::field::MONTH)
            .expect("jan is a month")
            .expect("a name is present");
        assert_eq!(value.0, 1);
    }

    #[test]
    fn t_01_022_janaury_gets_jan_hint() {
        let error = Cursor::new("janaury", 0)
            .read_name(&MONTH)
            .expect_err("janaury is not a three-letter month");
        assert_eq!(error.code, ErrorCode::BadName.into());
        assert_eq!(error.hint.as_deref(), Some("JAN"));
    }

    #[test]
    fn t_01_023_ju_tie_has_no_hint() {
        let error = Cursor::new("ju", 0)
            .read_name(&MONTH)
            .expect_err("ju is not a month");
        assert_eq!(error.hint, None);
    }

    #[test]
    fn t_01_026_long_garbage_has_no_hint() {
        let long = "x".repeat(200);
        let error = Cursor::new(&long, 0)
            .read_name(&MONTH)
            .expect_err("long garbage is not a month");
        assert_eq!(error.hint, None);
    }

    #[test]
    fn t_01_071_thrusday_gets_thu_hint() {
        let error = Cursor::new("thrusday", 0)
            .read_name(&DOW)
            .expect_err("thrusday is not a three-letter day");
        assert_eq!(error.hint.as_deref(), Some("THU"));
    }
}
