//! Letters and signs that Adobe keeps in Unicode's private use area.
//!
//! The `oneoldstyle` of its glyph list is U+F731, `Asmall` is U+F761, and the
//! top of a tall bracket, `bracketlefttp`, U+F8EE. Only their fonts say what
//! they look like. So a year in old-style digits came out as four empty boxes,
//! and a page of such numbers counted as one that was not decoded. Unicode has
//! a character for nearly all of them.

use super::ToUnicodeCMap;
use std::collections::BTreeSet;

/// U+F638 to `dotlessj` (U+F6BE), of which the glyph list has the last alone:
/// digits and signs of other widths and heights, small capitals with accents,
/// and brackets and dashes that stand as high as capitals. FontForge's
/// `adobes_pua_alts` names them.
const SET_APART: &str = "0023456789%0123456789₡€ƒ#£¥$¢0123456789,.0123456789,.\
    ăāąǽćčĉċďđĕěėēŋęğĝģġħĥĭĳīįĩĵķĺľļŀńňņŏőōǿŕřŗśşŝșŧťțŭűūųůũẃŵẅẁŷỳźżi()[]{}¡¿«»‹›-–—·ȷ";

/// `onefitted` (U+F6DC) to `Zcaronsmall` (U+F6FF). There is no character for
/// `rupiah`, the second.
const STYLED: &str = "1\u{F6DD}—¢¢,,$$--..abdeilmorst˘ˇˆ˙˝łœ˛˚š˜ž";

/// `copyrightserif` (U+F6D9) to `trademarkserif` (U+F6DB).
const MARKS: &str = "©®™";

/// `arrowvertex` (U+F8E6) to `bracerightbt` (U+F8FE).
const PIECES: &str = "⏐⎯®©™⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪⎮⎞⎟⎠⎤⎥⎦⎫⎬⎭";

/// The character for one of a row that begins at `first`.
fn of_row(row: &str, first: char, ch: char) -> Option<char> {
    let at = u32::from(ch).checked_sub(u32::from(first))?;
    row.chars().nth(at as usize)
}

/// The letter, digit or sign that one of an expert font stands for. A small
/// capital stands for a lower-case letter, because that is what it is set for.
pub(crate) fn expert_letter(ch: char) -> Option<char> {
    match ch {
        '\u{F638}'..='\u{F6BE}' => of_row(SET_APART, '\u{F638}', ch),
        '\u{F6DC}'..='\u{F6FF}' => of_row(STYLED, '\u{F6DC}', ch).filter(|&letter| letter != ch),
        // From `exclamsmall` on they are where Latin-1 has them, 0xF700 further on.
        '\u{F721}'
        | '\u{F724}'
        | '\u{F726}'
        | '\u{F730}'..='\u{F739}'
        | '\u{F73F}'
        | '\u{F760}'..='\u{F77A}'
        | '\u{F7A1}'
        | '\u{F7A2}'
        | '\u{F7A8}'
        | '\u{F7AF}'
        | '\u{F7B4}'
        | '\u{F7B8}'
        | '\u{F7BF}'
        | '\u{F7E0}'..='\u{F7F6}'
        | '\u{F7F8}'..='\u{F7FF}' => char::from_u32(u32::from(ch) - 0xF700),
        _ => None,
    }
}

/// The character for a piece of a tall bracket or for a mark like `©`. Any
/// other is left as it is.
pub(crate) fn standard_sign(ch: char) -> char {
    let marks = of_row(MARKS, '\u{F6D9}', ch);
    marks
        .or_else(|| of_row(PIECES, '\u{F8E6}', ch))
        .unwrap_or(ch)
}

fn is_private(ch: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&ch)
}

/// The private characters among those of a range of codes.
fn private_ones(&(first, last, base): &(u16, u16, u32)) -> impl Iterator<Item = char> {
    let end = base.saturating_add(u32::from(last.saturating_sub(first)));
    (base.max(0xE000)..=end.min(0xF8FF)).filter_map(char::from_u32)
}

impl ToUnicodeCMap {
    fn has_ordinary_letters(&self) -> bool {
        let of_ranges = self
            .ranges
            .iter()
            .filter_map(|range| char::from_u32(range.2));
        let of_texts = self.char_map.values().flat_map(|text| text.chars());
        of_ranges.chain(of_texts).any(char::is_alphanumeric)
    }

    /// Gives the letters of an expert font their characters.
    ///
    /// A font of icons has them at codes of its own choice in the same area. So
    /// all private characters of a map have to be Adobe's, and there have to be
    /// two of them, or ordinary letters and digits beside a single one.
    pub(super) fn read_expert_letters(&mut self) {
        let mut found = BTreeSet::new();
        let mut is_expert = |ch: char| {
            found.insert(ch);
            expert_letter(ch).is_some()
        };
        let mut texts = self.char_map.values().flat_map(|text| text.chars());
        let all = texts.all(|ch| !is_private(ch) || is_expert(ch))
            && self.ranges.iter().flat_map(private_ones).all(is_expert);
        let are_enough = found.len() > 1 || found.len() == 1 && self.has_ordinary_letters();
        if !all || !are_enough {
            return;
        }
        for text in self.char_map.values_mut() {
            *text = text
                .chars()
                .map(|ch| expert_letter(ch).unwrap_or(ch))
                .collect();
        }
        // The letters of a range do not have to stand side by side in Unicode.
        for range in std::mem::take(&mut self.ranges) {
            if private_ones(&range).next().is_none() {
                self.ranges.push(range);
                continue;
            }
            let letters = private_ones(&range).filter_map(expert_letter);
            for (code, letter) in (range.0..=range.1).zip(letters) {
                self.char_map.entry(code).or_insert_with(|| letter.into());
            }
        }
    }
}

#[cfg(test)]
mod tests;
