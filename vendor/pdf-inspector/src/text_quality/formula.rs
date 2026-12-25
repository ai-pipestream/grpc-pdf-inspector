//! Which words of digits and signs are formulas.

/// What a formula ends with so far, which says what can come next.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    /// An operator, or a sign before a number: a number has to follow.
    Operator,
    Number,
    /// A percent sign, or the operator that looks like one.
    Percent,
    /// The sign behind a number: an operator can follow, but no number.
    Factorial,
    /// A comparison or a comma: a number can follow, but no operator.
    Separator,
}

/// Whether digits and signs are a formula or a part of one, with each number
/// and each operator where one can stand: `5!*3+2%4=2`, `2**3+4&&5||6`,
/// `1+~!2`. It may be set in stars, as in Markdown. A mark that formulas do not
/// have, such as `"`, makes it none.
pub(super) fn is_formula(word: &str) -> bool {
    use Last::{Factorial, Number, Operator, Percent, Separator};
    let word = word.trim_matches('*');
    let (mut last, mut before) = (Operator, None);
    for sign in word.chars() {
        // `**` and `&&` are one operator each.
        if before.replace(sign) == Some(sign) {
            continue;
        }
        last = match (sign, last) {
            ('(' | ')' | '[' | ']' | '{' | '}' | '.', last) => last,
            ('0'..='9', Operator | Number | Percent | Separator) => Number,
            ('!', Number | Factorial) => Factorial,
            ('!' | '~' | '$' | '#', Operator | Percent | Separator) => Operator,
            ('+' | '-' | '−' | '±', _) => Operator,
            ('*' | '/' | '×' | '÷' | '·', Number | Percent | Factorial) => Operator,
            ('^' | '&' | '|', Number | Percent | Factorial) => Operator,
            ('%', Number | Factorial) => Percent,
            ('<' | '=' | '>' | ',' | ';' | ':' | '?', _) => Separator,
            _ => return false,
        };
    }
    last != Operator && word.contains(|ch: char| ch.is_ascii_digit())
}
