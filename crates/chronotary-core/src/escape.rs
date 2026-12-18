//! Terminal/SARIF-safe escaping and Unicode offender names.

use std::borrow::Cow;
use std::fmt::Write as _;

/// The Unicode `White_Space` and format characters named by self-test.
pub const UNICODE_NAMES: &[(char, &str)] = &[
    ('\u{00A0}', "NO-BREAK SPACE"),
    ('\u{00AD}', "SOFT HYPHEN"),
    ('\u{061C}', "ARABIC LETTER MARK"),
    ('\u{0660}', "ARABIC-INDIC DIGIT ZERO"),
    ('\u{0665}', "ARABIC-INDIC DIGIT FIVE"),
    ('\u{06F5}', "EXTENDED ARABIC-INDIC DIGIT FIVE"),
    ('\u{0966}', "DEVANAGARI DIGIT ZERO"),
    ('\u{096B}', "DEVANAGARI DIGIT FIVE"),
    ('\u{09EB}', "BENGALI DIGIT FIVE"),
    ('\u{0E55}', "THAI DIGIT FIVE"),
    ('\u{1680}', "OGHAM SPACE MARK"),
    ('\u{180E}', "MONGOLIAN VOWEL SEPARATOR"),
    ('\u{2000}', "EN QUAD"),
    ('\u{2002}', "EN SPACE"),
    ('\u{2003}', "EM SPACE"),
    ('\u{2007}', "FIGURE SPACE"),
    ('\u{2009}', "THIN SPACE"),
    ('\u{200A}', "HAIR SPACE"),
    ('\u{200B}', "ZERO WIDTH SPACE"),
    ('\u{200C}', "ZERO WIDTH NON-JOINER"),
    ('\u{200D}', "ZERO WIDTH JOINER"),
    ('\u{200E}', "LEFT-TO-RIGHT MARK"),
    ('\u{200F}', "RIGHT-TO-LEFT MARK"),
    ('\u{2010}', "HYPHEN"),
    ('\u{2011}', "NON-BREAKING HYPHEN"),
    ('\u{2013}', "EN DASH"),
    ('\u{2014}', "EM DASH"),
    ('\u{2028}', "LINE SEPARATOR"),
    ('\u{2029}', "PARAGRAPH SEPARATOR"),
    ('\u{202A}', "LEFT-TO-RIGHT EMBEDDING"),
    ('\u{202B}', "RIGHT-TO-LEFT EMBEDDING"),
    ('\u{202C}', "POP DIRECTIONAL FORMATTING"),
    ('\u{202D}', "LEFT-TO-RIGHT OVERRIDE"),
    ('\u{202E}', "RIGHT-TO-LEFT OVERRIDE"),
    ('\u{202F}', "NARROW NO-BREAK SPACE"),
    ('\u{2060}', "WORD JOINER"),
    ('\u{2066}', "LEFT-TO-RIGHT ISOLATE"),
    ('\u{2067}', "RIGHT-TO-LEFT ISOLATE"),
    ('\u{2068}', "FIRST STRONG ISOLATE"),
    ('\u{2069}', "POP DIRECTIONAL ISOLATE"),
    ('\u{2212}', "MINUS SIGN"),
    ('\u{2217}', "ASTERISK OPERATOR"),
    ('\u{3000}', "IDEOGRAPHIC SPACE"),
    ('\u{FEFF}', "ZERO WIDTH NO-BREAK SPACE"),
    ('\u{FF0A}', "FULLWIDTH ASTERISK"),
    ('\u{FF0C}', "FULLWIDTH COMMA"),
    ('\u{FF0F}', "FULLWIDTH SOLIDUS"),
    ('\u{FF10}', "FULLWIDTH DIGIT ZERO"),
    ('\u{FF15}', "FULLWIDTH DIGIT FIVE"),
    ('\u{0391}', "GREEK CAPITAL LETTER ALPHA"),
];

