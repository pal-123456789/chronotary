//! Bounded typo, lookalike and dialect hints.

#![expect(
    dead_code,
    reason = "used by the dialect parsers in P-005 and the zone lookup in P-016"
)]

const MONTH_CANDIDATES: &[(&str, &str)] = &[
    ("jan", "jan"),
    ("january", "jan"),
    ("feb", "feb"),
    ("february", "feb"),
    ("mar", "mar"),
    ("march", "mar"),
    ("apr", "apr"),
    ("april", "apr"),
    ("may", "may"),
    ("jun", "jun"),
    ("june", "jun"),
    ("jul", "jul"),
    ("july", "jul"),
    ("aug", "aug"),
    ("august", "aug"),
    ("sep", "sep"),
    ("september", "sep"),
    ("oct", "oct"),
    ("october", "oct"),
    ("nov", "nov"),
    ("november", "nov"),
    ("dec", "dec"),
    ("december", "dec"),
];

const DOW_CANDIDATES: &[(&str, &str)] = &[
    ("sun", "sun"),
    ("sunday", "sun"),
    ("mon", "mon"),
    ("monday", "mon"),
    ("tue", "tue"),
    ("tuesday", "tue"),
    ("wed", "wed"),
    ("wednesday", "wed"),
    ("thu", "thu"),
    ("thursday", "thu"),
    ("fri", "fri"),
    ("friday", "fri"),
    ("sat", "sat"),
    ("saturday", "sat"),
];

fn candidates(field: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match field {
        "month" => Some(MONTH_CANDIDATES),
        "day-of-week" => Some(DOW_CANDIDATES),
        _ => None,
    }
}

/// Bounded optimal-string-alignment distance; 3 means "too far or too long".
pub(crate) fn damerau_levenshtein(left: &str, right: &str) -> u32 {
    let left = left.to_ascii_lowercase();
    let right = right.to_ascii_lowercase();
    if left.chars().count() > 64 || right.chars().count() > 64 {
        return 3;
    }
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut two_back = vec![0usize; b.len().saturating_add(1)];
    let mut one_back: Vec<usize> = (0..=b.len()).collect();
    for (i, a_char) in a.iter().enumerate() {
        let mut current = vec![0usize; b.len().saturating_add(1)];
        if let Some(first) = current.first_mut() {
            *first = i.saturating_add(1);
        }
        let mut row_min = current.first().copied().unwrap_or(0);
        for (j, b_char) in b.iter().enumerate() {
            let cost = usize::from(a_char != b_char);
            let deletion = one_back
                .get(j.saturating_add(1))
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            let insertion = current.get(j).copied().unwrap_or(0).saturating_add(1);
            let substitution = one_back.get(j).copied().unwrap_or(0).saturating_add(cost);
            let mut value = deletion.min(insertion).min(substitution);
            if i > 0
                && j > 0
                && b.get(j.saturating_sub(1)) == Some(a_char)
                && a.get(i.saturating_sub(1)) == Some(b_char)
            {
                let transposition = two_back
                    .get(j.saturating_sub(1))
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(1);
                value = value.min(transposition);
            }
            if let Some(slot) = current.get_mut(j.saturating_add(1)) {
                *slot = value;
            }
            row_min = row_min.min(value);
        }
        if row_min > 2 {
            return 3;
        }
        two_back = one_back;
        one_back = current;
    }
    u32::try_from(one_back.get(b.len()).copied().unwrap_or(0))
        .unwrap_or(3)
        .min(3)
}

fn nearest_pair<'a>(input: &str, pairs: &[(&'a str, &'a str)]) -> Option<&'a str> {
    if input.chars().count() > 64 {
        return None;
    }
    let mut best = 3u32;
    let mut winner = None;
    let mut tied = false;
    for (spelling, canonical) in pairs {
        let distance = damerau_levenshtein(input, spelling);
        if distance < best {
            best = distance;
            winner = Some(*canonical);
            tied = false;
        } else if distance == best {
            tied = true;
        }
    }
    if best <= 2 && !tied { winner } else { None }
}

/// The nearest month/day name, if one candidate is uniquely within distance 2.
pub(crate) fn nearest_name(input: &str, field: &str) -> Option<&'static str> {
    candidates(field).and_then(|pairs| nearest_pair(input, pairs))
}

fn is_exact_name(input: &str, field: &str) -> bool {
    candidates(field).is_some_and(|pairs| {
        pairs
            .iter()
            .any(|(spelling, _)| input.eq_ignore_ascii_case(spelling))
    })
}

/// A wrong-field name takes priority over a plain typo.
pub(crate) fn wrong_field_hint(input: &str, field: &str) -> Option<&'static str> {
    match field {
        "day-of-week" if is_exact_name(input, "month") => {
            Some("a month name in the day-of-week field")
        }
        "month" if is_exact_name(input, "day-of-week") => {
            Some("a day-of-week name in the month field")
        }
        _ => None,
    }
}

