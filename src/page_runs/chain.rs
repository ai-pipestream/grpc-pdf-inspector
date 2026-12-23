// SPDX-License-Identifier: Apache-2.0

//! Following a block's letters from run to run.
//!
//! A block can be as many runs long as its page has: a table whose cells
//! came out as one paragraph, a justified page set letter by letter. The
//! chain is therefore followed in a loop. Followed by calls into calls, a
//! block of eight thousand runs was more than the stack of the thread it is
//! searched on could hold, and running out of stack ends the process and
//! every other call in it.

use std::collections::HashSet;

/// The most candidate runs one block's search may examine before it gives
/// up. A block the rendering has diverged from is answered with nothing
/// rather than with a page-sized backtracking search.
const SEARCH_BUDGET: usize = 2_000_000;

/// One stretch of one run's letters that a block took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// Which run.
    pub(super) run: usize,
    /// The first letter of the run the block took.
    pub(super) start: usize,
    /// How many letters it took from there.
    pub(super) len: usize,
}

/// A run on the chain being followed.
struct Link {
    piece: Piece,
    /// How many of the block's letters the runs before it took.
    offset: usize,
    /// How many runs have been tried as the one after it.
    tried: usize,
}

/// One block's search through its page's runs.
pub(super) struct Search<'a> {
    /// Each run's letters.
    letters: &'a [Vec<char>],
    /// How many of each run's letters earlier blocks took.
    claimed: &'a [usize],
    /// The block's letters.
    needle: &'a [char],
    /// How many more candidate runs the search may examine.
    budget: usize,
    /// The runs being followed.
    chain: Vec<Link>,
    /// Which of the page's runs are on it, so no run is taken twice.
    on_chain: &'a mut [bool],
    /// Continuations already shown to lead nowhere: the needle offset, the
    /// run and the letter of it the continuation started from.
    failed: HashSet<(usize, usize, usize)>,
}

impl<'a> Search<'a> {
    /// A search for `needle`, which has at least one letter. `on_chain`
    /// has a place for every run and none of them set, and is given back
    /// like that.
    pub(super) fn new(
        letters: &'a [Vec<char>],
        claimed: &'a [usize],
        on_chain: &'a mut [bool],
        needle: &'a [char],
    ) -> Self {
        Self {
            letters,
            claimed,
            needle,
            budget: SEARCH_BUDGET,
            chain: Vec::new(),
            on_chain,
            failed: HashSet::new(),
        }
    }

    /// The chain of runs whose letters, read in order, spell the block,
    /// looked for from the run at `cursor` on and then from the page's
    /// first.
    ///
    /// The first piece may begin inside its run, because the rendering
    /// drops list markers and folios that the run still carries; the last
    /// piece may end inside its run, because the rendering splits a line
    /// where the page did not. Every piece between takes a whole run.
    ///
    /// Runs are tried from their unclaimed beginning first, all of them,
    /// before any run is tried from the middle. A short block, a figure's
    /// one-word label, occurs inside some longer run of most pages by
    /// accident, and a match that starts there takes letters the run's
    /// own block needs later; the run that begins with the block is the
    /// one it came from.
    pub(super) fn starting_at(mut self, cursor: usize) -> Option<Vec<Piece>> {
        let count = self.letters.len();
        let cursor = cursor.min(count);
        for mid_run in [false, true] {
            for run in (cursor..count).chain(0..cursor) {
                let length = self.letters[run].len();
                let from = self.claimed[run];
                let starts = if mid_run {
                    from + 1..length
                } else {
                    from..(from + 1).min(length)
                };
                for start in starts {
                    self.budget = self.budget.checked_sub(1)?;
                    if self.letters[run][start] == self.needle[0] {
                        let found = self.follow(run, start);
                        self.let_go();
                        if found.is_some() {
                            return found;
                        }
                    }
                }
            }
        }
        None
    }

    /// The chain that begins with letter `start` of `run`, when there is
    /// one.
    ///
    /// The next run is looked for after the last one in page order first
    /// and before it second: the next line of a paragraph is a line or two
    /// further down the page, however many lines of the neighbouring
    /// column the extractor put between them. A continuation that failed
    /// once is not tried again from another path: a page of repeated
    /// tokens, a code listing or a formula, would otherwise be searched
    /// once per way of reaching each of them.
    fn follow(&mut self, run: usize, start: usize) -> Option<Vec<Piece>> {
        let (mut offset, mut run, mut start) = (0, run, start);
        loop {
            let available = &self.letters[run][start..];
            let rest = &self.needle[offset..];
            let mut piece = Piece {
                run,
                start,
                len: available.len(),
            };
            if rest.len() <= available.len() {
                if available.starts_with(rest) {
                    piece.len = rest.len();
                    let before = self.chain.iter().map(|link| link.piece);
                    return Some(before.chain([piece]).collect());
                }
            } else if rest.starts_with(available) && !self.failed.contains(&(offset, run, start)) {
                self.on_chain[run] = true;
                self.chain.push(Link {
                    piece,
                    offset,
                    tried: 0,
                });
            }
            (offset, run, start) = self.step()?;
        }
    }

