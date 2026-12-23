// SPDX-License-Identifier: Apache-2.0

//! Telling apart what is set side by side.
//!
//! A line of a page can hold a run in each of its columns, so a block can
//! have about as many gutters as it has runs. Everything here is looked at
//! once or kept sorted, and nothing is gone through again for every gutter.

use std::collections::BTreeSet;

use crate::proto::ai::pipestream::document::v1 as doc;

/// How wide a gap between two groups of a block's runs must be, in points,
/// before it is a gutter between two blocks set side by side rather than
/// the space between two words.
const MIN_GUTTER: f64 = 6.0;

/// How far one run's centre must sit above another's, in points, before the
/// two are on different lines of the page.
const LINE_SEPARATION: f64 = 1.0;

/// Which of the groups that sit side by side each run is in, counted from
/// the left, given the boxes of one block's runs; `None` when they are one
/// group.
///
/// Sorted by their right edges, the runs left of a gutter are a prefix and
/// the runs right of it are the rest, so every cut of that order is tried
/// and the leftmost gutter wins. What is right of it is cut again for a
/// third column. A gutter parts two groups only when their lines alternate.
pub(super) fn sides(boxes: &[&doc::BoundingBox]) -> Option<Vec<usize>> {
    let mut by_right: Vec<usize> = (0..boxes.len()).collect();
    by_right.sort_by(|left, right| boxes[*left].r.total_cmp(&boxes[*right].r));
    // How far left anything reaches from each place in that order on.
    let mut leftmost = f64::MAX;
    let mut reach: Vec<f64> = by_right
        .iter()
        .rev()
        .map(|&run| {
            leftmost = leftmost.min(boxes[run].l);
            leftmost
        })
        .collect();
    reach.reverse();
    let is_gutter: Vec<bool> = by_right
        .iter()
        .zip(reach.iter().skip(1))
        .map(|(&run, reach)| reach - boxes[run].r >= MIN_GUTTER)
        .collect();
    if !is_gutter.contains(&true) {
        return None;
    }

    let lines = Lines::of(boxes);
    let mut left = BTreeSet::new();
    let mut right: BTreeSet<usize> = lines.places.iter().copied().flatten().collect();
    let mut sides = vec![0; boxes.len()];
    let mut side = 0;
    for (cut, &run) in by_right.iter().enumerate() {
        sides[run] = side;
        if let Some(place) = lines.places[run] {
            right.remove(&place);
            left.insert(place);
        }
        if is_gutter.get(cut) == Some(&true)
            && (lines.alternate(&left, &right) || lines.alternate(&right, &left))
        {
            side += 1;
            left.clear();
        }
    }
    (side > 0).then_some(sides)
}

/// How high up the page each run sits.
struct Lines {
    /// The middles of the runs, in ascending order.
    heights: Vec<f64>,
    /// Where each run's middle is among them. A run placed nowhere has none
    /// and is neither above nor below any other.
    places: Vec<Option<usize>>,
}

impl Lines {
    fn of(boxes: &[&doc::BoundingBox]) -> Self {
        let middle = |run: usize| f64::midpoint(boxes[run].b, boxes[run].t);
        let mut placed: Vec<usize> = (0..boxes.len())
            .filter(|run| !middle(*run).is_nan())
            .collect();
        placed.sort_by(|left, right| middle(*left).total_cmp(&middle(*right)));
        let mut places = vec![None; boxes.len()];
        for (place, &run) in placed.iter().enumerate() {
            places[run] = Some(place);
        }
        Self {
            heights: placed.into_iter().map(middle).collect(),
            places,
        }
    }

