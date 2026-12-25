// SPDX-License-Identifier: Apache-2.0

//! What stands above a drawn grid in its columns and belongs to it: the names
//! of the columns, and rows that the drawn lines do not hold.

use std::rc::Rc;

use super::by_text::{Placed, Row, one_in_each_place, put_row};
use super::grid::{Cell, Grid, lines_between};
use super::names::{TableColumns, names_above};
use super::runs::{Run, by, lines_of, median};
use super::segments::{Segment, segments};
use super::values::is_number;
use super::{Area, Page};

/// The rows of a grid that a text begins in.
fn full_rows(grid: &Grid) -> Vec<Vec<&Cell>> {
    let mut rows = grid.by_row();
    rows.retain(|row| !row.is_empty());
    rows
}

fn count_numbers(cells: &[&Cell]) -> usize {
    cells.iter().filter(|cell| is_number(&cell.text())).count()
}

/// The rows at the top that are looked at for names over values.
const TOP_ROWS: usize = 7;

/// Whether the first row of a grid names what is below it: words over
/// numbers, or bold over plain.
pub(super) fn has_names(grid: &Grid) -> bool {
    let rows = full_rows(grid);
    let near = rows.partition_point(|row| row[0].rows.first < TOP_ROWS);
    let [first, rest @ ..] = &rows[..near] else {
        return true;
    };
    if rest.is_empty() {
        return true;
    }
    if first.len() == 1 && first[0].columns.first == 0 {
        // The label of a section.
        return false;
    }
    let rest: Vec<&Cell> = rest.iter().flatten().copied().collect();
    let bold = |cells: &[&Cell]| {
        let bold = cells
            .iter()
            .filter(|cell| cell.runs.iter().all(|run| run.bold))
            .count();
        bold as f64 / cells.len() as f64
    };
    if bold(first) >= 0.8 && bold(&rest) <= 0.5 {
        return true;
    }
    let behind: Vec<&Cell> = rest
        .into_iter()
        .filter(|cell| cell.columns.first > 0)
        .collect();
    !behind.is_empty()
        && 2 * count_numbers(&behind) >= behind.len()
        && count_numbers(first) == 0
        && (first.len() >= 2 || !first[0].columns.is_one())
}

/// Whether two rows of a grid hold numbers, or most of its rows words beside
/// each other.
pub(super) fn has_values(grid: &Grid) -> bool {
    let rows = full_rows(grid);
    count_rows_with_numbers(&rows) >= 2 || rows.iter().filter(|row| row.len() >= 2).count() >= 4
}

/// Whether a grid holds a row of numbers, and so more than names.
pub(super) fn has_a_row_of_values(grid: &Grid) -> bool {
    count_rows_with_numbers(&full_rows(grid)) > 0
}

/// How many rows hold a number behind their first column.
fn count_rows_with_numbers(rows: &[Vec<&Cell>]) -> usize {
    let has_number = |row: &&Vec<&Cell>| {
        row.iter()
            .any(|cell| cell.columns.first > 0 && is_number(&cell.text()))
    };
    rows.iter().filter(has_number).count()
}

/// What a line above a grid is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A text in the first column.
    Label,
    /// One text that begins there and goes on.
    Title,
    /// Values.
    Values,
    /// Names of columns.
    Names,
}

/// A line above a grid.
struct Line {
    kind: Kind,
    row: Row,
}

/// How far a line may be above the grid, and above the last line taken, in
/// font sizes.
const TO_THE_GRID: f64 = 1.9;
const TO_THE_NEXT: f64 = 2.2;

