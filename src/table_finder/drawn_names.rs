// SPDX-License-Identifier: Apache-2.0

//! The names of a table between the lines that the page draws around them: a
//! name is over all columns of its cell, and in all rows of it.

use std::collections::BTreeSet;

use super::Area;
use super::by_text::Row;
use super::grid::{Cell, Grid, Span, nearest};
use super::names::{TableColumns, names_in};
use super::segments::Segment;

/// The names in one drawn cell: the rows and the columns it goes over, and
/// what stands in it, in rows of its own.
struct Named {
    rows: Span,
    names: Vec<Cell>,
}

impl Named {
    /// How many rows its names need.
    fn height(&self) -> usize {
        self.names
            .iter()
            .map(|name| name.rows.last + 1)
            .max()
            .unwrap_or(0)
    }
}

/// The cells of the names over the values, and how many rows they take, when
/// a line of the grid is under them. `rows` are the lines of text above the
/// values, and `below` is the height that they end at. What stands between
/// the last line and the values is left to the caller: the second number says
/// how many of the rows are above that line.
pub(super) fn drawn_names(
    grid: &Grid,
    rows: &[Row],
    columns: &TableColumns<'_>,
    below: f64,
) -> Option<(Vec<Cell>, usize, usize)> {
    let bands = grid.ys[1..].iter().take_while(|&&y| y >= below).count();
    let line = *grid.ys.get(bands).filter(|_| bands > 0)?;
    let above = rows.partition_point(|row| row.base >= line);
    let column = |line: usize| match line {
        0 => 0,
        line if line == grid.count_columns() => columns.count(),
        line => nearest(&columns.xs, grid.xs[line]),
    };
    let mut found = Vec::new();
    // What is in no cell yet: a text may stand right between two of them.
    let mut rest = rows[..above].to_vec();
    let texts = rest.iter().map(|row| row.texts.len()).sum();
    let looks = &columns.page.looks;
    // From below, for a name over several columns stands over theirs.
    let mut drawn: Vec<&Cell> = grid
        .cells
        .iter()
        .filter(|cell| cell.rows.first < bands)
        .collect();
    drawn.sort_by_key(|cell| std::cmp::Reverse(cell.rows.first));
    let mut named = BTreeSet::new();
    for cell in drawn {
        if !looks.take(texts) {
            return None;
        }
        let cell_rows = Span::new(cell.rows.first, cell.rows.last.min(bands - 1));
        let under = Span::new(
            column(cell.columns.first),
            column(cell.columns.last + 1) - 1,
        );
        let area = Area {
            left: if cell.columns.first == 0 {
                f64::MIN
            } else {
                grid.xs[cell.columns.first]
            },
            right: if under.last + 1 == columns.count() {
                f64::MAX
            } else {
                grid.xs[cell.columns.last + 1]
            },
            bottom: grid.ys[cell_rows.last + 1],
            top: if cell_rows.first == 0 {
                f64::MAX
            } else {
                grid.ys[cell_rows.first]
            },
        };
        let own: Vec<Row> = rest
            .iter_mut()
            .filter_map(|row| row.take_within(&area))
            .collect();
        if own.is_empty() {
            continue;
        }
        let is_one = under.is_one() || own.iter().all(|row| row.texts.len() == 1);
        let names = if is_one {
            let runs = own
                .iter()
                .flat_map(|row| &row.texts)
                .flat_map(|text: &Segment| &text.runs);
            vec![Cell::new(Span::one(0), under, runs.cloned().collect())]
        } else {
            names_in(&own, under, &named, columns)
        };
        named.extend(
            names
                .iter()
                .filter(|name| name.columns.is_one())
                .map(|name| name.columns.first),
        );
        found.push(Named {
            rows: cell_rows,
            names,
        });
    }
    if rest.iter().any(|row| !row.texts.is_empty()) {
        return None;
    }
    // Lines over all of the table before the names of columns are its title.
    let is_title = |band: usize| {
        if !looks.take(found.len()) {
            return false;
        }
        let mut own = found.iter().filter(|cell| cell.rows.has(band));
        let is_over_all = |cell: &Named| matches!(&cell.names[..], [name] if name.columns.count() == columns.count());
        own.next().is_some_and(is_over_all) && own.next().is_none()
    };
    let titles = (0..bands).take_while(|&band| is_title(band)).count();
    let mut heights = vec![0; bands];
    for cell in &found {
        let height = &mut heights[cell.rows.last];
        if cell.rows.is_one() {
            *height = cell.height().max(*height);
        } else {
            *height = (*height).max(1);
        }
    }
    for cell in found.iter().filter(|cell| !cell.rows.is_one()) {
        let has: usize = heights[cell.rows.first..=cell.rows.last].iter().sum();
        heights[cell.rows.last] += cell.height().saturating_sub(has);
    }
    heights[..titles].fill(0);
    let mut starts = vec![0; bands + 1];
    for (band, height) in heights.iter().enumerate() {
        starts[band + 1] = starts[band] + height;
    }
    let mut cells = Vec::new();
    for cell in found.iter().filter(|cell| cell.rows.last >= titles) {
        let (first, end) = (starts[cell.rows.first], starts[cell.rows.last + 1]);
        let height = cell.height();
        for name in &cell.names {
            // The last of its names go down to its end.
            let last = if name.rows.last + 1 == height {
                end - 1
            } else {
                first + name.rows.last
            };
            let rows = Span::new(first + name.rows.first, last);
            cells.push(Cell::new(rows, name.columns, name.runs.clone()));
        }
    }
    Some((cells, starts[bands], above))
}

