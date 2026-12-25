// SPDX-License-Identifier: Apache-2.0

//! What a text says by the look of it: a number, a year, a row of dots.

/// The characters that stand for a dot in a leader.
pub(super) fn is_dot(c: char) -> bool {
    matches!(c, '.' | '·' | '…')
}

/// What may stand before the digits of a number, and between its parts.
fn is_before_number(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '$' | '€'
                | '£'
                | '¥'
                | '('
                | '+'
                | '-'
                | '–'
                | '—'
                | '−'
                | '.'
                | ','
                | '%'
                | '/'
                | ')'
        )
        || matches!(c, '*' | '<' | '>' | '≤' | '≥' | '±' | '~' | '↑' | '↓' | '|')
}

/// What may stand between the digits of a number and those of a second one
/// beside it: its error, its limits, what it became.
fn is_within_number(c: char) -> bool {
    c.is_ascii_digit()
        || c.is_whitespace()
        || matches!(c, '.' | ',' | ':' | '/' | '%' | '-' | '–' | '−' | '+' | '±')
        || matches!(c, '→' | '×' | '|' | '(' | ')' | '[' | ']')
}

fn is_behind_number(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            ')' | '%' | '*' | '∗' | '†' | '‡' | '↑' | '↓' | '€' | '$' | '°'
        )
}

/// The most letters that belong to a number behind it: a unit, or the mark
/// of a note.
const UNIT_LETTERS: usize = 3;

/// Whether a text is what stands in the cells of a table and names nothing:
/// a number with its signs and its unit, or a sign for "none" and "yes".
pub(super) fn is_value(text: &str) -> bool {
    let text = text.trim();
    let rest = text.trim_start_matches(is_before_number);
    if rest.is_empty() {
        // Signs alone: a dash, or a currency sign that lost its number.
        return text
            .trim_end_matches(|c| is_behind_number(c) && c != '$')
            .ends_with(['—', '–', '-', '$']);
    }
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        let rest = rest.trim_start_matches(is_within_number);
        let rest = after_exponent(rest).trim_start_matches(is_within_number);
        let unit = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        return rest.len() - unit.len() <= UNIT_LETTERS && unit.chars().all(is_behind_number);
    }
    let word = rest.trim_end_matches(is_behind_number);
    matches!(word, "NM" | "nm" | "●" | "✓" | "X" | "x" | "USD" | "EUR")
        || ["na", "n/a"]
            .iter()
            .any(|none| word.eq_ignore_ascii_case(none))
}

/// What stands behind the power of ten of a number like `2.5e-3`.
fn after_exponent(text: &str) -> &str {
    let Some(power) = text.strip_prefix(['e', 'E']) else {
        return text;
    };
    let power = power.trim_start_matches(['+', '-', '−']);
    let rest = power.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() < power.len() { rest } else { text }
}

/// Whether a text is a year, a span of years or a date, which name a column
/// although they are numbers.
pub(super) fn is_year(text: &str) -> bool {
    is_date(text) || is_year_with_its_signs(text)
}

/// A value that is no name of a column, and not the names of several that are
/// written in one go: `2022 2023 2024`.
pub(super) fn is_number(text: &str) -> bool {
    let text = text.trim();
    is_value(text) && !is_year(text) && !text.split_whitespace().all(is_year)
}

/// `12/31/2024`.
fn is_date(text: &str) -> bool {
    let mut parts = text.split('/');
    let (Some(month), Some(day), Some(year), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let digits = |part: &str| {
        let all = part.chars().all(|c| c.is_ascii_digit());
        if all { part.len() } else { 0 }
    };
    matches!(digits(month), 1 | 2) && matches!(digits(day), 1 | 2) && matches!(digits(year), 2 | 4)
}

/// `2024`, `FY'(2024)`, `2023-24*`.
fn is_year_with_its_signs(text: &str) -> bool {
    let quarter = |text: &str| {
        let mut chars = text.chars();
        chars.next() == Some('Q') && matches!(chars.next(), Some('1'..='4'))
    };
    let rest = if quarter(text) {
        &text[2..]
    } else {
        ["FY", "Fiscal"]
            .iter()
            .find_map(|name| text.strip_prefix(name))
            .unwrap_or(text)
    };
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('\'').unwrap_or(rest);
    let rest = rest.strip_prefix('(').unwrap_or(rest);
    let Some(rest) = after_year(rest) else {
        return false;
    };
    ends_a_year(rest) || after_dash(rest).is_some_and(ends_a_year)
}

/// What stands behind a year of four digits.
fn after_year(text: &str) -> Option<&str> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let is_year = digits >= 4 && (text.starts_with("19") || text.starts_with("20"));
    is_year.then(|| &text[4..])
}

