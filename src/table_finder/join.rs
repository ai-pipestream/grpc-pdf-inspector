// SPDX-License-Identifier: Apache-2.0

//! Grids that are one table, and tables in one grid.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::above::has_names;
use super::by_text::one_in_each_place;
use super::grid::{Cell, Grid, Span, area_between, common_columns};
use super::header_rows::header_rows;
use super::looks::Looks;
use super::names::TableColumns;
use super::runs::{by, lines_of, median};
use super::segments::{Segment, segments};
use super::values::{is_number, is_sequence};
use super::{Area, Page};

/// Of tables that lie over each other for the most part the one with more
/// texts stays.
pub(super) fn once(grids: Vec<Grid>, looks: &Looks) -> Vec<Grid> {
    let mut order: Vec<usize> = (0..grids.len()).collect();
    let texts: Vec<usize> = grids.iter().map(|grid| grid.full().count()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(texts[k]));
    let mut kept: Vec<Area> = Vec::new();
    let mut is_kept = vec![false; grids.len()];
    for k in order.into_iter().filter(|_| looks.take(grids.len())) {
        let area = grids[k].area;
        let is_over =
            |other: &Area| area.shared(other) > 0.5 * area.size().min(other.size()).max(1.0);
        if !kept.iter().any(is_over) {
            kept.push(area);
            is_kept[k] = true;
        }
    }
    grids
        .into_iter()
        .zip(is_kept)
        .filter(|(_, is_kept)| *is_kept)
        .map(|(grid, _)| grid)
        .collect()
}

/// What stands above a grid is of the grid below it only as far as no other
/// one has it.
pub(super) fn crowns_apart(grids: Vec<Grid>) -> Vec<Grid> {
    let mut held: HashMap<(usize, usize), usize> = HashMap::new();
    for word in grids.iter().flat_map(Grid::words) {
        *held.entry(word).or_default() += 1;
    }
    let is_shared = |cell: &&Cell| {
        cell.runs
            .iter()
            .flat_map(|run| run.words())
            .any(|word| held[&word] > 1)
    };
    let own = |grid: Grid| {
        let above = grid
            .cells
            .iter()
            .filter(|cell| cell.rows.first < grid.crown);
        let Some(last) = above.filter(is_shared).map(|cell| cell.rows.last).max() else {
            return grid;
        };
        let grid = grid.without_rows(|row| row <= last);
        Grid {
            area: Area {
                top: grid.ys[0],
                ..grid.area
            },
            ..grid
        }
    };
    grids.into_iter().map(own).collect()
}

/// Tables that have no text in common: what two of them hold is of the one
/// with more texts, and what one holds twice is where it is first. That comes
/// from regions that touch: both have the line between them, and their tables
/// can be one.
pub(super) fn each_text_once(mut grids: Vec<Grid>) -> Vec<Grid> {
    let mut order: Vec<usize> = (0..grids.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(grids[k].full().count()));
    let mut held: HashSet<(usize, usize)> = HashSet::new();
    for k in order {
        let mut lost: BTreeSet<usize> = BTreeSet::new();
        for cell in &mut grids[k].cells {
            let runs = cell.runs.len();
            cell.runs
                .retain(|run| !run.words().any(|word| held.contains(&word)));
            if cell.runs.len() < runs {
                lost.extend(cell.rows.all());
            }
            held.extend(cell.runs.iter().flat_map(|run| run.words()));
        }
        // Rows that held nothing else go as well.
        let left: BTreeSet<usize> = grids[k].full().flat_map(|cell| cell.rows.all()).collect();
        lost.retain(|row| !left.contains(row));
        if !lost.is_empty() && !left.is_empty() {
            let grid = grids[k].clone().without_rows(|row| lost.contains(&row));
            grids[k] = Grid {
                area: area_between(&grid.xs, &grid.ys),
                ..grid
            };
        }
    }
    grids
}

/// A line of a page, and at which height it is.
struct Between {
    level: f64,
    texts: Vec<Segment>,
}

