// SPDX-License-Identifier: Apache-2.0

//! The rectangles and rules of a page: they say where the cells of a table
//! are, and nothing about the tables and the text beside them.

mod common;

use grpc_pdf_inspector::proto::v1 as pb;

/// A cell as the page draws it: its text, and x, y, width and height of its
/// box.
type Cell = (String, [f64; 4]);

/// Draw `words` with its baseline starting at `x`, `y`.
fn text(x: f64, y: f64, words: &str) -> String {
    format!("BT /F1 9 Tf {x} {y} Td ({words}) Tj ET\n")
}

/// What is said of a page drawn with `content`.
async fn parsed(content: &str, rotate: Option<i64>) -> Vec<pb::parse_pdf_response::Event> {
    let harness = common::start().await;
    let options = pb::PdfOptions {
        emit_document: true,
        emit_spans: true,
        emit_tables: true,
        ..Default::default()
    };
    harness
        .parse(&common::framed_pdf(content, None, rotate), options)
        .await
        .expect("the page should parse")
}

/// The one grid of the page's `tables` event.
fn only_grid(events: &[pb::parse_pdf_response::Event]) -> &pb::TableRegion {
    let tables = &common::tables(events)[0].tables;
    assert_eq!(tables.len(), 1, "one grid: {tables:?}");
    &tables[0]
}

/// The rows and columns of each table of the page's Document.
fn document_tables(events: &[pb::parse_pdf_response::Event]) -> Vec<(i32, i32)> {
    common::documents(events)[0]
        .tables
        .iter()
        .map(|table| table.data.as_ref().expect("a grid"))
        .map(|data| (data.num_rows, data.num_cols))
        .collect()
}

/// The text of the page's Document, item by item.
fn document_text(events: &[pb::parse_pdf_response::Event]) -> String {
    let items = common::placed(common::documents(events)[0]);
    let texts: Vec<String> = items.into_iter().map(|item| item.text).collect();
    texts.join(" ")
}

/// Asserts that the page has a table of these cells, `columns` in a row, each
/// in the box the page draws around it.
fn assert_cells(events: &[pb::parse_pdf_response::Event], cells: &[Cell], columns: usize) {
    let grid = only_grid(events);
    assert_eq!(grid.rows.len(), cells.len() / columns);
    for (row, drawn) in grid.rows.iter().zip(cells.chunks(columns)) {
        let expected: Vec<&str> = drawn.iter().map(|cell| cell.0.as_str()).collect();
        assert_eq!(row.cells, expected);
        assert_eq!(row.boxes.len(), columns, "a box for every cell");
        for (found, (text, [x, y, width, height])) in row.boxes.iter().zip(drawn) {
            let found = [found.x, found.y, found.width, found.height];
            let off = |(a, b): (&f64, &f64)| (a - b).abs() > 0.01;
            let drawn = [*x, *y, *width, *height];
            assert!(
                !found.iter().zip(&drawn).any(off),
                "{text}: the page draws {drawn:?}, not {found:?}"
            );
        }
    }
}

/// Asserts that each cell of the page's table holds the run with its text,
/// on the wire and in the Document.
fn assert_cells_hold_their_runs(events: &[pb::parse_pdf_response::Event], cells: usize) {
    let runs = &common::spans(events)[0].spans;
    let assert_holds = |text: &str, [left, bottom, right, top]: [f64; 4]| {
        let run = runs.iter().find(|run| run.text.trim() == text);
        let run = run.and_then(|run| run.bbox.as_ref()).expect("its run");
        assert!(
            left <= run.x
                && bottom <= run.y
                && run.x + run.width <= right
                && run.y + run.height <= top,
            "{text}: {run:?} is not in {left} {bottom} {right} {top}"
        );
    };
    let on_the_wire = only_grid(events).rows.iter();
    let on_the_wire: Vec<_> = on_the_wire
        .flat_map(|row| row.cells.iter().zip(&row.boxes))
        .collect();
    assert_eq!(on_the_wire.len(), cells);
    for (text, found) in on_the_wire {
        let (right, top) = (found.x + found.width, found.y + found.height);
        assert_holds(text, [found.x, found.y, right, top]);
    }
    let document = common::documents(events)[0];
    let table = document.tables[0].data.as_ref().expect("a grid");
    assert_eq!(table.table_cells.len(), cells);
    for cell in &table.table_cells {
        let found = cell.bbox.as_ref().expect("its place");
        assert_holds(&cell.text, [found.l, found.b, found.r, found.t]);
    }
}