/// Correct `O/o`, `l/I` and `S` lookalikes when the whole token becomes a valid number.
pub(crate) fn lookalike_digit_fix(token: &str, lo: u32, hi: u32) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let mut digits = String::with_capacity(token.len());
    for c in token.chars() {
        match c {
            'O' | 'o' => digits.push('0'),
            'l' | 'I' => digits.push('1'),
            'S' => digits.push('5'),
            '0'..='9' => digits.push(c),
            _ => return None,
        }
    }
    let value: u32 = digits.parse().ok()?;
    if (lo..=hi).contains(&value) {
        Some(value.to_string())
    } else {
        None
    }
}

/// Turn `H:MM` in the minute field into `MM H * * *`.
pub(crate) fn colon_time_fix(token: &str) -> Option<String> {
    let (hours, minutes) = token.split_once(':')?;
    if hours.is_empty()
        || minutes.len() != 2
        || hours.len() > 2
        || !hours.chars().all(|c| c.is_ascii_digit())
        || !minutes.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let hour: u32 = hours.parse().ok()?;
    let minute: u32 = minutes.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(format!("{minute} {hour} * * *"))
}

/// Suggest a dialect when the expression clearly uses Quartz syntax.
pub(crate) fn dialect_guess(input: &str) -> Option<&'static str> {
    let tokens: Vec<&str> = input.split_ascii_whitespace().collect();
    let quartz_token = tokens.iter().any(|token| {
        token.contains('?') || token.contains('L') || token.contains('W') || token.contains('#')
    });
    if quartz_token || tokens.len() == 6 {
        Some("--dialect quartz")
    } else {
        None
    }
}

/// Whether a token is a Jenkins `H` hash marker.
pub(crate) fn is_jenkins_h(token: &str) -> bool {
    token.eq_ignore_ascii_case("H")
}

/// Suggest the nearest zone name from a caller-supplied list.
pub(crate) fn zone_suggest<'a>(input: &str, pairs: &[(&'a str, &'a str)]) -> Option<&'a str> {
    nearest_pair(input, pairs)
}

// Test ids covered here: T-01-020 T-01-021 T-01-022 T-01-023 T-01-024 T-01-025
// T-01-026 T-01-065 T-01-068 T-01-069 T-01-070 T-01-071.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_01_065_damerau_distance_examples() {
        assert_eq!(damerau_levenshtein("kitten", "sitting"), 3);
        assert_eq!(damerau_levenshtein("ab", "ba"), 1);
    }

    #[test]
    fn t_01_020_lookalike_l5_and_three_o() {
        assert_eq!(lookalike_digit_fix("3O", 0, 59), Some("30".to_string()));
        assert_eq!(lookalike_digit_fix("SO", 0, 59), Some("50".to_string()));
        assert_eq!(lookalike_digit_fix("O9O", 0, 59), None);
    }

    #[test]
    fn t_01_068_lookalike_hour() {
        assert_eq!(lookalike_digit_fix("l5", 0, 23), Some("15".to_string()));
    }

    #[test]
    fn t_01_021_colon_time() {
        assert_eq!(colon_time_fix("5:30"), Some("30 5 * * *".to_string()));
        assert_eq!(colon_time_fix("17:05"), Some("5 17 * * *".to_string()));
        assert_eq!(colon_time_fix("25:00"), None);
    }

    #[test]
    fn t_01_069_colon_time_second_example() {
        assert_eq!(colon_time_fix("17:05"), Some("5 17 * * *".to_string()));
    }

    #[test]
    fn t_01_022_janaury_hints_jan() {
        assert_eq!(nearest_name("janaury", "month"), Some("jan"));
    }

    #[test]
    fn t_01_023_ju_is_a_tie() {
        assert_eq!(nearest_name("ju", "month"), None);
    }

    #[test]
    fn t_01_070_ju_has_no_hint() {
        assert_eq!(nearest_name("ju", "month"), None);
    }

    #[test]
    fn t_01_071_thrusday_hints_thu() {
        assert_eq!(nearest_name("thrusday", "day-of-week"), Some("thu"));
    }

    #[test]
    fn t_01_026_long_garbage_has_no_hint() {
        let long = "x".repeat(200);
        assert_eq!(nearest_name(&long, "month"), None);
    }

    #[test]
    fn t_01_024_quartz_question_is_guessed() {
        assert_eq!(dialect_guess("0 0 ? * MON"), Some("--dialect quartz"));
    }

    #[test]
    fn t_01_025_jenkins_h_is_detected() {
        assert!(is_jenkins_h("H"));
        assert!(!is_jenkins_h("0"));
    }

    #[test]
    fn t_01_065_full_name_and_ties() {
        assert_eq!(nearest_name("jan", "month"), Some("jan"));
        assert_eq!(nearest_name("sept", "month"), Some("sep"));
        assert_eq!(nearest_name("monday", "day-of-week"), Some("mon"));
        assert_eq!(nearest_name("jn", "month"), None);
        assert_eq!(nearest_name("ma", "month"), None);
        assert_eq!(nearest_name("jang", "month"), Some("jan"));
    }

    #[test]
    fn wrong_field_name_is_explained() {
        assert_eq!(
            wrong_field_hint("jan", "day-of-week"),
            Some("a month name in the day-of-week field")
        );
        assert_eq!(
            wrong_field_hint("monday", "month"),
            Some("a day-of-week name in the month field")
        );
        assert_eq!(wrong_field_hint("jan", "month"), None);
    }
}