/// What stands behind the second year of a span: `-2024`, `/ 24`.
fn after_dash(text: &str) -> Option<&str> {
    let rest = text
        .trim_start()
        .strip_prefix(['-', '–', '/'])?
        .trim_start();
    after_year(rest).or_else(|| {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        (digits >= 2).then(|| &rest[2..])
    })
}

/// Whether a year may end with this: a bracket and the mark of a note.
fn ends_a_year(text: &str) -> bool {
    let text = text.strip_prefix(')').unwrap_or(text);
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (None, _) => true,
        (Some(c), None) => c.is_ascii_alphabetic() || c == '*',
        _ => false,
    }
}

/// Whether a text begins with a number in brackets: `(1)`, `[iv] ...`.
pub(super) fn is_numbered(text: &str) -> bool {
    let Some(rest) = text.strip_prefix(['(', '[']) else {
        return false;
    };
    let rest = rest.trim_start();
    let word = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    let letters = rest[..rest.len() - word.len()].chars().count();
    (1..=3).contains(&letters) && word.trim_start().starts_with([')', ']'])
}

/// Whether numbers only go up, as months, ages, limits and days do that
/// stand over columns.
pub(super) fn is_sequence(texts: &[&str]) -> bool {
    let first_number = |text: &&str| -> Option<f64> {
        if text.trim().ends_with('%') {
            return None;
        }
        let from = &text[text.find(|c: char| c.is_ascii_digit())?..];
        let to = from.trim_start_matches(|c: char| c.is_ascii_digit() || c == ',');
        let has_part = to
            .strip_prefix('.')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        if has_part {
            return None;
        }
        from[..from.len() - to.len()].replace(',', "").parse().ok()
    };
    if texts.len() < 3 {
        return false;
    }
    let numbers: Option<Vec<f64>> = texts.iter().map(first_number).collect();
    numbers.is_some_and(|numbers| numbers.windows(2).all(|pair| pair[1] > pair[0]))
}

/// The dots in a row that make a leader when they are the end of a text.
const DOTS_AT_THE_END: usize = 3;

/// The dots in a row that make a leader anywhere else.
pub(super) const DOTS_WITHIN: usize = 4;

/// The text without the leader it ends with.
pub(super) fn without_leader(text: &str) -> &str {
    let rest = text.trim_end_matches(|c: char| c.is_whitespace() || is_dot(c));
    let dots = text[rest.len()..].chars().filter(|&c| is_dot(c)).count();
    if dots >= DOTS_AT_THE_END { rest } else { text }
}

/// Whether a text is a leader and nothing else, one drawn with `_` as well.
pub(super) fn is_leader(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_whitespace() || is_dot(c) || c == '_')
        && text.chars().count() >= 3
}

/// Where the first leader within a text that ends before the end of it
/// begins, and where the text goes on behind it. A leader is a row of dots
/// with no more than one space between two of them.
pub(super) fn leader_within(text: &str) -> Option<(usize, usize)> {
    leaders_within(text).next()
}

/// All rows of dots of a text: where each begins, and where it ends.
pub(super) fn leaders_within(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut chars = text.char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((start, c)) = chars.next() {
            if !is_dot(c) {
                continue;
            }
            let (mut dots, mut end) = (1, start + c.len_utf8());
            loop {
                if let Some(&(at, space)) = chars.peek()
                    && space.is_whitespace()
                {
                    end = at + space.len_utf8();
                    chars.next();
                }
                match chars.peek() {
                    Some(&(at, dot)) if is_dot(dot) => {
                        dots += 1;
                        end = at + dot.len_utf8();
                        chars.next();
                    }
                    _ => break,
                }
            }
            if dots >= DOTS_WITHIN {
                return Some((start, end));
            }
        }
        None
    })
}

