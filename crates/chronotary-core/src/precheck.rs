//! The ASCII gate, input limits and list-item budget.

use crate::dialect::Dialect;
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::escape::{escape_for_display, unicode_name};
use crate::limits::Limits;
use crate::span::Span;

fn field_count(dialect: Dialect) -> (usize, &'static str) {
    match dialect {
        Dialect::Quartz | Dialect::Spring => {
            (6, "second minute hour day-of-month month day-of-week")
        }
        _ => (5, "minute hour day-of-month month day-of-week"),
    }
}

fn whole_span(input: &str) -> Span {
    Span {
        start: 0,
        end: u32::try_from(input.len()).unwrap_or(u32::MAX),
    }
}

fn truncate_echo(input: &str) -> String {
    let escaped = escape_for_display(input);
    let mut echo = escaped.chars().take(80).collect::<String>();
    echo.push_str("...");
    echo
}

fn too_long(input: &str, limits: &Limits) -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::InputTooLong)
            .span(whole_span(input))
            .arg("len", input.len().to_string())
            .arg("limit", limits.max_expr_bytes.to_string())
            .echo(truncate_echo(input)),
    )
}

fn empty(input: &str, dialect: Dialect) -> Diagnostics {
    let (n, fields) = field_count(dialect);
    Diagnostics::one(
        Diagnostic::new(ErrorCode::EmptyInput)
            .span(whole_span(input))
            .arg("n", n.to_string())
            .arg("fields", fields)
            .echo(input),
    )
}

fn control(input: &str, c: char, byte: u32, span: Span) -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::ControlChar)
            .span(span)
            .arg("char", c.to_string())
            .arg("byte", byte.to_string())
            .echo(input),
    )
}

fn non_ascii(input: &str, c: char, span: Span) -> Diagnostics {
    let label = format!("U+{:04X}", c as u32);
    let name = unicode_name(c).unwrap_or("non-ASCII character");
    Diagnostics::one(
        Diagnostic::new(ErrorCode::NonAscii)
            .span(span)
            .arg("char", label)
            .arg("name", name)
            .echo(input),
    )
}

fn check_gate(input: &str, allow_tab: bool, allow_unicode_ws: bool) -> Result<(), Diagnostics> {
    for (offset, c) in input.char_indices() {
        let byte = u32::try_from(offset).unwrap_or(u32::MAX);
        let end = byte.saturating_add(u32::try_from(c.len_utf8()).unwrap_or(u32::MAX));
        let span = Span { start: byte, end };
        if c == '\t' {
            if !allow_tab {
                return Err(control(input, c, byte, span));
            }
            continue;
        }
        if c == '\u{7f}' || (c as u32) < 0x20 {
            return Err(control(input, c, byte, span));
        }
        if !c.is_ascii() {
            if allow_unicode_ws && c.is_whitespace() {
                continue;
            }
            return Err(non_ascii(input, c, span));
        }
    }
    Ok(())
}

fn check_items(input: &str, allow_unicode_ws: bool, limits: &Limits) -> Result<(), Diagnostics> {
    let too_many = if allow_unicode_ws {
        input
            .split_whitespace()
            .any(|token| token.split(',').count() > limits.max_items)
    } else {
        input
            .split_ascii_whitespace()
            .any(|token| token.split(',').count() > limits.max_items)
    };
    if too_many {
        Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::TooManyItems)
                .span(whole_span(input))
                .arg("limit", limits.max_items.to_string())
                .echo(input),
        ))
    } else {
        Ok(())
    }
}

/// Check length, emptiness, the ASCII gate and the list-item budget before parsing.
pub fn precheck(input: &str, dialect: Dialect, limits: &Limits) -> Result<(), Diagnostics> {
    if input.len() > limits.max_expr_bytes {
        return Err(too_long(input, limits));
    }
    if input.chars().all(|c| c.is_ascii_whitespace()) {
        return Err(empty(input, dialect));
    }
    let allow_tab = matches!(
        dialect,
        Dialect::Vixie | Dialect::Posix | Dialect::Quartz | Dialect::Spring | Dialect::K8s
    );
    let allow_unicode_ws = matches!(dialect, Dialect::K8s);
    check_gate(input, allow_tab, allow_unicode_ws)?;
    check_items(input, allow_unicode_ws, limits)
}

// Test ids covered here: T-01-001 T-01-002 T-01-003 T-01-004 T-01-005 T-01-006
// T-01-007 T-01-008 T-01-009 T-01-010 T-01-011 T-01-012 T-01-013 T-01-014 T-01-015
// T-01-018 T-01-019 T-01-027 T-01-028 T-01-067.
#[cfg(test)]
mod tests {
    use super::*;

