// SPDX-License-Identifier: Apache-2.0

//! The rules a page draws, the cells they close around its text, and the
//! boxes both bound.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::rows::Row;
use super::{Bounds, Page};

/// The thickest rectangle still drawn as a rule, in points.
const RULE_THICKNESS: f32 = 2.6;

/// The shortest rule worth keeping, in points.
const MIN_RULE: f32 = 6.0;

/// How many rules are looked at on each side of a run for the one that
/// closes its cell, or between two runs for the one that parts them.
const RULES_LOOKED_AT: usize = 256;

/// The most rules a page may draw and still have its cells closed. Past it
/// the page is a drawing.
const MAX_RULES: usize = 3000;

/// A straight rule. `at` is where it sits, `from`..`to` how far it runs:
/// a level rule's height and its extent across the page, an upright one's
/// distance from the left and its extent up the page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rule {
    pub(super) at: f32,
    pub(super) from: f32,
    pub(super) to: f32,
}

/// The page's rules, each kind in ascending order of `at`.
pub(super) struct Rules {
    pub(super) level: Vec<Rule>,
    pub(super) upright: Vec<Rule>,
}

impl Rules {
    /// Count the rules in and around `bounds`: the level ones between the
    /// two heights of `reach`, the upright ones beside its rows.
    pub(super) fn around(&self, bounds: &Bounds, reach: (f32, f32), font: f32) -> Ruled {
        let width = bounds.right - bounds.left;
        let mut out = Ruled {
            level: 0,
            wide: 0,
            short: 0,
            upright: 0,
        };
        let first = self.level.partition_point(|rule| rule.at < reach.0);
        for rule in self.level[first..]
            .iter()
            .take_while(|rule| rule.at <= reach.1)
        {
            let over = rule.to.min(bounds.right) - rule.from.max(bounds.left);
            if over <= 0.0 {
                continue;
            }
            out.level += 1;
            if over >= 0.7 * width && rule.to - rule.from <= width + 60.0 {
                out.wide += 1;
            } else if rule.to - rule.from < 0.5 * width {
                out.short += 1;
            }
        }
        let first = self
            .upright
            .partition_point(|rule| rule.at <= bounds.left - 6.0);
        out.upright = self.upright[first..]
            .iter()
            .take_while(|rule| rule.at < bounds.right + 6.0)
            .filter(|rule| rule.from < bounds.top + 0.5 * font && rule.to > bounds.bottom)
            .count();
        out
    }
}

/// The rules in and around a box, counted.
pub(super) struct Ruled {
    pub(super) level: usize,
    /// Level rules about as wide as the box.
    pub(super) wide: usize,
    /// Level rules under half its width.
    pub(super) short: usize,
    pub(super) upright: usize,
}

/// A cell the printed rules close around a run, with the rules that close
/// it: below, above, left, right. A side no upright rule closes ends where
/// the level rules end.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub(super) bounds: Bounds,
    below: usize,
    above: usize,
    before: Option<usize>,
    after: Option<usize>,
}

/// Whether an upright rule stands between `left` and `right` and runs from
/// `low` to `high`.
pub(super) fn crosses(upright: &[Rule], left: f32, right: f32, low: f32, high: f32) -> bool {
    let first = upright.partition_point(|rule| rule.at < left);
    upright[first..]
        .iter()
        .take(RULES_LOOKED_AT)
        .take_while(|rule| rule.at <= right)
        .any(|rule| rule.from <= low && rule.to >= high)
}

