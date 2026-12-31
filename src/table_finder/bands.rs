// SPDX-License-Identifier: Apache-2.0

//! Tables with every second row or so on a ground of its own: the shaded
//! rows are boxes, and those between them stand on the bare page.

use std::rc::Rc;

use super::grid::{Cell, Grid, Span, area_between, common_columns};
use super::looks::Looks;
use super::runs::{Run, by, lines_of, median};
use super::segments::{Segment, segments};
use super::{Area, Page};

/// The most lines of text between two shaded rows.
const MOST_LINES: usize = 6;

/// The farthest that two shaded rows are from each other, in font sizes.
const FARTHEST: f64 = 6.0;

/// Shaded rows of one table as one grid, with the rows between them. The
/// grids are still without their texts.
pub(super) fn with_rows_between(mut grids: Vec<Grid>, page: &Page) -> Vec<Grid> {
    if grids.len() < 2 {
        return grids;
    }
    let mut runs = page.runs.clone();
    runs.sort_by(|a, b| by(a.level(), b.level()));
    grids.sort_by(|a, b| by(b.area.top, a.area.top));
    let mut out: Vec<Shaded> = Vec::new();
    for grid in grids {
        let rows = grid.count_rows();
        let has_columns =
            |other: &Shaded| common_columns(&other.table.xs, &grid.xs, 2.0, 2.0).is_some();
        let goes_on = |above: &Shaded| {
            page.looks.take(1)
                && are_shaded_rows(
                    &above.table,
                    &grid,
                    &runs,
                    above.last == 1 || rows == 1,
                    &page.looks,
                )
                && page
                    .looks
                    .take(above.table.reading() + out.len() * grid.xs.len())
                && !out.iter().any(|other| {
                    is_between(&other.table.area, &above.table.area, &grid.area)
                        && has_columns(other)
                })
        };
        match out.iter().rposition(goes_on) {
            Some(above) => {
                let above = &mut out[above];
                above.space = Some(above.table.area.bottom - grid.area.top);
                above.last = rows;
                add_below(&mut above.table, grid);
            }
            None => out.push(Shaded {
                table: grid,
                last: rows,
                space: None,
            }),
        }
    }
    let with_last_row = |Shaded { table, last, space }: Shaded| match space {
        Some(space) if last == 1 => with_row_below(table, space, &runs, &page.looks),
        _ => table,
    };
    with_empty_rows_between(out, &runs, &page.looks)
        .into_iter()
        .map(with_last_row)
        .collect()
}

/// Joins the parts of tables that have a row without a text between them: a
/// space as high as their lowest row.
fn with_empty_rows_between(parts: Vec<Shaded>, runs: &[Rc<Run>], looks: &Looks) -> Vec<Shaded> {
    let mut out: Vec<Shaded> = Vec::new();
    for part in parts {
        let goes_on = |above: &Shaded| {
            let space = above.table.area.bottom - part.table.area.top;
            let between = (part.table.area.top, above.table.area.bottom);
            let rows = [&above.table, &part.table]
                .into_iter()
                .flat_map(|table| table.ys.windows(2));
            // A rule close to the end of a row takes some of its height.
            let is_as_high = |row: f64| 3.0 * (space - row).abs() <= row;
            looks.take(1)
                && (above.space.is_some() || part.space.is_some())
                && looks.take(above.table.reading() + part.table.reading())
                && rows
                    .map(|ys| ys[0] - ys[1])
                    .reduce(f64::min)
                    .is_some_and(is_as_high)
                && common_columns(&above.table.xs, &part.table.xs, 2.0, 2.0).is_some()
                && runs_between(runs, between, &above.table, looks).is_empty()
        };
        match out.iter().rposition(goes_on) {
            Some(above) => {
                let above = &mut out[above];
                (above.last, above.space) = (part.last, part.space.or(above.space));
                add_below(&mut above.table, part.table);
            }
            None => out.push(part),
        }
    }
    out
}

/// Whether an area is below one of two others, over the other one, and in
/// its breadth.
fn is_between(area: &Area, above: &Area, below: &Area) -> bool {
    area.top <= above.bottom
        && below.top <= area.bottom
        && area.left < below.right
        && below.left < area.right
}

