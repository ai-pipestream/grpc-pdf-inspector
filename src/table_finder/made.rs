// SPDX-License-Identifier: Apache-2.0

//! Pages made for tests, and tables written down so that a test can compare
//! all of one at once.

use std::rc::Rc;

use super::by_text::{Hints, table_in};
use super::looks::Looks;
use super::segments::{Segment, segments};
use super::turned::Turned;
use super::{
    Area, Cell, Grid, Line, Page, Region, Run, Shade, Span, Tables, runs, tables, words_of,
};

/// The size of the letters of a made page.
pub(super) const SIZE: f64 = 10.0;

/// How wide each of them is.
pub(super) const LETTER: f64 = 5.0;

/// The page that is shown: a letter one.
pub(super) const SHEET: Area = Area {
    left: 0.0,
    bottom: 0.0,
    right: 612.0,
    top: 792.0,
};

/// A text that begins at `x`, with the places of its words.
pub(super) fn run(x: f64, y: f64, text: &str) -> Run {
    let place = |word: &str| {
        let before = &text[..word.as_ptr() as usize - text.as_ptr() as usize];
        let from = x + LETTER * before.chars().count() as f64;
        [from, from + LETTER * word.chars().count() as f64]
    };
    Run {
        x,
        y,
        width: width_of(text),
        size: SIZE,
        text: text.to_owned(),
        bold: false,
        italic: false,
        places: words_of(text).into_iter().map(place).collect(),
        turned: None,
        parts: Vec::new(),
    }
}

/// How wide a text is.
fn width_of(text: &str) -> f64 {
    LETTER * text.chars().count() as f64
}

/// A text that ends at `x`.
pub(super) fn run_to(x: f64, y: f64, text: &str) -> Run {
    run(x - width_of(text), y, text)
}

/// A text with its middle at `x`.
pub(super) fn run_over(x: f64, y: f64, text: &str) -> Run {
    run(x - width_of(text) / 2.0, y, text)
}

/// A text that is written up the page from `y`, on the line at `x`.
pub(super) fn run_up(x: f64, y: f64, text: &str) -> Run {
    let area = Area {
        left: x - 0.8 * SIZE,
        bottom: y,
        right: x,
        top: y + width_of(text),
    };
    Run {
        width: 0.0,
        turned: Some(Turned { is_up: true, area }),
        ..run(x, y, text)
    }
}

/// Bold letters.
pub(super) fn bold(run: Run) -> Run {
    Run { bold: true, ..run }
}

/// Letters of another size.
pub(super) fn sized(run: Run, size: f64) -> Run {
    let scaled = |x: f64| run.x + (x - run.x) * size / run.size;
    let places = run
        .places
        .iter()
        .map(|&[from, to]| [scaled(from), scaled(to)])
        .collect();
    Run {
        width: run.width * size / run.size,
        size,
        places,
        ..run
    }
}

/// Where the texts of a column begin, or end, or have their middle.
#[derive(Clone, Copy, Debug)]
pub(super) enum At {
    From(f64),
    To(f64),
    Over(f64),
}

use At::{From, Over, To};

/// Rows of texts from `top` down, `step` apart: the cells of each are written
/// with `|` between them. An empty one has no text.
pub(super) fn rows(top: f64, step: f64, columns: &[At], rows: &[&str]) -> Vec<Run> {
    let mut out = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let y = top - step * k as f64;
        for (at, text) in columns
            .iter()
            .zip(row.split('|'))
            .filter(|(_, text)| !text.is_empty())
        {
            out.push(match *at {
                From(x) => run(x, y, text),
                To(x) => run_to(x, y, text),
                Over(x) => run_over(x, y, text),
            });
        }
    }
    out
}

/// Lines of prose, 12 apart, each this many words long. Ten of them are 230
/// wide.
pub(super) fn prose(top: f64, x: f64, lines: usize, words: usize) -> Vec<Run> {
    let text = [
        "these", "words", "are", "some", "of", "those", "that", "make", "a", "text",
    ];
    (0..lines)
        .map(|line| {
            let own: Vec<&str> = (0..words)
                .map(|k| text[(3 * line + k) % text.len()])
                .collect();
            run(x, top - 12.0 * line as f64, &own.join(" "))
        })
        .collect()
}

