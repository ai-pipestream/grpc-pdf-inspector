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
