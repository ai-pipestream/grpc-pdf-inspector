// SPDX-License-Identifier: Apache-2.0

//! Grids out of the lines a page draws, and out of the sides of its boxes.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::bands::with_rows_between;
use super::grid::{Cell, Grid, Span, common_columns, nearest};
use super::looks::Looks;
use super::runs::{Run, by, placed_words, run_of};
use super::{Area, Page};

/// Lines this close to each other are one.
const SAME_LINE: f64 = 3.0;

/// How many times as far apart the lines may be that are one because each is
/// close to the next.
const MOST_CLOSE: f64 = 5.0;

/// How far a line may end before the one it meets.
const REACH: f64 = 3.5;

/// The least side of a row or a column.
const LEAST_SIDE: f64 = 4.0;

/// How far a line may lean and still be level or upright: two degrees.
const LEAN: f64 = 0.034_920_769_491_747_73;

/// The most places of a grid. One with more is a pattern and no table.
pub(super) const MOST_PLACES: usize = 20_000;

/// A level or an upright line: where it is, and from where to where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    at: f64,
    from: f64,
    to: f64,
}

impl Stroke {
    const fn new(at: f64, from: f64, to: f64) -> Self {
        Self { at, from, to }
    }

    /// Whether it goes as far as to a place on its way, or nearly so.
    fn reaches(&self, at: f64) -> bool {
        self.from - REACH <= at && at <= self.to + REACH
    }
}

/// Level lines and upright ones.
#[derive(Clone, Debug, Default)]
struct Strokes {
    level: Vec<Stroke>,
    upright: Vec<Stroke>,
}

/// The lines under words, so that they are not taken for the lines of a grid.
struct Underlines {
    /// Baseline, left and right end and size of each text, by baseline.
    texts: Vec<(f64, f64, f64, f64)>,
}

impl Underlines {
    fn of(page: &Page) -> Self {
        let mut texts: Vec<_> = page
            .runs
            .iter()
            .map(|run| (run.y, run.x, run.right(), run.size))
            .collect();
        texts.sort_by(|a, b| by(a.0, b.0));
        Self { texts }
    }

    /// Whether a level line only goes under words, from the first to the
    /// last of them.
    fn has(&self, line: &Stroke, looks: &Looks) -> bool {
        let start = self.texts.partition_point(|text| text.0 < line.at - 1.0);
        let end = self.texts.partition_point(|text| text.0 <= line.at + 5.0);
        if !looks.take(end - start) {
            return true;
        }
        let (mut left, mut right) = (f64::MAX, f64::MIN);
        for &(base, from, to, size) in &self.texts[start..end] {
            let is_near = (-0.08 * size..=0.32 * size).contains(&(base - line.at));
            if is_near && to >= line.from - 1.0 && from <= line.to + 1.0 {
                left = left.min(from);
                right = right.max(to);
            }
        }
        left - 1.5 <= line.from && line.to <= right + 1.5
    }
}

/// The lines of a page, and with `boxes` the sides of its boxes as well.
fn strokes_of(page: &Page, boxes: bool) -> Strokes {
    let mut out = Strokes::default();
    if page.lines.is_empty() && (page.boxes.is_empty() || !boxes) {
        return out;
    }
    let underlines = Underlines::of(page);
    // What goes on to the edge of the page is no part of a grid: a coloured
    // band, a mark for cutting, a frame of the page.
    let ends_at_edge = |area: &Area| {
        (area.left - page.area.left).abs() < 1.0
            || (area.right - page.area.right).abs() < 1.0
            || (area.bottom - page.area.bottom).abs() < 1.0
            || (area.top - page.area.top).abs() < 1.0
    };
    for line in page.lines.iter().filter(|line| !ends_at_edge(&line.area())) {
        let (wide, high) = ((line.x2 - line.x1).abs(), (line.y2 - line.y1).abs());
        if wide > 0.5 && high <= wide * LEAN {
            let at = (line.y1 + line.y2) / 2.0;
            let line = Stroke::new(at, line.x1.min(line.x2), line.x1.max(line.x2));
            if !underlines.has(&line, &page.looks) {
                out.level.push(line);
            }
        } else if high > 0.5 && wide <= high * LEAN {
            let at = (line.x1 + line.x2) / 2.0;
            out.upright
                .push(Stroke::new(at, line.y1.min(line.y2), line.y1.max(line.y2)));
        }
    }
    if boxes {
        for shade in &page.boxes {
            let area = shade.area();
            let is_thin = shade.width <= 2.0 || shade.height <= 2.0;
            if is_thin || ends_at_edge(&area) || is_ground(page, shade) {
                continue;
            }
            out.level
                .push(Stroke::new(area.bottom, area.left, area.right));
            out.level.push(Stroke::new(area.top, area.left, area.right));
            out.upright
                .push(Stroke::new(area.left, area.bottom, area.top));
            out.upright
                .push(Stroke::new(area.right, area.bottom, area.top));
        }
    }
    out
}

