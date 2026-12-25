// SPDX-License-Identifier: Apache-2.0

//! The rows and columns that the lines of a drawn grid leave out: a page
//! often rules only the names, or every fifth row, or nothing but the
//! outside.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::Page;
use super::by_text::{Hints, table_in};
use super::grid::{Cell, Grid, Span};
use super::looks::Looks;
use super::runs::{Run, SIGNS_BEFORE, SIGNS_BEHIND, by, lines_of, text_of};
use super::segments::{Segment, gutters_of, segments};
use super::values::is_value;

/// A drawn grid with the rows and columns that its texts show.
pub(super) fn refined(grid: Grid, page: &Page) -> Grid {
    let looks = &*page.looks;
    let grid = with_columns_split(grid.without_unused_lines(), looks);
    let grid = with_rows_split(with_rows_apart(grid), looks);
    let plain = grid.clone().without_empty_lines();
    if has_columns_inside(&plain, looks) {
        let hints = Hints {
            grid: Some(&plain),
            with_words: false,
        };
        let area = super::grid::area_between(&plain.xs, &plain.ys);
        if let Some(anew) = table_in(page, &area, hints) {
            return anew;
        }
    }
    let grid = with_rows_split(with_gutters(with_columns_split(grid, looks), looks), looks);
    let grid = with_units_joined(grid.without_empty_lines(), looks);
    let area = super::grid::area_between(&grid.xs, &grid.ys);
    Grid { area, ..grid }
}

/// The table with each cell over several columns, whose texts stand apart in
/// them, as many cells.
fn with_columns_split(grid: Grid, looks: &Looks) -> Grid {
    let mut cells = Vec::with_capacity(grid.cells.len());
    for cell in &grid.cells {
        if !looks.take((cell.columns.count() - 1) * cell.runs.len()) {
            return grid;
        }
        let is_crossed = |&line: &usize| {
            let x = grid.xs[line];
            cell.runs
                .iter()
                .any(|run| run.x + 1.5 < x && x < run.right() - 1.5)
        };
        let cuts: Vec<usize> = (cell.columns.first + 1..=cell.columns.last)
            .filter(|line| !is_crossed(line))
            .collect();
        if cell.runs.len() < 2 || cuts.is_empty() {
            cells.push(cell.clone());
            continue;
        }
        let mut parts: Vec<Cell> = [cell.columns.first]
            .iter()
            .chain(&cuts)
            .zip(cuts.iter().chain([&(cell.columns.last + 1)]))
            .map(|(&first, &next)| Cell::new(cell.rows, Span::new(first, next - 1), Vec::new()))
            .collect();
        for run in &cell.runs {
            let part = cuts.partition_point(|&line| grid.xs[line] <= run.middle());
            parts[part].runs.push(Rc::clone(run));
        }
        if parts.iter().filter(|part| !part.is_empty()).count() < 2 {
            cells.push(cell.clone());
        } else {
            cells.append(&mut parts);
        }
    }
    let (xs, ys) = (grid.xs.clone(), grid.ys.clone());
    grid.with(xs, ys, cells)
}

/// The table with each cell over several rows, that has a line of text in
/// nearly all of them, as many cells.
fn with_rows_apart(grid: Grid) -> Grid {
    let mut cells = Vec::with_capacity(grid.cells.len());
    for cell in &grid.cells {
        if cell.rows.is_one() || cell.runs.len() < 2 {
            cells.push(cell.clone());
            continue;
        }
        let mut parts: Vec<Cell> = cell
            .rows
            .all()
            .map(|row| Cell::new(Span::one(row), cell.columns, Vec::new()))
            .collect();
        let lines = &grid.ys[cell.rows.first + 1..=cell.rows.last];
        for run in &cell.runs {
            let part = lines.partition_point(|&y| run.level() < y);
            parts[part].runs.push(Rc::clone(run));
        }
        let full = parts.iter().filter(|part| !part.is_empty()).count();
        if full as f64 >= (0.8 * cell.rows.count() as f64).max(2.0) {
            cells.append(&mut parts);
        } else {
            cells.push(cell.clone());
        }
    }
    let (xs, ys) = (grid.xs.clone(), grid.ys.clone());
    grid.with(xs, ys, cells)
}