/// Grids one under the other with the same columns are one table, unless the
/// lower one has names of its own.
pub(super) fn stacked(grids: Vec<Grid>, page: &Page) -> Vec<Grid> {
    if grids.len() < 2 {
        return grids;
    }
    let size = median(page.runs.iter().map(|run| run.size)).unwrap_or(10.0);
    let lines: Vec<Between> = lines_of(&page.runs)
        .iter()
        .map(|line| Between {
            level: line.level,
            texts: segments(&line.runs, size),
        })
        .collect();
    let mut todo = grids;
    todo.sort_by(|a, b| by(b.area.top, a.area.top));
    let mut out = Vec::new();
    while !todo.is_empty() {
        let mut upper = todo.remove(0);
        while let Some((k, joined)) = todo
            .iter()
            .enumerate()
            .find_map(|(k, lower)| Some((k, joined(&upper, lower, &lines, size, page)?)))
        {
            upper = joined;
            todo.remove(k);
        }
        out.push(upper);
    }
    out
}

/// Two grids as one table, where they are one.
fn joined(upper: &Grid, lower: &Grid, lines: &[Between], size: f64, page: &Page) -> Option<Grid> {
    let gap = upper.area.bottom - lower.area.top;
    if !page.looks.take(1) || !(-2.0..=2.6 * size).contains(&gap) {
        return None;
    }
    if !page.looks.take(upper.xs.len() * lower.xs.len()) {
        return None;
    }
    let xs = if upper.by_text == lower.by_text {
        common_columns(&upper.xs, &lower.xs, 6.0, 4.0)?
    } else {
        drawn_columns(upper, lower)?
    };
    if !page
        .looks
        .take(lines.len() + upper.reading() + lower.reading())
    {
        return None;
    }
    let (left, right) = (xs[0], xs[xs.len() - 1]);
    let is_beside = |text: &&Segment| text.left < right && text.right > left;
    let between: Vec<Vec<&Segment>> = lines
        .iter()
        .filter(|line| lower.area.top < line.level && line.level < upper.area.bottom)
        .map(|line| line.texts.iter().filter(is_beside).collect())
        .filter(|texts: &Vec<&Segment>| !texts.is_empty())
        .collect();
    let is_crossing = |text: &&Segment| {
        xs[1..xs.len() - 1]
            .iter()
            .any(|&x| text.left + 2.0 < x && x < text.right - 2.0)
    };
    let are_rows = between.len() <= 2
        && between
            .iter()
            .all(|texts| texts.len() > 1 && !texts.iter().any(is_crossing));
    if !are_rows || repeats_names(upper, lower) {
        return None;
    }
    let columns = TableColumns::new(xs.clone(), page, size, 0.0);
    let mut cells = upper.clone().on_columns(&xs).cells;
    let mut ys = upper.ys.clone();
    let mut rows = upper.count_rows();
    for texts in between {
        let mut own: Vec<Cell> = (0..columns.count())
            .map(|column| Cell::new(Span::one(rows), Span::one(column), Vec::new()))
            .collect();
        for text in &texts {
            own[columns.at(text.left + 2.0)]
                .runs
                .extend(text.runs.iter().cloned());
        }
        cells.extend(own);
        rows += 1;
        let runs = texts.iter().flat_map(|text| &text.runs);
        ys.push(runs.map(|run| run.y).fold(f64::MAX, f64::min));
    }
    ys.pop();
    ys.extend(&lower.ys);
    // No line is above the one before it, wherever a text stands.
    for row in 1..ys.len() {
        ys[row] = ys[row].min(ys[row - 1]);
    }
    let area = Area {
        left,
        bottom: lower.area.bottom,
        right,
        top: upper.area.top,
    };
    let below = lower.clone().on_columns(&xs).cells.into_iter();
    cells.extend(below.map(|cell| Cell {
        rows: cell.rows.behind(rows),
        ..cell
    }));
    Some(Grid {
        area,
        names: upper.names,
        ..upper.clone().with(xs, ys, cells)
    })
}

/// The columns of the one of two grids that is drawn, when the texts of the
/// other one stand in them.
fn drawn_columns(upper: &Grid, lower: &Grid) -> Option<Vec<f64>> {
    let (drawn, other) = if upper.by_text {
        (lower, upper)
    } else {
        (upper, lower)
    };
    let is_within = |cell: &Cell| {
        let (left, right) = (
            drawn.xs[cell.columns.first],
            drawn.xs[cell.columns.last + 1],
        );
        cell.ink()
            .is_some_and(|ink| left - 2.0 <= ink.0 && ink.1 <= right + 2.0)
    };
    let are_same = drawn.count_columns() == other.count_columns() && other.full().all(is_within);
    are_same.then(|| drawn.xs.clone())
}