/// Whether a box is the ground of the page: a big one with nearly all of the
/// page's texts on it.
fn is_ground(page: &Page, shade: &super::Shade) -> bool {
    if shade.width <= 300.0 || shade.height <= 300.0 || !page.looks.take(page.runs.len()) {
        return false;
    }
    let area = shade.area();
    let on_it = page
        .runs
        .iter()
        .filter(|run| area.has(run.x, run.y))
        .count();
    on_it as f64 > 0.9 * page.runs.len() as f64
}

/// The means of values that are close to the one before them. Many lines
/// beside each other, a pattern or a scale, are not one.
fn means(mut values: Vec<f64>, close: f64) -> Vec<f64> {
    values.sort_by(|a, b| by(*a, *b));
    let mean = |group: &[f64]| group.iter().sum::<f64>() / group.len() as f64;
    let mut out = Vec::new();
    for mut group in values.chunk_by(|a, b| b - a <= close) {
        if group[group.len() - 1] - group[0] > MOST_CLOSE * close {
            while let [first, .., last] = group
                && last - first > close
            {
                let (own, rest) =
                    group.split_at(group.partition_point(|value| value - first <= close));
                out.push(mean(own));
                group = rest;
            }
        }
        out.push(mean(group));
    }
    out
}

/// Lines in one place that touch as one.
fn joined(strokes: &[Stroke]) -> Vec<Stroke> {
    let mut places: Vec<f64> = strokes.iter().map(|stroke| stroke.at).collect();
    places.sort_by(|a, b| by(*a, *b));
    places.dedup();
    let places = means(places, SAME_LINE);
    let mut lines: BTreeMap<usize, Vec<Stroke>> = BTreeMap::new();
    for stroke in strokes {
        let line = nearest(&places, stroke.at);
        lines.entry(line).or_default().push(Stroke {
            at: places[line],
            ..*stroke
        });
    }
    let mut out: Vec<Stroke> = Vec::new();
    for mut parts in lines.into_values() {
        parts.sort_by(|a, b| by(a.from, b.from).then(by(a.to, b.to)));
        let first = out.len();
        for part in parts {
            match out[first..].last_mut() {
                Some(last) if part.from <= last.to + REACH => last.to = last.to.max(part.to),
                _ => out.push(part),
            }
        }
    }
    out
}

/// The lines that hang together: groups of level and upright ones that meet.
/// Both are in the order of their places.
fn groups(strokes: &Strokes, looks: &Looks) -> Vec<Strokes> {
    let level = strokes.level.len();
    let mut parent: Vec<usize> = (0..level + strokes.upright.len()).collect();
    fn root(parent: &mut [usize], mut one: usize) -> usize {
        while parent[one] != one {
            parent[one] = parent[parent[one]];
            one = parent[one];
        }
        one
    }
    for (i, line) in strokes.level.iter().enumerate() {
        let from = strokes
            .upright
            .partition_point(|other| other.at < line.from - REACH);
        let end = strokes
            .upright
            .partition_point(|other| other.at <= line.to + REACH);
        if !looks.take(end - from) {
            return Vec::new();
        }
        for k in (from..end).filter(|&k| strokes.upright[k].reaches(line.at)) {
            let (a, b) = (root(&mut parent, i), root(&mut parent, level + k));
            parent[a] = b;
        }
    }
    let mut found: BTreeMap<usize, Strokes> = BTreeMap::new();
    for (i, line) in strokes.level.iter().enumerate() {
        found
            .entry(root(&mut parent, i))
            .or_default()
            .level
            .push(*line);
    }
    for (k, line) in strokes.upright.iter().enumerate() {
        found
            .entry(root(&mut parent, level + k))
            .or_default()
            .upright
            .push(*line);
    }
    found
        .into_values()
        .filter(|group| !group.level.is_empty() && !group.upright.is_empty())
        .collect()
}

