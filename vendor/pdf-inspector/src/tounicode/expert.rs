//! Letters and signs that Adobe keeps in Unicode's private use area.
//!
//! The `oneoldstyle` of its glyph list is U+F731, `Asmall` is U+F761, and the
//! top of a tall bracket, `bracketlefttp`, U+F8EE. Only their fonts say what
//! they look like. So a year in old-style digits came out as four empty boxes,
//! and a page of such numbers counted as one that was not decoded. Unicode has
//! a character for nearly all of them.

use super::ToUnicodeCMap;
use crate::text_quality::is_private_use_char;
use crate::types::FontEncodingMap;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// U+F638 to `dotlessj` (U+F6BE), of which the glyph list has the last alone:
/// digits and signs of other widths and heights, small capitals with accents,
/// and brackets and dashes that stand as high as capitals. FontForge's
/// `adobes_pua_alts` names them. The first is a zero with a stroke. The next
/// ones are 0 and 2 to 9 as wide as they look: their 1 is `onefitted`, U+F6DC.
const SET_APART: &str = "0023456789%0123456789₡€ƒ#£¥$¢0123456789,.0123456789,.\
    ăāąǽćčĉċďđĕěėēŋęğĝģġħĥĭĳīįĩĵķĺľļŀńňņŏőōǿŕřŗśşŝșŧťțŭűūųůũẃŵẅẁŷỳźżi()[]{}¡¿«»‹›-–—·ȷ";

/// `copyrightserif` (U+F6D9) to `Zcaronsmall` (U+F6FF). Unicode has nothing
/// for `rupiah` (U+F6DD).
const STYLED: &str = "©®™1\u{F6DD}—¢¢,,$$--..abdeilmorst˘ˇˆ˙˝łœ˛˚š˜ž";

/// `radicalex` (U+F8E5), for which Unicode has nothing, to `bracerightbt`
/// (U+F8FE).
const PIECES: &str = "\u{F8E5}⏐⎯®©™⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪⎮⎞⎟⎠⎤⎥⎦⎫⎬⎭";

/// The letter, digit or sign that one of Adobe's private characters stands
/// for, or the character itself where Unicode has no other for it. A small
/// capital stands for a lower-case letter, because that is what it is set for.
pub(crate) fn expert_letter(ch: char) -> Option<char> {
    let (row, first) = match ch {
        '\u{F638}'..='\u{F6BE}' => (SET_APART, '\u{F638}'),
        '\u{F6D9}'..='\u{F6FF}' => (STYLED, '\u{F6D9}'),
        '\u{F8E5}'..='\u{F8FE}' => (PIECES, '\u{F8E5}'),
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
        | '\u{F7F8}'..='\u{F7FF}' => return char::from_u32(u32::from(ch) - 0xF700),
        // `LL`, `ll` and the accents of capital letters.
        '\u{F6BF}'..='\u{F6D8}' => return Some(ch),
        _ => return None,
    };
    row.chars().nth((u32::from(ch) - u32::from(first)) as usize)
}

/// Where Unicode has letters and digits: the first and the last of each row
/// without a gap.
static ORDINARY: LazyLock<Vec<(u32, u32)>> = LazyLock::new(|| {
    let mut rows = Vec::<(u32, u32)>::new();
    for ch in ('\0'..=char::MAX).filter(|ch| ch.is_alphanumeric()) {
        let code = u32::from(ch);
        match rows.last_mut() {
            Some((_, last)) if *last + 1 == code => *last = code,
            _ => rows.push((code, code)),
        }
    }
    rows
});

/// Whether the private characters of a font are Adobe's.
///
/// A font of icons has them at codes of its own choice in the same area. So all
/// of them have to be Adobe's, and there have to be two, or ordinary letters
/// and digits beside a single one.
fn are_adobes(mut private: impl Iterator<Item = char>, has_letters: impl FnOnce() -> bool) -> bool {
    let mut found = BTreeSet::new();
    let all = private.all(|ch| {
        found.insert(ch);
        expert_letter(ch).is_some()
    });
    all && (found.len() > 1 || found.len() == 1 && has_letters())
}

/// Gives the letters that an encoding names by their codes (`uniF731`) their
/// characters. The names of the glyph list have theirs.
pub(crate) fn read_expert_names(mut encoding: FontEncodingMap) -> FontEncodingMap {
    let letters = || encoding.values().copied();
    if are_adobes(letters().filter(|&ch| is_private_use_char(ch)), || {
        letters().any(char::is_alphanumeric)
    }) {
        for ch in encoding.values_mut() {
            *ch = expert_letter(*ch).unwrap_or(*ch);
        }
    }
    encoding
}

/// The characters of a range of codes.
fn all_of(&(first, last, base): &(u16, u16, u32)) -> std::ops::RangeInclusive<u32> {
    base..=base.saturating_add(u32::from(last.saturating_sub(first)))
}

/// The private ones among them.
fn private_ones(range: &(u16, u16, u32)) -> impl Iterator<Item = char> {
    let all = all_of(range);
    [
        (0xE000, 0xF8FF),
        (0xF_0000, 0xF_FFFD),
        (0x10_0000, 0x10_FFFD),
    ]
    .into_iter()
    .flat_map(move |(first, last)| *all.start().max(&first)..=*all.end().min(&last))
    .filter_map(char::from_u32)
}

impl ToUnicodeCMap {
    fn has_ordinary_letters(&self) -> bool {
        let mut of_texts = self.char_map.values().flat_map(|text| text.chars());
        of_texts.any(char::is_alphanumeric)
            || self.ranges.iter().map(all_of).any(|range| {
                let next = ORDINARY.partition_point(|(_, last)| last < range.start());
                ORDINARY
                    .get(next)
                    .is_some_and(|(first, _)| first <= range.end())
            })
    }

    /// Gives the letters of an expert font their characters.
    pub(super) fn read_expert_letters(&mut self) {
        let of_texts = self.char_map.values().flat_map(|text| text.chars());
        let private = of_texts
            .filter(|&ch| is_private_use_char(ch))
            .chain(self.ranges.iter().flat_map(private_ones));
        if !are_adobes(private, || self.has_ordinary_letters()) {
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