/// The grid with the lines above it that belong to it. `others` are the
/// other grids of the page.
pub(super) fn with_names_above(grid: Grid, page: &Page, others: &[Area]) -> Grid {
    if grid.count_columns() < 2 {
        return grid;
    }
    let size = grid.size();
    let mut columns = TableColumns::new(grid.xs.clone(), page, size, 1.5);
    for (sides, ink) in columns.ink.iter_mut().zip(grid.ink()) {
        *sides = ink.unwrap_or(*sides);
    }
    let mut lines = lines_above(&grid, page, &columns, others);
    // Labels on top of all are titles.
    while lines.last().is_some_and(|line| line.kind == Kind::Label) {
        lines.pop();
    }
    let names: Vec<f64> = lines
        .iter()
        .filter(|line| line.kind == Kind::Names)
        .map(|line| line.row.base)
        .collect();
    let pitch = median(names.windows(2).map(|pair| pair[1] - pair[0])).unwrap_or(0.0);
    if lines.is_empty() || names.len() > 5 && pitch > 1.35 * size {
        // Nothing, or rows of a table without lines.
        return grid;
    }
    let first_name = lines
        .iter()
        .position(|line| line.kind == Kind::Names)
        .unwrap_or(lines.len());
    let mut names: Vec<Row> = lines
        .split_off(first_name)
        .into_iter()
        .map(|line| line.row)
        .collect();
    names.reverse();
    let body: Vec<Row> = lines.into_iter().rev().map(|line| line.row).collect();
    let runs = || {
        names
            .iter()
            .chain(&body)
            .flat_map(|row| &row.texts)
            .flat_map(|text| &text.runs)
    };
    let top = runs()
        .map(|run| run.y + run.size)
        .fold(grid.ys[0], f64::max);
    let below = body.first().map_or(grid.ys[0], |row| row.base);
    let (mut cells, mut count) = names_above(&names, &columns, below, &[]);
    for row in &body {
        put_row(
            &mut cells,
            count,
            &[&Placed::new(row, &columns)],
            &page.looks,
        );
        count += 1;
    }
    if count == 0 || !page.looks.take_places(count * grid.count_columns()) {
        return grid;
    }
    let mut cells = one_in_each_place(cells, count, grid.count_columns());
    let mut ys = lines_between(&cells, count, (top, grid.ys[0]));
    ys.extend(&grid.ys[1..]);
    cells.extend(grid.cells.iter().map(|cell| Cell {
        rows: cell.rows.behind(count),
        ..cell.clone()
    }));
    let xs = grid.xs.clone();
    let area = Area {
        left: xs[0],
        right: xs[xs.len() - 1],
        top,
        ..grid.area
    };
    Grid {
        crown: count,
        area,
        ..grid.with(xs, ys, cells)
    }
}

/// The lines right above a grid that may belong to it, from the bottom up.
fn lines_above(grid: &Grid, page: &Page, columns: &TableColumns<'_>, others: &[Area]) -> Vec<Line> {
    let size = columns.size;
    if !page.looks.take(page.runs.len()) {
        return Vec::new();
    }
    let (left, right, top) = (grid.xs[0], grid.xs[grid.count_columns()], grid.ys[0]);
    let near: Vec<Rc<Run>> = page
        .runs
        .iter()
        .filter(|run| top - 0.1 * size < run.level() && run.level() < top + 14.0 * size)
        .cloned()
        .collect();
    let mut lines = lines_of(&near);
    lines.sort_by(|a, b| by(a.level, b.level));
    let first_row: Vec<&Cell> = grid.full().filter(|cell| cell.rows.first == 0).collect();
    let behind: Vec<&Cell> = first_row
        .iter()
        .copied()
        .filter(|cell| cell.columns.first > 0)
        .collect();
    let said = if behind.is_empty() { first_row } else { behind };
    let begins_with_values = !said.is_empty() && 2 * count_numbers(&said) >= said.len();
    let is_named = !begins_with_values && has_names(grid);

    let mut out: Vec<Line> = Vec::new();
    let mut last = top;
    let mut names = false;
    for line in lines {
        let most = if out.is_empty() {
            TO_THE_GRID
        } else {
            TO_THE_NEXT
        };
        if line.level - last > most * size || !page.looks.take(others.len()) {
            break;
        }
        let (own, beside): (Vec<Segment>, Vec<Segment>) = segments(&line.runs, size)
            .into_iter()
            .partition(|text| (left - 4.0..=right + 4.0).contains(&text.middle()));
        let (Some(first), Some(end)) = (own.first(), own.last()) else {
            continue;
        };
        // What stands beside the grid is of something else, and prose that
        // goes on into it is not of the grid.
        let is_beside = beside
            .iter()
            .any(|text| text.right > left - size && text.left < right + size);
        let reaches_out = first.left < left - 4.0 - 0.4 * first.width()
            || end.right > right + 4.0 + 0.4 * end.width();
        let is_of_another = others.iter().any(|other| {
            (other.bottom - 1.0..=other.top + 1.0).contains(&line.level)
                && first.left < other.right
                && end.right > other.left
        });
        if is_beside || reaches_out || is_of_another {
            break;
        }
        let kind = kind_of(&own, columns);
        let base = own
            .iter()
            .flat_map(|text| &text.runs)
            .map(|run| run.y)
            .fold(f64::MAX, f64::min);
        let is_prose = 2 * own.iter().filter(|text| text.count_words() >= 5).count() > own.len();
        let over_several = 2 * own
            .iter()
            .filter(|text| !columns.under(text).is_one())
            .count()
            >= own.len();
        let is_of_the_grid = match kind {
            Kind::Title => false,
            Kind::Label => !names || line.level - last <= 1.5 * size,
            Kind::Values => begins_with_values && !names,
            Kind::Names => {
                !is_prose
                    && (own.len() > 1 || !is_title(&own[0], base, columns))
                    && (!is_named || over_several)
            }
        };
        if !is_of_the_grid {
            break;
        }
        names |= kind == Kind::Names;
        last = line.level;
        out.push(Line {
            kind,
            row: Row { texts: own, base },
        });
    }
    out
}