/// A table as far as it is known from its shaded rows.
struct Shaded {
    table: Grid,
    /// How many rows its last part has.
    last: usize,
    /// How high the last space between two parts is.
    space: Option<f64>,
}

/// The table with the row below its last shaded one, which stands on the bare
/// page as those between them do and is as high: nothing drawn says that it is
/// there.
fn with_row_below(mut table: Grid, height: f64, runs: &[Rc<Run>], looks: &Looks) -> Grid {
    let bottom = table.area.bottom - height;
    let own = runs_between(runs, (bottom, table.area.bottom), &table, looks);
    let Some(size) = median(own.iter().map(|run| run.size)) else {
        return table;
    };
    let lines: Vec<Vec<Segment>> = lines_of(&own)
        .iter()
        .map(|line| segments(&line.runs, size))
        .collect();
    let inner = &table.xs[1..table.xs.len() - 1];
    let is_row =
        |line: &Vec<Segment>| line.len() >= 2 && !line.iter().any(|text| is_crossing(text, inner));
    if lines.len() != 1 || !lines.iter().all(is_row) {
        return table;
    }
    let row = Span::one(table.count_rows());
    let cells =
        (0..table.count_columns()).map(|column| Cell::new(row, Span::one(column), Vec::new()));
    table.cells.extend(cells);
    table.ys.push(bottom);
    table.area.bottom = bottom;
    table
}

/// The texts between two heights that stand in the breadth of a grid. `runs`
/// go up the page.
fn runs_between(
    runs: &[Rc<Run>],
    (low, high): (f64, f64),
    grid: &Grid,
    looks: &Looks,
) -> Vec<Rc<Run>> {
    let first = runs.partition_point(|run| run.level() <= low);
    let end = runs.partition_point(|run| run.level() < high).max(first);
    if !looks.take(end - first) {
        return Vec::new();
    }
    let (left, right) = (grid.area.left - 2.0, grid.area.right + 2.0);
    let is_within = |run: &&Rc<Run>| (left..=right).contains(&run.middle());
    runs[first..end].iter().filter(is_within).cloned().collect()
}

/// Whether words go over a line between two columns.
fn is_crossing(text: &Segment, lines: &[f64]) -> bool {
    text.text.contains(char::is_alphabetic)
        && lines
            .iter()
            .any(|&x| text.left + 2.0 < x && x < text.right - 2.0)
}

/// Adds a grid, and the row between, to the one above it.
fn add_below(above: &mut Grid, below: Grid) {
    let xs = if above.xs.len() >= below.xs.len() {
        above.xs.clone()
    } else {
        below.xs.clone()
    };
    let below = below.on_columns(&xs);
    let upper = above.clone().on_columns(&xs);
    let rows = upper.count_rows();
    let between = (0..upper.count_columns())
        .map(|column| Cell::new(Span::one(rows), Span::one(column), Vec::new()));
    let own = below.cells.into_iter();
    let own = own.map(|cell| Cell {
        rows: cell.rows.behind(rows + 1),
        ..cell
    });
    let cells = upper
        .cells
        .iter()
        .cloned()
        .chain(between)
        .chain(own)
        .collect();
    let ys: Vec<f64> = upper.ys.iter().chain(&below.ys).copied().collect();
    let area = area_between(&xs, &ys);
    *above = Grid {
        area,
        ..upper.with(xs, ys, cells)
    };
}

