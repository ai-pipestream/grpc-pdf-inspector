// SPDX-License-Identifier: Apache-2.0

//! The tables of a page, found by the lines it draws and by where its texts
//! stand.

mod above;
mod bands;
mod blocks;
mod by_text;
mod captions;
mod drawn;
mod drawn_names;
mod grid;
mod header_rows;
mod join;
mod judge;
mod labels;
mod looks;
#[cfg(test)]
mod made;
mod names;
mod page_columns;
mod refine;
mod runs;
mod segments;
#[cfg(test)]
mod tests;
mod turned;
mod values;

use std::collections::BTreeSet;
use std::rc::Rc;

pub use grid::{Cell, Grid, Span};
pub use runs::{Part, Run, is_leader, words_of};
pub use turned::Turned;

use captions::Captions;
use looks::Looks;
use page_columns::PageColumns;
use runs::by;

/// A box on the page, in points from its lower left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// Its left side.
    pub left: f64,
    /// Its lower side.
    pub bottom: f64,
    /// Its right side.
    pub right: f64,
    /// Its upper side.
    pub top: f64,
}

impl Area {
    fn width(&self) -> f64 {
        self.right - self.left
    }

    fn height(&self) -> f64 {
        self.top - self.bottom
    }

    /// How big it is.
    fn size(&self) -> f64 {
        self.width().max(0.0) * self.height().max(0.0)
    }

    /// Whether a point is in it.
    #[must_use]
    pub fn has(&self, x: f64, y: f64) -> bool {
        self.left <= x && x <= self.right && self.bottom <= y && y <= self.top
    }

    /// How much of it is in another one.
    fn shared(&self, other: &Self) -> f64 {
        self.common(other).map_or(0.0, |both| both.size())
    }

    /// The box that is in both.
    fn common(&self, other: &Self) -> Option<Self> {
        let both = Self {
            left: self.left.max(other.left),
            bottom: self.bottom.max(other.bottom),
            right: self.right.min(other.right),
            top: self.top.min(other.top),
        };
        (both.left <= both.right && both.bottom <= both.top).then_some(both)
    }

    /// The box around both.
    fn with(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right),
            top: self.top.max(other.top),
        }
    }

    /// The box with `more` on each side.
    fn grown(&self, more: f64) -> Self {
        Self {
            left: self.left - more,
            bottom: self.bottom - more,
            right: self.right + more,
            top: self.top + more,
        }
    }
}

/// A line the page draws, from one end to the other.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    /// Where it begins.
    pub x1: f64,
    /// Where it begins.
    pub y1: f64,
    /// Where it ends.
    pub x2: f64,
    /// Where it ends.
    pub y2: f64,
}

impl Line {
    /// The box it goes from one corner of to another.
    fn area(&self) -> Area {
        Area {
            left: self.x1.min(self.x2),
            bottom: self.y1.min(self.y2),
            right: self.x1.max(self.x2),
            top: self.y1.max(self.y2),
        }
    }

    /// What of it can be seen on a page: a level or an upright one is cut at
    /// the page's edges.
    fn on(self, page: &Area) -> Option<Self> {
        let area = self.area();
        let seen = area.common(page)?;
        if area.width() >= 1.0 && area.height() >= 1.0 {
            return Some(self);
        }
        Some(Self {
            x1: seen.left,
            y1: seen.bottom,
            x2: seen.right,
            y2: seen.top,
        })
    }
}

/// A box the page draws or fills.
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    /// Its left side.
    pub x: f64,
    /// Its lower side.
    pub y: f64,
    /// How wide it is.
    pub width: f64,
    /// How high it is.
    pub height: f64,
}

impl Shade {
    fn area(&self) -> Area {
        Area {
            left: self.x,
            bottom: self.y,
            right: self.x + self.width,
            top: self.y + self.height,
        }
    }

    /// What of it can be seen on a page.
    fn on(self, page: &Area) -> Option<Self> {
        let seen = self.area().common(page)?;
        Some(Self {
            x: seen.left,
            y: seen.bottom,
            width: seen.width(),
            height: seen.height(),
        })
    }
}

/// A level line of the page, or a box as thin as one.
#[derive(Clone, Copy, Debug)]
struct Rule {
    y: f64,
    left: f64,
    right: f64,
}

impl Rule {
    fn width(&self) -> f64 {
        self.right - self.left
    }

    /// How much of it is between two places.
    fn shared(&self, left: f64, right: f64) -> f64 {
        self.right.min(right) - self.left.max(left)
    }