const FULLWIDTH_DIGIT_NAMES: [&str; 10] = [
    "FULLWIDTH DIGIT ZERO",
    "FULLWIDTH DIGIT ONE",
    "FULLWIDTH DIGIT TWO",
    "FULLWIDTH DIGIT THREE",
    "FULLWIDTH DIGIT FOUR",
    "FULLWIDTH DIGIT FIVE",
    "FULLWIDTH DIGIT SIX",
    "FULLWIDTH DIGIT SEVEN",
    "FULLWIDTH DIGIT EIGHT",
    "FULLWIDTH DIGIT NINE",
];

/// The Unicode name of a common offender, if known.
pub fn unicode_name(c: char) -> Option<&'static str> {
    if let Some((_, name)) = UNICODE_NAMES.iter().find(|(candidate, _)| *candidate == c) {
        return Some(name);
    }
    if ('\u{FF10}'..='\u{FF19}').contains(&c) {
        let index = usize::try_from((c as u32).saturating_sub(0xFF10)).unwrap_or(0);
        return FULLWIDTH_DIGIT_NAMES.get(index).copied();
    }
    None
}

/// Escape every non-printable or non-ASCII character for a terminal or JSON viewer.
pub fn escape_for_display(s: &str) -> Cow<'_, str> {
    let needs_escape = s
        .chars()
        .any(|c| c == '\\' || !matches!(c, '\x20'..='\x7e'));
    if !needs_escape {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\x20'..='\x7e' => out.push(c),
            _ => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
        }
    }
    Cow::Owned(out)
}

// Test ids covered here: T-01-060 T-01-061 T-01-066 T-01-073.
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn named_offenders_have_exact_names() {
        assert_eq!(unicode_name('\u{0665}'), Some("ARABIC-INDIC DIGIT FIVE"));
        assert_eq!(unicode_name('\u{FF15}'), Some("FULLWIDTH DIGIT FIVE"));
        assert_eq!(unicode_name('\u{FF11}'), Some("FULLWIDTH DIGIT ONE"));
        assert_eq!(unicode_name('A'), None);
    }

    #[test]
    fn t_01_066_unicode_table_has_fifty_named_rows() {
        assert_eq!(UNICODE_NAMES.len(), 50);
        let mut seen = std::collections::BTreeSet::new();
        for (code_point, name) in UNICODE_NAMES {
            assert!(seen.insert(*code_point));
            assert_eq!(unicode_name(*code_point), Some(*name));
        }
        assert_eq!(unicode_name('\u{FF11}'), Some("FULLWIDTH DIGIT ONE"));
    }

    #[test]
    fn t_01_073_escape_is_literal_backslash_u() {
        assert_eq!(escape_for_display("a\u{202e}b"), "a\\u{202e}b");
    }

    #[test]
    fn escaping_is_safe_and_injective_for_examples() {
        assert_eq!(escape_for_display("a\u{202e}b"), "a\\u{202e}b");
        assert_eq!(escape_for_display("\0"), "\\u{0}");
        assert_eq!(escape_for_display("\x1b[31m"), "\\u{1b}[31m");
        assert_eq!(escape_for_display("abc"), "abc");
    }

    #[test]
    fn unescape_inverts_the_escape() {
        assert_eq!(
            unescape(&escape_for_display("a\\b\tc\u{202e}")),
            Some("a\\b\tc\u{202e}".to_string())
        );
    }

    fn unescape(input: &str) -> Option<String> {
        let mut chars = input.chars();
        let mut out = String::new();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next()? {
                '\\' => out.push('\\'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'n' => out.push('\n'),
                'u' => {
                    if chars.next()? != '{' {
                        return None;
                    }
                    let mut hex = String::new();
                    loop {
                        let digit = chars.next()?;
                        if digit == '}' {
                            break;
                        }
                        hex.push(digit);
                    }
                    let value = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(value)?);
                }
                _ => return None,
            }
        }
        Some(out)
    }

    proptest! {
        #[test]
        fn escape_output_is_printable_ascii(input in any::<String>()) {
            let escaped = escape_for_display(&input);
            prop_assert!(escaped.chars().all(|c| c.is_ascii_graphic() || c == ' '));
        }

        #[test]
        fn escape_is_injective(input in any::<String>()) {
            let escaped = escape_for_display(&input).into_owned();
            prop_assert_eq!(unescape(&escaped), Some(input));
        }
    }
}