fn kind_of(texts: &[Segment], columns: &TableColumns<'_>) -> Kind {
    let behind: Vec<&Segment> = texts
        .iter()
        .filter(|text| columns.under(text).first > 0)
        .collect();
    let numbers = behind.iter().filter(|text| text.is_number).count();
    if texts.iter().all(|text| columns.under(text).last == 0) {
        Kind::Label
    } else if texts.len() == 1 && behind.is_empty() {
        Kind::Title
    } else if !behind.is_empty() && 2 * numbers >= behind.len() {
        Kind::Values
    } else {
        Kind::Names
    }
}

/// Whether a text alone in its line is the title of a grid: in the middle of
/// its whole width, not of the columns with values, and without a rule under
/// it that is shorter than the grid. One that begins where the texts of a
/// column do is the name of that column.
fn is_title(text: &Segment, base: f64, columns: &TableColumns<'_>) -> bool {
    let (left, right) = (columns.xs[0], columns.xs[columns.count()]);
    let width = right - left;
    let is_ruled = columns.rules().iter().any(|rule| {
        (-0.6 * columns.size..=columns.size).contains(&(base - rule.y))
            && text.shared(rule.left, rule.right) > 0.6 * text.width()
            && rule.width() < 0.9 * width
    });
    let of_all = (text.middle() - (left + right) / 2.0).abs();
    let of_values = (text.middle() - (columns.xs[1] + right) / 2.0).abs();
    let own = columns.under(text);
    let is_name = own.is_one() && (text.left - columns.ink[own.first].0).abs() < 1.5;
    !is_ruled && !is_name && (of_all <= of_values + 1.0 || text.width() > 0.6 * width)
}

#[cfg(test)]
mod tests {
    use super::super::Line as Drawn;
    use super::super::made::{At::*, SHEET, bold, grid, level, read, rows, run, run_over};
    use super::*;

    const VALUES: [&str; 3] = ["Net|11|12", "Costs|21|22", "Taxes|31|32"];

    /// A grid with the texts of all columns but the first one in the middle.
    fn centred(texts: &[&str]) -> Grid {
        let mut table = grid(texts);
        for cell in table.cells.iter_mut().filter(|cell| cell.columns.first > 0) {
            let middle = (table.xs[cell.columns.first] + table.xs[cell.columns.last + 1]) / 2.0;
            for run in &mut cell.runs {
                *run = Rc::new(run_over(middle, run.y, &run.text));
            }
        }
        table
    }

    /// Texts in its columns, 14 apart, the last ones right above its upper
    /// side.
    fn over(texts: &[&str]) -> Vec<Run> {
        rows(
            704.0 + 14.0 * (texts.len() - 1) as f64,
            14.0,
            &[From(52.0), Over(200.0), Over(300.0)],
            texts,
        )
    }