/// A table between these lines, x from left to right and y from the top
/// down: its cells, and their text drawn into them.
fn between(xs: &[f64], ys: &[f64]) -> (Vec<Cell>, String) {
    let (mut cells, mut drawn) = (Vec::new(), String::new());
    for (row, band) in ys.windows(2).enumerate() {
        for (column, sides) in xs.windows(2).enumerate() {
            let words = format!("Cell {row}.{column}");
            // Small beside its box, and near its top left corner.
            drawn.push_str(&text(sides[0] + 3.0, band[0] - 10.0, &words));
            let size = [sides[1] - sides[0], band[0] - band[1]];
            cells.push((words, [sides[0], band[1], size[0], size[1]]));
        }
    }
    (cells, drawn)
}

#[tokio::test]
async fn a_cell_is_the_box_the_page_draws() {
    // Eight rows of four boxes that touch.
    let ys: Vec<f64> = (0..=8).map(|row| 700.0 - 14.0 * f64::from(row)).collect();
    let (cells, words) = between(&[72.0, 172.0, 272.0, 372.0, 472.0], &ys);
    let boxes: String = cells
        .iter()
        .map(|(_, [x, y, width, height])| format!("{x} {y} {width} {height} re S\n"))
        .collect();
    let content = boxes + &words;

    let events = parsed(&content, None).await;
    assert_cells(&events, &cells, 4);
    let grid = only_grid(&events);
    assert_eq!(
        grid.column_boundaries,
        [72.0, 172.0, 272.0, 372.0, 472.0],
        "the sides of the columns"
    );
    assert_eq!(grid.row_boundaries, ys[1..], "the bottom of each row");
    assert_eq!(document_tables(&events), [(8, 4)]);
    for rotate in [None, Some(90), Some(180), Some(270)] {
        assert_cells_hold_their_runs(&parsed(&content, rotate).await, cells.len());
    }
}

#[tokio::test]
async fn a_cell_is_the_room_between_the_rules() {
    // Rows and columns of every size, so that no row could be taken for
    // the next.
    let xs = [72.0, 132.0, 262.0, 540.0];
    let ys = [700.0, 640.0, 620.0, 530.0, 500.0];
    let (cells, words) = between(&xs, &ys);
    let across = ys.map(|y| format!("{} {y} m {} {y} l S\n", xs[0], xs[3]));
    let down = xs.map(|x| format!("{x} {} m {x} {} l S\n", ys[0], ys[4]));
    let content = across.concat() + &down.concat() + &words;

    let events = parsed(&content, None).await;
    assert_cells(&events, &cells, 3);
    let grid = only_grid(&events);
    assert_eq!(grid.column_boundaries, xs, "the rules that go down");
    assert_eq!(grid.row_boundaries, ys[1..], "the rule under each row");
    for rotate in [None, Some(90), Some(180), Some(270)] {
        assert_cells_hold_their_runs(&parsed(&content, rotate).await, cells.len());
    }
}

