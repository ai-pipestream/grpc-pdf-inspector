//! How far apart two runs of text can be and still say one word.

/// The widest gap inside a word, in parts of the size of its letters, between
/// a run that ends like `last` and one that begins like `next`. A wider one is
/// a space.
///
/// Character and word spacing move letters apart without a space between them,
/// so two small letters, which are likely from one word, may stand further
/// apart than others, and a mark that closes further still.
pub(crate) fn widest_in_a_word(last: &str, next: &str) -> f32 {
    let last = last.trim_end().chars().next_back();
    match next.trim_start().chars().next() {
        Some('.' | ',' | ';' | ')' | ']' | '}') => 0.25,
        Some(next) if next.is_lowercase() && last.is_some_and(char::is_lowercase) => 0.13,
        _ => 0.08,
    }
}

#[cfg(test)]
mod tests {
    use super::widest_in_a_word;

    #[test]
    fn what_meets_says_how_wide_a_gap_in_a_word_can_be() {
        for (last, next, widest) in [
            ("wor", "ds", 0.13),
            ("wor ", " ds", 0.13),
            ("Wor", "Ds", 0.08),
            ("WOR", "ds", 0.08),
            ("wor", "2", 0.08),
            ("", "ds", 0.08),
            ("wor", "", 0.08),
            ("WOR", ", and", 0.25),
            ("(2", ")", 0.25),
        ] {
            assert_eq!(widest_in_a_word(last, next), widest, "{last}|{next}");
        }
    }
}
