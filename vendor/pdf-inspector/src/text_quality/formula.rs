//! Which words of digits and signs are formulas.

/// What a sign is for in a formula.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Opens,
    Closes,
    /// A digit, `½` or `²`.
    Digit,
    /// A dot or a line: a blank to fill in, or between the digits of a number.
    Dot,
    /// Between digits or around a formula.
    Accent,
    /// `?` in the place of a value or of an operator.
    Unknown,
    /// Between two values or in front of one, like `+`.
    Sign,
    /// Between two values, like `*`.
    Between,
    /// Between two values and beside others of its kind, like `<` and `=`.
    Compares,
    /// Around a value (`|5|`) or between two.
    Bar,
    /// `!` in front of a value or behind it.
    Not,
    /// In front of a number or behind it, like `$` and `#`.
    Unit,
    /// Behind a number, like `%`, and a comma.
    Behind,
}

impl Kind {
    fn of(sign: char) -> Option<Self> {
        Some(match sign {
            '(' | '[' | '{' => Self::Opens,
            ')' | ']' | '}' => Self::Closes,
            '.' | '_' | '…' | '□' | '☐' => Self::Dot,
            '\'' | '’' | '`' => Self::Accent,
            '?' => Self::Unknown,
            '+' | '-' | '~' | '±' | '∓' | '−' | '–' | '√' | '¬' => Self::Sign,
            '*' | '/' | '^' | '&' | '×' | '÷' | '·' => Self::Between,
            '<' | '=' | '>' => Self::Compares,
            '|' | '‖' => Self::Bar,
            '!' => Self::Not,
            '$' | '#' | '€' | '£' | '¥' => Self::Unit,
            '%' | '‰' | '°' | '′' | '″' | '†' | '‡' | ',' | ';' | ':' => Self::Behind,
            // Raised and lowered signs, arrows, and the signs of mathematics.
            '\u{207A}'..='\u{207E}'
            | '\u{208A}'..='\u{208E}'
            | '\u{2190}'..='\u{22FF}'
            | '\u{27C0}'..='\u{27FF}'
            | '\u{2900}'..='\u{2AFF}' => Self::Compares,
            _ if sign.is_numeric() => Self::Digit,
            _ => return None,
        })
    }
}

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
const MARKS: [char; 12] = ['*', '#', '&', '$', '@', '^', '+', '~', '†', '‡', '§', '¶'];

/// Whether digits and signs are a formula (`5!*3+2%4=2`, `1+~!2`,
/// `1≤2²+3*4^5`), what a line has of one (`2*3^4+`), or a number with a few marks
/// of footnotes (`0.45*#&`). In a formula every number and every operator is
/// where one can stand, and an operator stands between two values: signs around
/// a single number (`!+0#`) are none. It may be set in quotes, stars, accents or
/// dollars, as in Markdown and TeX. A quote within it makes it none: the codes
/// of a font without a map often begin with `!"#`.
pub(super) fn is_formula(word: &str) -> bool {
    let mut word = word.trim_matches([
        '(', ')', '[', ']', ',', '.', ';', ':', '“', '”', '„', '«', '»',
    ]);
    for quote in ['"', '$'] {
        let quoted = word
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote));
        word = quoted.unwrap_or(word);
    }
    for _ in 0..3 {
        word = word.strip_suffix(MARKS).unwrap_or(word);
    }
    is_number(word) || has_operator_between_values(word)
}

/// Whether this is one number, with a comparison, a sign and a currency in
/// front of it at most, and a percent sign behind it.
fn is_number(mut word: &str) -> bool {
    for signs in ["<>≤≥=~≈", "=", "+-−–±", "$€£¥#", "+-−–"] {
        word = word
            .strip_prefix(|sign| signs.contains(sign))
            .unwrap_or(word);
    }
    word = word.trim_end_matches([')', ']']);
    word = word.strip_suffix(['%', '‰', '°']).unwrap_or(word);
    word.contains(char::is_numeric)
        && word
            .chars()
            .all(|sign| sign.is_numeric() || ".,'’".contains(sign))
}

fn has_operator_between_values(word: &str) -> bool {
    let word = word.trim_start_matches(['*', '&', '×', '÷', '·', '•']);
    let mut signs = word.chars().peekable();
    let (mut last, mut before) = (Last::Operator, None);
    let (mut has_value, mut has_operator, mut is_formula) = (false, false, false);
    while let Some(sign) = signs.next() {
        let sign_before = before.replace(sign);
        // `**` and `&&` are one operator each, and so is `+/-`.
        let is_plus_or_minus = (sign_before, sign) == (Some('+'), '/')
            && matches!(signs.peek(), Some('-' | '–' | '−'));
        if sign_before == Some(sign) || is_plus_or_minus {
            continue;
        }
        // TeX and Markdown have it in front of a sign.
        if sign == '\\' && signs.peek().is_none_or(char::is_ascii_punctuation) {
            continue;
        }
        let Some(kind) = Kind::of(sign) else {
            return false;
        };
        let was_opened = sign_before.and_then(Kind::of) == Some(Kind::Opens);
        // An empty pair of brackets is a blank to fill in as well.
        let is_blank =
            last == Last::Operator && (kind == Kind::Dot || kind == Kind::Closes && was_opened);
        last = match (kind, last) {
            _ if is_blank => Last::Number,
            (Kind::Dot | Kind::Accent, last) => last,
            (Kind::Digit, Last::Suffix) if sign.is_ascii() => return false,
            (Kind::Digit, _) => Last::Number,
            (Kind::Opens, _) | (Kind::Bar, Last::Operator | Last::Prefix) => Last::Operator,
            (Kind::Sign | Kind::Not, Last::Prefix) => Last::Prefix,
            (Kind::Sign, _) => Last::Operator,
            // Behind `|5|` it may be of what is before it or behind it.
            (Kind::Not, Last::Other) => Last::Other,
            (Kind::Not | Kind::Unit, Last::Number | Last::Suffix) => Last::Suffix,
            (Kind::Not | Kind::Unit, Last::Operator | Last::Other) => Last::Prefix,
            (_, Last::Prefix) => return false,
            (Kind::Compares | Kind::Bar | Kind::Unknown, _) => Last::Other,
            (_, Last::Operator) => return false,
            (Kind::Closes, _) => Last::Number,
            (Kind::Between, _) => Last::Operator,
            (Kind::Behind, _) => Last::Other,
        };
        if is_blank || matches!(kind, Kind::Digit | Kind::Unknown) {
            is_formula |= has_operator;
            has_value = true;
        } else if matches!(
            kind,
            Kind::Sign | Kind::Between | Kind::Compares | Kind::Bar
        ) || sign == '%'
        {
            has_operator = has_value;
        }
    }
    is_formula && last != Last::Prefix
}
