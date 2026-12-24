// SPDX-License-Identifier: Apache-2.0

//! Tables as grids.
//!
//! The detector measures column and row boundaries in page points and knows
//! whether it found data or a table of contents. Markdown can hold none of
//! that: it flattens a grid into pipe characters, and the fold used to keep
//! the pipe characters as the text of a paragraph. A consumer wanting a
//! table had to parse GFM back out of prose.

mod common;

use grpc_pdf_inspector::proto::ai::pipestream::document::v1 as doc;
use grpc_pdf_inspector::proto::v1 as pb;

#[tokio::test]
async fn tables_stay_off_the_wire_unless_they_are_asked_for() {
    let harness = common::start().await;
    let events = harness.parse_ok(&common::table_pdf()).await;
    assert_eq!(common::shape(&events), ["info", "page", "status"]);
}

#[tokio::test]
async fn a_borderless_table_reaches_the_wire_as_a_grid_with_coordinates() {
    let harness = common::start().await;
    let events = harness
        .parse(
            &common::table_pdf(),
            pb::PdfOptions {
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    assert_eq!(
        common::shape(&events),
        ["info", "tables", "page", "status"],
        "the grid arrives before the markdown that flattens it"
    );

    let pages = common::tables(&events);
    assert_eq!(pages[0].page_no, 1);
    let table = &pages[0].tables[0];
    assert_eq!(table.kind, pb::TableKind::Data as i32);
    assert_eq!(
        table.column_boundaries.len(),
        3,
        "three columns of aligned text: {:?}",
        table.column_boundaries
    );
    assert_eq!(table.rows.len(), 4);
    assert_eq!(table.rows[0].cells, ["Year", "Engine", "Cards"]);

    let bbox = table.bbox.as_ref().expect("boundaries are an extent");
    assert!(bbox.width > 0.0 && bbox.height > 0.0, "{bbox:?}");

    // The same page's markdown can only say this much:
    let markdown = &common::pages(&events)[0].markdown;
    assert!(
        markdown.contains("|Year|"),
        "which is pipe characters: {markdown:?}"
    );
}

#[tokio::test]
async fn a_ruled_table_the_alignment_detector_misses_reaches_the_wire() {
    // The alignment detector finds nothing here: the cells are prose, of
    // every width, and nothing about the text says "table". What says it is
    // the rules the document drew, and until the vendored crate published
    // its vector geometry the detector that reads them was unreachable, so
    // a table with real rules came out worse than a borderless one.
    let ruled = common::ruled_table_pdf();
    let items = pdf_inspector::extract_text_with_positions_mem(&ruled).expect("runs");
    assert!(
        pdf_inspector::tables::detect_tables(
            &items,
            grpc_pdf_inspector::tables::body_font_size(&items),
            false,
        )
        .is_empty(),
        "the fixture is only interesting while alignment alone misses it"
    );

    let harness = common::start().await;
    let events = harness
        .parse(
            &ruled,
            pb::PdfOptions {
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    let pages = common::tables(&events);
    assert_eq!(pages.len(), 1, "one page, one table event");
    let table = &pages[0].tables[0];
    assert_eq!(table.kind, pb::TableKind::Data as i32);
    assert_eq!(
        table.column_boundaries,
        [72.0, 220.0, 540.0],
        "the boundaries are the rules the document drew, to the point"
    );
    let cells: Vec<&str> = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter().map(String::as_str))
        .collect();
    assert!(
        cells.contains(&"Analytical Engine"),
        "the cells are the document's own: {cells:?}"
    );

    let layout = common::status(&events)
        .layout
        .as_ref()
        .expect("FULL reports layout");
    assert_eq!(
        layout.pages_with_tables,
        [1],
        "and the layout verdict now comes from the same detector that found it"
    );
    assert!(layout.is_complex);
}

#[tokio::test]
async fn the_layout_verdict_survives_the_analysis_pass_it_replaced() {
    // The borderless fixture reached `pages_with_tables` through a separate
    // analysis pass over the file. It reaches it through the page loop now,
    // and the answer is the same one.
    let harness = common::start().await;
    let events = harness.parse_ok(&common::table_pdf()).await;
    let layout = common::status(&events)
        .layout
        .as_ref()
        .expect("FULL reports layout");
    assert_eq!(layout.pages_with_tables, [1]);
    assert!(layout.pages_with_columns.is_empty());
    assert!(layout.is_complex);

    let plain = harness.parse_ok(&common::text_pdf(2, 60, "prose")).await;
    let layout = common::status(&plain)
        .layout
        .as_ref()
        .expect("FULL reports layout");
    assert!(!layout.is_complex, "and prose is still prose: {layout:?}");
}

#[tokio::test]
async fn the_fold_puts_the_grid_in_the_documents_tables_not_in_a_paragraph() {
    let harness = common::start().await;
    let events = harness
        .parse(
            &common::table_pdf(),
            pb::PdfOptions {
                emit_document: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    let document = common::documents(&events)[0];
    assert_eq!(document.tables.len(), 1, "one table, once");

    let table = &document.tables[0];
    assert_eq!(table.label, doc::DocItemLabel::Table as i32);
    assert_eq!(table.prov[0].page_no, 1);
    assert!(
        table.prov[0].bbox.is_some(),
        "a table detected from coordinates has coordinates"
    );

    let data = table.data.as_ref().expect("a grid");
    assert_eq!((data.num_rows, data.num_cols), (4, 3));
    assert_eq!(data.table_cells.len(), 12);
    assert_eq!(data.grid.len(), 4);
    assert_eq!(data.table_cells[0].text, "Year");
    assert!(data.table_cells[0].column_header);

    for cell in &data.table_cells {
        let bbox = cell.bbox.as_ref().expect("every cell is placed");
        assert!(bbox.r > bbox.l, "{bbox:?}");
        assert!(bbox.t > bbox.b, "{bbox:?}");
    }

    // And nothing anywhere in the fragment is still carrying the pipes.
    for item in &document.texts {
        let text = match item.item.as_ref() {
            Some(doc::base_text_item::Item::Text(text)) => &text.base.as_ref().unwrap().text,
            Some(doc::base_text_item::Item::SectionHeader(header)) => {
                &header.base.as_ref().unwrap().text
            }
            other => panic!("unexpected item {other:?}"),
        };
        assert!(!text.contains('|'), "a table survived as prose: {text:?}");
    }
}

/// Prose over a table whose cells are drawn as boxes, one rectangle for
/// each, with no line on the page, and `beneath` under it. The cells hold
/// prose of every width, so the boxes are all that says "table".
fn boxed_table_pdf(beneath: &str) -> Vec<u8> {
    let mut content = String::new();
    for line in 0..4 {
        let y = 760 - 14 * line;
        content.push_str(&format!(
            "BT /F1 11 Tf 72 {y} Td (Introductory line {line} of ordinary running prose, set to fill the measure.) Tj ET\n"
        ));
    }
    for (row, cells) in BOXED_CELLS.iter().enumerate() {
        let bottom = 670 - 30 * row;
        for ((left, width), text) in [(72, 148), (220, 320)].into_iter().zip(cells) {
            content.push_str(&format!(
                "{left} {bottom} {width} 30 re S\nBT /F1 10 Tf {} {} Td ({text}) Tj ET\n",
                left + 6,
                bottom + 10
            ));
        }
    }
    content.push_str(beneath);
    common::framed_pdf(&content, None, None)
}

/// What the cells of [`boxed_table_pdf`] hold.
const BOXED_CELLS: [[&str; 2]; 4] = [
    [
        "Analytical Engine",
        "A general purpose machine described in 1837 and never built.",
    ],
    [
        "Difference Engine",
        "A special purpose calculator for polynomial tables.",
    ],
    [
        "Jacquard loom",
        "The punched card mechanism both engines borrowed from weaving.",
    ],
    [
        "Notes upon it",
        "The 1843 translation whose appendix carries the first program.",
    ],
];

#[tokio::test]
async fn a_table_drawn_as_boxes_is_a_table_of_the_document() {
    // The grid was on the wire all along. The renderer was not told where
    // the page's rectangles are, so its markdown had the cells as prose, and
    // the Document, which is read out of the markdown, had no table.
    let harness = common::start().await;
    let events = harness
        .parse(
            &boxed_table_pdf(""),
            pb::PdfOptions {
                emit_document: true,
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    let grids = common::tables(&events);
    assert_eq!(grids[0].tables.len(), 1, "the boxes are a grid");
    let wire: Vec<&str> = grids[0].tables[0]
        .rows
        .iter()
        .flat_map(|row| row.cells.iter().map(String::as_str))
        .collect();
    assert_eq!(wire, BOXED_CELLS.concat(), "with the cells of the page");

    let document = common::documents(&events)[0];
    assert_eq!(document.tables.len(), 1, "and it is a table, once");
    let table = &document.tables[0];
    let data = table.data.as_ref().expect("a grid");
    let cells: Vec<&str> = data
        .table_cells
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(cells, BOXED_CELLS.concat(), "with the same cells");
    assert!(
        data.table_cells.iter().all(|cell| cell.bbox.is_some()),
        "each in its place"
    );
    assert!(table.prov[0].bbox.is_some(), "and so is the table");

    let prose: Vec<String> = common::placed(document)
        .into_iter()
        .map(|item| item.text)
        .collect();
    assert_eq!(
        prose.iter().filter(|text| text.contains("Engine")).count(),
        0,
        "no cell is left behind as prose: {prose:?}"
    );
    assert!(
        prose
            .iter()
            .any(|text| text.contains("Introductory line 0")),
        "and the prose is not swallowed: {prose:?}"
    );
}

#[tokio::test]
async fn a_table_set_by_alignment_under_a_boxed_one_has_a_grid_too() {
    // The boxes used to end the search for tables, so the one below them had
    // no grid: its cells were nowhere on the page, and its own place was
    // looked up by its text, which a page can hold twice.
    const ALIGNED: [[&str; 3]; 4] = [
        ["Year", "Engine", "Cards"],
        ["1837", "Analytical", "Punched"],
        ["1843", "Notes", "Woven"],
        ["1854", "Difference", "None"],
    ];
    let mut beneath = String::new();
    for (row, cells) in ALIGNED.iter().enumerate() {
        for (x, text) in [72, 240, 400].into_iter().zip(cells) {
            let y = 480 - 24 * row;
            beneath.push_str(&format!("BT /F1 11 Tf {x} {y} Td ({text}) Tj ET\n"));
        }
    }
    let harness = common::start().await;
    let events = harness
        .parse(
            &boxed_table_pdf(&beneath),
            pb::PdfOptions {
                emit_document: true,
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    let grids = &common::tables(&events)[0].tables;
    let document = common::documents(&events)[0];
    let expected = [BOXED_CELLS.concat(), ALIGNED.concat()];
    assert_eq!(grids.len(), expected.len(), "both tables are grids");
    assert_eq!(document.tables.len(), expected.len(), "and both are tables");
    for ((grid, table), cells) in grids.iter().zip(&document.tables).zip(expected) {
        let wire: Vec<&str> = grid
            .rows
            .iter()
            .flat_map(|row| row.cells.iter().map(String::as_str))
            .collect();
        assert_eq!(wire, cells);
        let data = &table.data.as_ref().expect("a grid").table_cells;
        let texts: Vec<&str> = data.iter().map(|cell| cell.text.as_str()).collect();
        assert_eq!(texts, cells);
        assert!(data.iter().all(|cell| cell.bbox.is_some()), "{cells:?}");
        let (extent, bbox) = (
            &grid.bbox.as_ref().unwrap(),
            &table.prov[0].bbox.as_ref().unwrap(),
        );
        assert_eq!((extent.x, extent.y), (bbox.l, bbox.b), "{cells:?}");
    }
}

#[tokio::test]
async fn a_table_with_a_few_shaded_rows_is_one_table() {
    // Each shaded cell is a rectangle, and the rectangles of three rows are
    // a grid. That grid was the page's table, without the nine rows around
    // it, because boxes are asked before alignment.
    const SHADED: std::ops::Range<usize> = 5..8;
    let mut content = String::new();
    let mut expected = Vec::new();
    for row in 0..12 {
        let y = 700 - 18 * row;
        for (column, name) in ["Year", "Cards", "Looms", "Wheels"].iter().enumerate() {
            let x = 72 + 120 * column;
            let text = match row {
                0 => name.to_string(),
                _ => format!("{}", 1830 + row + 217 * row * column),
            };
            if SHADED.contains(&row) {
                let (left, bottom) = (x - 4, y - 5);
                content.push_str(&format!("0.9 g {left} {bottom} 120 18 re f 0 g\n"));
            }
            content.push_str(&format!("BT /F1 11 Tf {x} {y} Td ({text}) Tj ET\n"));
            expected.push(text);
        }
    }
    let harness = common::start().await;
    let events = harness
        .parse(
            &common::framed_pdf(&content, None, None),
            pb::PdfOptions {
                emit_document: true,
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    let grids = &common::tables(&events)[0].tables;
    assert_eq!(grids.len(), 1, "one grid");
    let wire: Vec<&str> = grids[0]
        .rows
        .iter()
        .flat_map(|row| row.cells.iter().map(String::as_str))
        .collect();
    assert_eq!(wire, expected, "with every row");

    let document = common::documents(&events)[0];
    assert_eq!(document.tables.len(), 1, "one table");
    let data = document.tables[0].data.as_ref().expect("a grid");
    let cells: Vec<&str> = data
        .table_cells
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(cells, expected, "with every row");
    assert!(document.texts.is_empty(), "and nothing beside it");
}

#[tokio::test]
async fn a_pipe_block_is_never_given_another_detectors_grid() {
    // The line detector reports the ruled grid and only it; the renderer
    // prints the borderless table as pipes and the ruled one as prose. The
    // fold used to hand the pipe block the ruled grid because it came
    // first, which dropped the borderless table's cells and printed the
    // ruled table's twice.
    let harness = common::start().await;
    let events = harness
        .parse(
            &common::ruled_and_borderless_tables_pdf(),
            pb::PdfOptions {
                emit_document: true,
                emit_tables: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");

    // The fixture is only interesting while the two detectors disagree.
    let grids = common::tables(&events);
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0].tables.len(), 1, "only the ruled grid is detected");
    let markdown = &common::pages(&events)[0].markdown;
    assert!(markdown.contains("|Year|Engine|Cards|"), "{markdown:?}");

    let document = common::documents(&events)[0];
    let mut text: Vec<String> = common::placed(document)
        .into_iter()
        .map(|item| item.text)
        .collect();
    for table in &document.tables {
        let data = table.data.as_ref().expect("a grid");
        text.extend(data.table_cells.iter().map(|cell| cell.text.clone()));
    }
    let occurrences = |needle: &str| text.iter().filter(|text| text.contains(needle)).count();
    assert_eq!(
        occurrences("Analytical Engine"),
        1,
        "the ruled table is in the Document once: {text:?}"
    );
    assert!(
        occurrences("Punched") >= 1,
        "the borderless table is still in the Document: {text:?}"
    );
    common::assert_layers_and_parents_agree(document);
}

/// Every cell of the one table on the page holds the run that carries its
/// text, wherever the page is turned: the grid is read in one frame and
/// shown in another, and a cell must land with its text, not with the
/// mirror cell's.
async fn assert_cells_hold_their_text(pdf: &[u8], what: &str) {
    let harness = common::start().await;
    let events = harness
        .parse(
            pdf,
            pb::PdfOptions {
                emit_spans: true,
                emit_document: true,
                ..Default::default()
            },
        )
        .await
        .expect("the fixture should parse");
    let runs = &common::spans(&events)[0].spans;
    let document = common::documents(&events)[0];
    assert_eq!(document.tables.len(), 1, "{what}: one grid");
    let size = document.pages[&1].size.as_ref().expect("a measured page");
    let data = document.tables[0].data.as_ref().expect("the table's cells");
    assert_eq!(data.table_cells.len(), 12, "{what}: every cell");
    for cell in &data.table_cells {
        let bbox = cell.bbox.as_ref().expect("every cell is placed");
        assert!(
            bbox.l >= -0.01
                && bbox.r <= size.width + 0.01
                && bbox.b >= -0.01
                && bbox.t <= size.height + 0.01,
            "{what}: cell {:?} {bbox:?} is on the {size:?} page",
            cell.text
        );
        let run = runs
            .iter()
            .find(|run| run.text.trim() == cell.text.trim())
            .and_then(|run| run.bbox.as_ref())
            .unwrap_or_else(|| panic!("{what}: the run for cell {:?}", cell.text));
        assert!(
            run.x >= bbox.l - 0.5
                && run.x + run.width <= bbox.r + 0.5
                && run.y >= bbox.b - 0.5
                && run.y + run.height <= bbox.t + 0.5,
            "{what}: cell {:?} {bbox:?} holds its run {run:?}",
            cell.text
        );
    }
}

#[tokio::test]
async fn the_cells_of_a_grid_shown_upside_down_hold_their_text() {
    assert_cells_hold_their_text(&common::grid_pdf(Some(180), false), "/Rotate 180").await;
}

#[tokio::test]
async fn the_cells_of_an_upright_grid_on_a_turned_sheet_hold_their_text() {
    assert_cells_hold_their_text(&common::grid_pdf(Some(90), false), "upright on /Rotate 90").await;
}

#[tokio::test]
async fn the_cells_of_a_turned_grid_shown_anticlockwise_hold_their_text() {
    assert_cells_hold_their_text(&common::grid_pdf(Some(270), true), "turned on /Rotate 270").await;
}

#[tokio::test]
async fn the_cells_of_an_unturned_grid_hold_their_text() {
    assert_cells_hold_their_text(&common::grid_pdf(None, false), "no rotation").await;
}

#[tokio::test]
async fn the_cells_of_a_grid_read_down_an_unturned_sheet_hold_their_text() {
    // A portrait document with a table turned clockwise: no /Rotate, the
    // text running down the sheet.
    assert_cells_hold_their_text(&common::grid_pdf(None, true), "down, no rotation").await;
}

#[tokio::test]
async fn the_cells_of_a_grid_read_down_a_clockwise_sheet_hold_their_text() {
    assert_cells_hold_their_text(&common::grid_pdf(Some(90), true), "down on /Rotate 90").await;
}

#[tokio::test]
async fn the_cells_of_a_grid_read_up_an_anticlockwise_sheet_hold_their_text() {
    assert_cells_hold_their_text(&common::upward_grid_pdf(Some(270)), "up on /Rotate 270").await;
}

#[tokio::test]
async fn the_cells_of_a_grid_read_up_a_clockwise_sheet_hold_their_text() {
    // Distiller's landscape page: the common case.
    assert_cells_hold_their_text(&common::upward_grid_pdf(Some(90)), "up on /Rotate 90").await;
}

#[tokio::test]
async fn the_cells_of_a_grid_read_up_an_unturned_sheet_hold_their_text() {
    assert_cells_hold_their_text(&common::upward_grid_pdf(None), "up, no rotation").await;
}