#[tokio::test]
async fn text_that_reads_down_the_sheet_is_in_its_boxes() {
    // Tables of a sheet that lies on its side, one between rules and one of
    // boxes that touch. A point of the table is (y, 792 - x) on the sheet.
    let (xs, ys) = (
        [72.0, 152.0, 282.0, 420.0, 560.0].as_slice(),
        [520.0, 460.0, 440.0, 350.0, 320.0, 304.0, 250.0].as_slice(),
    );
    let across = ys.iter().map(|y| format!("{y} 720 m {y} 232 l S\n"));
    let down = xs.iter().map(|x| 792.0 - x);
    let down = down.map(|y| format!("250 {y} m 520 {y} l S\n"));
    let rules: String = across.chain(down).collect();
    let sides = [72.0, 172.0, 272.0, 372.0, 472.0].as_slice();
    let rows: Vec<f64> = (0..=8).map(|row| 500.0 - 14.0 * f64::from(row)).collect();
    let boxes: String = between(sides, &rows)
        .0
        .iter()
        .map(|(_, [x, y, width, height])| (y, 792.0 - x - width, height, width))
        .map(|(x, y, width, height)| format!("{x} {y} {width} {height} re S\n"))
        .collect();
    for (lines, xs, ys) in [(&rules, xs, ys), (&boxes, sides, &rows)] {
        // At the left of its cell, or at the right of it.
        for right in [0.0, 1.0] {
            let mut content = format!("{lines}q 0 -1 1 0 0 792 cm\n");
            let mut cells = 0;
            for (row, band) in ys.windows(2).enumerate() {
                for (column, sides) in xs.windows(2).enumerate() {
                    let x = sides[0] + 3.0 + right * (sides[1] - sides[0] - 45.0);
                    let words = format!("Cell {row}.{column}");
                    content.push_str(&text(x, band[1] + 4.0, &words));
                    cells += 1;
                }
            }
            content.push_str("Q\n");
            for rotate in [None, Some(90), Some(180), Some(270)] {
                assert_cells_hold_their_runs(&parsed(&content, rotate).await, cells);
            }
        }
    }
}

#[tokio::test]
async fn small_boxes_at_the_foot_do_not_hide_a_table() {
    // Ten rows of a name and four numbers without a rule. Half of the cells
    // are set a size larger, and only the last of the searches finds those.
    let mut table = String::new();
    for cell in 0..50 {
        let (row, column) = (cell / 5, cell % 5);
        let words = match column {
            0 => format!("Station {}", 11 + 7 * row),
            _ => format!("{}.{column}", 100 + 37 * row * column % 89),
        };
        let size = if (3 * row + column) % 4 < 2 { 10 } else { 9 };
        let (x, y) = (72 + 90 * column, 700 - 16 * row);
        table.push_str(&format!("BT /F1 {size} Tf {x} {y} Td ({words}) Tj ET\n"));
    }
    let ticks: String = (0..6)
        .map(|tick| format!("{} 40 8 8 re S\n", 72 + 20 * tick))
        .collect();
    for content in [table.clone(), table + &ticks] {
        assert_eq!(document_tables(&parsed(&content, None).await), [(10, 5)]);
    }
}

#[tokio::test]
async fn shaded_cells_are_no_chart() {
    // Behind the numbers of two columns are shades, each of them as high as
    // some rows: bars of a chart are drawn that way too.
    let mut content = String::from("0.9 g 72 684 340 16 re f\n");
    for (left, shades) in [(200, [2, 3, 1]), (320, [1, 2, 4])] {
        let mut top = 684;
        for rows in shades {
            top -= 16 * rows;
            content.push_str(&format!("{left} {top} 60 {} re f\n", 16 * rows));
        }
    }
    content.push_str("0 g\n");
    for row in 0..8 {
        let cells = match row {
            0 => ["Mill", "Looms", "Wheels"].map(str::to_owned),
            _ => [
                format!("Site {row}"),
                format!("{}", 900 - 97 * row),
                format!("{}", 80 + 61 * row),
            ],
        };
        for (cell, x) in cells.iter().zip([76.0, 210.0, 330.0]) {
            content.push_str(&text(x, 689.0 - 16.0 * f64::from(row), cell));
        }
    }
    assert_eq!(document_tables(&parsed(&content, None).await), [(8, 3)]);
}

