// SPDX-License-Identifier: Apache-2.0

//! A table as a grid of cells, and the lines of a grid that go again.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::rc::Rc;

use super::Area;
use super::looks::READING;
use super::runs::{Run, median, text_of};

/// Rows or columns next to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    /// The first of them.
    pub first: usize,
    /// The last of them, which is the first one as well where it is one.
    pub last: usize,
}

impl Span {
    pub(super) const fn new(first: usize, last: usize) -> Self {
        Self { first, last }
    }

    /// The one place `only`.
    #[must_use]
    pub const fn one(only: usize) -> Self {
        Self::new(only, only)
    }

    pub(super) const fn is_one(self) -> bool {
        self.first == self.last
    }

    /// How many there are.
    #[must_use]
    pub const fn count(self) -> usize {
        self.last - self.first + 1
    }

    pub(super) const fn has(self, one: usize) -> bool {
        self.first <= one && one <= self.last
    }

    pub(super) const fn all(self) -> RangeInclusive<usize> {
        self.first..=self.last
    }

    /// The same with `more` before it.
    pub(super) const fn behind(self, more: usize) -> Self {
        Self::new(self.first + more, self.last + more)
    }
}

/// A place of a table, over several rows and columns where it is merged.
#[derive(Clone, Debug)]
pub struct Cell {
    /// The rows it is in, from the top.
    pub rows: Span,
    /// The columns it is in, from the left.
    pub columns: Span,
    /// The runs that stand in it.
    pub runs: Vec<Rc<Run>>,
}

impl Cell {
    pub(super) const fn new(rows: Span, columns: Span, runs: Vec<Rc<Run>>) -> Self {
        Self {
            rows,
            columns,
            runs,
        }
    }

    /// What stands in it.
    #[must_use]
    pub fn text(&self) -> String {
        text_of(&self.runs)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// From where to where its runs go.
    pub(super) fn ink(&self) -> Option<(f64, f64)> {
        let left = self.runs.iter().map(|run| run.x).reduce(f64::min)?;
        let right = self.runs.iter().map(|run| run.right()).reduce(f64::max)?;
        Some((left, right))
    }
}

/// A table: the lines between its columns and rows, and its cells.
#[derive(Clone, Debug)]
pub struct Grid {
    /// The lines between the columns and around them, from the left.
    pub xs: Vec<f64>,
    /// The lines between the rows and around them, from the top.
    pub ys: Vec<f64>,
    /// The cells, no two in one place, by the row they begin in and from the
    /// left.
    pub cells: Vec<Cell>,
    /// Where the table is.
    pub area: Area,
    /// How many rows at the top name the columns, where that is known.
    pub names: Option<usize>,
    /// Whether its cells were found by the places of the texts.
    pub(super) by_text: bool,
    /// Whether a caption and the rules around it say that it is one table.
    pub(super) is_framed: bool,
    /// How many of its rows were put on top of it from above its lines.
    pub(super) crown: usize,
}

/// The size of type taken for a grid without a text.
const USUAL_SIZE: f64 = 10.0;

fn in_order(mut cells: Vec<Cell>) -> Vec<Cell> {
    cells.sort_by_key(|cell| (cell.rows.first, cell.columns.first));
    cells
}

impl Grid {
    /// The grid between some lines.
    pub(super) fn between(xs: Vec<f64>, ys: Vec<f64>, cells: Vec<Cell>) -> Self {
        let area = area_between(&xs, &ys);
        let cells = in_order(cells);
        Self {
            xs,
            ys,
            cells,
            area,
            names: None,
            by_text: false,
            is_framed: false,
            crown: 0,
        }
    }

    /// The same table in another grid.
    pub(super) fn with(self, xs: Vec<f64>, ys: Vec<f64>, cells: Vec<Cell>) -> Self {
        Self {
            xs,
            ys,
            cells: in_order(cells),
            ..self
        }
    }

    /// The same table on the columns between `xs`, which hold all of its own
    /// lines ([`common_columns`]).
    pub(super) fn on_columns(self, xs: &[f64]) -> Self {
        let columns = lines_among(&self.xs, xs);
        let cells = self
            .cells
            .iter()
            .map(|cell| {
                let first = columns[cell.columns.first];
                let last = columns[cell.columns.last + 1].saturating_sub(1).max(first);
                Cell {
                    columns: Span::new(first, last),
                    ..cell.clone()
                }
            })
            .collect();
        let ys = self.ys.clone();
        self.with(xs.to_vec(), ys, cells)
    }