    /// The next run to try, with the letter of it to start from and how
    /// many of the block's letters come before it. It is one more behind
    /// the last run of the chain. A run that has none left leads nowhere
    /// and is taken off, and the one before it gets its next try.
    fn step(&mut self) -> Option<(usize, usize, usize)> {
        let count = self.letters.len();
        while let Some(link) = self.chain.last_mut() {
            let Piece { run, start, len } = link.piece;
            let offset = link.offset + len;
            let after = count - run - 1;
            while link.tried < count - 1 {
                let candidate = if link.tried < after {
                    run + 1 + link.tried
                } else {
                    run - 1 - (link.tried - after)
                };
                link.tried += 1;
                self.budget = self.budget.checked_sub(1)?;
                let from = self.claimed[candidate];
                if self.letters[candidate].get(from) == Some(&self.needle[offset])
                    && !self.on_chain[candidate]
                {
                    return Some((offset, candidate, from));
                }
            }
            self.failed.insert((link.offset, run, start));
            self.on_chain[run] = false;
            self.chain.pop();
        }
        None
    }

    /// Take every run off the chain.
    fn let_go(&mut self) {
        for link in self.chain.drain(..) {
            self.on_chain[link.piece.run] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search as calls into calls, one for every run of the chain. It is
    /// the plainest way to say what is looked for, and needs a stack as deep
    /// as the block is long.
    struct Deep<'a> {
        letters: &'a [Vec<char>],
        claimed: &'a [usize],
        needle: &'a [char],
        used: Vec<usize>,
        failed: HashSet<(usize, usize, usize)>,
    }

    impl Deep<'_> {
        fn starting_at(mut self, cursor: usize) -> Option<Vec<Piece>> {
            let runs = (cursor..self.letters.len()).chain(0..cursor);
            let begin = runs.clone().map(|run| (run, self.claimed[run]));
            let within = runs.flat_map(|run| {
                (self.claimed[run] + 1..self.letters[run].len()).map(move |start| (run, start))
            });
            begin.chain(within).find_map(|(run, start)| {
                self.used = vec![run];
                self.extend(0, run, start)
            })
        }

        fn extend(&mut self, offset: usize, run: usize, start: usize) -> Option<Vec<Piece>> {
            let available = self.letters[run]
                .get(start..)
                .filter(|some| !some.is_empty())?;
            let rest = &self.needle[offset..];
            let len = available.len().min(rest.len());
            let piece = Piece { run, start, len };
            if available[..len] != rest[..len] || self.failed.contains(&(offset, run, start)) {
                return None;
            }
            if len == rest.len() {
                return Some(vec![piece]);
            }
            for next in (run + 1..self.letters.len()).chain((0..run).rev()) {
                if !self.used.contains(&next) {
                    self.used.push(next);
                    if let Some(tail) = self.extend(offset + len, next, self.claimed[next]) {
                        return Some([vec![piece], tail].concat());
                    }
                    self.used.pop();
                }
            }
            self.failed.insert((offset, run, start));
            None
        }
    }

    #[test]
    fn the_chain_is_the_one_that_calls_into_calls_find() {
        // Runs and blocks of two letters, so that a page has many ways to
        // spell a block and most of them end nowhere.
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % 1_000_003).expect("a small number") % limit
        };
        let (mut found, mut parted) = (0, 0);
        for _ in 0..20_000 {
            let letters: Vec<Vec<char>> = (0..=below(9))
                .map(|_| (0..below(4)).map(|_| ['a', 'b'][below(2)]).collect())
                .collect();
            let claimed: Vec<usize> = letters
                .iter()
                .map(|run| below(run.len() + 1).min(below(3)))
                .collect();
            let needle: Vec<char> = (0..=below(12)).map(|_| ['a', 'b'][below(2)]).collect();
            let cursor = below(letters.len() + 1);
            let deep = Deep {
                letters: &letters,
                claimed: &claimed,
                needle: &needle,
                used: Vec::new(),
                failed: HashSet::new(),
            };
            let mut on_chain = vec![false; letters.len()];
            let search = Search::new(&letters, &claimed, &mut on_chain, &needle);
            let chain = search.starting_at(cursor);
            assert_eq!(
                chain,
                deep.starting_at(cursor),
                "{needle:?} in {letters:?} {claimed:?}"
            );
            assert!(!on_chain.contains(&true), "a run is left on the chain");
            found += usize::from(chain.is_some());
            parted += usize::from(chain.is_some_and(|pieces| pieces.len() > 2));
        }
        assert!(
            found > 5_000 && found < 15_000 && parted > 1_500,
            "{found} found, {parted} of them long"
        );
    }

    #[test]
    fn a_block_as_long_as_its_page_needs_no_deeper_stack() {
        let runs = 100_000;
        let search = move || {
            let letters = vec![vec!['a', 'b']; runs];
            let mut on_chain = vec![false; runs];
            let needle = ['a', 'b'].repeat(runs);
            let search =
                Search::new(&letters, &vec![0; runs], &mut on_chain, &needle).starting_at(0);
            search.map_or(0, |pieces| pieces.len())
        };
        let thread = std::thread::Builder::new().stack_size(128 * 1024);
        let found = thread.spawn(search).expect("a thread").join();
        assert_eq!(found.expect("the search ends"), runs);
    }

    #[test]
    fn a_search_that_leads_nowhere_ends_and_takes_no_run() {
        // Every order of the runs spells all of the block but its end.
        let letters = vec![vec!['a']; 1_000];
        let needle = [vec!['a'; 999], vec!['b']].concat();
        let claimed = vec![0; letters.len()];
        let mut on_chain = vec![false; letters.len()];
        let mut search = Search::new(&letters, &claimed, &mut on_chain, &needle);
        assert_eq!(search.follow(0, 0), None);
        assert_eq!(search.budget, 0, "it is given up, not finished");
        search.let_go();
        let search = Search::new(&letters, &claimed, &mut on_chain, &needle);
        assert_eq!(search.starting_at(0), None);
        assert!(!on_chain.contains(&true), "a run is left on the chain");
    }
}
