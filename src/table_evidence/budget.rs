// SPDX-License-Identifier: Apache-2.0

//! How long one page may be looked at.
//!
//! Most of what is measured here looks at a run or a rule once, which costs
//! less than reading it from the file did. The rest looks again: down the
//! rows below every gap, into every box the rules close, at the cells and
//! the rules around every candidate. On a page drawn to be slow those looks
//! multiply, so they are counted, and a page that uses them up is given up
//! on. One number holds for all of them, so that no two of them can multiply
//! past it.

/// The most text a page may hold and still be judged, in bytes. What is made
/// of it here takes some forty times the memory.
pub(super) const MAX_TEXT: usize = 1 << 20;

/// The most looks one page may take. The busiest of the 35,980 pages this was
/// fitted to and checked on takes under 150,000, and a sheet of 50,000 cells
/// closed by rules a million and a half.
pub(super) const MAX_LOOKS: usize = 2_000_000;

/// The page holds more than may be looked at, so whether it has a table is
/// not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooCrowded;

impl std::fmt::Display for TooCrowded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the page is too crowded to judge")
    }
}

impl std::error::Error for TooCrowded {}

/// What is left of one page's looks.
pub(super) struct Budget {
    looks: usize,
}

impl Budget {
    /// The budget of a page with `text` bytes of text.
    pub(super) const fn of_page(text: usize) -> Result<Self, TooCrowded> {
        if text > MAX_TEXT {
            return Err(TooCrowded);
        }
        Ok(Self { looks: MAX_LOOKS })
    }

    /// Take `looks` off what is left, or give the page up.
    pub(super) fn spend(&mut self, looks: usize) -> Result<(), TooCrowded> {
        self.looks = self.looks.checked_sub(looks).ok_or(TooCrowded)?;
        Ok(())
    }
}

/// What `look` finds with a whole budget, and how many looks it takes.
#[cfg(test)]
pub(super) fn counted<T>(look: impl FnOnce(&mut Budget) -> Result<T, TooCrowded>) -> (T, usize) {
    let mut budget = Budget { looks: MAX_LOOKS };
    let found = look(&mut budget).expect("no more than a page may take");
    (found, MAX_LOOKS - budget.looks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_is_spent_to_the_last_look_and_no_further() {
        assert!(Budget::of_page(MAX_TEXT + 1).is_err());
        let mut budget = Budget::of_page(MAX_TEXT).expect("as much text as a page may hold");
        assert_eq!(budget.spend(MAX_LOOKS - 1), Ok(()));
        assert_eq!(budget.spend(2), Err(TooCrowded));
        assert_eq!(budget.spend(1), Ok(()));
        assert_eq!(budget.spend(1), Err(TooCrowded));
    }
}