    /// The grid with what is taken from above it.
    #[track_caller]
    fn check(own: &[&str], above: Vec<Run>, lines: Vec<Drawn>, expected: &[&str]) {
        let own = centred(own);
        let (crown, rows) = (expected.len() - own.count_rows(), own.count_rows());
        let runs = own
            .cells
            .iter()
            .flat_map(|cell| &cell.runs)
            .map(|run| (**run).clone());
        let page = Page::new(runs.chain(above).collect(), lines, Vec::new(), SHEET);
        let table = with_names_above(own, &page, &[]);
        assert_eq!(read(&table), expected);
        assert_eq!((table.crown, table.count_rows()), (crown, rows + crown));
        assert!(table.ys.is_sorted_by(|a, b| a > b), "{:?}", table.ys);
        assert_eq!(table.area.top, table.ys[0]);
    }

    #[test]
    fn a_first_row_of_words_names_the_numbers_below_it() {
        assert!(has_names(&grid(&[
            "Item|2022|High",
            "Net|1|2",
            "Costs|3|4"
        ])));
        assert!(!has_names(&grid(&["Net|11|12", "Costs|21|22"])));
        assert!(
            !has_names(&grid(&["Item|Low|High", "Net|ab|cd", "Costs|ef|gh"])),
            "words over words"
        );
        // A label alone is said of a section, a name over several columns of
        // them.
        assert!(!has_names(&grid(&["Assets||", "Net|1|2", "Costs|3|4"])));
        assert!(has_names(&grid(&["|Sales|<", "Net|1|2", "Costs|3|4"])));
        assert!(!has_names(&grid(&["|Sales|", "Net|1|2", "Costs|3|4"])));
        // Nothing is below the only row.
        assert!(has_names(&grid(&["Net|1|2"])) && has_names(&grid(&["||"])));
    }

    #[test]
    fn bold_letters_over_plain_ones_are_names() {
        let mut table = grid(&["Item|Low|High", "Net|ab|cd", "Costs|ef|gh"]);
        for cell in &mut table.cells[..3] {
            cell.runs = vec![Rc::new(bold((*cell.runs[0]).clone()))];
        }
        assert!(has_names(&table));
    }

    #[test]
    fn rows_of_numbers_or_of_many_words_are_values() {
        assert!(has_values(&grid(&["Item|2022", "Net|1", "Costs|3"])));
        assert!(!has_values(&grid(&["Item|Low", "Net|1"])));
        assert!(has_a_row_of_values(&grid(&["Item|Low", "Net|1"])));
        assert!(
            !has_a_row_of_values(&grid(&["1|Low", "2|High"])),
            "numbers of the rows are none"
        );
        assert!(has_values(&grid(&["a|b", "c|d", "e|f", "g|h"])));
        assert!(!has_values(&grid(&["a|b", "c|d", "e|f", "g|"])));
    }

    #[test]
    fn names_and_what_they_are_names_of_are_rows_of_the_grid() {
        check(
            &VALUES,
            over(&["Item|2022|2023"]),
            Vec::new(),
            &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
        );
        // One over both columns, and a unit.
        let mut two = over(&["Item|2022|2023"]);
        two.push(run_over(250.0, 718.0, "All amounts of it"));
        check(
            &VALUES,
            two,
            Vec::new(),
            &[
                "Item|All amounts of it|<",
                "^|2022|2023",
                "Net|11|12",
                "Costs|21|22",
                "Taxes|31|32",
            ],
        );
    }

    #[test]
    fn a_label_between_names_and_values_is_a_row() {
        let above = over(&["Item|2022|2023", "Assets||"]);
        check(
            &VALUES,
            above,
            Vec::new(),
            &[
                "Item|2022|2023",
                "Assets||",
                "Net|11|12",
                "Costs|21|22",
                "Taxes|31|32",
            ],
        );
        // On top of all it is a title.
        check(
            &VALUES,
            over(&["Assets||", "Item|2022|2023"]),
            Vec::new(),
            &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
        );
        check(&VALUES, over(&["Assets||"]), Vec::new(), &VALUES);
    }

    #[test]
    fn values_above_a_grid_that_begins_with_values_are_of_it() {
        let above = over(&["Item|2022|2023", "Rent|51|52"]);
        check(
            &VALUES,
            above,
            Vec::new(),
            &[
                "Item|2022|2023",
                "Rent|51|52",
                "Net|11|12",
                "Costs|21|22",
                "Taxes|31|32",
            ],
        );
        // One with names has none above them.
        let named = ["Item|Low|High", "Net|11|12", "Costs|21|22"];
        check(&named, over(&["Rent|51|52"]), Vec::new(), &named);
        // But a name over several of them.
        let sales = vec![run_over(250.0, 704.0, "Sales of all kinds")];
        check(
            &named,
            sales,
            Vec::new(),
            &[
                "|Sales of all kinds|<",
                "Item|Low|High",
                "Net|11|12",
                "Costs|21|22",
            ],
        );
    }