    /// The lines of a page as it draws them, from the top down.
    fn drawn(lines: &[Line], boxes: &[Shade]) -> Vec<Self> {
        let lines = lines
            .iter()
            .filter(|line| (line.y1 - line.y2).abs() < 1.0 && (line.x1 - line.x2).abs() > 4.0)
            .map(|line| Self {
                y: (line.y1 + line.y2) / 2.0,
                left: line.x1.min(line.x2),
                right: line.x1.max(line.x2),
            });
        let boxes = boxes
            .iter()
            .filter(|shade| shade.height.abs() <= 2.0 && shade.width > 4.0)
            .map(|shade| Self {
                y: shade.y + shade.height / 2.0,
                left: shade.x,
                right: shade.x + shade.width,
            });
        let mut drawn: Vec<Self> = lines.chain(boxes).collect();
        drawn.sort_by(|a, b| by(b.y, a.y));
        drawn
    }

    /// Lines from the top down, pieces of one as a whole: those less than
    /// `height` below each other, with no more than `gap` between them. Many
    /// files draw a line in pieces, one for each column, and some of them the
    /// whole line over those.
    fn whole(mut rules: Vec<Self>, height: f64, gap: f64) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for level in rules.chunk_by_mut(|a, b| a.y - b.y < height) {
            level.sort_by(|a, b| by(a.left, b.left).then(by(b.y, a.y)));
            let first = out.len();
            for rule in level.iter() {
                match out[first..].last_mut() {
                    Some(last) if rule.left <= last.right + gap => {
                        last.right = last.right.max(rule.right);
                    }
                    _ => out.push(*rule),
                }
            }
        }
        out
    }
}

/// The farthest place of a page, in points.
const FARTHEST_PLACE: f64 = 1e7;

/// Whether some numbers can be places of a page: none is without a value or
/// beyond all measure.
fn are_places<const N: usize>(numbers: [f64; N]) -> bool {
    numbers
        .into_iter()
        .all(|number| number.abs() <= FARTHEST_PLACE)
}

impl Area {
    fn is_place(&self) -> bool {
        are_places([self.left, self.bottom, self.right, self.top])
    }
}

/// What a page shows, or one of its columns.
#[derive(Clone, Debug, Default)]
pub struct Page {
    runs: Vec<Rc<Run>>,
    lines: Vec<Line>,
    boxes: Vec<Shade>,
    /// The level ones of its lines as it draws them, and with their pieces as
    /// one.
    pieces: Vec<Rule>,
    rules: Vec<Rule>,
    area: Area,
    /// How much of it may still be looked at.
    looks: Rc<Looks>,
}

/// How often each line and box of a page is looked at, at least.
const LOOKS_AT_LINES: usize = 5;

impl Page {
    /// A page with its texts, the lines and boxes it draws, and the area of
    /// it that is shown. Of the lines and boxes only what is in that area
    /// counts, and what is at no place that a page can have is left out.
    #[must_use]
    pub fn new(runs: Vec<Run>, lines: Vec<Line>, boxes: Vec<Shade>, area: Area) -> Self {
        Self::with_looks(Looks::default(), runs, lines, boxes, area)
    }

    /// The same page, to be looked at so often.
    fn with_looks(
        looks: Looks,
        runs: Vec<Run>,
        lines: Vec<Line>,
        boxes: Vec<Shade>,
        area: Area,
    ) -> Self {
        if !area.is_place() {
            return Self::default();
        }
        let lines: Vec<Line> = lines
            .into_iter()
            .filter(|line| are_places([line.x1, line.y1, line.x2, line.y2]))
            .filter_map(|line| line.on(&area))
            .collect();
        let boxes: Vec<Shade> = boxes
            .into_iter()
            .filter(|shade| are_places([shade.x, shade.y, shade.width, shade.height]))
            .filter_map(|shade| shade.on(&area))
            .collect();
        let looks = Rc::new(looks);
        let runs = runs::prepared(runs, &looks);
        if !looks.take(LOOKS_AT_LINES * (lines.len() + boxes.len())) {
            return Self {
                area,
                looks,
                ..Self::default()
            };
        }
        Self {
            runs,
            lines,
            boxes,
            area,
            looks,
            ..Self::default()
        }
        .with_rules()
    }

    /// The same page with its level lines.
    fn with_rules(mut self) -> Self {
        self.pieces = Rule::drawn(&self.lines, &self.boxes);
        self.rules = Rule::whole(self.pieces.clone(), 0.5, 0.5);
        self
    }
}

/// A place of the page that may hold a table, with how many rows and columns
/// it seems to have.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    /// Where it is.
    pub area: Area,
    /// How many rows were seen.
    pub rows: f64,
    /// How many spaces between columns were seen.
    pub columns: f64,
}