/// What some cells say.
fn texts_of(cells: &[&Cell]) -> Vec<String> {
    cells.iter().map(|cell| cell.text()).collect()
}

/// Whether the lower of two grids begins with names: those of the upper one
/// again, or words over numbers, or bold ones.
pub(super) fn repeats_names(upper: &Grid, lower: &Grid) -> bool {
    let rows = lower.by_row();
    if matches!(rows[0][..], [name] if name.columns.first > 0) {
        // A name over several columns.
        return true;
    }
    let Some(row) = rows.iter().position(|row| row.len() >= 2) else {
        return true;
    };
    let names: BTreeSet<String> = upper
        .by_row()
        .iter()
        .take(3)
        .flat_map(|row| texts_of(row))
        .collect();
    let own = texts_of(&rows[row]);
    let again = own
        .iter()
        .filter(|&text| names.contains(text) && !is_number(text))
        .count();
    if 5 * again >= 3 * own.len() {
        return true;
    }
    let below: Vec<String> = rows[row + 1..]
        .iter()
        .take(6)
        .flat_map(|row| texts_of(row).into_iter().skip(1))
        .collect();
    let numbers = below.iter().filter(|text| is_number(text)).count();
    let is_over_numbers =
        !below.is_empty() && 2 * numbers >= below.len() && !own.iter().any(|text| is_number(text));
    (is_over_numbers || row == 0 && has_names(lower)) && !has_titles(lower, upper)
}

/// Whether what stands over the values of a grid names few of their columns:
/// titles of a section, not names. Numbers that only go up are names, and so
/// are those of the grid above it.
fn has_titles(grid: &Grid, upper: &Grid) -> bool {
    let is_value = |cell: &&Cell| cell.columns.first > 0 && is_number(&cell.text());
    let Some(first) = grid
        .full()
        .filter(is_value)
        .map(|cell| cell.rows.first)
        .min()
    else {
        return false;
    };
    let above: BTreeSet<String> = upper.full().map(Cell::text).collect();
    let own = texts_of(&grid.by_row()[first]);
    let again = own.iter().filter(|&text| above.contains(text)).count();
    let behind: Vec<&str> = own.iter().skip(1).map(String::as_str).collect();
    if 2 * again >= own.len() || is_sequence(&behind) {
        return false;
    }
    let columns = |cells: &mut dyn Iterator<Item = &Cell>| -> usize {
        cells
            .map(|cell| cell.columns.first)
            .collect::<BTreeSet<usize>>()
            .len()
    };
    let is_name =
        |cell: &&Cell| cell.rows.last < first && cell.columns.is_one() && cell.columns.first > 0;
    let values = columns(&mut grid.full().filter(is_value));
    let names = columns(&mut grid.full().filter(is_name));
    first > 0 && values >= 3 && 2 * names < values
}

/// The name nearest to the values for each column, and how many rows the
/// names take.
fn names_of(grid: &Grid) -> (Vec<String>, usize) {
    let rows = grid.names.unwrap_or_else(|| header_rows(grid));
    let mut names = vec![String::new(); grid.count_columns()];
    for cell in grid
        .full()
        .filter(|cell| cell.rows.first < rows.max(1) && cell.columns.is_one())
    {
        names[cell.columns.first].push_str(&cell.text());
    }
    (names, rows)
}

/// Tables of the same names side by side, with a wider space between them
/// than between their columns, are tables of their own.
pub(super) fn parted_beside(grid: Grid, looks: &Looks) -> Vec<Grid> {
    if grid.is_framed {
        return vec![grid];
    }
    let (names, rows) = names_of(&grid);
    let count = names.len();
    if rows < 1 || count < 4 || names.iter().any(String::is_empty) {
        return vec![grid];
    }
    let comes_again = |&columns: &usize| {
        let different: BTreeSet<&String> = names[..columns].iter().collect();
        count.is_multiple_of(columns)
            && different.len() == columns
            && names
                .iter()
                .enumerate()
                .all(|(k, name)| *name == names[k % columns])
    };
    let Some(columns) = (2..=count / 2).find(comes_again) else {
        return vec![grid];
    };
    let Some(ink) = grid.ink().into_iter().collect::<Option<Vec<_>>>() else {
        return vec![grid];
    };
    let (mut between, mut within) = (f64::MAX, f64::MIN);
    for (k, pair) in ink.windows(2).enumerate() {
        let space = pair[1].0 - pair[0].1;
        if (k + 1).is_multiple_of(columns) {
            between = between.min(space);
        } else {
            within = within.max(space);
        }
    }
    if between < 1.2 * within {
        return vec![grid];
    }
    let parts: Vec<Grid> = (0..count)
        .step_by(columns)
        .filter(|_| looks.take(grid.reading()))
        .filter_map(|first| part_of(&grid, Span::new(first, first + columns - 1)))
        .collect();
    if parts.is_empty() { vec![grid] } else { parts }
}

