//! Which words of digits and signs are formulas.

use super::is_private_use_char;

/// What a sign is for in a formula.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Opens,
    Closes,
    /// A digit, `½`, `²` or `∞`.
    Digit,
    /// A line or dots: a blank to fill in, or between the digits of a number.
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
            _ if is_digit(sign) => Self::Digit,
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
/// Brackets, bars and quotes around a value.
const OPENS: [char; 14] = [
    '(', '[', '{', '|', '‖', '\'', '’', '‘', '‚', '`', '“', '„', '«', '_',
];
const CLOSES: [char; 13] = [
    ')', ']', '}', '|', '‖', '\'', '’', '‘', '`', '“', '”', '»', '_',
];
const STOPS: [char; 5] = [',', '.', ';', ':', '…'];

/// Whether digits and signs are a formula (`5!*3+2%4=2`, `1+~!2`,
/// `1≤2²+3*4^5`), what a line has of one (`2*3^4+`), or a value with a few marks
/// of footnotes (`0.45*#&`, `5!*#`). In a formula every number and every
/// operator is where one can stand, and an operator stands between two values:
/// signs around a single number (`!+0#`) are none. It may be set in quotes,
/// stars, accents or dollars, as in Markdown and TeX. A quote within it makes it
/// none: the codes of a font without a map often begin with `!"#`.
pub(super) fn is_formula(word: &str) -> bool {
    let word = without_escapes(word);
    let mut word = word.trim_matches([
        '(', ')', '[', ']', ',', '.', ';', ':', '“', '”', '„', '«', '»',
    ]);
    for quote in ["\"", "$", "**", "*"] {
        let quoted = word
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote));
        word = quoted.unwrap_or(word);
    }
    if is_value(word) {
        return true;
    }
    for _ in 0..3 {
        word = word.strip_suffix(MARKS).unwrap_or(word);
    }
    has_operator_between_values(word)
}

/// TeX and Markdown have a `\` in front of a sign.
fn without_escapes(word: &str) -> String {
    let mut signs = word.chars().peekable();
    let mut plain = String::new();
    while let Some(sign) = signs.next() {
        if sign != '\\' || !signs.peek().is_none_or(char::is_ascii_punctuation) {
            plain.push(sign);
        }
    }
    plain
}

/// Whether this is one number with what can stand in front of it (`<=-$5`) and
/// behind it (`5!`, `5%`, `65+`), and with marks of footnotes. Brackets and bars
/// may be around it.
fn is_value(word: &str) -> bool {
    let fronts: [&dyn Fn(char) -> bool; 5] = [
        &|sign| "<>≤≥~≈≠".contains(sign),
        &|sign| sign == '=',
        &is_plus_or_minus,
        &|sign| "$#".contains(sign) || is_unit(sign),
        &is_plus_or_minus,
    ];
    let mut rest = word.trim_start_matches(OPENS);
    for front in fronts {
        rest = rest.strip_prefix(front).unwrap_or(rest);
        rest = rest.trim_start_matches(OPENS);
    }
    let front = &word[..word.len() - rest.len()];
    let signs = front.matches(is_plus_or_minus).count();
    if signs > 1 {
        return false;
    }
    rest = without_end(rest);
    for _ in 0..3 {
        rest = rest.strip_suffix(MARKS).unwrap_or(rest);
    }
    rest = without_end(rest);
    // Behind it is a sign, if none is in front, or a unit and `!`.
    let signed = rest.strip_suffix(is_plus_or_minus).filter(|_| signs == 0);
    rest = signed.unwrap_or_else(|| {
        let factorial = rest.strip_suffix("!!").or(rest.strip_suffix('!'));
        let value = factorial.unwrap_or(rest);
        let behind = |sign| "$%?".contains(sign) || is_unit(sign);
        value.strip_suffix(behind).unwrap_or(value)
    });
    rest = rest.trim_end_matches(CLOSES);
    // `.5` and `5.` are numbers. Between two digits is one separator at most.
    rest = rest.strip_prefix('.').unwrap_or(rest);
    rest = rest.strip_suffix('.').unwrap_or(rest);
    rest.split(['.', ',', ':', '\'', '’', '_'])
        .all(|digits| !digits.is_empty() && digits.chars().all(is_digit))
}

/// Without the brackets at its end and the stops in them and behind them.
fn without_end(word: &str) -> &str {
    let word = word.trim_end_matches(STOPS).trim_end_matches(CLOSES);
    word.trim_end_matches(STOPS)
}

fn is_digit(sign: char) -> bool {
    sign.is_numeric() || sign == '∞'
}

fn is_plus_or_minus(sign: char) -> bool {
    "+-−–±".contains(sign)
}

/// Whether a sign beyond ASCII can be a unit: `€5`, `▲5`, `5°`, `5℃`.
fn is_unit(sign: char) -> bool {
    let is_known = sign != char::REPLACEMENT_CHARACTER && !is_private_use_char(sign);
    is_known && !sign.is_ascii() && !is_digit(sign) && !is_plus_or_minus(sign)
}

fn has_operator_between_values(word: &str) -> bool {
    let word = word.trim_start_matches(['*', '&', '×', '÷', '·', '•']);
    let mut signs = word.chars().peekable();
    let (mut last, mut before) = (Last::Operator, None);
    let (mut has_value, mut has_operator, mut is_formula) = (false, false, false);
    let mut has_number = false;
    while let Some(sign) = signs.next() {
        let sign_before = before.replace(sign);
        // `**` and `&&` are one operator each, and so is `+/-`.
        let goes_on = (sign_before, sign) == (Some('+'), '/')
            && matches!(signs.peek(), Some('-' | '–' | '−'));
        if sign_before == Some(sign) || goes_on {
            continue;
        }
        let Some(kind) = Kind::of(sign) else {
            return false;
        };
        let was_opened = sign_before.and_then(Kind::of) == Some(Kind::Opens);
        // A blank to fill in is a line, some dots or an empty pair of brackets.
        let is_line = kind == Kind::Dot && (sign != '.' || signs.peek() == Some(&'.'));
        let is_blank = last == Last::Operator && (is_line || kind == Kind::Closes && was_opened);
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
        has_number |= kind == Kind::Digit;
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
    is_formula && has_number && last != Last::Prefix
}