/// A level line.
pub(super) fn level(y: f64, x1: f64, x2: f64) -> Line {
    Line {
        x1,
        y1: y,
        x2,
        y2: y,
    }
}

/// An upright line.
pub(super) fn upright(x: f64, y1: f64, y2: f64) -> Line {
    Line {
        x1: x,
        y1,
        x2: x,
        y2,
    }
}

/// The lines of a grid with these upright and these level ones.
pub(super) fn lattice(xs: &[f64], ys: &[f64]) -> Vec<Line> {
    let ends = |all: &[f64]| {
        (
            all.iter().copied().fold(f64::MAX, f64::min),
            all.iter().copied().fold(f64::MIN, f64::max),
        )
    };
    let ((left, right), (low, high)) = (ends(xs), ends(ys));
    let levels = ys.iter().map(|&y| level(y, left, right));
    levels
        .chain(xs.iter().map(|&x| upright(x, low, high)))
        .collect()
}

/// A box from its left lower corner.
pub(super) fn shade(x: f64, y: f64, width: f64, height: f64) -> Shade {
    Shade {
        x,
        y,
        width,
        height,
    }
}

/// A page that shows some texts and draws some lines.
pub(super) fn page(runs: Vec<Run>, lines: Vec<Line>) -> Page {
    Page::new(runs, lines, Vec::new(), SHEET)
}

/// The place around some texts, as one that may hold a table.
pub(super) fn region(runs: &[Run], rows: f64, columns: f64) -> Region {
    let upright = |run: &Run| Area {
        left: run.x,
        bottom: run.y,
        right: run.right(),
        top: run.y + run.size,
    };
    let area = runs
        .iter()
        .map(|run| {
            run.turned
                .map_or_else(|| upright(run), |turned| turned.area)
        })
        .reduce(|a, b| a.with(&b))
        .unwrap_or_default();
    Region {
        area,
        rows,
        columns,
    }
}

/// Runs as a page has them.
pub(super) fn shared(all: Vec<Run>) -> Vec<Rc<Run>> {
    all.into_iter().map(Rc::new).collect()
}

/// The lines of some texts from the top, each as the texts that stand apart
/// in it.
pub(super) fn segment_rows(all: Vec<Run>) -> Vec<Vec<Segment>> {
    let all = runs::prepared(all, &Looks::default());
    runs::lines_of(&all)
        .iter()
        .map(|line| segments(&line.runs, SIZE))
        .collect()
}

/// What some segments say.
pub(super) fn texts(all: &[Segment]) -> Vec<&str> {
    all.iter().map(|segment| segment.text.as_str()).collect()
}

/// A grid as text: a line for each row, with `|` between its cells. A place
/// that a cell reaches over from the left is `<`, and one that it reaches over
/// from above `^`.
pub(super) fn read(grid: &Grid) -> Vec<String> {
    let mut places = vec![vec![String::from("?"); grid.xs.len() - 1]; grid.ys.len() - 1];
    for cell in &grid.cells {
        let (rows, columns) = (
            cell.rows.first..=cell.rows.last,
            cell.columns.first..=cell.columns.last,
        );
        for row in rows {
            for column in columns.clone() {
                places[row][column] = if row > cell.rows.first {
                    "^".to_owned()
                } else if column > cell.columns.first {
                    "<".to_owned()
                } else {
                    cell.text()
                };
            }
        }
    }
    places.into_iter().map(|row| row.join("|")).collect()
}

/// How wide a column of [`grid`] is, and how high one of its rows.
pub(super) const COLUMN: f64 = 100.0;
pub(super) const ROW: f64 = 14.0;

