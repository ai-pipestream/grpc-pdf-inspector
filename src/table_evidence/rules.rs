// SPDX-License-Identifier: Apache-2.0

//! The rules a page draws, the cells they close around its text, and the
//! boxes both bound.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::budget::{Budget, TooCrowded};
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

/// How many of them are tried in the time of one look. A sheet with some
/// cells shaded has hundreds of rules beside every run and few that close
/// one.
const RULES_A_LOOK: usize = 16;

/// How many cells are held against a line in the time of one look.
const SPANS_A_LOOK: usize = 64;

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
    /// two heights of `reach`, the upright ones beside its rows. Every rule
    /// at those heights, or as far across, is a look.
    pub(super) fn around(
        &self,
        bounds: &Bounds,
        reach: (f32, f32),
        font: f32,
        budget: &mut Budget,
    ) -> Result<Ruled, TooCrowded> {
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
            budget.spend(1)?;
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
        for rule in self.upright[first..]
            .iter()
            .take_while(|rule| rule.at < bounds.right + 6.0)
        {
            budget.spend(1)?;
            out.upright +=
                usize::from(rule.from < bounds.top + 0.5 * font && rule.to > bounds.bottom);
        }
        Ok(out)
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
pub(super) fn crosses(
    upright: &[Rule],
    (left, right): (f32, f32),
    (low, high): (f32, f32),
    budget: &mut Budget,
) -> Result<bool, TooCrowded> {
    let first = upright.partition_point(|rule| rule.at < left);
    let between = (first..upright.len()).take_while(|&index| upright[index].at <= right);
    let parts = |index: usize| upright[index].from <= low && upright[index].to >= high;
    Ok(nearest(between, parts, budget)?.is_some())
}

/// The first of `rules`, given by their places, that is `wanted`, when it is
/// among as many as are looked at.
fn nearest(
    rules: impl Iterator<Item = usize>,
    wanted: impl Fn(usize) -> bool,
    budget: &mut Budget,
) -> Result<Option<usize>, TooCrowded> {
    let mut tried = 0_usize;
    let found = rules
        .take(RULES_LOOKED_AT)
        .inspect(|_| tried += 1)
        .find(|index| wanted(*index));
    budget.spend(tried.div_ceil(RULES_A_LOOK))?;
    Ok(found)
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
pub(super) fn cells_of(
    rows: &[Row],
    rules: &Rules,
    budget: &mut Budget,
) -> Result<Vec<Cell>, TooCrowded> {
    let mut cells = Vec::new();
    if rules.level.len() < 2 || rules.level.len() > MAX_RULES || rules.upright.len() > MAX_RULES {
        return Ok(cells);
    }
    let mut seen = HashSet::new();
    for row in rows {
        let y = row.y + 0.3 * row.size;
        let split = rules.level.partition_point(|rule| rule.at <= y);
        for run in &row.runs {
            let x = run.centre();
            let spans = |index: usize| {
                let rule = rules.level[index];
                rule.from <= x && rule.to >= x
            };
            let Some(below) = nearest((0..split).rev(), spans, budget)? else {
                continue;
            };
            let Some(above) = nearest(split..rules.level.len(), spans, budget)? else {
                continue;
            };
            let across = rules.upright.partition_point(|rule| rule.at <= x);
            let stands = |index: usize| {
                let rule = rules.upright[index];
                rule.from <= y && rule.to >= y
            };
            let before = nearest((0..across).rev(), stands, budget)?;
            let after = nearest(across..rules.upright.len(), stands, budget)?;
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
    Ok(cells)
}

/// Which stretch of a rule each cell on it takes up.
#[derive(Default)]
struct Stretches {
    /// From where to where, and which cell, in ascending order.
    all: Vec<(f32, f32, usize)>,
    /// How far the ones up to each of them reach.
    reach: Vec<f32>,
}

impl Stretches {
    /// The stretches on every rule, by the rule.
    fn by_rule(
        stretches: impl Iterator<Item = (usize, (f32, f32, usize))>,
    ) -> HashMap<usize, Self> {
        let mut rules = HashMap::<usize, Self>::new();
        for (rule, stretch) in stretches {
            rules.entry(rule).or_default().all.push(stretch);
        }
        for on in rules.values_mut() {
            on.all.sort_by(|a, b| a.0.total_cmp(&b.0));
            on.reach = on
                .all
                .iter()
                .scan(f32::MIN, |reach, (_, to, _)| {
                    *reach = reach.max(*to);
                    Some(*reach)
                })
                .collect();
        }
        rules
    }

    /// The cells that share more than half of what the shorter of the two
    /// takes up with `from`..`to`, in ascending order. Every stretch that
    /// could is a look.
    fn sharing(&self, from: f32, to: f32, budget: &mut Budget) -> Result<Vec<usize>, TooCrowded> {
        let mut cells = Vec::new();
        let first = self.reach.partition_point(|reach| *reach <= from);
        for &(start, end, cell) in self.all[first..].iter().take_while(|on| on.0 < to) {
            budget.spend(1)?;
            if to.min(end) - from.max(start) > 0.5 * (to - from).min(end - start) {
                cells.push(cell);
            }
        }
        cells.sort_unstable();
        Ok(cells)
    }
}

/// Boxes around the cells that share edges. A lone cell is a frame around
/// text, and no candidate.
pub(super) fn cell_groups(cells: &[Cell], budget: &mut Budget) -> Result<Vec<Bounds>, TooCrowded> {
    let mut parent: Vec<usize> = (0..cells.len()).collect();
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }
    // The cells right of each upright rule, and those standing on each level
    // one.
    let right_of = Stretches::by_rule(cells.iter().enumerate().filter_map(|(index, cell)| {
        let Bounds { bottom, top, .. } = cell.bounds;
        Some((cell.before?, (bottom, top, index)))
    }));
    let standing_on = Stretches::by_rule(cells.iter().enumerate().map(|(index, cell)| {
        let Bounds { left, right, .. } = cell.bounds;
        (cell.below, (left, right, index))
    }));
    for (index, cell) in cells.iter().enumerate() {
        let Bounds {
            left,
            bottom,
            right,
            top,
        } = cell.bounds;
        let mut touching = Vec::new();
        if let Some(beside) = cell.after.and_then(|after| right_of.get(&after)) {
            touching.extend(beside.sharing(bottom, top, budget)?);
        }
        // What stands on the rule this one hangs from is above it.
        if let Some(above) = standing_on.get(&cell.above) {
            touching.extend(above.sharing(left, right, budget)?);
        }
        for other in touching {
            let (a, b) = (root(&mut parent, index), root(&mut parent, other));
            parent[a] = b;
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
    Ok(groups
        .into_values()
        .filter(|(size, _)| *size >= 2)
        .map(|(_, bounds)| bounds)
        .collect())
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
///
/// Cells in one row share most of their height, cells in one column most of
/// their width. Counting along a line through each cell's middle finds both
/// without pairing every cell with every other: only the distinct middles are
/// asked, and only so many of them.
pub(super) fn grid_of(
    cells: &[&Bounds],
    budget: &mut Budget,
) -> Result<(usize, usize), TooCrowded> {
    let mut most_along = |spans: Vec<(f32, f32)>| {
        let mut middles: Vec<f32> = spans
            .iter()
            .map(|(low, high)| f32::midpoint(*low, *high))
            .collect();
        middles.sort_by(f32::total_cmp);
        middles.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        middles.truncate(64);
        budget.spend(middles.len() * spans.len() / SPANS_A_LOOK)?;
        let across = |at: &f32| {
            let spans = spans.iter();
            spans.filter(|(low, high)| low < at && high > at).count()
        };
        Ok(middles.iter().map(across).max().unwrap_or(0))
    };
    Ok((
        most_along(cells.iter().map(|cell| (cell.bottom, cell.top)).collect())?,
        most_along(cells.iter().map(|cell| (cell.left, cell.right)).collect())?,
    ))
}

#[cfg(test)]
mod tests {
    use pdf_inspector::{PdfLine, PdfRect, TextItem};

    use super::super::budget::counted;
    use super::super::holds_table;
    use super::super::rows::rows_of;
    use super::super::tests::{item, page, rect};
    use super::*;

    /// The cells `rects` close around `items`, and how many looks finding
    /// them takes.
    fn cells(items: &[TextItem], rects: &[PdfRect]) -> (Vec<Cell>, usize) {
        let rules = rules_of(&page(items, rects));
        let texts: Vec<&TextItem> = items.iter().collect();
        let (rows, _) = counted(|budget| rows_of(&texts, &rules.upright, budget));
        counted(|budget| cells_of(&rows, &rules, budget))
    }

    #[test]
    fn a_frame_around_text_is_no_table_and_cells_group_by_the_edges_they_share() {
        let items = [
            item("A note the author", 80.0, 700.0),
            item("set in a box", 80.0, 686.0),
        ];
        let groups = |rects: &[PdfRect]| {
            let (cells, _) = cells(&items, rects);
            counted(|budget| cell_groups(&cells, budget)).0
        };
        let frame = [rect(72.0, 680.0, 300.0, 40.0)];
        assert!(groups(&frame).is_empty());
        assert_eq!(holds_table(&page(&items, &frame)), Ok(false));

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
    fn a_cell_looks_no_further_than_the_rules_that_close_it() {
        // A run in the middle of a hundred by a hundred cells.
        let mut rects = Vec::new();
        for row in 0_u8..100 {
            for column in 0_u8..100 {
                let (x, y) = (60.0 * f32::from(column), 20.0 * f32::from(row));
                rects.push(rect(x, y, 60.0, 20.0));
            }
        }
        let (found, looks) = cells(&[item("ab", 3010.0, 1005.0)], &rects);
        let [Cell { bounds, .. }] = found[..] else {
            panic!("one run is in one cell: {found:?}");
        };
        let expected = Bounds {
            left: 3000.0,
            bottom: 1000.0,
            right: 3060.0,
            top: 1020.0,
        };
        assert_eq!(bounds, expected);
        assert_eq!(looks, 4, "the first rule on each side");
    }

    #[test]
    fn a_cell_ends_where_its_level_rules_do_when_what_closes_it_is_too_far_on() {
        let right_end = |misses: u16| {
            let mut rects = vec![
                rect(0.0, 600.0, 2000.0, 0.5),
                rect(0.0, 650.0, 2000.0, 0.5),
                rect(1000.0, 600.0, 0.5, 50.0),
            ];
            // Between the run and that last one, and below both.
            rects.extend((0..misses).map(|n| rect(200.0 + 2.0 * f32::from(n), 400.0, 0.5, 100.0)));
            let (found, looks) = cells(&[item("ab", 150.0, 625.0)], &rects);
            let [Cell { bounds, .. }] = found[..] else {
                panic!("one run is in one cell: {found:?}");
            };
            (bounds.right, looks)
        };
        // One look for each level rule, and one for every sixteen upright.
        assert_eq!(right_end(0), (1000.25, 2 + 1));
        assert_eq!(right_end(16), (1000.25, 2 + 2));
        assert_eq!(right_end(255), (1000.25, 2 + 256 / RULES_A_LOOK));
        assert_eq!(right_end(256), (2000.0, 2 + 256 / RULES_A_LOOK));
    }

    #[test]
    fn cells_meet_across_a_rule_whatever_else_stands_on_it() {
        // Stretches of every length and in no order, some of them the same.
        let mut seed = 7_u32;
        let mut next = |below: u16| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f32::from(u16::try_from(seed >> 16).expect("half of it") % below)
        };
        let all: Vec<(f32, f32)> = (0..400)
            .map(|_| {
                let from = next(500);
                (from, from + next(40) * next(4))
            })
            .collect();
        let on = Stretches::by_rule(
            all.iter()
                .enumerate()
                .map(|(cell, s)| (3, (s.0, s.1, cell))),
        );
        let mut looks = 0;
        for &(from, to) in &all {
            let shared = |other: &&(f32, f32)| {
                let shorter = (to - from).min(other.1 - other.0);
                to.min(other.1) - from.max(other.0) > 0.5 * shorter
            };
            let expected = all.iter().filter(shared).count();
            let (found, taken) = counted(|budget| on[&3].sharing(from, to, budget));
            assert_eq!(found.len(), expected, "{from} to {to}");
            assert!(found.is_sorted());
            looks += taken;
        }
        assert!(looks < all.len() * all.len() / 2, "{looks} looks");

        // Stacked like a table's, a cell looks at the one across from it.
        let on = Stretches::by_rule((0_u16..500).map(|row| {
            let from = 20.0 * f32::from(row);
            (3, (from, from + 20.0, usize::from(row)))
        }));
        let across = counted(|budget| on[&3].sharing(4000.0, 4020.0, budget));
        assert_eq!(across, (vec![200], 1));
    }

    #[test]
    fn a_grid_is_as_wide_and_as_high_as_its_fullest_row_and_column() {
        // How many cells each row has, from the left.
        let grid = |rows: &[u8]| {
            let mut cells = Vec::new();
            for (row, columns) in (0_u8..).zip(rows) {
                for column in 0..*columns {
                    let (left, bottom) = (60.0 * f32::from(column), 20.0 * f32::from(row));
                    cells.push(Bounds {
                        left,
                        bottom,
                        right: left + 60.0,
                        top: bottom + 20.0,
                    });
                }
            }
            let cells: Vec<&Bounds> = cells.iter().collect();
            counted(|budget| grid_of(&cells, budget))
        };
        assert_eq!(grid(&[3, 5, 3, 3]).0, (5, 4));
        // The cells are held against the middle of each row and each column.
        assert_eq!(grid(&[16; 16]), ((16, 16), 2 * 256 * 16 / SPANS_A_LOOK));
    }

    #[test]
    fn the_rules_around_a_box_are_told_apart() {
        let rules = rules_of(&page(
            &[],
            &[
                rect(100.0, 500.0, 200.0, 0.5),
                rect(100.0, 480.0, 60.0, 0.5),
                rect(100.0, 100.0, 200.0, 0.5),
                rect(200.0, 400.0, 0.5, 120.0),
                rect(210.0, 100.0, 0.5, 120.0),
                rect(500.0, 400.0, 0.5, 120.0),
            ],
        ));
        let bounds = Bounds {
            left: 100.0,
            bottom: 400.0,
            right: 300.0,
            top: 500.0,
        };
        let reach = (398.0, 502.0);
        let (ruled, looks) = counted(|budget| rules.around(&bounds, reach, 10.0, budget));
        assert_eq!(
            [ruled.level, ruled.wide, ruled.short, ruled.upright],
            [2, 1, 1, 1]
        );
        // The level rules at its heights and the upright ones as far across,
        // of which one is too low.
        assert_eq!(looks, 2 + 2);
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