/// The page's rules: thin rectangles, line segments, and the edges of the
/// rectangles large enough to be cells.
pub(super) fn rules_of(page: &Page<'_>) -> Rules {
    let mut level = Vec::new();
    let mut upright = Vec::new();
    let mut straight = |across: Extent, up: Extent, thickness: f32| {
        if up.length() <= thickness && across.length() >= MIN_RULE {
            level.push(across.at(up.middle()));
        } else if across.length() <= thickness && up.length() >= MIN_RULE {
            upright.push(up.at(across.middle()));
        } else {
            return false;
        }
        true
    };
    let mut boxes = Vec::new();
    for rect in page.rects {
        let across = Extent::of(rect.x, rect.x + rect.width);
        let up = Extent::of(rect.y, rect.y + rect.height);
        let (Some(across), Some(up)) = (across, up) else {
            continue;
        };
        if !straight(across, up, RULE_THICKNESS) && across.length() >= 10.0 && up.length() >= 5.0 {
            boxes.push((across, up));
        }
    }
    for line in page.lines {
        let across = Extent::of(line.x1, line.x2);
        let up = Extent::of(line.y1, line.y2);
        if let (Some(across), Some(up)) = (across, up) {
            straight(across, up, 1.0);
        }
    }
    for (across, up) in boxes {
        level.extend([up.from, up.to].map(|height| across.at(height)));
        upright.extend([across.from, across.to].map(|left| up.at(left)));
    }
    Rules {
        level: joined(level),
        upright: joined(upright),
    }
}

/// How far something runs along one side of the page.
#[derive(Clone, Copy)]
struct Extent {
    from: f32,
    to: f32,
}

impl Extent {
    /// From one end to the other, in whichever order they were drawn. A
    /// number too large for the file's reader is infinite here, and what
    /// ends there is on no page.
    fn of(a: f32, b: f32) -> Option<Self> {
        (a.is_finite() && b.is_finite()).then(|| Self {
            from: a.min(b),
            to: a.max(b),
        })
    }

    fn length(self) -> f32 {
        self.to - self.from
    }

    fn middle(self) -> f32 {
        f32::midpoint(self.from, self.to)
    }

    /// The rule that runs this far at `at`.
    const fn at(self, at: f32) -> Rule {
        Rule {
            at,
            from: self.from,
            to: self.to,
        }
    }
}