#[cfg(test)]
mod tests {
    use super::super::Run;
    use super::super::by_text::{Hints, table_in};
    use super::super::made::{At::*, grid, page, read, rows, run, run_over};
    use super::*;

    /// The values below the names, in columns that no line parts.
    fn values() -> Vec<Run> {
        rows(
            640.0,
            14.0,
            &[From(52.0), Over(180.0), Over(230.0), Over(300.0)],
            &["Net|11|12|13", "Costs|21|22|23", "Taxes|31|32|33"],
        )
    }

    const VALUES: [&str; 3] = ["Net|11|12|13", "Costs|21|22|23", "Taxes|31|32|33"];

    /// Checks what the names are over, that stand in the cells of a drawn grid.
    /// Its columns begin at 50, 150 and 250, and its rows are 14 high. The last
    /// one holds all of the values.
    #[track_caller]
    fn check(drawn: &[&str], names: Vec<Run>, expected: &[&str]) {
        let mut grid = grid(&[drawn, &["||"]].concat());
        grid.ys[drawn.len() + 1] = 600.0;
        let page = page(names.into_iter().chain(values()).collect(), Vec::new());
        let area = Area {
            left: 50.0,
            bottom: 600.0,
            right: 350.0,
            top: 710.0,
        };
        let table = table_in(
            &page,
            &area,
            Hints {
                grid: Some(&grid),
                with_words: false,
            },
        )
        .expect("a table");
        assert_eq!(read(&table), [expected, &VALUES].concat());
        assert_eq!(table.names, Some(expected.len()));
    }

    #[test]
    fn a_name_is_over_all_columns_of_its_cell() {
        // It stands at the left end of the cell, over the first column only.
        check(
            &["||", "||"],
            vec![
                run(52.0, 689.0, "Item"),
                run(152.0, 689.0, "Sales"),
                run(280.0, 689.0, "Rest"),
                run_over(180.0, 675.0, "2022"),
                run_over(230.0, 675.0, "2023"),
                run_over(300.0, 675.0, "2024"),
            ],
            &["Item|Sales|<|Rest", "|2022|2023|2024"],
        );
        check(
            &["||", "^||"],
            vec![
                run(52.0, 682.0, "Item"),
                run(152.0, 689.0, "Sales"),
                run(280.0, 689.0, "Rest"),
                run_over(180.0, 675.0, "2022"),
                run_over(230.0, 675.0, "2023"),
                run_over(300.0, 675.0, "2024"),
            ],
            &["Item|Sales|<|Rest", "^|2022|2023|2024"],
        );
    }

    #[test]
    fn a_name_that_stands_on_a_line_is_in_the_cell_above_it_alone() {
        check(
            &["||", "||"],
            vec![
                run(52.0, 686.0, "Item"),
                run(152.0, 686.0, "Sales"),
                run(280.0, 686.0, "Rest"),
                run_over(180.0, 673.0, "2022"),
                run_over(230.0, 673.0, "2023"),
                run_over(300.0, 673.0, "2024"),
            ],
            &["Item|Sales|<|Rest", "|2022|2023|2024"],
        );
    }

    #[test]
    fn several_lines_in_a_cell_are_one_name() {
        check(
            &["||", "^|^|^"],
            vec![
                run(52.0, 689.0, "Item"),
                run(52.0, 676.0, "sold"),
                run(152.0, 689.0, "All"),
                run(152.0, 676.0, "sales"),
                run(280.0, 682.0, "Rest"),
            ],
            &["Item sold|All sales|<|Rest"],
        );
    }

    #[test]
    fn a_line_over_all_of_the_table_is_its_title() {
        check(
            &["|<|<", "||"],
            vec![
                run(52.0, 689.0, "What was sold"),
                run(52.0, 675.0, "Item"),
                run_over(205.0, 675.0, "Sales"),
                run(280.0, 675.0, "Rest"),
            ],
            &["Item|Sales|<|Rest"],
        );
    }

    #[test]
    fn what_stands_below_the_last_line_is_read_by_its_place() {
        check(
            &["||", "||"],
            vec![
                run_over(205.0, 689.0, "Sales"),
                run(52.0, 675.0, "Item"),
                run_over(180.0, 675.0, "2022"),
                run_over(230.0, 675.0, "2023"),
                run(280.0, 675.0, "Rest"),
                run(155.0, 658.0, "(in millions)"),
            ],
            &["|Sales|<|", "Item|2022|2023|Rest", "|(in millions)|<|<"],
        );
    }

    #[test]
    fn a_name_in_no_cell_is_read_by_its_place() {
        // The grid has no cell over the last column, so nothing is told by its
        // lines.
        let mut table = grid(&["||", "||"]);
        table.cells.remove(2);
        let names = vec![
            run(52.0, 689.0, "Item"),
            run_over(205.0, 689.0, "Sales"),
            run_over(300.0, 689.0, "Rest"),
        ];
        let page = page(names, Vec::new());
        let columns = TableColumns::new(vec![50.0, 150.0, 205.0, 250.0, 350.0], &page, 10.0, 1.0);
        let row =
            Row::of(super::super::segments::segments(&page.runs, 10.0)).expect("a line of names");
        assert!(drawn_names(&table, std::slice::from_ref(&row), &columns, 650.0).is_none());
        // Without a line above the values as well.
        assert!(drawn_names(&table, &[row], &columns, 690.0).is_none());
    }
}