/// A line of text that goes through the cells of a row.
struct Line {
    base: f64,
    /// The runs of each cell that it goes through.
    cells: BTreeMap<usize, Vec<Rc<Run>>>,
}

impl Line {
    fn has_values(&self) -> bool {
        let values = self
            .cells
            .values()
            .filter(|runs| is_value(&text_of(runs)))
            .count();
        2 * values >= self.cells.len()
    }
}

/// The table with a line between each two rows of a band that holds several.
fn with_rows_split(grid: Grid, looks: &Looks) -> Grid {
    let size = grid.size();
    let mut cuts: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for (row, mut own) in grid.by_row().into_iter().enumerate() {
        own.retain(|cell| cell.rows.is_one());
        if own.len() < 2 {
            continue;
        }
        let lines = lines_through(&own, size);
        let need = own.len().div_ceil(2).max(2);
        let dense: Vec<usize> = (0..lines.len())
            .filter(|&k| lines[k].cells.len() >= need)
            .collect();
        let values = dense.iter().filter(|&&k| lines[k].has_values()).count();
        let by_numbers = values >= 2 && 2 * values >= dense.len() && 2 * dense.len() >= lines.len();
        let by_length = dense.len() >= 6 && 4 * dense.len() >= 3 * lines.len();
        if by_numbers || by_length {
            // A text may stand over the row's edge, but no line of the row does.
            let is_inside = |y: &f64| grid.ys[row + 1] < *y && *y < grid.ys[row];
            let between = |&k: &usize| (lines[k].base + lines[k - 1].base) / 2.0 + 0.35 * size;
            cuts.insert(
                row,
                dense[1..].iter().map(between).filter(is_inside).collect(),
            );
        }
    }
    let rows = grid.count_rows() + cuts.values().map(Vec::len).sum::<usize>();
    if cuts.is_empty() || !looks.take_places(rows * grid.count_columns()) {
        return grid;
    }
    // Where each row begins among the new ones.
    let mut starts = Vec::with_capacity(grid.ys.len());
    let mut ys = Vec::new();
    for (row, &y) in grid.ys.iter().enumerate() {
        starts.push(ys.len());
        ys.push(y);
        ys.extend(cuts.get(&row).into_iter().flatten());
    }
    let mut cells = Vec::with_capacity(grid.cells.len());
    for cell in &grid.cells {
        let first = starts[cell.rows.first];
        let Some(cuts) = cuts.get(&cell.rows.first).filter(|_| cell.rows.is_one()) else {
            let rows = Span::new(first, starts[cell.rows.last + 1] - 1);
            cells.push(Cell {
                rows,
                ..cell.clone()
            });
            continue;
        };
        let mut parts: Vec<Cell> = (first..=first + cuts.len())
            .map(|row| Cell::new(Span::one(row), cell.columns, Vec::new()))
            .collect();
        for run in &cell.runs {
            let part = cuts.partition_point(|&y| run.level() < y);
            parts[part].runs.push(Rc::clone(run));
        }
        cells.append(&mut parts);
    }
    let xs = grid.xs.clone();
    grid.with(xs, ys, cells)
}

/// The lines of text through some cells of one row, from the top.
fn lines_through(cells: &[&Cell], size: f64) -> Vec<Line> {
    let mut runs: Vec<(usize, &Rc<Run>)> = cells
        .iter()
        .enumerate()
        .flat_map(|(k, cell)| cell.runs.iter().map(move |run| (k, run)))
        .collect();
    runs.sort_by(|a, b| by(b.1.y, a.1.y));
    let near = (0.35 * size).max(1.5);
    let mut lines: Vec<Line> = Vec::new();
    for (k, run) in runs {
        if !lines.last().is_some_and(|line| line.base - run.y <= near) {
            lines.push(Line {
                base: run.y,
                cells: BTreeMap::new(),
            });
        }
        if let Some(line) = lines.last_mut() {
            line.cells.entry(k).or_default().push(Rc::clone(run));
        }
    }
    lines
}