/// Join the pieces of a rule drawn cell by cell, and rules drawn twice.
fn joined(mut rules: Vec<Rule>) -> Vec<Rule> {
    rules.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out: Vec<Rule> = Vec::with_capacity(rules.len());
    let mut start = 0;
    while start < rules.len() {
        // The first rule is in its own band whatever it is compared with, so
        // every band takes at least one.
        let end = start
            + 1
            + rules[start + 1..]
                .iter()
                .take_while(|rule| rule.at - rules[start].at <= 1.2)
                .count();
        let band = &mut rules[start..end];
        band.sort_by(|a, b| a.from.total_cmp(&b.from));
        let first = out.len();
        for rule in band.iter() {
            match out[first..].last_mut() {
                Some(last) if rule.from - last.to <= 2.5 => last.to = last.to.max(rule.to),
                _ => out.push(*rule),
            }
        }
        start = end;
    }
    // Joining a band keeps its first height for every piece, so the order
    // by height is only as good as the bands are apart.
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// The cells the printed rules close around the page's runs.
pub(super) fn cells_of(rows: &[Row], rules: &Rules) -> Vec<Cell> {
    let mut cells = Vec::new();
    if rules.level.len() < 2 || rules.level.len() > MAX_RULES || rules.upright.len() > MAX_RULES {
        return cells;
    }
    let mut seen = HashSet::new();
    for row in rows {
        let y = row.y + 0.3 * row.size;
        let split = rules.level.partition_point(|rule| rule.at <= y);
        for run in &row.runs {
            let x = run.centre();
            let spans = |index: &usize| {
                let rule = rules.level[*index];
                rule.from <= x && rule.to >= x
            };
            let Some(below) = (0..split).rev().take(RULES_LOOKED_AT).find(spans) else {
                continue;
            };
            let Some(above) = (split..rules.level.len()).take(RULES_LOOKED_AT).find(spans) else {
                continue;
            };
            let across = rules.upright.partition_point(|rule| rule.at <= x);
            let stands = |index: &usize| {
                let rule = rules.upright[*index];
                rule.from <= y && rule.to >= y
            };
            let before = (0..across).rev().take(RULES_LOOKED_AT).find(stands);
            let after = (across..rules.upright.len())
                .take(RULES_LOOKED_AT)
                .find(stands);
            if !seen.insert((below, above, before, after)) {
                continue;
            }
            let (low, high) = (rules.level[below], rules.level[above]);
            let mut bounds = Bounds {
                left: low.from.max(high.from),
                bottom: low.at,
                right: low.to.min(high.to),
                top: high.at,
            };
            if let Some(before) = before {
                bounds.left = bounds.left.max(rules.upright[before].at);
            }
            if let Some(after) = after {
                bounds.right = bounds.right.min(rules.upright[after].at);
            }
            cells.push(Cell {
                bounds,
                below,
                above,
                before,
                after,
            });
        }
    }
    cells
}

/// Boxes around the cells that share edges. A lone cell is a frame around
/// text, and no candidate.
pub(super) fn cell_groups(cells: &[Cell]) -> Vec<Bounds> {
    let mut parent: Vec<usize> = (0..cells.len()).collect();
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }
    let mut left_of = HashMap::<usize, Vec<usize>>::new();
    let mut under = HashMap::<usize, Vec<usize>>::new();
    for (index, cell) in cells.iter().enumerate() {
        if let Some(before) = cell.before {
            left_of.entry(before).or_default().push(index);
        }
        under.entry(cell.below).or_default().push(index);
    }
    for (index, cell) in cells.iter().enumerate() {
        let beside = cell.after.and_then(|after| left_of.get(&after));
        for &other in beside.into_iter().flatten() {
            let (a, b) = (&cell.bounds, &cells[other].bounds);
            let shared = a.top.min(b.top) - a.bottom.max(b.bottom);
            if shared > 0.5 * (a.top - a.bottom).min(b.top - b.bottom) {
                let (a, b) = (root(&mut parent, index), root(&mut parent, other));
                parent[a] = b;
            }
        }
        // The cells standing on the rule this one hangs from are above it.
        for &other in under.get(&cell.above).into_iter().flatten() {
            let (a, b) = (&cell.bounds, &cells[other].bounds);
            let shared = a.right.min(b.right) - a.left.max(b.left);
            if shared > 0.5 * (a.right - a.left).min(b.right - b.left) {
                let (a, b) = (root(&mut parent, index), root(&mut parent, other));
                parent[a] = b;
            }
        }
    }
    let mut groups = BTreeMap::<usize, (usize, Bounds)>::new();
    for (index, cell) in cells.iter().enumerate() {
        let group = groups
            .entry(root(&mut parent, index))
            .or_insert((0, Bounds::EMPTY));
        group.0 += 1;
        group.1.add(&cell.bounds);
    }
    groups
        .into_values()
        .filter(|(size, _)| *size >= 2)
        .map(|(_, bounds)| bounds)
        .collect()
}

/// Boxes spanned by level rules of one length: the head, middle and foot
/// rules of a table that draws no upright ones.
pub(super) fn rule_families(level: &[Rule]) -> Vec<Bounds> {
    let mut families: Vec<(usize, Bounds)> = Vec::new();
    if level.len() > MAX_RULES {
        return Vec::new();
    }
    for rule in level.iter().filter(|rule| rule.to - rule.from >= 60.0) {
        // Rules come from the bottom up, so the family a rule belongs to is
        // among the ones that reached highest.
        let family = families.iter_mut().rev().take(32).find(|(_, bounds)| {
            (bounds.left - rule.from).abs() <= 3.0
                && (bounds.right - rule.to).abs() <= 3.0
                && rule.at - bounds.top <= 260.0
        });
        if let Some((size, bounds)) = family {
            *size += 1;
            bounds.top = bounds.top.max(rule.at);
        } else {
            families.push((
                1,
                Bounds {
                    left: rule.from,
                    bottom: rule.at,
                    right: rule.to,
                    top: rule.at,
                },
            ));
        }
    }
    families
        .into_iter()
        .filter(|(size, bounds)| *size >= 2 && bounds.top - bounds.bottom >= 12.0)
        .map(|(_, bounds)| bounds)
        .collect()
}