/// The box around some lines.
fn hull(strokes: &Strokes) -> Area {
    let (level, upright) = (&strokes.level, &strokes.upright);
    let least = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MAX, f64::min);
    let most = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MIN, f64::max);
    Area {
        left: least(
            &mut level
                .iter()
                .map(|l| l.from)
                .chain(upright.iter().map(|u| u.at)),
        ),
        bottom: least(
            &mut upright
                .iter()
                .map(|u| u.from)
                .chain(level.iter().map(|l| l.at)),
        ),
        right: most(
            &mut level
                .iter()
                .map(|l| l.to)
                .chain(upright.iter().map(|u| u.at)),
        ),
        top: most(
            &mut upright
                .iter()
                .map(|u| u.to)
                .chain(level.iter().map(|l| l.at)),
        ),
    }
}

/// Whether lines go along most of the way from `from` to `to`.
fn is_wall(strokes: &[Stroke], from: f64, to: f64) -> bool {
    let along: f64 = strokes
        .iter()
        .map(|s| (to.min(s.to) - from.max(s.from)).max(0.0))
        .sum();
    along >= 0.6 * (to - from)
}

/// The lines of a grid with the walls between its places.
struct Walls {
    rows: usize,
    columns: usize,
    /// Whether there is one on the left of each place, and behind the last
    /// one of each row.
    upright: Vec<bool>,
    /// Whether there is one over each place, and under those of the last row.
    level: Vec<bool>,
}

impl Walls {
    fn on_the_left(&self, row: usize, column: usize) -> bool {
        self.upright[row * (self.columns + 1) + column]
    }

    fn above(&self, row: usize, column: usize) -> bool {
        self.level[row * self.columns + column]
    }

    /// The places next to one that no wall parts from it.
    fn beside(&self, row: usize, column: usize) -> impl Iterator<Item = (usize, usize)> {
        let left = (column > 0 && !self.on_the_left(row, column)).then(|| (row, column - 1));
        let right = (column + 1 < self.columns && !self.on_the_left(row, column + 1))
            .then_some((row, column + 1));
        let up = (row > 0 && !self.above(row, column)).then(|| (row - 1, column));
        let down =
            (row + 1 < self.rows && !self.above(row + 1, column)).then_some((row + 1, column));
        [left, right, up, down].into_iter().flatten()
    }
}

/// The grid that some lines make, without texts. A table without all of its
/// outer lines ends where the others end.
fn grid_of(mut strokes: Strokes, looks: &Looks) -> Option<Grid> {
    let area = hull(&strokes);
    strokes
        .upright
        .push(Stroke::new(area.left, area.bottom, area.top));
    strokes
        .upright
        .push(Stroke::new(area.right, area.bottom, area.top));
    strokes
        .level
        .push(Stroke::new(area.bottom, area.left, area.right));
    strokes
        .level
        .push(Stroke::new(area.top, area.left, area.right));
    let xs = means(
        strokes.upright.iter().map(|line| line.at).collect(),
        LEAST_SIDE,
    );
    let ys = means(
        strokes.level.iter().map(|line| line.at).collect(),
        LEAST_SIDE,
    );
    let (rows, columns) = (ys.len() - 1, xs.len() - 1);
    if rows == 0 || columns == 0 || rows * columns > MOST_PLACES {
        return None;
    }
    let along = rows * strokes.upright.len() + columns * strokes.level.len();
    if !looks.take_places(rows * columns) || !looks.take(along) {
        return None;
    }
    let mut at_x = vec![Vec::new(); xs.len()];
    for line in strokes.upright {
        at_x[nearest(&xs, line.at)].push(line);
    }
    let mut at_y = vec![Vec::new(); ys.len()];
    for line in strokes.level {
        at_y[rows - nearest(&ys, line.at)].push(line);
    }
    let ys: Vec<f64> = ys.into_iter().rev().collect();
    let walls = Walls {
        rows,
        columns,
        upright: (0..rows)
            .flat_map(|row| at_x.iter().map(move |lines| (row, lines)))
            .map(|(row, lines)| is_wall(lines, ys[row + 1], ys[row]))
            .collect(),
        level: at_y
            .iter()
            .flat_map(|lines| {
                xs.windows(2)
                    .map(move |ends| is_wall(lines, ends[0], ends[1]))
            })
            .collect(),
    };
    let cells = cells_between(&walls);
    (cells.len() >= 2).then(|| Grid::between(xs, ys, cells))
}