/// Whether two grids are shaded rows of one table. `runs` go up the page.
fn are_shaded_rows(
    above: &Grid,
    below: &Grid,
    runs: &[Rc<Run>],
    is_one: bool,
    looks: &Looks,
) -> bool {
    let space = above.area.bottom - below.area.top;
    if space <= 2.0 {
        return false;
    }
    let Some(xs) = common_columns(&above.xs, &below.xs, 2.0, 2.0) else {
        return false;
    };
    let own = runs_between(runs, (below.area.top, above.area.bottom), above, looks);
    let Some(size) = median(own.iter().map(|run| run.size)) else {
        return false;
    };
    if space > FARTHEST * size {
        return false;
    }
    let lines: Vec<Vec<Segment>> = lines_of(&own)
        .iter()
        .map(|line| segments(&line.runs, size))
        .collect();
    if lines.is_empty() || lines.len() > if is_one { MOST_LINES } else { 1 } {
        return false;
    }
    let second = xs[1];
    let inner = &xs[1..xs.len() - 1];
    // A label may go on over the columns where nothing else stands.
    let is_row = |line: &Vec<Segment>| {
        !line.iter().any(|text| is_crossing(text, inner))
            || line.len() == 1 && line[0].left < second
    };
    if !lines.iter().all(is_row) {
        return false;
    }
    // Words over numbers name the columns of another table.
    let behind = |texts: &mut dyn Iterator<Item = &Segment>| {
        let (mut numbers, mut words) = (0, 0);
        for text in texts.filter(|text| text.middle() > second) {
            if text.is_number {
                numbers += 1
            } else {
                words += 1
            }
        }
        (numbers, words)
    };
    let (numbers, words) = behind(&mut lines.iter().flatten());
    if !is_one && numbers == 0 {
        return false;
    }
    let next = runs_between(runs, (below.ys[1], below.ys[0]), above, looks);
    let next: Vec<Vec<Segment>> = lines_of(&next)
        .iter()
        .map(|line| segments(&line.runs, size))
        .collect();
    let (next_numbers, next_words) = behind(&mut next.iter().flatten());
    !(numbers == 0 && words > 0 && next_numbers > 0 && next_numbers >= next_words)
}

#[cfg(test)]
mod tests {
    use super::super::drawn::{grids_of, rows_joined};
    use super::super::made::{At::*, SHEET, read, rows, run, shade};
    use super::*;

    /// A page with rows 14 apart of which some are on a ground, cell by cell.
    fn shaded(texts: &[&str], grounds: &[usize], also: Vec<Run>) -> Vec<Vec<String>> {
        let columns = [From(72.0), To(240.0), To(320.0)];
        let mut runs = rows(700.0, 14.0, &columns, texts);
        runs.extend(also);
        let ends = [70.0, 170.0, 250.0, 330.0];
        let boxes = grounds.iter().flat_map(|&row| {
            let y = 696.0 - 14.0 * row as f64;
            ends.windows(2)
                .map(move |pair| shade(pair[0], y, pair[1] - pair[0], 14.0))
        });
        let page = Page::new(runs, Vec::new(), boxes.collect(), SHEET);
        rows_joined(grids_of(&page, true), &page.looks)
            .iter()
            .map(read)
            .collect()
    }

    const TABLE: [&str; 5] = [
        "Net sales|1|2",
        "Costs|3|4",
        "Taxes|5|6",
        "Profit|7|8",
        "Shares|9|10",
    ];

    #[test]
    fn rows_between_shaded_ones_are_of_the_same_table() {
        assert_eq!(shaded(&TABLE, &[0, 2, 4], Vec::new()), [TABLE]);
    }

    #[test]
    fn a_row_below_the_last_shaded_one_is_of_the_table() {
        assert_eq!(shaded(&TABLE, &[0, 2], Vec::new()), [&TABLE[..4]]);
        assert_eq!(shaded(&TABLE, &[1, 3], Vec::new()), [&TABLE[1..]]);
        // A text alone is none, nor is one that stands further below.
        let texts = ["Net sales|1|2", "Costs|3|4", "Taxes|5|6", "A note"];
        assert_eq!(shaded(&texts, &[0, 2], Vec::new()), [&texts[..3]]);
        let far = vec![run(72.0, 648.0, "Profit"), run(230.0, 648.0, "7")];
        assert_eq!(shaded(&texts[..3], &[0, 2], far), [&texts[..3]]);
        // After one shaded row nothing says that a row follows.
        assert_eq!(shaded(&TABLE[..2], &[0], Vec::new()), [&TABLE[..1]]);
    }

    #[test]
    fn a_shaded_row_goes_on_with_the_last_one_above_it() {
        // Each row on a ground of its own, with more space between two of them
        // than lines that touch have.
        let runs = rows(
            700.0,
            20.0,
            &[From(72.0), To(240.0)],
            &["Net sales|1", "Costs|3", "Taxes|5"],
        );
        let boxes = [696.0, 676.0, 656.0]
            .iter()
            .flat_map(|&y| [shade(70.0, y, 100.0, 14.0), shade(170.0, y, 80.0, 14.0)]);
        let page = Page::new(runs, Vec::new(), boxes.collect(), SHEET);
        let found: Vec<Vec<String>> = rows_joined(grids_of(&page, true), &page.looks)
            .iter()
            .map(read)
            .collect();
        assert_eq!(found, [["Net sales|1", "Costs|3", "Taxes|5"]]);
    }