    #[test]
    fn a_text_alone_is_a_name_or_the_title_of_the_grid() {
        // In the middle of all, and of the values.
        check(
            &VALUES,
            vec![run_over(200.0, 704.0, "What was paid")],
            Vec::new(),
            &VALUES,
        );
        let named = [
            "|What was paid|<",
            "Net|11|12",
            "Costs|21|22",
            "Taxes|31|32",
        ];
        check(
            &VALUES,
            vec![run_over(250.0, 704.0, "What was paid")],
            Vec::new(),
            &named,
        );
        // With a rule under it that is shorter than the grid.
        let rule = vec![level(701.0, 160.0, 340.0)];
        check(
            &VALUES,
            vec![run_over(200.0, 704.0, "What was paid")],
            rule,
            &named,
        );
        // Where the texts of a column begin.
        let name = ["|Paid|", "Net|11|12", "Costs|21|22", "Taxes|31|32"];
        check(&VALUES, vec![run(195.0, 704.0, "Paid")], Vec::new(), &name);
        // One nearly as wide as the grid says something else.
        let long = run(
            60.0,
            704.0,
            "What the company paid in all of these years, and why",
        );
        check(&VALUES, vec![long], Vec::new(), &VALUES);
    }

    #[test]
    fn prose_and_what_stands_beside_the_grid_end_it() {
        let prose = |x: f64| run(x, 718.0, "a long text that goes on and on over the page");
        let names = over(&["Item|2022|2023"]);
        let table = ["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"];
        for text in [prose(52.0), prose(200.0), prose(-90.0)] {
            check(
                &VALUES,
                [names.clone(), vec![text]].concat(),
                Vec::new(),
                &table,
            );
        }
        // A line that goes on beside the grid is none of its names.
        let beside = [
            over(&["Item|2022|2023"]),
            vec![run(352.0, 704.0, "more words")],
        ]
        .concat();
        check(&VALUES, beside, Vec::new(), &VALUES);
        // What stands far to the side says nothing.
        let far = [vec![run(500.0, 704.0, "far")], names].concat();
        check(&VALUES, far, Vec::new(), &table);
        // Nor do names that stand far above.
        let high: Vec<Run> = over(&["Item|2022|2023"])
            .into_iter()
            .map(|run| Run { y: 720.0, ..run })
            .collect();
        check(&VALUES, high, Vec::new(), &VALUES);
    }

    #[test]
    fn names_that_stand_in_another_grid_are_of_that_one() {
        let own = grid(&VALUES);
        let runs = own
            .cells
            .iter()
            .flat_map(|cell| &cell.runs)
            .map(|run| (**run).clone());
        let page = Page::new(
            runs.chain(over(&["Item|2022|2023"])).collect(),
            Vec::new(),
            Vec::new(),
            SHEET,
        );
        let other = Area {
            left: 50.0,
            bottom: 702.0,
            right: 350.0,
            top: 760.0,
        };
        assert_eq!(with_names_above(own.clone(), &page, &[other]).crown, 0);
        let beside = Area {
            left: 360.0,
            right: 500.0,
            ..other
        };
        assert_eq!(with_names_above(own, &page, &[beside]).crown, 1);
    }

    #[test]
    fn many_rows_of_words_are_a_table_without_lines() {
        let texts = ["a|b|c", "d|e|f", "g|h|i", "j|k|l", "m|n|o", "p|q|r"];
        let own = ["Net|ab|cd", "Costs|ef|gh"];
        check(&own, over(&texts), Vec::new(), &own);
    }

    #[test]
    fn one_column_has_no_names() {
        let own = grid(&["Net", "Costs"]);
        let page = Page::new(over(&["Item"]), Vec::new(), Vec::new(), SHEET);
        assert_eq!(with_names_above(own, &page, &[]).crown, 0);
    }
}