    /// Whether its cells were found by the places of the texts, not by lines.
    #[must_use]
    pub fn is_by_text(&self) -> bool {
        self.by_text
    }

    /// How many rows it has.
    #[must_use]
    pub fn count_rows(&self) -> usize {
        self.ys.len() - 1
    }

    /// How many columns it has.
    #[must_use]
    pub fn count_columns(&self) -> usize {
        self.xs.len() - 1
    }

    /// The font size of its texts.
    pub(super) fn size(&self) -> f64 {
        median(
            self.cells
                .iter()
                .flat_map(|cell| &cell.runs)
                .map(|run| run.size),
        )
        .unwrap_or(USUAL_SIZE)
    }

    /// The words of the page that stand in it, each as which of the page's
    /// texts it is in and which word ([`super::words_of`]) of that text it is.
    pub fn words(&self) -> impl Iterator<Item = (usize, usize)> {
        self.cells
            .iter()
            .flat_map(|cell| &cell.runs)
            .flat_map(|run| run.words())
    }

    /// How many looks it takes to go over its cells and to read their texts.
    pub(super) fn reading(&self) -> usize {
        let runs: usize = self.cells.iter().map(|cell| cell.runs.len()).sum();
        10 * self.cells.len() + READING * runs
    }

    /// The cells that hold a text.
    pub(super) fn full(&self) -> impl Iterator<Item = &Cell> {
        self.cells.iter().filter(|cell| !cell.is_empty())
    }

    /// The cells that hold a text, by the row they begin in and from the left.
    pub(super) fn by_row(&self) -> Vec<Vec<&Cell>> {
        let mut rows = vec![Vec::new(); self.count_rows()];
        for cell in self.full() {
            rows[cell.rows.first].push(cell);
        }
        rows
    }

    /// The cells of one column alone that hold a text, by that column.
    pub(super) fn by_column(&self) -> Vec<Vec<&Cell>> {
        let mut columns = vec![Vec::new(); self.count_columns()];
        for cell in self.full().filter(|cell| cell.columns.is_one()) {
            columns[cell.columns.first].push(cell);
        }
        columns
    }

    /// From where to where the texts of each column go that hold one.
    pub(super) fn ink(&self) -> Vec<Option<(f64, f64)>> {
        let around = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
        let of_cells = |cells: Vec<&Cell>| cells.into_iter().filter_map(Cell::ink).reduce(around);
        self.by_column().into_iter().map(of_cells).collect()
    }