    /// Whether some run of `inner` sits strictly between two runs of
    /// `outer` on the page: below one and above another.
    fn alternate(&self, inner: &BTreeSet<usize>, outer: &BTreeSet<usize>) -> bool {
        let (Some(&lowest), Some(&highest)) = (outer.first(), outer.last()) else {
            return false;
        };
        let (lowest, highest) = (self.heights[lowest], self.heights[highest]);
        let from = self
            .heights
            .partition_point(|y| y - LINE_SEPARATION <= lowest);
        let to = self
            .heights
            .partition_point(|y| highest > y + LINE_SEPARATION);
        from < to && inner.range(from..to).next().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A run from `l` to `r` whose middle is at `y`.
    fn run(l: f64, r: f64, y: f64) -> doc::BoundingBox {
        doc::BoundingBox {
            l,
            r,
            b: y - 5.0,
            t: y + 5.0,
            ..doc::BoundingBox::default()
        }
    }

    fn sides_of(runs: &[doc::BoundingBox]) -> Option<Vec<usize>> {
        sides(&runs.iter().collect::<Vec<_>>())
    }

    /// The same groups as the rule reads: every cut is tried with every run
    /// on both sides of it, and what is right of the first that parts two
    /// groups is cut again.
    fn the_slow_way(runs: &[doc::BoundingBox]) -> Option<Vec<usize>> {
        let middle = |run: &usize| f64::midpoint(runs[*run].b, runs[*run].t);
        let alternate = |inner: &[usize], outer: &[usize]| {
            inner.iter().any(|run| {
                let y = middle(run);
                outer
                    .iter()
                    .any(|other| middle(other) > y + LINE_SEPARATION)
                    && outer
                        .iter()
                        .any(|other| middle(other) < y - LINE_SEPARATION)
            })
        };
        let mut rest: Vec<usize> = (0..runs.len()).collect();
        rest.sort_by(|left, right| runs[*left].r.total_cmp(&runs[*right].r));
        let mut sides = vec![0; runs.len()];
        let mut side = 0;
        while let Some(cut) = (1..rest.len()).find(|&cut| {
            let (left, right) = rest.split_at(cut);
            let beyond = right
                .iter()
                .map(|run| runs[*run].l)
                .fold(f64::MAX, f64::min);
            beyond - runs[left[cut - 1]].r >= MIN_GUTTER
                && (alternate(left, right) || alternate(right, left))
        }) {
            rest.drain(..cut);
            side += 1;
            for run in &rest {
                sides[*run] = side;
            }
        }
        (side > 0).then_some(sides)
    }

    #[test]
    fn every_cut_is_judged_as_it_would_be_on_its_own() {
        // Places on a coarse grid, so that edges and heights meet exactly,
        // and gaps and lines are just wide enough and just not.
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut below = |limit: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            f64::from(u32::try_from(seed % 1_000_003 % limit).expect("a small number"))
        };
        let mut groups = [0; 4];
        for _ in 0..50_000 {
            let runs: Vec<doc::BoundingBox> = (0..8)
                .map(|_| {
                    let left = 20.0 * below(4) + 2.0 * below(3);
                    let height = if below(40) > 0.0 {
                        0.5 * below(8)
                    } else {
                        f64::NAN
                    };
                    run(left, left + 8.0 + 2.0 * below(5), height)
                })
                .collect();
            let found = sides_of(&runs);
            assert_eq!(found, the_slow_way(&runs), "{runs:?}");
            groups[found.map_or(0, |sides| sides.into_iter().max().unwrap_or(0))] += 1;
        }
        assert!(groups[..3].iter().all(|seen| *seen > 1_000), "{groups:?}");
    }

    #[test]
    fn as_many_gutters_as_runs_are_judged_in_one_pass() {
        let started = Instant::now();
        // Going down like stairs, no gutter parts two groups.
        let place = |index: u16| f64::from(index) * 20.0;
        let stairs: Vec<doc::BoundingBox> = (0..60_000)
            .map(|index| run(place(index), place(index) + 10.0, -place(index)))
            .collect();
        assert_eq!(sides_of(&stairs), None);
        // Of six hundred columns, every gutter does.
        let columns: Vec<doc::BoundingBox> = (0..60_000)
            .map(|index| {
                run(
                    place(index % 600),
                    place(index % 600) + 10.0,
                    place(index / 600),
                )
            })
            .collect();
        let sides = sides_of(&columns).expect("the columns are parted");
        assert!((0..60_000).all(|index| sides[index] == index % 600));
        let took = started.elapsed();
        assert!(took < Duration::from_secs(20), "{took:?}");
    }
}