/// The table with a line between the columns that stand in one of its.
fn with_gutters(grid: Grid, looks: &Looks) -> Grid {
    let size = grid.size();
    let mut cuts: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for (column, own) in grid.by_column().into_iter().enumerate() {
        if own.iter().filter(|cell| cell.runs.len() > 1).count() < 2 {
            continue;
        }
        let mut ink: Vec<(f64, f64)> = own
            .iter()
            .flat_map(|cell| &cell.runs)
            .map(|run| (run.x, run.right()))
            .collect();
        ink.sort_by(|a, b| by(a.0, b.0));
        let runs = ink.len();
        let mut end = ink[0].1;
        let mut found = Vec::new();
        for (left, right) in ink {
            let middle = (end + left) / 2.0;
            let is_inside = grid.xs[column] < middle && middle < grid.xs[column + 1];
            let is_wide = is_inside && left - end >= 0.8 * size;
            end = end.max(right);
            // Enough cells have a text on both sides.
            let has_both = |cell: &&&Cell| {
                cell.runs.iter().any(|run| run.x < middle)
                    && cell.runs.iter().any(|run| run.x > middle)
            };
            if is_wide && looks.take(2 * runs) {
                let both = own.iter().filter(has_both).count();
                if both >= 2 && 5 * both >= 3 * own.len() {
                    found.push(middle);
                }
            }
        }
        if !found.is_empty() {
            cuts.insert(column, found);
        }
    }
    let columns = grid.count_columns() + cuts.values().map(Vec::len).sum::<usize>();
    if cuts.is_empty() || !looks.take_places(grid.count_rows() * columns) {
        return grid;
    }
    let mut starts = Vec::with_capacity(grid.xs.len());
    let mut xs = Vec::new();
    for (column, &x) in grid.xs.iter().enumerate() {
        starts.push(xs.len());
        xs.push(x);
        xs.extend(cuts.get(&column).into_iter().flatten());
    }
    let mut cells = Vec::with_capacity(grid.cells.len());
    for cell in &grid.cells {
        let first = starts[cell.columns.first];
        let Some(cuts) = cuts
            .get(&cell.columns.first)
            .filter(|_| cell.columns.is_one())
        else {
            let columns = Span::new(first, starts[cell.columns.last + 1] - 1);
            cells.push(Cell {
                columns,
                ..cell.clone()
            });
            continue;
        };
        let mut parts: Vec<Cell> = (first..=first + cuts.len())
            .map(|column| Cell::new(cell.rows, Span::one(column), Vec::new()))
            .collect();
        for run in &cell.runs {
            let part = cuts.partition_point(|&x| x <= run.middle());
            parts[part].runs.push(Rc::clone(run));
        }
        cells.append(&mut parts);
    }
    let ys = grid.ys.clone();
    grid.with(xs, ys, cells)
}

/// The mark behind a number that is statistically significant.
const STAR: &str = "*";

/// The table without columns of nothing but signs, which belong to the
/// numbers beside them.
fn with_units_joined(mut grid: Grid, looks: &Looks) -> Grid {
    loop {
        let count = grid.count_columns();
        if !looks.take(grid.reading()) {
            return grid;
        }
        let found = grid
            .by_column()
            .iter()
            .enumerate()
            .find_map(|(column, own)| {
                let are_all = |is_sign: &dyn Fn(&str) -> bool| {
                    !own.is_empty() && own.iter().all(|cell| is_sign(&cell.text()))
                };
                let is_behind = |text: &str| SIGNS_BEHIND.contains(&text) || text == STAR;
                if are_all(&|text| SIGNS_BEFORE.contains(&text)) && column + 1 < count {
                    Some((column, column + 1))
                } else if are_all(&is_behind) && column > 0 {
                    Some((column, column - 1))
                } else {
                    None
                }
            });
        let Some((column, to)) = found else {
            return grid;
        };
        for k in 0..grid.cells.len() {
            if grid.cells[k].columns != Span::one(column) || !looks.take(grid.cells.len()) {
                continue;
            }
            let row = grid.cells[k].rows.first;
            let other = grid
                .cells
                .iter()
                .position(|cell| cell.columns.has(to) && cell.rows.has(row));
            if let Some(other) = other {
                let mut runs = std::mem::take(&mut grid.cells[k].runs);
                grid.cells[other].runs.append(&mut runs);
            }
        }
        grid = grid.without_columns(|other| other == column);
    }
}