/// The cells that walls close: places without a wall between them are one.
fn cells_between(walls: &Walls) -> Vec<Cell> {
    let mut seen = vec![false; walls.rows * walls.columns];
    let mut cells = Vec::new();
    for start in 0..seen.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut own = BTreeSet::new();
        let mut todo = vec![(start / walls.columns, start % walls.columns)];
        while let Some((row, column)) = todo.pop() {
            own.insert((row, column));
            for (row, column) in walls.beside(row, column) {
                if !std::mem::replace(&mut seen[row * walls.columns + column], true) {
                    todo.push((row, column));
                }
            }
        }
        let rows = Span::new(
            own.iter().next().map_or(0, |p| p.0),
            own.iter().last().map_or(0, |p| p.0),
        );
        let columns = Span::new(
            own.iter().map(|place| place.1).min().unwrap_or(0),
            own.iter().map(|place| place.1).max().unwrap_or(0),
        );
        if own.len() == rows.count() * columns.count() {
            cells.push(Cell::new(rows, columns, Vec::new()));
            continue;
        }
        // Not a rectangle: row by row.
        let own: Vec<(usize, usize)> = own.into_iter().collect();
        for part in own.chunk_by(|a, b| a.0 == b.0 && a.1 + 1 == b.1) {
            let columns = Span::new(part[0].1, part[part.len() - 1].1);
            cells.push(Cell::new(Span::one(part[0].0), columns, Vec::new()));
        }
    }
    cells
}

/// Which cell each place of a grid is in.
fn cells_by_place(grid: &Grid) -> Vec<Option<usize>> {
    let columns = grid.count_columns();
    let mut out = vec![None; grid.count_rows() * columns];
    for (k, cell) in grid.cells.iter().enumerate() {
        for row in cell.rows.all() {
            out[row * columns + cell.columns.first..=row * columns + cell.columns.last]
                .fill(Some(k));
        }
    }
    out
}

/// The column of a grid that `x` is in, the nearest one outside of it.
fn column_at(xs: &[f64], x: f64) -> usize {
    xs.partition_point(|&line| line <= x)
        .saturating_sub(1)
        .min(xs.len() - 2)
}

/// The row of a grid that `y` is in, the nearest one outside of it.
fn row_at(ys: &[f64], y: f64) -> usize {
    ys.partition_point(|&line| line >= y)
        .saturating_sub(1)
        .min(ys.len() - 2)
}

