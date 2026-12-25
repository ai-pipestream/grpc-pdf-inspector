//! Which words of digits and signs are formulas.

/// What a formula ends with so far, which says what can come next.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    /// A value has to follow, or a sign in front of one.
    Operator,
    /// `!`, `$` or `#` in front of a value: only that can follow, or its own
    /// sign.
    Prefix,
    Number,
    /// `!`, `$` or `#` behind a number: an operator can follow, but no number.
    Suffix,
    /// A sign that everything can follow.
    Other,
}

/// The marks of footnotes.
const MARKS: [char; 8] = ['*', '#', '&', '$', '@', '^', '+', '~'];

/// Whether digits and signs are a formula (`5!*3+2%4=2`, `1+~!2`,
/// `1≤2²+3*4^5`), what a line has of one (`2*3^4+`), or a value with a few marks
/// of footnotes (`0.45*#&`). In a formula every number and every operator is
/// where one can stand. It may be set in quotes, stars, accents or dollars, as
/// in Markdown and TeX. A quote within it makes it none: the codes of a font
/// without a map often begin with `!"#`.
pub(super) fn is_formula(word: &str) -> bool {
    use Last::{Number, Operator, Other, Prefix, Suffix};
    let mut word = word.trim_matches(['(', ')', '[', ']', ',', '.', ';', ':']);
    if let Some(quoted) = word
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        word = quoted;
    }
    for _ in 0..3 {
        word = word.strip_suffix(MARKS).unwrap_or(word);
    }
    let mut signs = word.trim_start_matches(['*', '&']).chars().peekable();
    let (mut last, mut before) = (Operator, None);
    while let Some(sign) = signs.next() {
        let sign_before = before.replace(sign);
        // `**` and `&&` are one operator each, and so is `+/-`.
        let is_plus_or_minus = (sign_before, sign) == (Some('+'), '/')
            && matches!(signs.peek(), Some('-' | '–' | '−'));
        if sign_before == Some(sign) || is_plus_or_minus {
            continue;
        }
        last = match (sign, last) {
            ('(' | '[' | '{', _) | ('|', Operator | Prefix) => Operator,
            (')' | ']' | '}', Operator | Number | Suffix | Other) => Number,
            // A blank to fill in is a number. Behind one they part its digits.
            ('.' | '_', Operator) => Number,
            ('.' | '_' | '\'' | '`', last) => last,
            // TeX and Markdown have it in front of a sign.
            ('\\', last) if signs.peek().is_none_or(char::is_ascii_punctuation) => last,
            ('0'..='9', Operator | Prefix | Number | Other) => Number,
            ('+' | '-' | '~' | '!', Prefix) => Prefix,
            ('!' | '$' | '#', Number | Suffix) => Suffix,
            // Behind `|5|` or `5²` it may be of what is before it or behind it.
            ('!', Other) => Other,
            ('!' | '$' | '#', Operator | Other) => Prefix,
            ('+' | '-' | '~', _) => Operator,
            ('*' | '/' | '^' | '&', Number | Suffix | Other) => Operator,
            ('%' | ',' | ';' | ':', Number | Suffix | Other) => Other,
            ('<' | '=' | '>' | '|' | '?', Operator | Number | Suffix | Other) => Other,
            (sign, _) if !sign.is_ascii() => Other,
            _ => return false,
        };
    }
    last != Prefix && word.contains(char::is_numeric)
}