    /// The box around its texts.
    pub(super) fn area_of_texts(&self, size: f64) -> Area {
        let runs = || self.cells.iter().flat_map(|cell| &cell.runs);
        let least = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MAX, f64::min);
        let most = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MIN, f64::max);
        Area {
            left: least(&mut runs().map(|run| run.x)) - 1.0,
            bottom: least(&mut runs().map(|run| run.level())) - 0.6 * size,
            right: most(&mut runs().map(|run| run.right())) + 1.0,
            top: most(&mut runs().map(|run| run.level())) + 0.7 * size,
        }
    }

    /// The table where its texts are.
    pub(super) fn around_its_texts(self, size: f64) -> Self {
        let area = self.area_of_texts(size);
        let ys = lines_between(&self.cells, self.count_rows(), (area.top, area.bottom));
        Self { ys, area, ..self }
    }

    /// Whether it has two rows and two columns with four texts in them.
    pub(super) fn is_good(&self) -> bool {
        let rows: BTreeSet<usize> = self.full().map(|cell| cell.rows.first).collect();
        let columns: BTreeSet<usize> = self.full().map(|cell| cell.columns.first).collect();
        self.full().count() >= 4 && rows.len() >= 2 && columns.len() >= 2
    }

    /// The table without some of its columns. What lies in one of them and in
    /// another one stays in the other.
    pub(super) fn without_columns(self, gone: impl Fn(usize) -> bool) -> Self {
        let kept: Vec<usize> = (0..self.count_columns())
            .filter(|&column| !gone(column))
            .collect();
        let Some(&last) = kept.last() else {
            return self;
        };
        let xs = kept
            .iter()
            .map(|&k| self.xs[k])
            .chain([self.xs[last + 1]])
            .collect();
        let cells = self
            .cells
            .iter()
            .filter_map(|cell| {
                let columns = kept_of(cell.columns, &kept)?;
                Some(Cell {
                    columns,
                    ..cell.clone()
                })
            })
            .collect();
        let ys = self.ys.clone();
        self.with(xs, ys, cells)
    }

    /// The table without some of its rows.
    pub(super) fn without_rows(self, gone: impl Fn(usize) -> bool) -> Self {
        let kept: Vec<usize> = (0..self.count_rows()).filter(|&row| !gone(row)).collect();
        let Some(&last) = kept.last() else {
            return self;
        };
        let ys = kept
            .iter()
            .map(|&k| self.ys[k])
            .chain([self.ys[last + 1]])
            .collect();
        let cells = self
            .cells
            .iter()
            .filter_map(|cell| {
                let rows = kept_of(cell.rows, &kept)?;
                Some(Cell {
                    rows,
                    ..cell.clone()
                })
            })
            .collect();
        let xs = self.xs.clone();
        let crown = kept.partition_point(|&row| row < self.crown);
        Self {
            crown,
            ..self.with(xs, ys, cells)
        }
    }

    /// The table without the lines that no cell ends at.
    pub(super) fn without_unused_lines(self) -> Self {
        let used = |spans: &dyn Fn(&Cell) -> Span, lines: usize| -> Vec<usize> {
            let ends: BTreeSet<usize> = self
                .cells
                .iter()
                .flat_map(|cell| [spans(cell).first, spans(cell).last + 1])
                .chain([0, lines - 1])
                .collect();
            ends.into_iter().collect()
        };
        let across = used(&|cell| cell.rows, self.ys.len());
        let down = used(&|cell| cell.columns, self.xs.len());
        // A line before the first cell of a row goes, so the row begins at
        // the line before it.
        let place = |lines: &[usize], span: Span| {
            let first = lines.partition_point(|&line| line <= span.first) - 1;
            let end = lines.partition_point(|&line| line < span.last + 1);
            Span::new(first, end - 1)
        };
        let cells = self
            .cells
            .iter()
            .map(|cell| Cell {
                rows: place(&across, cell.rows),
                columns: place(&down, cell.columns),
                runs: cell.runs.clone(),
            })
            .collect();
        let xs = down.iter().map(|&k| self.xs[k]).collect();
        let ys = across.iter().map(|&k| self.ys[k]).collect();
        self.with(xs, ys, cells)
    }

    /// The table without the columns and rows that have no text of their own.
    pub(super) fn without_empty_lines(self) -> Self {
        let columns: BTreeSet<usize> = self
            .full()
            .filter(|cell| cell.columns.is_one())
            .map(|cell| cell.columns.first)
            .collect();
        let table = if columns.is_empty() {
            self
        } else {
            self.without_columns(|column| !columns.contains(&column))
        };
        let rows: BTreeSet<usize> = table
            .full()
            .filter(|cell| cell.rows.is_one())
            .map(|cell| cell.rows.first)
            .collect();
        if rows.is_empty() {
            table
        } else {
            table.without_rows(|row| !rows.contains(&row))
        }
    }
}

/// The lines between the rows of some cells and around them, from the top
/// down: half way between the last line of text of one row and the first of
/// the next. `ends` are the upper side and the lower one.
pub(super) fn lines_between(cells: &[Cell], rows: usize, ends: (f64, f64)) -> Vec<f64> {
    let mut first: Vec<Option<f64>> = vec![None; rows];
    let mut last: Vec<Option<f64>> = vec![None; rows];
    for cell in cells {
        for level in cell.runs.iter().map(|run| run.level()) {
            let top = &mut first[cell.rows.first];
            *top = Some(top.map_or(level, |top| top.max(level)));
            let bottom = &mut last[cell.rows.last];
            *bottom = Some(bottom.map_or(level, |bottom| bottom.min(level)));
        }
    }
    let (top, bottom) = ends;
    let mut ys = vec![top];
    for row in 1..rows {
        let above = ys[row - 1];
        // Where a row has no text of its own the rest is parted evenly.
        let even = above - (above - bottom) / (rows - row + 1) as f64;
        let between = last[row - 1]
            .zip(first[row])
            .map(|(upper, lower)| (upper + lower) / 2.0);
        ys.push(between.filter(|&y| bottom < y && y < above).unwrap_or(even));
    }
    ys.push(bottom);
    ys
}

