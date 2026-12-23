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
    // Beside an edge that is no number there is no width to go by, and the
    // lines decide.
    let is_gutter: Vec<bool> = by_right
        .iter()
        .zip(reach.iter().skip(1))
        .map(|(&run, reach)| reach - boxes[run].r)
        .map(|width| width >= MIN_GUTTER || width.is_nan())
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

    /// The rule as it reads, which is also how it was written before every
    /// run was looked at once: every cut is tried with every run on both
    /// sides of it, and what is right of the first that parts two groups is
    /// cut again.
    fn regions(runs: &[usize], boxes: &[doc::BoundingBox]) -> Option<Vec<Vec<usize>>> {
        let mut by_right = runs.to_vec();
        by_right.sort_by(|left, right| boxes[*left].r.total_cmp(&boxes[*right].r));
        for cut in 1..by_right.len() {
            let gutter_left = boxes[by_right[cut - 1]].r;
            let gutter_right = by_right[cut..]
                .iter()
                .map(|run| boxes[*run].l)
                .fold(f64::MAX, f64::min);
            if gutter_right - gutter_left < MIN_GUTTER {
                continue;
            }
            let (left, right) = by_right.split_at(cut);
            if !alternate(left, right, boxes) && !alternate(right, left, boxes) {
                continue;
            }
            let in_order = |side: &[usize]| -> Vec<usize> {
                runs.iter()
                    .copied()
                    .filter(|run| side.contains(run))
                    .collect()
            };
            let mut groups = vec![in_order(left)];
            let rest = in_order(right);
            match regions(&rest, boxes) {
                Some(more) => groups.extend(more),
                None => groups.push(rest),
            }
            return Some(groups);
        }
        None
    }

    /// Whether some run of `inner` sits strictly between two runs of `outer`
    /// on the page: below one and above another.
    fn alternate(inner: &[usize], outer: &[usize], boxes: &[doc::BoundingBox]) -> bool {
        let centre = |run: usize| f64::midpoint(boxes[run].b, boxes[run].t);
        inner.iter().any(|&run| {
            let y = centre(run);
            outer
                .iter()
                .any(|&other| centre(other) > y + LINE_SEPARATION)
                && outer
                    .iter()
                    .any(|&other| centre(other) < y - LINE_SEPARATION)
        })
    }

    /// The groups of [`regions`], as the group each run is in.
    fn the_slow_way(boxes: &[doc::BoundingBox]) -> Option<Vec<usize>> {
        let runs: Vec<usize> = (0..boxes.len()).collect();
        let groups = regions(&runs, boxes)?;
        let mut sides = vec![usize::MAX; boxes.len()];
        for (side, group) in groups.iter().enumerate() {
            for run in group {
                sides[*run] = side;
            }
        }
        Some(sides)
    }

    #[test]
    fn every_cut_is_judged_as_it_would_be_on_its_own() {
        // Places on a coarse grid, so that edges and heights meet exactly,
        // and gaps and lines are just wide enough and just not. One place in
        // forty is no number, or beyond every number.
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut below = |limit: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            u32::try_from(seed % 1_000_003 % limit).expect("a small number")
        };
        let mut groups = [0; 8];
        let mut without_an_edge = 0;
        for _ in 0..100_000 {
            let runs: Vec<doc::BoundingBox> = (0..8)
                .map(|_| {
                    let left = 20.0 * f64::from(below(4)) + 2.0 * f64::from(below(3));
                    let right = left + 8.0 + 2.0 * f64::from(below(5));
                    let height = 0.5 * f64::from(below(8));
                    let [left, right, height] =
                        [left, right, height].map(|place| match below(120) {
                            0 => f64::NAN,
                            1 => f64::INFINITY,
                            2 => f64::NEG_INFINITY,
                            _ => place,
                        });
                    run(left, right, height)
                })
                .collect();
            let found = sides_of(&runs);
            assert_eq!(found, the_slow_way(&runs), "{runs:?}");
            if found.is_some() && runs.iter().any(|run| run.r.is_nan()) {
                without_an_edge += 1;
            }
            groups[found.map_or(0, |sides| sides.into_iter().max().unwrap_or(0))] += 1;
        }
        assert!(groups[..3].iter().all(|seen| *seen > 1_000), "{groups:?}");
        assert!(without_an_edge > 1_000, "{without_an_edge}");
    }

    #[test]
    fn beside_an_edge_that_is_no_number_the_lines_decide() {
        let (nan, nowhere) = (f64::NAN, f64::NEG_INFINITY);
        let between_the_lines_of_the_others = [
            run(0.0, 10.0, 0.0),
            run(0.0, nan, 20.0),
            run(50.0, nan, 10.0),
        ];
        let on_a_line_after_them = [
            run(0.0, 10.0, 0.0),
            run(0.0, nan, 20.0),
            run(50.0, nan, 40.0),
        ];
        // From an edge at infinity to another there is no width either.
        let between_them_from_infinity = [
            run(nowhere, nowhere, 0.0),
            run(nowhere, nowhere, 20.0),
            run(nowhere, 10.0, 10.0),
        ];
        for (runs, sides) in [
            (between_the_lines_of_the_others, Some(vec![0, 0, 1])),
            (on_a_line_after_them, None),
            (between_them_from_infinity, Some(vec![0, 0, 1])),
        ] {
            assert_eq!(the_slow_way(&runs), sides, "{runs:?}");
            assert_eq!(sides_of(&runs), sides, "{runs:?}");
        }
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