impl Region {
    /// How many places its table seems to have.
    fn places(&self) -> f64 {
        self.rows * (self.columns + 1.0)
    }

    fn is_place(&self) -> bool {
        self.area.is_place() && are_places([self.rows, self.columns])
    }
}

/// What was found on a page.
#[derive(Clone, Debug, Default)]
pub struct Tables {
    /// The tables.
    pub grids: Vec<Grid>,
    /// Whether there was too much on the page to look for all of them.
    pub is_crowded: bool,
}

/// The tables of a page: the grids it draws, and those that only the places
/// of its texts show, which are looked for in `regions`. A page with too much
/// on it for the latter has those that it draws, and one with too much for
/// these as well has none.
#[must_use]
pub fn tables(page: &Page, regions: &[Region]) -> Tables {
    let captions = Captions::of(page);
    let page = &captions.left_out_of(page);
    let looks = &*page.looks;
    let drawn = drawn_grids(page)
        .into_iter()
        .filter(|grid| judge::is_table(grid, page))
        .filter(|grid| judge::is_full(grid) || !captions.is_figure(&grid.area))
        .collect();
    let mut drawn = join::stacked(join::once(drawn, looks), page);
    drawn.retain(|grid| !judge::is_form(grid));
    let framed = framed_tables(page, &captions, &mut drawn);
    if looks.are_spent() {
        return Tables {
            grids: Vec::new(),
            is_crowded: true,
        };
    }
    let regions: Vec<Region> = regions.iter().copied().filter(Region::is_place).collect();
    looks.renew();
    let all = with_tables_by_text(page, &captions, &regions, &framed, drawn.clone());
    if let Some(grids) = finished(page, &captions, &framed, all) {
        return Tables {
            grids,
            is_crowded: false,
        };
    }
    looks.renew();
    let grids = finished(page, &captions, &framed, drawn).unwrap_or_default();
    Tables {
        grids,
        is_crowded: true,
    }
}

/// The tables of a page from what was found on it, unless it is given up on.
fn finished(
    page: &Page,
    captions: &Captions,
    framed: &[Grid],
    mut all: Vec<Grid>,
) -> Option<Vec<Grid>> {
    let looks = &*page.looks;
    let listings = captions::listings(page, captions);
    all.retain(|grid| {
        looks.take(listings.len())
            && !listings
                .iter()
                .any(|program| grid.area.shared(program) > 0.5 * grid.area.size())
    });
    all.extend_from_slice(framed);
    let grids = join::each_text_once(all)
        .into_iter()
        .flat_map(|grid| join::parted_beside(grid, looks))
        .flat_map(|grid| join::parted_below(grid, looks))
        .filter(Grid::is_good)
        .map(|grid| Grid {
            names: Some(header_rows::header_rows(&grid)),
            ..grid
        })
        .collect();
    (!looks.are_spent()).then_some(grids)
}

/// The tables that a page draws and those that only the places of its texts
/// show. A drawn one that is a piece of such a table goes.
fn with_tables_by_text(
    page: &Page,
    captions: &Captions,
    regions: &[Region],
    framed: &[Grid],
    mut drawn: Vec<Grid>,
) -> Vec<Grid> {
    let areas: Vec<Area> = drawn.iter().chain(framed).map(|grid| grid.area).collect();
    let columns = PageColumns::of(page, &areas);
    let mut by_text = Vec::new();
    for part in columns.all() {
        if columns.is_one() {
            by_text.extend(blocks::tables_by_text(part, regions, framed, &mut drawn));
        } else {
            let regions = regions_in(part, regions);
            by_text.extend(blocks::tables_by_text(part, &regions, framed, &mut drawn));
        }
    }
    by_text.retain(|grid| {
        !judge::is_form(grid)
            && judge::is_text_table(grid)
            && !judge::is_drawing(grid, page)
            && !captions.is_figure(&grid.area)
    });
    drawn.extend(by_text);
    join::stacked(drawn, page)
}

/// The tables that captions are said of, within the rules that bound them.
/// What is `drawn` in one of them is a part of it, unless it is all of it.
fn framed_tables(page: &Page, captions: &Captions, drawn: &mut Vec<Grid>) -> Vec<Grid> {
    let mut out = Vec::new();
    for frame in captions::frames(page, captions) {
        let is_all = |grid: &Grid| grid.area.shared(&frame) > 0.9 * frame.size();
        if !page.looks.take(drawn.len()) || drawn.iter().any(is_all) {
            continue;
        }
        if let Some(table) = blocks::framed_table(page, &frame) {
            drawn.retain(|grid| grid.area.shared(&frame) <= 0.5 * grid.area.size());
            out.push(Grid {
                is_framed: true,
                ..table
            });
        }
    }
    out
}