/// The most characters of what a leader leads to.
const LED_TO: usize = 25;

/// Whether a text is a line of a list of contents or of an index: a name, a
/// leader and something short.
pub(super) fn is_entry(text: &str) -> bool {
    let mut names = false;
    let mut from = 0;
    for (start, end) in leaders_within(text) {
        names |= text[from..start]
            .chars()
            .any(|c| c.is_alphanumeric() || c == '_');
        from = end;
        let rest = text[end..].trim_start();
        if names && !rest.is_empty() && !rest.starts_with(is_dot) && rest.chars().count() <= LED_TO
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_with_their_signs_and_units_are_values() {
        for text in [
            "1",
            "1,234.50",
            "$ 12",
            "(3.5)%",
            "12bps",
            "—",
            "–",
            "$",
            "- ",
            "N/A",
            "n/a",
            "NA",
            "nm",
            "✓",
            "x",
            "USD",
            "3.4 %",
            "≥ 65",
            "10:30",
            "1.5x*",
            "2024",
            "($1,250)",
            "2.5e-3",
            "1E+06",
            "6.02e23",
            "1.5e−4 %",
        ] {
            assert!(is_value(text), "{text}");
        }
        for text in [
            "",
            "Total",
            "12 months",
            "Q1",
            "1st quarter",
            "a1",
            "...",
            "5 abcd",
            "%",
            "2e-x",
        ] {
            assert!(!is_value(text), "{text}");
        }
    }

    #[test]
    fn years_and_dates_name_columns() {
        for text in [
            "2024",
            "FY2024",
            "FY 2024",
            "Fiscal 2024",
            "Q3 2024",
            "'2024",
            "(2024)",
            "2023-24",
            "2023 – 2024",
            "1995-19",
            "2024*",
            "2024)a",
            "12/31/2024",
            "1/2/99",
        ] {
            assert!(is_year(text), "{text}");
        }
        for text in [
            "1824",
            "202",
            "20245",
            "2024 100",
            "12/31",
            "12/31/202",
            "Q5 2024",
            "2023-2",
        ] {
            assert!(!is_year(text), "{text}");
        }
        assert!(is_number("1,204") && !is_number("2024") && !is_number("Total"));
    }

    #[test]
    fn numbers_in_brackets_at_the_front_count_a_text() {
        for text in ["(1)", "[2] = 3", "( iv ) Loans", "(a]"] {
            assert!(is_numbered(text), "{text}");
        }
        for text in ["1)", "(1", "(four)", "()", "x (1)"] {
            assert!(!is_numbered(text), "{text}");
        }
    }

    #[test]
    fn a_sequence_only_goes_up() {
        assert!(is_sequence(&["1", "2", "3"]));
        assert!(is_sequence(&[
            "0-3 months",
            "4-6 months",
            "7-12 months",
            "1,000 days"
        ]));
        for texts in [
            &["1", "2"][..],
            &["1", "2", "2"],
            &["1%", "2%", "3%"],
            &["1.5", "2", "3"],
            &["1", "a", "3"],
        ] {
            assert!(!is_sequence(texts), "{texts:?}");
        }
    }

    #[test]
    fn leaders_are_rows_of_dots() {
        assert_eq!(without_leader("Introduction . . . . "), "Introduction");
        assert_eq!(without_leader("etc.."), "etc..");
        assert!(is_leader("....") && is_leader("___") && !is_leader("..") && !is_leader("...4"));
        assert_eq!(leader_within("Scope .... 4"), Some((6, 11)));
        assert_eq!(leader_within("Scope ... 4"), None);
        assert_eq!(leader_within("Scope . . . . 4"), Some((6, 14)));
        assert_eq!(leader_within("Scope .  .  .  . 4"), None);
        assert!(is_entry("Scope ........ 4"));
        assert!(!is_entry("........ 4"));
        assert!(!is_entry("Scope ........"));
        assert!(!is_entry(
            "Scope ........ a text that is far too long to be a page"
        ));
        assert!(is_entry("Scope ...... 4 Terms ...... 5"));
    }
}
