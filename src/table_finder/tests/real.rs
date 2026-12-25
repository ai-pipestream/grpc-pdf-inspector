// SPDX-License-Identifier: Apache-2.0

//! Pages of real documents, with no more on them than their tables need and
//! with other words of the same length. All of it stands where it stood.

use super::super::made::read;
use super::super::{Area, Line, Page, Region, Run, Shade, tables};

/// The pages, with an empty line between two. The first word of a line says
/// what the rest is, all of it in points:
///
/// - `page`: where it is, from the left, the bottom, the right and the top.
/// - `text`: a baseline and a font size, with `b` for bold and `i` for italic
///   letters. Behind each `|` is a run, with where each of its words begins
///   and ends before the word. Words that have no places of their own are
///   joined by `_`.
/// - `line`: where one begins and where it ends.
/// - `box`: its left and its bottom, how wide and how high it is.
/// - `region`: where something looks like a table, and how many rows and
///   columns it seems to have.
/// - `table`: one that has to be found: how many of its rows are names, and
///   where it is. Its rows follow behind `=`, as [`read`] writes them.
const PAGES: &str = include_str!("pages.txt");

/// How far from its place a side of a table may be.
const NEAR: f64 = 1.0;

/// What a page shows, and the tables it has.
#[derive(Default)]
struct Shown {
    area: Area,
    runs: Vec<Run>,
    lines: Vec<Line>,
    boxes: Vec<Shade>,
    regions: Vec<Region>,
    tables: Vec<(usize, Area, Vec<String>)>,
}

fn numbers<const N: usize>(text: &str) -> [f64; N] {
    let numbers: Vec<f64> = text
        .split(' ')
        .map(|number| number.parse().expect(text))
        .collect();
    numbers.try_into().expect(text)
}

fn area([left, bottom, right, top]: [f64; 4]) -> Area {
    Area {
        left,
        bottom,
        right,
        top,
    }
}

/// The runs of a line of text.
fn runs(line: &str) -> impl Iterator<Item = Run> {
    let mut parts = line.split(" | ");
    let (base, style) = parts
        .next()
        .and_then(|head| head.split_once(' '))
        .expect(line);
    let y = base.parse().expect(line);
    let size = style.trim_end_matches(['b', 'i']).parse().expect(line);
    parts.map(move |run| {
        let words: Vec<&str> = run.split(' ').collect();
        let places = words.iter().step_by(2).map(|place| {
            let (left, right) = place.split_once("..").expect(line);
            [left.parse().expect(line), right.parse().expect(line)]
        });
        let places: Vec<[f64; 2]> = places.collect();
        let text: Vec<&str> = words.into_iter().skip(1).step_by(2).collect();
        let (x, right) = (places[0][0], places[places.len() - 1][1]);
        Run {
            x,
            y,
            width: right - x,
            size,
            text: text.join(" ").replace('_', " "),
            bold: style.contains('b'),
            italic: style.contains('i'),
            places,
            turned: None,
            parts: Vec::new(),
        }
    })
}

fn shown(page: &str) -> Shown {
    let mut out = Shown::default();
    for line in page.lines() {
        let (kind, rest) = line.split_once(' ').expect(line);
        match kind {
            "page" => out.area = area(numbers(rest)),
            "text" => out.runs.extend(runs(rest)),
            "line" => {
                let [x1, y1, x2, y2] = numbers(rest);
                out.lines.push(Line { x1, y1, x2, y2 });
            }
            "box" => {
                let [x, y, width, height] = numbers(rest);
                out.boxes.push(Shade {
                    x,
                    y,
                    width,
                    height,
                });
            }
            "region" => {
                let [left, bottom, right, top, rows, columns] = numbers(rest);
                out.regions.push(Region {
                    area: area([left, bottom, right, top]),
                    rows,
                    columns,
                });
            }
            "table" => {
                let [names, place @ ..]: [f64; 5] = numbers(rest);
                out.tables.push((names as usize, area(place), Vec::new()));
            }
            "=" => out
                .tables
                .last_mut()
                .expect("a table")
                .2
                .push(rest.to_owned()),
            _ => panic!("what is this? {line}"),
        }
    }
    out
}

#[test]
fn the_tables_of_real_pages_are_found() {
    for (count, page) in PAGES.trim_end().split("\n\n").enumerate() {
        let shown = shown(page);
        let page = Page::new(shown.runs, shown.lines, shown.boxes, shown.area);
        let found = tables(&page, &shown.regions).grids;
        let rows: Vec<(usize, Vec<String>)> = found
            .iter()
            .map(|grid| (grid.names.unwrap_or(0), read(grid)))
            .collect();
        let expected: Vec<(usize, Vec<String>)> = shown
            .tables
            .iter()
            .map(|(names, _, rows)| (*names, rows.clone()))
            .collect();
        assert_eq!(rows, expected, "page {}", count + 1);
        for (grid, (_, place, _)) in found.iter().zip(&shown.tables) {
            let sides = |area: &Area| [area.left, area.bottom, area.right, area.top];
            let is_near = |(a, b): (f64, f64)| (a - b).abs() <= NEAR;
            assert!(
                sides(&grid.area).into_iter().zip(sides(place)).all(is_near),
                "page {}: {:?} is not at {place:?}",
                count + 1,
                grid.area
            );
        }
    }
}