/// Some columns of a grid as a grid of their own, with the rows that hold a
/// text in them.
fn part_of(grid: &Grid, columns: Span) -> Option<Grid> {
    let cells: Vec<Cell> = grid
        .cells
        .iter()
        .filter(|cell| columns.has(cell.columns.first) && columns.has(cell.columns.last))
        .map(|cell| Cell {
            columns: Span::new(
                cell.columns.first - columns.first,
                cell.columns.last - columns.first,
            ),
            ..cell.clone()
        })
        .collect();
    let used: BTreeSet<usize> = cells
        .iter()
        .filter(|cell| !cell.is_empty())
        .flat_map(|cell| cell.rows.all())
        .collect();
    if used.is_empty() {
        return None;
    }
    let xs = grid.xs[columns.first..=columns.last + 1].to_vec();
    let names = grid
        .names
        .map(|names| used.iter().filter(|&&row| row < names).count());
    let part = Grid {
        names,
        ..grid.clone().with(xs, grid.ys.clone(), cells)
    };
    let mut part = part.without_rows(|row| !used.contains(&row));
    // What went over several of the parts has left its places.
    part.cells = one_in_each_place(part.cells, part.ys.len() - 1, part.xs.len() - 1);
    Some(Grid {
        area: area_between(&part.xs, &part.ys),
        ..part
    })
}

/// A table in which the names come again further down is as many tables,
/// where no lines say that it is one.
pub(super) fn parted_below(grid: Grid, looks: &Looks) -> Vec<Grid> {
    if !grid.by_text || grid.is_framed {
        return vec![grid];
    }
    let rows = grid.count_rows();
    let texts: Vec<Vec<String>> = grid.by_row().iter().map(|row| texts_of(row)).collect();
    let is_word = |text: &&String| {
        !is_number(text) && text.chars().filter(|c| c.is_alphabetic()).count() >= 3
    };
    let words = |row: usize| texts[row].iter().filter(is_word).collect::<Vec<_>>();
    let has_no_number = |row: usize| !texts[row].iter().skip(1).any(|text| is_number(text));
    let Some(first) = (0..rows.min(3)).find(|&row| words(row).len() >= 2 && has_no_number(row))
    else {
        return vec![grid];
    };
    let names = words(first);
    let known: BTreeSet<&String> = names.iter().copied().collect();
    let over_first = first.checked_sub(1).map(|above| &texts[above]);
    let mut cuts: Vec<usize> = Vec::new();
    for row in first + 2..rows.saturating_sub(1) {
        let own = words(row);
        let same = own.iter().filter(|text| known.contains(*text)).count();
        if own.len() < 2 || 5 * same < 4 * own.len().max(names.len()) {
            continue;
        }
        // What is over the names goes with them: a label, or the same names
        // over several columns.
        let floor = cuts.last().copied().unwrap_or(first) + 1;
        let is_over = |row: &usize| texts[*row].len() <= 1 || Some(&texts[*row]) == over_first;
        let over = (floor + 1..row).rev().take_while(is_over).count();
        cuts.push(row - over);
    }
    let is_cut = |cell: &Cell| {
        let next = cuts.partition_point(|&cut| cut <= cell.rows.first);
        cuts.get(next).is_some_and(|&cut| cut <= cell.rows.last)
    };
    if cuts.is_empty() || grid.cells.iter().any(is_cut) {
        return vec![grid];
    }
    let starts = [0].into_iter().chain(cuts.iter().copied());
    let ends = cuts.iter().copied().chain([rows]);
    starts
        .zip(ends)
        .filter(|_| looks.take(grid.reading()))
        .map(|(start, end)| {
            let part = grid.clone().without_rows(|row| row < start || row >= end);
            Grid {
                area: area_between(&part.xs, &part.ys),
                ..part
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