    #[test]
    fn a_row_without_a_text_is_of_the_table_as_well() {
        // On the bare page, and on a ground of its own.
        let texts = [
            "Net sales|1|2",
            "Costs|3|4",
            "Taxes|5|6",
            "||",
            "Profit|7|8",
            "Shares|9|10",
            "||",
            "Staff|11|12",
            "All|13|14",
        ];
        assert_eq!(shaded(&texts, &[0, 2, 4, 6, 8], Vec::new()), [texts]);
        // The same before the first two that have a row between them.
        let texts = [
            "Net sales|1|2",
            "||",
            "Taxes|5|6",
            "Costs|3|4",
            "Profit|7|8",
        ];
        assert_eq!(shaded(&texts, &[0, 2, 4], Vec::new()), [texts]);
        // A higher space is none of the rows.
        let texts = [
            "Net sales|1|2",
            "Costs|3|4",
            "Taxes|5|6",
            "",
            "",
            "Profit|7|8",
        ];
        assert_eq!(
            shaded(&texts, &[0, 2, 5], Vec::new()),
            [&texts[..3], &texts[5..]]
        );
    }

    #[test]
    fn shaded_rows_beside_each_other_are_of_two_tables() {
        let texts = ["Net sales|1|2", "Costs|3|4", "Taxes|5|6"];
        let mut runs = Vec::new();
        let mut boxes = Vec::new();
        for left in [70.0, 340.0] {
            runs.extend(rows(
                700.0,
                14.0,
                &[From(left + 2.0), To(left + 170.0), To(left + 250.0)],
                &texts,
            ));
            boxes.extend([696.0, 668.0].iter().flat_map(|&y| {
                [
                    shade(left, y, 100.0, 14.0),
                    shade(left + 100.0, y, 80.0, 14.0),
                    shade(left + 180.0, y, 80.0, 14.0),
                ]
            }));
        }
        let page = Page::new(runs, Vec::new(), boxes, SHEET);
        let found: Vec<Vec<String>> = rows_joined(grids_of(&page, true), &page.looks)
            .iter()
            .map(read)
            .collect();
        assert_eq!(found, [texts, texts]);
    }

    #[test]
    fn a_line_of_text_between_two_shaded_rows_is_no_row() {
        // Its words go over the lines between the columns.
        let texts = ["Net sales|1|2", "", "Taxes|5|6"];
        let line = run(
            72.0,
            686.0,
            "a line of the text that goes over the columns below",
        );
        assert_eq!(shaded(&texts, &[0, 2], vec![line]).len(), 2);
        // A label that ends before the numbers of its row begin is one.
        let texts = ["Net sales|1|2", "Costs of the goods|<|4", "Taxes|5|6"];
        assert_eq!(shaded(&texts, &[0, 2], Vec::new()).len(), 1);
    }

    #[test]
    fn names_over_the_numbers_of_the_next_one_begin_another_table() {
        let texts = ["Net sales|1|2", "|Year|Total", "Taxes|5|6"];
        assert_eq!(shaded(&texts, &[0, 2], Vec::new()).len(), 2);
        // Words over words are a row.
        let texts = ["Net|yes|no", "|maybe|never", "Tax|no|yes"];
        assert_eq!(shaded(&texts, &[0, 2], Vec::new()).len(), 1);
    }

    #[test]
    fn grids_with_nothing_or_too_much_between_them_are_two() {
        let texts = ["Net sales|1|2", "", "Taxes|5|6"];
        assert_eq!(
            shaded(&texts, &[0, 2], Vec::new()).len(),
            2,
            "nothing between"
        );
        // Several rows each, and words between them.
        let texts = ["a|1|2", "b|3|4", "c|high|low", "d|5|6", "e|7|8"];
        assert_eq!(shaded(&texts, &[0, 1, 3, 4], Vec::new()).len(), 2);
        let texts = ["a|1|2", "b|3|4", "c|9|9", "d|5|6", "e|7|8"];
        assert_eq!(shaded(&texts, &[0, 1, 3, 4], Vec::new()).len(), 1);
    }
}