/// Whether the texts between two drawn lines stand in columns of their own.
fn has_columns_inside(grid: &Grid, looks: &Looks) -> bool {
    let size = grid.size();
    grid.by_column().into_iter().any(|cells| {
        let lines: Vec<Vec<Segment>> = cells
            .into_iter()
            .flat_map(|cell| lines_of(&cell.runs))
            .map(|line| segments(&line.runs, size))
            .collect();
        let has_values = |line: &&Vec<Segment>| {
            line.len() > 1
                && 2 * line.iter().filter(|text| is_value(&text.text)).count() >= line.len()
        };
        let several: Vec<&[Segment]> = lines.iter().filter(has_values).map(Vec::as_slice).collect();
        several.len() >= 3
            && 2 * several.len() >= lines.len()
            && !gutters_of(&several, size, 0.0, looks).is_empty()
    })
}

#[cfg(test)]
mod tests {
    use super::super::made::{grid, page, read, run};
    use super::*;

    /// A grid with more texts at some places of the page.
    fn with_texts(rows: &[&str], more: &[(f64, f64, &str)]) -> Grid {
        let mut table = grid(rows);
        for &(x, y, text) in more {
            let run = run(x, y, text);
            let (middle, level) = (run.middle(), run.level());
            let row = table.ys.partition_point(|&line| line > level) - 1;
            let column = table.xs.partition_point(|&line| line < middle) - 1;
            let cell = table
                .cells
                .iter_mut()
                .find(|cell| cell.rows.has(row) && cell.columns.has(column));
            cell.expect("a cell at that place").runs.push(Rc::new(run));
        }
        table
    }

    #[test]
    fn texts_apart_in_a_cell_over_several_columns_are_cells_of_their_own() {
        let looks = Looks::default();
        let years = [(152.0, 689.0, "2022"), (252.0, 689.0, "2023")];
        let table = with_texts(&["Item|<|<", "Net|1|2"], &years);
        assert_eq!(
            read(&with_columns_split(table, &looks)),
            ["Item|2022|2023", "Net|1|2"]
        );
        // Not where a text goes over the line between them.
        let table = with_texts(
            &["Item|<|<", "Net|1|2"],
            &[(152.0, 689.0, "of 2022 and of the next year")],
        );
        assert_eq!(
            read(&with_columns_split(table, &looks)),
            ["Item|of 2022 and of the next year|<", "Net|1|2"]
        );
        // Nor where nothing stands in the others.
        let table = with_texts(&["Item|<|<", "Net|1|2"], &[(90.0, 689.0, "sold")]);
        assert_eq!(
            read(&with_columns_split(table, &looks)),
            ["Item sold|<|<", "Net|1|2"]
        );
    }

    #[test]
    fn lines_in_nearly_all_rows_of_a_cell_are_cells_of_their_own() {
        let rows = ["a|1", "^|2", "^|3", "^|4", "^|5"];
        let more = [(52.0, 675.0, "b"), (52.0, 661.0, "c"), (52.0, 647.0, "d")];
        assert_eq!(
            read(&with_rows_apart(with_texts(&rows, &more))),
            ["a|1", "b|2", "c|3", "d|4", "|5"]
        );
        let few = with_rows_apart(with_texts(&rows, &more[..2]));
        assert_eq!(read(&few), ["a b c|1", "^|2", "^|3", "^|4", "^|5"]);
    }

    /// A grid of one drawn row under its names, with these lines in it.
    fn band(lines: &[&str]) -> Grid {
        let step = 12.0;
        let height = step * lines.len() as f64;
        let texts: Vec<(f64, f64, &str)> = lines
            .iter()
            .enumerate()
            .flat_map(|(k, line)| {
                let y = 674.0 - step * k as f64;
                line.split('|')
                    .enumerate()
                    .map(move |(column, text)| (52.0 + 100.0 * column as f64, y, text))
            })
            .filter(|(_, _, text)| !text.is_empty())
            .collect();
        let mut table = grid(&["Item|2022|2023", "||"]);
        table.ys[2] = 686.0 - height - 4.0;
        for (x, y, text) in texts {
            let column = ((x - 50.0) / 100.0) as usize;
            table.cells[3 + column].runs.push(Rc::new(run(x, y, text)));
        }
        table
    }