    fn code(input: &str) -> ErrorCode {
        match precheck(input, Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected")
            .0[0]
            .code
        {
            crate::error::Code::E(code) => code,
            crate::error::Code::W(_) => panic!("expected an error code"),
        }
    }

    fn code_with(input: &str, dialect: Dialect) -> ErrorCode {
        match precheck(input, dialect, &Limits::default())
            .expect_err("must be rejected")
            .0[0]
            .code
        {
            crate::error::Code::E(code) => code,
            crate::error::Code::W(_) => panic!("expected an error code"),
        }
    }

    #[test]
    fn t_01_001_empty_input_is_e001() {
        assert_eq!(code(""), ErrorCode::EmptyInput);
    }

    #[test]
    fn t_01_002_whitespace_is_e001() {
        assert_eq!(code("   \t "), ErrorCode::EmptyInput);
    }

    #[test]
    fn t_01_003_too_long_is_e002_and_truncated() {
        let input = "*".repeat(4097);
        let error =
            precheck(&input, Dialect::Vixie, &Limits::default()).expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::InputTooLong.into());
        assert!(
            error.0[0]
                .echo
                .as_deref()
                .is_some_and(|echo| echo.ends_with("..."))
        );
    }

    #[test]
    fn t_01_004_exactly_4096_bytes_is_not_e002() {
        let input = "*".repeat(4096);
        assert!(precheck(&input, Dialect::Vixie, &Limits::default()).is_ok());
    }

    #[test]
    fn t_01_005_nul_is_e003() {
        let error = precheck("\0 * * * *", Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::ControlChar.into());
        assert!(
            error.0[0]
                .echo
                .as_deref()
                .is_some_and(|echo| echo.contains("\\u{0}"))
        );
    }

    #[test]
    fn t_01_006_escape_is_e003() {
        assert_eq!(code("\x1b[31m0 * * * *"), ErrorCode::ControlChar);
    }

    #[test]
    fn t_01_007_del_is_e003_at_column_ten() {
        let error = precheck("0 * * * *\u{7f}", Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::ControlChar.into());
        assert_eq!(error.0[0].span.map(|span| span.start), Some(9));
    }

    #[test]
    fn t_01_008_to_013_non_ascii_names() {
        let cases = [
            ("٥ * * * *", "U+0665 ARABIC-INDIC DIGIT FIVE"),
            ("０ * * * *", "U+FF10 FULLWIDTH DIGIT ZERO"),
            ("0\u{00a0}* * * *", "U+00A0 NO-BREAK SPACE"),
            ("0 * * * *\u{202e}", "U+202E RIGHT-TO-LEFT OVERRIDE"),
            ("0\u{200b} * * * *", "U+200B ZERO WIDTH SPACE"),
            ("0 * * * *\u{3000}", "U+3000 IDEOGRAPHIC SPACE"),
        ];
        for (input, expected) in cases {
            let error =
                precheck(input, Dialect::Vixie, &Limits::default()).expect_err("must be rejected");
            assert_eq!(error.0[0].code, ErrorCode::NonAscii.into());
            assert!(
                error.0[0].message.contains(expected),
                "message was {}",
                error.0[0].message
            );
        }
    }

    #[test]
    fn t_01_027_first_position_wins() {
        let error = precheck("0\u{0665}\0 * * * *", Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::NonAscii.into());
        assert_eq!(error.0[0].span.map(|span| span.start), Some(1));
    }

    #[test]
    fn t_01_028_crlf_is_e003_at_cr() {
        let error = precheck("0 * * * *\r\n", Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::ControlChar.into());
        assert_eq!(error.0[0].span.map(|span| span.start), Some(9));
    }

    #[test]
    fn t_01_067_minus_sign_is_e004() {
        let error = precheck("0 0 * * mon\u{2212}fri", Dialect::Vixie, &Limits::default())
            .expect_err("must be rejected");
        assert_eq!(error.0[0].code, ErrorCode::NonAscii.into());
        assert!(error.0[0].message.contains("U+2212 MINUS SIGN"));
    }

    #[test]
    fn t_01_014_vixie_allows_tab_separator() {
        assert!(precheck("0\t*\t*\t*\t*", Dialect::Vixie, &Limits::default()).is_ok());
    }

    #[test]
    fn t_01_015_gha_rejects_tab() {
        assert_eq!(
            code_with("0\t* * * *", Dialect::Gha),
            ErrorCode::ControlChar
        );
    }

    #[test]
    fn t_01_018_257_items_is_e009() {
        let field = (0..257)
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input = format!("{field} * * * *");
        assert_eq!(code(&input), ErrorCode::TooManyItems);
    }

    #[test]
    fn t_01_019_256_items_is_accepted() {
        let field = (0..256)
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let input = format!("{field} * * * *");
        assert!(precheck(&input, Dialect::Vixie, &Limits::default()).is_ok());
    }
}