/// The lines between the columns of two grids, when those of the one with
/// fewer are among those of the other, no two of them one line of it. `sides`
/// and `inner` are how far two lines may be from each other that are one.
pub(super) fn common_columns(a: &[f64], b: &[f64], sides: f64, inner: f64) -> Option<Vec<f64>> {
    let (many, few) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let is_near = |a: f64, b: f64, most: f64| (a - b).abs() <= most;
    let have_same_sides =
        is_near(many[0], few[0], sides) && is_near(many[many.len() - 1], few[few.len() - 1], sides);
    let among = lines_among(few, many);
    let is_among = |k: usize| is_near(few[k], many[among[k]], inner);
    let are_among =
        (1..few.len() - 1).all(is_among) && among.windows(2).all(|pair| pair[0] < pair[1]);
    (few.len() >= 3 && have_same_sides && are_among).then(|| many.to_vec())
}

/// Which lines of a grid the lines of another one are that has the same
/// sides: the outer ones are its sides, and the others those nearest to them.
fn lines_among(few: &[f64], many: &[f64]) -> Vec<usize> {
    let place = |(k, &x): (usize, &f64)| match k {
        0 => 0,
        k if k + 1 == few.len() => many.len() - 1,
        _ => nearest(many, x),
    };
    few.iter().enumerate().map(place).collect()
}

/// Which of some places, that go up, is the nearest one to `at`.
pub(super) fn nearest(places: &[f64], at: f64) -> usize {
    let above = places.partition_point(|&place| place < at);
    if above == places.len() || above > 0 && at - places[above - 1] <= places[above] - at {
        above - 1
    } else {
        above
    }
}

/// The box around a grid's lines.
pub(super) fn area_between(xs: &[f64], ys: &[f64]) -> Area {
    let at = |lines: &[f64], k: usize| lines.get(k).copied().unwrap_or_default();
    Area {
        left: at(xs, 0),
        bottom: at(ys, ys.len().saturating_sub(1)),
        right: at(xs, xs.len().saturating_sub(1)),
        top: at(ys, 0),
    }
}

/// Which of the lines that are `kept` a span is in, counted among them.
fn kept_of(span: Span, kept: &[usize]) -> Option<Span> {
    let first = kept.partition_point(|&line| line < span.first);
    let end = kept.partition_point(|&line| line <= span.last);
    (first < end).then(|| Span::new(first, end - 1))
}

#[cfg(test)]
mod tests {
    use super::super::made::{grid, read, run, shared, sized};
    use super::*;

    #[test]
    fn a_span_holds_the_lines_between_its_ends() {
        let span = Span::new(2, 4);
        assert_eq!(
            (span.count(), span.is_one(), Span::one(3).is_one()),
            (3, false, true)
        );
        assert_eq!(
            (1..=5).filter(|&line| span.has(line)).collect::<Vec<_>>(),
            [2, 3, 4]
        );
        assert_eq!(span.behind(3), Span::new(5, 7));
    }

    #[test]
    fn a_grid_on_more_columns_has_cells_over_several_of_them() {
        let table = grid(&["Net|1", "Costs|2"]);
        let wider = table.on_columns(&[50.0, 100.0, 150.0, 200.0, 250.0]);
        assert_eq!(read(&wider), ["Net|<|1|<", "Costs|<|2|<"]);
    }

    #[test]
    fn a_table_loses_columns_and_keeps_what_reaches_over_them() {
        let table = grid(&["Sales|<|<", "Net|1|2"]).without_columns(|column| column == 1);
        assert_eq!(read(&table), ["Sales|<", "Net|2"]);
        assert_eq!(table.xs, [50.0, 250.0, 350.0]);
        let whole = grid(&["Net|1"]).without_columns(|_| true);
        assert_eq!(read(&whole), ["Net|1"], "a table keeps at least one");
    }

    #[test]
    fn a_table_loses_rows_and_keeps_what_reaches_over_them() {
        let table = Grid {
            crown: 2,
            ..grid(&["Name|2024", "|", "Net|1", "^|2", "Costs|3"])
        };
        let table = table.without_rows(|row| row == 1 || row == 3);
        assert_eq!(read(&table), ["Name|2024", "Net|1", "Costs|3"]);
        assert_eq!(table.ys, [700.0, 672.0, 644.0, 630.0]);
        assert_eq!(table.crown, 1, "one of the two rows put on top is left");
    }

    #[test]
    fn lines_that_no_cell_ends_at_go() {
        let table = grid(&["Net|<|1", "^|<|^", "Costs|<|2"]).without_unused_lines();
        assert_eq!(read(&table), ["Net|1", "Costs|2"]);
        assert_eq!(
            (table.xs, table.ys),
            (vec![50.0, 250.0, 350.0], vec![700.0, 672.0, 658.0])
        );
    }