    #[test]
    fn lines_of_numbers_in_one_drawn_row_are_rows() {
        let looks = Looks::default();
        let split = |lines: &[&str]| read(&with_rows_split(band(lines), &looks));
        assert_eq!(
            split(&["Net|1|2", "Costs|3|4"]),
            ["Item|2022|2023", "Net|1|2", "Costs|3|4"]
        );
        // The second line of a label is of the row above it.
        let lines = ["Net|1|2", "sales||", "Costs|3|4"];
        assert_eq!(
            split(&lines),
            ["Item|2022|2023", "Net sales|1|2", "Costs|3|4"]
        );
        // Words in a few lines may be one text, in many they are rows.
        let words = ["a|b|c", "d|e|f", "g|h|i", "j|k|l", "m|n|o"];
        assert_eq!(
            split(&words),
            ["Item|2022|2023", "a d g j m|b e h k n|c f i l o"]
        );
        let more = [&words[..], &["p|q|r"]].concat();
        assert_eq!(split(&more), [&["Item|2022|2023"], &more[..]].concat());
    }

    #[test]
    fn columns_of_texts_in_one_drawn_column_are_parted() {
        let looks = Looks::default();
        let more = [
            (120.0, 675.0, "1"),
            (120.0, 661.0, "2"),
            (120.0, 647.0, "3"),
        ];
        let table = with_texts(&["Item|2022", "a|4", "b|5", "c|6"], &more);
        let parted = with_gutters(table, &looks);
        assert_eq!(read(&parted), ["Item||2022", "a|1|4", "b|2|5", "c|3|6"]);
        // One with a cell over several columns keeps it.
        let table = with_texts(&["Item|<", "a|4", "b|5", "c|6"], &more);
        assert_eq!(
            read(&with_gutters(table, &looks)),
            ["Item|<|<", "a|1|4", "b|2|5", "c|3|6"]
        );
        // A space as wide as one between two words parts nothing, and neither
        // does one that most of the cells lack.
        let near = [(62.0, 675.0, "1"), (62.0, 661.0, "2"), (62.0, 647.0, "3")];
        assert_eq!(
            with_gutters(
                with_texts(&["Item|2022", "a|4", "b|5", "c|6"], &near),
                &looks
            )
            .count_columns(),
            2
        );
        let rows = ["Item|2022", "a|4", "b|5", "c|6", "d|7", "e|8"];
        assert_eq!(
            with_gutters(with_texts(&rows, &more[..2]), &looks).count_columns(),
            2
        );
    }

    #[test]
    fn columns_of_signs_are_of_the_numbers_beside_them() {
        let looks = Looks::default();
        let table = grid(&["Net|$|11|%|$|12", "Costs|$|21|%|$|22"]);
        assert_eq!(
            read(&with_units_joined(table, &looks)),
            ["Net|$ 11 %|$ 12", "Costs|$ 21 %|$ 22"]
        );
        let stars = grid(&["Net|11|*|12", "Costs|21|*|22"]);
        assert_eq!(
            read(&with_units_joined(stars, &looks)),
            ["Net|11 *|12", "Costs|21 *|22"]
        );
        // At the end of the table nothing is behind a sign, and at its front
        // nothing before one.
        for alone in [&["Net|11|$", "Costs|21|$"], &["%|Net|11", "%|Costs|21"]] {
            assert_eq!(read(&with_units_joined(grid(alone), &looks)), *alone);
        }
    }

    #[test]
    fn a_grid_is_read_anew_where_columns_stand_between_its_lines() {
        let rows = ["Item|2022|2023", "Net|1|2", "Costs|3|4", "Taxes|5|6"];
        let mut table = grid(&["|", "|", "|", "|"]);
        table.xs = vec![50.0, 150.0, 350.0];
        let mut runs = Vec::new();
        for (row, texts) in rows.iter().enumerate() {
            for (column, text) in texts.split('|').enumerate() {
                let own = run(
                    52.0 + 100.0 * column as f64,
                    689.0 - 14.0 * row as f64,
                    text,
                );
                table.cells[2 * row + column.min(1)]
                    .runs
                    .push(Rc::new(own.clone()));
                runs.push(own);
            }
        }
        let refined = refined(table, &page(runs, Vec::new()));
        assert_eq!(read(&refined), rows);
        assert_eq!((refined.names, refined.by_text), (Some(1), true));
    }
}
