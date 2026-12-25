// SPDX-License-Identifier: Apache-2.0

//! Pages of any kind: whatever is found on one holds together.

use std::collections::HashSet;

use super::super::made::{Made, level, run, shade, upright, written};
use super::super::{Area, Grid, Region, Run, Turned};

/// Numbers that follow from each other, so that all runs of a test see the
/// same pages.
struct Any(u64);

impl Any {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.next() as usize % all.len()]
    }

    fn between(&mut self, least: f64, most: f64) -> f64 {
        least + (most - least) * (self.next() % 1000) as f64 / 1000.0
    }

    /// Whether something is so that is so once in this many times.
    fn is_one_in(&mut self, many: u64) -> bool {
        self.next().is_multiple_of(many)
    }
}

const TEXTS: [&str; 32] = [
    "1.5",
    "12",
    "2019",
    "word",
    "two words",
    "$",
    "%",
    ")",
    "-",
    "±",
    "•",
    "A",
    "1",
    "1.5 2.5 3.5",
    "12 13 14 15 16",
    "2019 2020 2021",
    "$ 12",
    "12 %",
    "(3)",
    "96.0±0.2",
    "0.641 [0.623, 0.659]",
    "Total",
    "Name:",
    "Q1",
    "N/A",
    "* note",
    "1. item",
    "name ........ 12",
    "Table 1: of it",
    "Figure 1: of it",
    "This is a longer sentence that ends here.",
    "a text that goes on over the line that follows",
];

/// Texts in rows and columns of any kind, with lines and boxes around them.
fn put(made: &mut Made, any: &mut Any) {
    let (rows, columns) = (any.of(&[1, 2, 3, 5, 8, 20]), any.of(&[1, 2, 3, 4, 6, 9]));
    let (left, top) = (any.between(10.0, 300.0), any.between(100.0, 780.0));
    let wide = any.between(20.0, 600.0 - left) / f64::from(columns);
    let high = any.of(&[1.5, 5.0, 9.0, 12.0, 14.0, 14.0, 20.0, 40.0]);
    let [names, labels, values, others] = [0; 4].map(|_| any.of(&TEXTS));
    let missing = any.of(&[40, 5, 2]);
    let moved = any.of(&[0.0, 0.0, 0.5, 4.0]);
    let (bold, turned) = (any.of(&[1, 5, 100]), any.of(&[10, 200, 200]));
    let every = [
        any.of(&[1, 1, 2, 5, 100]),
        any.of(&[1, 2, 100, 100]),
        any.of(&[1, 2, 100, 100]),
    ];
    let in_pieces = any.is_one_in(3);
    // Where the texts of a row stand: often exactly on the line under it.
    let stands_on_lines = any.is_one_in(4);
    let (right, bottom) = (
        left + wide * f64::from(columns),
        top - high * f64::from(rows),
    );
    for row in 0..rows {
        let y = top - high * f64::from(row);
        for column in 0..columns {
            let x = left + wide * f64::from(column);
            if (row * columns + column) % every[2] == 0 {
                made.boxes.push(shade(x, y - high, wide, high));
            }
            if any.is_one_in(missing) {
                continue;
            }
            let text = match (row, column) {
                (0, _) => names,
                (_, 0) => labels,
                _ if any.is_one_in(4) => others,
                _ => values,
            };
            let base = if stands_on_lines {
                top - high * f64::from(row + 1)
            } else {
                y - 0.8 * high + any.between(0.0, moved)
            };
            let text = run(x + 2.0 + any.between(0.0, moved), base, text);
            let turned = any.is_one_in(turned).then(|| Turned {
                is_up: any.is_one_in(2),
                area: Area {
                    left: text.x - text.size,
                    bottom: text.y,
                    right: text.x,
                    top: text.y + text.width,
                },
            });
            let width = if turned.is_some() { 0.0 } else { text.width };
            made.runs.push(Run {
                bold: any.is_one_in(bold),
                width,
                turned,
                ..text
            });
        }
        if row % every[0] == 0 {
            // Whole, in pieces, or first in pieces and then whole.
            if in_pieces {
                for column in 0..columns {
                    let (x, up) = (left + wide * f64::from(column), any.of(&[0.0, 0.0, 0.3]));
                    if !any.is_one_in(4) {
                        made.lines.push(level(y + up, x, x + wide));
                    }
                }
            }
            if !in_pieces || any.is_one_in(2) {
                made.lines.push(level(y, left, right));
            }
        }
    }
    for column in (0..=columns).filter(|column| column % every[1] == 0) {
        made.lines
            .push(upright(left + wide * f64::from(column), bottom, top));
    }
    if any.is_one_in(2) {
        // One region, or two that touch.
        let between = any.between(bottom, top);
        let middle = any.of(&[bottom, bottom, between]);
        for (bottom, top) in [(middle, top), (bottom, middle)] {
            if top > bottom {
                made.regions.push(Region {
                    area: Area {
                        left,
                        bottom,
                        right,
                        top,
                    },
                    rows: f64::from(rows),
                    columns: f64::from(columns),
                });
            }
        }
    }
}

/// Checks that a table has one cell in each of its places, and says where it
/// is.
fn holds_together(grid: &Grid) {
    let (rows, columns) = (grid.count_rows(), grid.count_columns());
    let mut places = HashSet::new();
    for cell in &grid.cells {
        for row in cell.rows.first..=cell.rows.last {
            for column in cell.columns.first..=cell.columns.last {
                assert!(
                    row < rows && column < columns,
                    "a cell outside of its table"
                );
                assert!(places.insert((row, column)), "two cells in one place");
            }
        }
    }
    assert_eq!(places.len(), rows * columns, "a place without a cell");
    assert!(
        grid.names.is_some_and(|names| names <= rows),
        "more names than rows"
    );
    assert!(
        grid.xs.is_sorted() && grid.ys.is_sorted_by(|a, b| a >= b),
        "lines out of order"
    );
    assert!(
        grid.area.is_place() && grid.area.size() >= 0.0,
        "a table that is nowhere"
    );
}

/// The next page of any kind.
fn next(any: &mut Any) -> Made {
    let mut made = Made::default();
    for _ in 0..any.of(&[1, 1, 2, 4]) {
        put(&mut made, any);
    }
    made
}

#[test]
fn what_is_found_on_a_page_holds_together() {
    let mut any = Any(77);
    let mut found = 0;
    for page in 0..3000 {
        let made = next(&mut any);
        let texts: Vec<usize> = made
            .runs
            .iter()
            .map(|run| super::super::words_of(&run.text).len())
            .collect();
        let tables = made.found();
        assert!(!tables.is_crowded, "page {page}");
        let mut words = HashSet::new();
        for grid in &tables.grids {
            holds_together(grid);
            for (text, word) in grid.words() {
                assert!(word < texts[text], "page {page}: a word that is not there");
                assert!(words.insert((text, word)), "page {page}: a word twice");
            }
        }
        found += tables.grids.len();
    }
    assert!(found > 1000, "{found} tables");
}

#[test]
fn it_does_not_matter_which_line_or_box_comes_first() {
    let mut any = Any(78);
    for page in 0..1000 {
        let made = next(&mut any);
        let mut other = made.clone();
        other.lines.reverse();
        other.boxes.reverse();
        let [own, other] = [made, other].map(|made| {
            let grids = made.found().grids;
            grids
                .iter()
                .map(|grid| (grid.area, written(grid)))
                .collect::<Vec<_>>()
        });
        assert_eq!(own, other, "page {page}");
    }
}
