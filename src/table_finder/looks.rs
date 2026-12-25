// SPDX-License-Identifier: Apache-2.0

//! How long one page may be looked at.
//!
//! Most of the finder goes over the texts and the lines of a page a few times.
//! In some places it looks at one of them for each of another: at the rules
//! for each name, at the grids for each grid. On a page made to be slow those
//! looks multiply, so they are counted, and a page that uses them up is given
//! up on. One number holds for all of them, so that no two of them can
//! multiply past it.

use std::cell::Cell;

/// The most looks that the lines of a page may take, and that its texts may
/// take after them. The busiest of the 37,700 pages this was measured on takes
/// 4,641,248.
const MOST_LOOKS: usize = 30_000_000;

/// The most places that all grids of a page may have together which are made
/// while it is looked at. Each of them takes memory, however empty it is. The
/// most on a page of those is 16,360.
const MOST_PLACES: usize = 200_000;

/// How many looks it is worth to read a text: to find its line, to take its
/// words apart and to write down what it says.
pub(super) const READING: usize = 50;

/// What is left of the looks of a page.
#[derive(Debug)]
pub(super) struct Looks {
    /// How many there are when none are taken.
    most: usize,
    /// None once more were wanted than there were.
    left: Cell<Option<usize>>,
    /// How many places the grids that are still to be made may have.
    places: Cell<usize>,
}

impl Default for Looks {
    fn default() -> Self {
        Self::of(MOST_LOOKS)
    }
}

impl Looks {
    /// This many looks.
    pub(super) fn of(most: usize) -> Self {
        Self {
            most,
            left: Cell::new(Some(most)),
            places: Cell::new(MOST_PLACES),
        }
    }

    /// Takes some of those that are left. Says whether there were as many; if
    /// not, there are none from then on.
    pub(super) fn take(&self, looks: usize) -> bool {
        let left = self.left.get().and_then(|left| left.checked_sub(looks));
        self.left.set(left);
        left.is_some()
    }

    /// Takes the places of a grid that is to be made. A page with too many has
    /// no looks left either.
    pub(super) fn take_places(&self, places: usize) -> bool {
        match self.places.get().checked_sub(places) {
            Some(left) => self.places.set(left),
            None => self.left.set(None),
        }
        self.take(places)
    }

    /// Whether more were wanted than there were.
    pub(super) fn are_spent(&self) -> bool {
        self.left.get().is_none()
    }

    /// Gives a page all of its looks again.
    pub(super) fn renew(&self) {
        self.left.set(Some(self.most));
        self.places.set(MOST_PLACES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_there_until_more_are_wanted_than_there_are() {
        let looks = Looks::default();
        assert!(looks.take(MOST_LOOKS - 1) && looks.take(1) && looks.take(0));
        assert!(!looks.are_spent());
        assert!(!looks.take(1) && looks.are_spent());
        assert!(!looks.take(0), "none from then on");
        looks.renew();
        assert!(!looks.are_spent() && looks.take(MOST_LOOKS));
    }

    #[test]
    fn a_page_with_too_many_places_has_no_looks_either() {
        let looks = Looks::default();
        assert!(looks.take_places(MOST_PLACES) && looks.take(1));
        assert!(!looks.take_places(1) && looks.are_spent());
        looks.renew();
        assert!(looks.take_places(MOST_PLACES));
        // The places are looked at as well.
        looks.renew();
        assert!(looks.take(MOST_LOOKS - 5) && !looks.take_places(6));
    }
}