/// A grid with its left upper corner at 50 and 700, from text as [`read`]
/// writes it down. Each text begins at the left side of its cell.
pub(super) fn grid(rows: &[&str]) -> Grid {
    let places: Vec<Vec<&str>> = rows.iter().map(|row| row.split('|').collect()).collect();
    let x = |column: usize| 50.0 + COLUMN * column as f64;
    let y = |row: usize| 700.0 - ROW * row as f64;
    let mut cells = Vec::new();
    for (row, own) in places.iter().enumerate() {
        for (column, text) in own
            .iter()
            .enumerate()
            .filter(|(_, text)| !matches!(**text, "<" | "^"))
        {
            let wide = own[column + 1..]
                .iter()
                .take_while(|text| **text == "<")
                .count();
            let high = places[row + 1..]
                .iter()
                .take_while(|own| own[column] == "^")
                .count();
            let runs = if text.is_empty() {
                Vec::new()
            } else {
                vec![Rc::new(run(x(column) + 2.0, y(row) - 11.0, text))]
            };
            cells.push(Cell::new(
                Span::new(row, row + high),
                Span::new(column, column + wide),
                runs,
            ));
        }
    }
    let xs = (0..=places[0].len()).map(x).collect();
    let ys = (0..=rows.len()).map(y).collect();
    Grid::between(xs, ys, cells)
}

/// What [`super::by_text::table_in`] makes of the place around some texts:
/// how many rows of names there are, and the table as text.
pub(super) fn found_in(
    runs: Vec<Run>,
    lines: Vec<Line>,
    with_words: bool,
) -> Option<(usize, Vec<String>)> {
    let area = region(&runs, 0.0, 0.0).area;
    let hints = Hints {
        grid: None,
        with_words,
    };
    let table = table_in(&page(runs, lines), &area, hints)?;
    Some((table.names?, read(&table)))
}

/// A table as [`read`] writes it down, with a line `=` under its names.
pub(super) fn written(grid: &Grid) -> Vec<String> {
    let mut out = read(grid);
    if let Some(names) = grid.names.filter(|&names| names > 0) {
        out.insert(names, "=".to_owned());
    }
    out
}

/// A page that is being made.
#[derive(Clone, Debug, Default)]
pub(super) struct Made {
    pub(super) runs: Vec<Run>,
    pub(super) lines: Vec<Line>,
    pub(super) boxes: Vec<Shade>,
    /// Where a table by text may be: all of the page, if nothing else is said.
    pub(super) regions: Vec<Region>,
}

impl Made {
    /// The page with rows of texts, as [`rows`] makes them.
    pub(super) fn rows(mut self, top: f64, step: f64, columns: &[At], texts: &[&str]) -> Self {
        self.runs.extend(rows(top, step, columns, texts));
        self
    }

    /// The page with some more texts.
    pub(super) fn texts(mut self, runs: impl IntoIterator<Item = Run>) -> Self {
        self.runs.extend(runs);
        self
    }

    /// The page with some more lines.
    pub(super) fn lines(mut self, lines: impl IntoIterator<Item = Line>) -> Self {
        self.lines.extend(lines);
        self
    }

    /// The page with a level line from one place to another at each height.
    pub(super) fn ruled(self, ys: &[f64], x1: f64, x2: f64) -> Self {
        self.lines(ys.iter().map(|&y| level(y, x1, x2)))
    }

    /// The page with some more boxes.
    pub(super) fn boxes(mut self, boxes: impl IntoIterator<Item = Shade>) -> Self {
        self.boxes.extend(boxes);
        self
    }

    /// The page with a place that may hold a table.
    pub(super) fn region(mut self, area: Area) -> Self {
        self.regions.push(Region {
            area,
            rows: 5.0,
            columns: 2.0,
        });
        self
    }

    /// The page, and where a table by text may be on it.
    pub(super) fn made(self) -> (Page, Vec<Region>) {
        let regions = if self.regions.is_empty() && !self.runs.is_empty() {
            vec![region(&self.runs, 5.0, 2.0)]
        } else {
            self.regions
        };
        (Page::new(self.runs, self.lines, self.boxes, SHEET), regions)
    }

    /// What is found on it.
    pub(super) fn found(self) -> Tables {
        let (page, regions) = self.made();
        tables(&page, &regions)
    }

    /// Checks that exactly these tables are found on it, each as [`written`].
    #[track_caller]
    pub(super) fn has(self, tables: &[&[&str]]) {
        let found = self.found();
        assert!(!found.is_crowded);
        let found: Vec<Vec<String>> = found.grids.iter().map(written).collect();
        assert!(found == tables, "found {found:#?}");
    }
}