#[tokio::test]
async fn a_table_with_shaded_columns_is_found_once() {
    // The shades of a column touch each other and those of the next do not, so
    // the columns say one by one that there is a table, and they are too wide
    // to be taken for one place.
    let mut content = String::new();
    for (left, shades) in [
        (60, [1, 2, 1, 1, 2, 1, 1]),
        (230, [2, 1, 1, 2, 1, 1, 1]),
        (400, [1, 1, 2, 1, 1, 1, 2]),
    ] {
        let mut top = 700;
        for (at, rows) in shades.into_iter().enumerate() {
            top -= 16 * rows;
            let height = 16 * rows;
            content.push_str(&format!(
                "0.{} g {left} {top} 150 {height} re f\n",
                8 + at % 2
            ));
        }
    }
    content.push_str("0 g\n");
    for row in 0..9 {
        let cells = match row {
            0 => ["Mill", "Looms", "Wheels"].map(str::to_owned),
            _ => [
                format!("Site {row}"),
                format!("{}", 900 - 97 * row),
                format!("{}", 80 + 61 * row),
            ],
        };
        for (cell, x) in cells.iter().zip([64.0, 240.0, 410.0]) {
            content.push_str(&text(x, 689.0 - 16.0 * f64::from(row), cell));
        }
    }
    assert_eq!(document_tables(&parsed(&content, None).await), [(9, 3)]);
}

#[tokio::test]
async fn bars_beside_each_other_are_no_table() {
    // Eight bars of six parts, each with its share written on it, over a
    // table without a rule.
    let mut content = String::new();
    for bar in 0..8 {
        let (left, mut bottom) = (80 + 46 * bar, 440);
        content.push_str(&text(
            f64::from(left + 6),
            426.0,
            &format!("{}", 1990 + bar),
        ));
        for part in 0..6 {
            let share = 12 + (7 * bar + 11 * part) % 41;
            content.push_str(&format!(
                "0.{} g {left} {bottom} 32 {share} re f 0 g\n",
                4 + part % 5
            ));
            let middle = f64::from(bottom) + f64::from(share) / 2.0 - 3.0;
            content.push_str(&text(f64::from(left + 6), middle, &format!("{share}%")));
            bottom += share;
        }
    }
    for row in 0..8 {
        let cells = match row {
            0 => ["Mill", "Looms", "Wheels"].map(str::to_owned),
            _ => [
                format!("Site {row}"),
                format!("{}", 900 - 97 * row),
                format!("{}", 80 + 61 * row),
            ],
        };
        for (cell, x) in cells.iter().zip([76.0, 210.0, 330.0]) {
            content.push_str(&text(x, 360.0 - 16.0 * f64::from(row), cell));
        }
    }
    assert_eq!(document_tables(&parsed(&content, None).await), [(8, 3)]);
}

#[tokio::test]
async fn columns_under_heat_maps_are_read_one_after_the_other() {
    const LEFT: [&str; 8] = [
        "The harbour master kept a ledger of every vessel",
        "that entered the bay during the long winter and",
        "noted the state of its rigging in a second book",
        "which nobody was shown before the spring came",
        "and the ice had gone from the outer moorings so",
        "that the first of the barges could be brought in",
        "with its load of timber for the new breakwater",
        "that the council had voted for two years before",
    ];
    const RIGHT: [&str; 8] = [
        "Nobody expected the orchard to bear any fruit",
        "after the fire that took the southern fields in",
        "one dry week of August but the older trees had",
        "stood behind the wall and lost only their leaves",
        "while the young ones by the road were gone and",
        "had to be cut down and carted away before the",
        "ground could be turned over for the planting of",
        "the rows that are still to be seen there today",
    ];
    let mut content = String::new();
    for left in [60, 180, 320, 440] {
        for cell in 0..100 {
            let (x, y) = (left + 10 * (cell % 10), 600 + 10 * (cell / 10));
            let shade = (cell * 7 % 10) as f64 / 10.0;
            content.push_str(&format!("{shade} g {x} {y} 10 10 re f\n"));
        }
    }
    content.push_str("0 g\n");
    for (line, (left, right)) in LEFT.into_iter().zip(RIGHT).enumerate() {
        let y = 560.0 - 13.0 * line as f64;
        content.push_str(&text(60.0, y, left));
        content.push_str(&text(320.0, y, right));
    }
    let events = parsed(&content, None).await;
    let read = document_text(&events);
    assert_eq!(read, [LEFT, RIGHT].concat().join(" "));
}