    #[test]
    fn columns_and_rows_without_a_text_of_their_own_go() {
        let table = grid(&["Sales|<||1", "|||", "Net|||2"]).without_empty_lines();
        assert_eq!(read(&table), ["Sales|1", "Net|2"]);
    }

    #[test]
    fn a_line_between_two_rows_is_half_way_between_their_texts() {
        let at = |row: usize, y: f64| {
            Cell::new(
                Span::one(row),
                Span::one(0),
                shared(vec![run(50.0, y - 3.5, "x")]),
            )
        };
        let cells = [at(0, 690.0), at(0, 678.0), at(1, 660.0), at(3, 620.0)];
        // The third row has no text, so the space that is left is parted evenly.
        assert_eq!(
            lines_between(&cells, 4, (700.0, 610.0)),
            [
                700.0,
                669.0,
                649.333_333_333_333_4,
                629.666_666_666_666_7,
                610.0
            ]
        );
        // Texts beyond the ends say nothing about the lines.
        let beyond = [at(0, 600.0), at(1, 580.0)];
        assert_eq!(
            lines_between(&beyond, 2, (700.0, 610.0)),
            [700.0, 655.0, 610.0]
        );
    }

    #[test]
    fn columns_are_common_when_the_fewer_lines_are_among_the_more() {
        let many = [50.0, 100.0, 150.0, 200.0];
        assert_eq!(
            common_columns(&many, &[51.0, 151.0, 199.0], 2.0, 2.0),
            Some(many.to_vec())
        );
        assert_eq!(
            common_columns(&[51.0, 151.0, 199.0], &many, 2.0, 2.0),
            Some(many.to_vec())
        );
        assert_eq!(common_columns(&many, &[50.0, 125.0, 200.0], 2.0, 2.0), None);
        assert_eq!(common_columns(&many, &[50.0, 150.0, 210.0], 2.0, 2.0), None);
        assert_eq!(
            common_columns(&many, &[50.0, 200.0], 2.0, 2.0),
            None,
            "one column says nothing"
        );
        // Two lines that are both nearest to one of the other grid.
        assert_eq!(
            common_columns(&many, &[50.0, 98.0, 102.0, 200.0], 3.0, 3.0),
            None
        );
    }

    #[test]
    fn the_side_of_a_grid_is_the_side_of_the_common_one() {
        // The last column of the other grid is narrower than the sides may be
        // apart, so its inner line is nearer to the side of this one.
        let table = grid(&["Net|1", "Costs|2"]);
        let xs = [50.0, 150.0, 249.0, 255.0];
        assert_eq!(common_columns(&table.xs, &xs, 6.0, 4.0), Some(xs.to_vec()));
        assert_eq!(read(&table.on_columns(&xs)), ["Net|1|<", "Costs|2|<"]);
    }

    #[test]
    fn the_nearest_place_is_the_lower_one_of_two() {
        let places = [10.0, 20.0, 30.0];
        let found: Vec<usize> = [-5.0, 14.0, 15.0, 16.0, 30.0, 99.0]
            .iter()
            .map(|&at| nearest(&places, at))
            .collect();
        assert_eq!(found, [0, 0, 0, 1, 2, 2]);
    }

    #[test]
    fn a_table_has_two_rows_and_two_columns_with_four_texts() {
        for good in [&["a|b", "c|d"][..], &["a|b|c", "|d|"]] {
            assert!(grid(good).is_good(), "{good:?}");
        }
        for bad in [&["a|b", "c|"][..], &["a|b|c|d"], &["a", "b", "c", "d"]] {
            assert!(!grid(bad).is_good(), "{bad:?}");
        }
    }

    #[test]
    fn texts_bound_a_table_that_has_no_lines() {
        let table = grid(&["Net|1", "Costs|2"]);
        assert_eq!(table.ink(), [Some((52.0, 77.0)), Some((152.0, 157.0))]);
        assert_eq!(table.size(), 10.0);
        let around = table.around_its_texts(10.0);
        assert_eq!(
            around.area,
            Area {
                left: 51.0,
                bottom: 672.5,
                right: 158.0,
                top: 699.5
            }
        );
        assert_eq!(around.ys, [699.5, 685.5, 672.5]);
        let small = grid(&["|"]);
        assert_eq!(small.size(), USUAL_SIZE);
        let sizes = Cell::new(
            Span::one(0),
            Span::one(0),
            shared(vec![sized(run(0.0, 0.0, "x"), 7.0)]),
        );
        assert_eq!(
            Grid::between(vec![0.0, 9.0], vec![9.0, 0.0], vec![sizes]).size(),
            7.0
        );
    }
}