/// The grids a page draws, with the texts that stand in them. A text in two
/// grids is of the smaller one.
pub(super) fn grids_of(page: &Page, boxes: bool) -> Vec<Grid> {
    let strokes = strokes_of(page, boxes);
    let long = |strokes: Vec<Stroke>| -> Vec<Stroke> {
        let lines = joined(&strokes);
        lines
            .into_iter()
            .filter(|line| line.to - line.from >= LEAST_SIDE)
            .collect()
    };
    let strokes = Strokes {
        level: long(strokes.level),
        upright: long(strokes.upright),
    };
    let looks = &*page.looks;
    let groups = groups(&strokes, looks).into_iter();
    let grids = groups.filter_map(|group| grid_of(group, looks)).collect();
    let mut grids = if boxes {
        with_rows_between(grids, page)
    } else {
        grids
    };
    grids.sort_by(|a, b| by(a.area.size(), b.area.size()));
    let places: Vec<Vec<Option<usize>>> = grids.iter().map(cells_by_place).collect();
    let count = grids.len();
    for run in page.runs.iter().filter(|_| looks.take(count)) {
        let (x, y) = (run.middle(), run.level());
        let holds = |grid: &Grid| {
            let area = &grid.area;
            area.left - 2.0 <= x
                && x <= area.right + 2.0
                && area.bottom - 1.0 <= y
                && y <= area.top + 1.0
        };
        let Some((grid, places)) = grids
            .iter_mut()
            .zip(&places)
            .find(|(grid, places)| holds(grid) && place_of(grid, places, x, y).is_some())
        else {
            continue;
        };
        put(run, grid, places);
    }
    grids
}

/// The cell of a place on the page.
fn place_of(grid: &Grid, places: &[Option<usize>], x: f64, y: f64) -> Option<usize> {
    places[row_at(&grid.ys, y) * grid.count_columns() + column_at(&grid.xs, x)]
}

/// Puts a run into its cell, one that goes over a line word by word into as
/// many.
fn put(run: &Rc<Run>, grid: &mut Grid, places: &[Option<usize>]) {
    let y = run.level();
    let Some(cell) = place_of(grid, places, run.middle(), y) else {
        return;
    };
    let columns = grid.cells[cell].columns;
    let (left, right) = (grid.xs[columns.first], grid.xs[columns.last + 1]);
    let is_inside = run.x >= left - 3.0 && run.right() <= right + 3.0;
    let next = grid.xs.partition_point(|&x| x <= run.x + 2.0);
    let is_crossed = grid.xs.get(next).is_some_and(|&x| x < run.right() - 2.0);
    if is_inside || !is_crossed || !run.text.trim().contains(' ') {
        grid.cells[cell].runs.push(Rc::clone(run));
        return;
    }
    let words = placed_words(run);
    for k in 0..words.len() {
        let word = run_of(run, &words, k..k + 1);
        if let Some(cell) = place_of(grid, places, word.middle(), y) {
            grid.cells[cell].runs.push(Rc::new(word));
        }
    }
}

/// Rows that are boxes of their own, with a little space between them, are
/// one table.
pub(super) fn rows_joined(mut grids: Vec<Grid>, looks: &Looks) -> Vec<Grid> {
    grids.sort_by(|a, b| by(b.ys[0], a.ys[0]));
    let mut out: Vec<Grid> = Vec::new();
    for grid in grids {
        let size = grid.size();
        let goes_on = |above: &&mut Grid| {
            let space = above.area.bottom - grid.area.top;
            looks.take(1)
                && (above.count_rows() == 1 || grid.count_rows() == 1)
                && (-0.5..=0.8 * size).contains(&space)
                && common_columns(&above.xs, &grid.xs, 2.0, 2.0).is_some()
                && looks.take(above.reading())
        };
        let Some(above) = out.iter_mut().find(goes_on) else {
            out.push(grid);
            continue;
        };
        let xs = if above.xs.len() >= grid.xs.len() {
            above.xs.clone()
        } else {
            grid.xs.clone()
        };
        let grid = grid.on_columns(&xs);
        *above = above.clone().on_columns(&xs);
        let rows = above.count_rows();
        above.ys[rows] = (above.ys[rows] + grid.ys[0]) / 2.0;
        above.ys.extend_from_slice(&grid.ys[1..]);
        above.cells.extend(grid.cells.into_iter().map(|cell| Cell {
            rows: cell.rows.behind(rows),
            ..cell
        }));
        above.area.bottom = grid.area.bottom;
    }
    out
}

/// The level lines of a page and of its boxes: at which height each is, and
/// from where to where it goes.
pub(super) fn level_lines(page: &Page) -> Vec<(f64, f64, f64)> {
    let lines = joined(&strokes_of(page, true).level);
    lines
        .into_iter()
        .map(|line| (line.at, line.from, line.to))
        .collect()
}

#[cfg(test)]
mod tests;