/// The most cells side by side, and the most one above another.
pub(super) fn grid_of(cells: &[&Bounds]) -> (usize, usize) {
    // Cells in one row share most of their height, cells in one column most
    // of their width. Counting along a line through each cell's middle finds
    // both without pairing every cell with every other: only the distinct
    // middles are asked.
    let along = |middle: fn(&Bounds) -> f32, low: fn(&Bounds) -> f32, high: fn(&Bounds) -> f32| {
        let mut middles: Vec<f32> = cells.iter().map(|cell| middle(cell)).collect();
        middles.sort_by(f32::total_cmp);
        middles.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        middles
            .iter()
            .take(64)
            .map(|at| {
                cells
                    .iter()
                    .filter(|cell| low(cell) < *at && high(cell) > *at)
                    .count()
            })
            .max()
            .unwrap_or(0)
    };
    (
        along(|c| f32::midpoint(c.bottom, c.top), |c| c.bottom, |c| c.top),
        along(|c| f32::midpoint(c.left, c.right), |c| c.left, |c| c.right),
    )
}

#[cfg(test)]
mod tests {
    use pdf_inspector::{PdfLine, PdfRect, TextItem};

    use super::super::holds_table;
    use super::super::rows::rows_of;
    use super::super::tests::{item, page, rect};
    use super::*;

    #[test]
    fn a_frame_around_text_is_no_table_and_cells_group_by_the_edges_they_share() {
        let items = [
            item("A note the author", 80.0, 700.0),
            item("set in a box", 80.0, 686.0),
        ];
        let groups = |rects: &[PdfRect]| {
            let page = page(&items, rects);
            let rules = rules_of(&page);
            let texts: Vec<&TextItem> = items.iter().collect();
            cell_groups(&cells_of(&rows_of(&texts, &rules.upright), &rules))
        };
        let frame = [rect(72.0, 680.0, 300.0, 40.0)];
        assert!(groups(&frame).is_empty());
        assert!(!holds_table(&page(&items, &frame)));

        let stacked = [
            rect(72.0, 694.0, 300.0, 20.0),
            rect(72.0, 674.0, 300.0, 20.0),
        ];
        let [group] = groups(&stacked)[..] else {
            panic!("two cells on one edge are one group");
        };
        assert!((group.bottom - 674.0).abs() < 0.01 && (group.top - 714.0).abs() < 0.01);
    }

    #[test]
    fn a_rule_drawn_in_pieces_or_twice_is_one_rule() {
        let pieces = [
            rect(72.0, 700.0, 100.0, 0.5),
            rect(172.0, 700.2, 100.0, 0.5),
            rect(72.0, 700.4, 200.0, 0.5),
            rect(72.0, 650.0, 200.0, 0.5),
        ];
        let rules = rules_of(&page(&[], &pieces));
        assert_eq!(rules.level.len(), 2);
        assert!((rules.level[1].from - 72.0).abs() < f32::EPSILON);
        assert!((rules.level[1].to - 272.0).abs() < f32::EPSILON);
        assert!(rules.upright.is_empty());
    }

    #[test]
    fn a_rule_no_page_can_hold_is_left_out() {
        let endless = f32::INFINITY;
        let rects = [
            rect(72.0, 500.0, 300.0, endless),
            rect(72.0, 500.0, -endless, 20.0),
            rect(f32::NAN, 500.0, 300.0, 20.0),
            rect(72.0, 3e38, 300.0, 3e38),
            rect(72.0, 650.0, 200.0, 0.5),
        ];
        let line = |x1: f32, x2: f32| PdfLine {
            x1,
            y1: 600.0,
            x2,
            y2: 600.0,
            page: 1,
        };
        let lines = [line(72.0, endless), line(72.0, 272.0)];
        let rules = rules_of(&Page {
            lines: &lines,
            ..page(&[], &rects)
        });
        let heights: Vec<f32> = rules.level.iter().map(|rule| rule.at).collect();
        assert_eq!(heights, [600.0, 650.25]);
        assert!(rules.upright.is_empty());
    }
}