/// The regions as far as they hold lines of one column of the page.
fn regions_in(part: &Page, regions: &[Region]) -> Vec<Region> {
    regions
        .iter()
        .filter(|_| part.looks.take(part.runs.len()))
        .filter_map(|region| {
            let area = region.area;
            let area = Area {
                bottom: area.bottom + 1.0,
                top: area.top - 1.0,
                ..area
            }
            .grown(2.0);
            let own: Vec<&Rc<Run>> = part
                .runs
                .iter()
                .filter(|run| area.has(run.middle(), run.level()))
                .collect();
            let bases: BTreeSet<i64> = own
                .iter()
                .map(|run| run.y.round_ties_even() as i64)
                .collect();
            if bases.len() < 2 {
                return None;
            }
            let hull = own
                .iter()
                .map(|run| Area {
                    left: run.x,
                    bottom: run.y,
                    right: run.right(),
                    top: run.y + run.size,
                })
                .reduce(|a, b| a.with(&b))?;
            Some(Region {
                area: hull,
                ..*region
            })
        })
        .collect()
}

/// The grids a page draws, with the names above them.
fn drawn_grids(page: &Page) -> Vec<Grid> {
    // From lines, and from the sides of boxes where those give none.
    let looks = &*page.looks;
    let by_lines = drawn::rows_joined(drawn::grids_of(page, false), looks);
    let by_boxes = drawn::rows_joined(drawn::grids_of(page, true), looks);
    if by_lines.is_empty() && by_boxes.is_empty() {
        return Vec::new();
    }
    let areas: Vec<Area> = by_lines
        .iter()
        .chain(&by_boxes)
        .filter(|grid| grid.full().count() >= 4)
        .map(|grid| grid.area)
        .collect();
    // What stands in another column of the page is no part of a table.
    let columns = PageColumns::of(page, &areas);
    let column = |area: &Area| {
        columns.at(
            (area.left + area.right) / 2.0,
            (area.bottom + area.top) / 2.0,
        )
    };
    // One row may get its names from above.
    let may_be = |grid: &Grid| {
        let texts: BTreeSet<usize> = grid.full().map(|cell| cell.columns.first).collect();
        grid.is_good() || texts.len() >= 3 && !grid.by_text
    };
    let refined = |grids: Vec<Grid>| -> Vec<Grid> {
        grids
            .into_iter()
            .map(|grid| {
                let page = column(&grid.area);
                refine::refined(grid, page)
            })
            .filter(may_be)
            .collect()
    };
    let mut grids = refined(by_lines);
    let first = grids.len();
    for grid in refined(by_boxes) {
        let is_apart = |other: &Grid| {
            let (a, b) = (&grid.area, &other.area);
            a.right.min(b.right) - a.left.max(b.left) <= 2.0
                || a.top.min(b.top) - a.bottom.max(b.bottom) <= 2.0
        };
        if looks.take(first) && grids[..first].iter().all(is_apart) {
            grids.push(grid);
        }
    }
    let grids = join::once(grids, looks);
    // Names stand above a grid, not in another one that has rows of values.
    let with_values: Vec<Area> = grids
        .iter()
        .filter(|grid| above::has_values(grid) || above::has_a_row_of_values(grid))
        .map(|grid| grid.area)
        .collect();
    let mut grids: Vec<Grid> = grids
        .into_iter()
        .filter(|_| looks.take(with_values.len()))
        .map(|grid| {
            let others: Vec<Area> = with_values
                .iter()
                .filter(|&&area| area != grid.area)
                .copied()
                .collect();
            let page = column(&grid.area);
            above::with_names_above(grid, page, &others)
        })
        .filter(Grid::is_good)
        .collect();
    // What a grid took from above it is no table of its own.
    let taken: Vec<bool> = grids
        .iter()
        .enumerate()
        .map(|(k, grid)| {
            let others = grids.iter().enumerate().filter(|(other, _)| *other != k);
            let mut others = others
                .map(|(_, other)| other)
                .filter(|other| other.crown > 0);
            looks.take(grids.len()) && others.any(|other| is_part_of_names(grid, other, looks))
        })
        .collect();
    let mut taken = taken.into_iter();
    grids.retain(|_| !taken.next().unwrap_or(false));
    join::crowns_apart(grids)
}

/// Whether some of a grid without values is in another one.
fn is_part_of_names(grid: &Grid, other: &Grid, looks: &Looks) -> bool {
    grid.area.shared(&other.area) > 0.2 * grid.area.size()
        && looks.take(grid.reading())
        && !above::has_values(grid)
}
