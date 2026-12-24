// SPDX-License-Identifier: Apache-2.0

//! Which pages hold a table, said before any page is sent.
//!
//! A caller that reads tables with something heavier than this server wants
//! to start on the pages that have one while the others are still being
//! rendered. So the answer has to be early, and it has to be right about the
//! pages that only look like tables: columns of prose, lists, contents of a
//! figure.

mod common;

use std::sync::mpsc;
use std::time::Duration;

use common::FramedPage;
use grpc_pdf_inspector::frame::PageFrame;
use grpc_pdf_inspector::proto::v1 as pb;
use grpc_pdf_inspector::spans::grouped;
use grpc_pdf_inspector::table_evidence::{Candidate, Page, candidates};

const LINES: [&str; 6] = [
    "The survey was repeated in the spring, when the river had fallen and the",
    "lower terraces could be reached on foot. Each terrace was walked twice by",
    "different pairs, who marked what they found on a sheet and did not compare",
    "notes until the evening. Where the two sheets disagreed the terrace was",
    "walked a third time by both pairs together, and the third sheet was kept.",
    "Nothing found by one pair alone is reported here without saying so first.",
];

/// Draw `words` with its baseline starting at `x`, `y`.
fn text(x: u32, y: u32, size: u32, words: &str) -> String {
    format!("BT /F1 {size} Tf {x} {y} Td ({words}) Tj ET\n")
}

/// Draw a straight rule.
fn rule(from: (u32, u32), to: (u32, u32)) -> String {
    format!("0.6 w {} {} m {} {} l S\n", from.0, from.1, to.0, to.1)
}

/// `lines` lines of prose down from `top`.
fn prose(top: u32, lines: usize) -> String {
    (0u32..)
        .zip(LINES.iter().cycle().take(lines))
        .map(|(line, words)| text(72, top - 14 * line, 11, words))
        .collect()
}

fn prose_page() -> String {
    text(72, 730, 16, "Walking the lower terraces") + &prose(700, 40)
}

/// Some of the 45 lines of one of two columns: paragraphs of seven lines
/// whose last is short, the first of them ending on line `ends`.
fn paragraphs(x: u32, lines: std::ops::Range<u32>, ends: u32) -> String {
    lines
        .map(|line| {
            let words = LINES[line as usize % LINES.len()];
            let kept = if line % 7 == ends { 17 } else { 44 };
            text(x, 720 - 14 * line, 10, words[..kept].trim_end())
        })
        .collect()
}

/// The gutter between two columns stays open down the page like the space
/// between a table's, and where a paragraph ends only a few words stand
/// beside it.
fn two_column_page() -> String {
    paragraphs(60, 0..45, 6) + &paragraphs(320, 0..45, 3)
}

/// Who said what: names down the left, their words beside them.
fn dialogue_page() -> String {
    let mut page = text(72, 730, 16, "What the pairs said");
    for (turn, words) in (0u32..20).zip(LINES.iter().cycle()) {
        let y = 700 - 30 * turn;
        page += &text(72, y, 11, ["ADA", "TOM", "INES"][turn as usize % 3]);
        page += &text(130, y, 11, &words[..60]);
        page += &text(130, y - 13, 11, &words[..30]);
    }
    page
}

fn list_page() -> String {
    let mut page = text(72, 730, 16, "Before leaving the site") + &prose(700, 6);
    for (item, words) in (0u32..12).zip(LINES.iter().cycle()) {
        let y = 600 - 30 * item;
        page += &text(80, y, 11, &format!("{}.", item + 1));
        page += &text(104, y, 11, &words[..60]);
        page += &text(104, y - 13, 11, "and then sign the sheet.");
    }
    page
}

const FINDS: [[&str; 5]; 7] = [
    ["Terrace", "Sherds", "Flint", "Bone", "Area"],
    ["North, upper", "128", "14", "3", "1.42"],
    ["North, lower", "96", "22", "11", "1.10"],
    ["Mill field", "41", "7", "0", "0.87"],
    ["Long bank", "212", "31", "18", "2.05"],
    ["Ferry slope", "18", "2", "5", "0.64"],
    ["All terraces", "495", "76", "37", "6.08"],
];
const FINDS_X: [u32; 5] = [80, 230, 310, 390, 470];

/// The finds with nothing drawn around them, between prose.
fn borderless_table_page() -> String {
    let mut page = prose(720, 14) + &text(72, 500, 10, "Table 1. Finds by terrace");
    for (row, cells) in (0u32..).zip(FINDS) {
        for (x, cell) in FINDS_X.into_iter().zip(cells) {
            page += &text(x, 478 - 15 * row, 10, cell);
        }
    }
    page + &prose(350, 16)
}

/// The same between three level rules, as a printed report sets it.
fn level_ruled_table_page() -> String {
    let mut page = borderless_table_page();
    for y in [490, 473, 383] {
        page += &rule((76, y), (520, y));
    }
    page
}

/// What is said of three of the people who walked, each under their name.
const PEOPLE: [[&str; 5]; 3] = [
    [
        "Ada Lovelace, Ph.D.",
        "Trustee, University of London",
        "Member, Board of Overseers",
        "Chair of the Finance Committee",
        "Walks since October 1989",
    ],
    [
        "Charles Babbage",
        "Professor Emeritus, Mathematics",
        "Lucasian Chair at Cambridge",
        "Fellow of the Royal Society",
        "Walks since January 1991",
    ],
    [
        "Mary Somerville",
        "President and Chief Executive",
        "Somerville Strategies, LLC",
        "Adjunct Assistant Professor",
        "Walks since January 2001",
    ],
];

/// The people side by side, three times over, between prose. Their lines
/// stand in rows, and those of one person in a column.
fn people_page() -> String {
    let mut page = String::new();
    for block in 0u32..3 {
        for (x, person) in [72, 235, 400].into_iter().zip(PEOPLE) {
            for (line, words) in (0u32..).zip(person) {
                page += &text(x, 608 - 76 * block - 12 * line, 9, words);
            }
        }
    }
    for (line, words) in (0u32..).zip(LINES) {
        page += &text(72, 710 - 12 * line, 9, words);
        page += &text(72, 370 - 12 * line, 9, words);
    }
    page
}

/// Cells of words, closed by rules on every side.
fn grid_page() -> String {
    let mut page = prose(720, 14);
    let edges = [72, 200, 360, 540];
    let rows = [
        ["Tool", "Kept in", "Asked for by"],
        ["Ranging rods", "The hut", "Whoever walks first"],
        ["Finds bags", "The van, left side", "Both pairs"],
        ["Sheets", "The dry box", "The recorder"],
        ["Spare pencils", "The dry box", "The recorder"],
    ];
    for (row, cells) in (0u32..).zip(rows) {
        for (x, cell) in edges.into_iter().zip(cells) {
            page += &text(x + 5, 486 - 20 * row, 10, cell);
        }
    }
    for line in 0..=5 {
        page += &rule((72, 500 - 20 * line), (540, 500 - 20 * line));
    }
    for x in edges {
        page += &rule((x, 400), (x, 500));
    }
    page + &prose(360, 16)
}

/// The finds in one of two columns, on the lines the other column's
/// paragraphs are on.
fn table_in_one_column_page() -> String {
    let mut page =
        paragraphs(60, 0..45, 6) + &paragraphs(320, 0..16, 3) + &paragraphs(320, 25..45, 3);
    for (row, cells) in (0u32..).zip(FINDS) {
        for (x, cell) in [320, 420, 465, 505].into_iter().zip(cells) {
            page += &text(x, 720 - 14 * (17 + row), 10, cell);
        }
    }
    page
}

/// A table of two columns across a page of two, so that its columns part
/// where the page's do. With `rules` one stands above it and one below.
fn table_across_two_columns_page(rules: bool) -> String {
    let mut page = paragraphs(60, 0..16, 6)
        + &paragraphs(320, 0..16, 3)
        + &paragraphs(60, 24..45, 6)
        + &paragraphs(320, 24..45, 3);
    let rows = [
        ["Terrace", "What was found there"],
        ["North, upper", "128 sherds, 14 flints"],
        ["Mill field", "41 sherds, 7 flints"],
        ["Long bank", "212 sherds, 31 flints"],
        ["Ferry slope", "18 sherds, 2 flints"],
        ["Old weir", "9 sherds"],
    ];
    for (row, cells) in (0u32..).zip(rows) {
        for (x, cell) in [60, 320].into_iter().zip(cells) {
            page += &text(x, 720 - 14 * (17 + row), 10, cell);
        }
    }
    if rules {
        page += &rule((60, 495), (540, 495));
        page += &rule((60, 411), (540, 411));
    }
    page
}

/// A strip of cells one above another, with no second column to part from.
/// Without `rules` it is a few short lines.
fn strip_page(rules: bool) -> String {
    let mut page = text(72, 730, 16, "The bags that were kept") + &prose(700, 4);
    for (row, cell) in (0u32..).zip(["Bag", "12", "14", "19", "20", "31"]) {
        page += &text(80, 606 - 20 * row, 11, cell);
    }
    if rules {
        for line in 0..=6 {
            page += &rule((72, 620 - 20 * line), (122, 620 - 20 * line));
        }
        page += &rule((72, 500), (72, 620));
        page += &rule((122, 500), (122, 620));
    }
    page + &prose(430, 20)
}

/// What is measured on a page drawing `content`, read as the server reads
/// it. A page that is never done with fails the test and does not hang it.
fn measured(content: String) -> Vec<Candidate> {
    let (done, waiting) = mpsc::channel();
    std::thread::spawn(move || {
        let walk = pdf_inspector::extract_text_with_positions_rects_and_forms_mem_with_ocr_layer(
            &document([content]),
            None,
        )
        .expect("the fixture should parse");
        let frames =
            PageFrame::of_pages(&walk.page_boxes, &walk.rotated_pages, &walk.downward_pages);
        let (width, height) = frames[&1].layout_size();
        let (items, rects, lines) = walk.extraction;
        let items = grouped(items, |item| item.page);
        let rects = grouped(rects, |rect| rect.page);
        let lines = grouped(lines, |line| line.page);
        let found = candidates(&Page {
            page_no: 1,
            items: items.get(&1).map_or(&[], Vec::as_slice),
            rects: rects.get(&1).map_or(&[], Vec::as_slice),
            lines: lines.get(&1).map_or(&[], Vec::as_slice),
            width,
            height,
        });
        let found = found.expect("the page is not too crowded to judge");
        done.send(found).expect("the test is waiting");
    });
    waiting
        .recv_timeout(Duration::from_secs(30))
        .expect("one page is measured in well under a second")
}

/// A page of the usual size that draws `content`.
fn plain(content: String) -> FramedPage {
    FramedPage {
        content,
        ..FramedPage::default()
    }
}

fn document(pages: impl IntoIterator<Item = String>) -> Vec<u8> {
    common::framed_pages_pdf(pages.into_iter().map(plain).collect())
}

/// A page drawn to be slow. At the top are 97 lines, each parted 196 times by
/// leaders set so narrow that all the gaps stand in one place. Around them
/// are 195 frames, one inside the other, and each has two cells of its own
/// below the lines, so that each could be a table with all the lines in it.
fn frames_in_frames_page() -> FramedPage {
    const FRAMES: u32 = 195;
    const RIGHT: u32 = 1700;
    const TOP: u32 = 2130;

    let mut page = String::new();
    for frame in 0..FRAMES {
        let (left, line) = (10 + 8 * frame, 320 + 7 * frame);
        let low = 10.0 + 1.5 * f64::from(frame);
        for y in [low, f64::from(TOP) - low] {
            page += &format!("0.6 w {left} {y} m {RIGHT} {y} l S\n");
        }
        page += &rule((left + 4, line), (left + 4, line + 6));
        page += &text(left + 1, line + 1, 3, "a");
        page += &text(left + 6, line + 1, 3, "b");
    }
    let leaders = "a....".repeat(196);
    for line in 0..97 {
        let y = 1690.0 + 1.41 * f64::from(line);
        page += &format!("BT /F1 1 Tf 1590 {y:.2} Td (a) Tj ET\n");
        page += &format!("BT /F1 40 Tf 0.01 Tz 1595 {y:.2} Td ({leaders}) Tj ET\n");
    }
    FramedPage {
        content: page,
        media_box: [0, 0, RIGHT.into(), TOP.into()],
        ..FramedPage::default()
    }
}

/// Six pages, of which the second, fourth and sixth hold a table.
fn field_report() -> Vec<u8> {
    document([
        prose_page(),
        borderless_table_page(),
        two_column_page(),
        grid_page(),
        list_page(),
        level_ruled_table_page(),
    ])
}

fn asking() -> pb::PdfOptions {
    pb::PdfOptions {
        report_table_pages: true,
        ..Default::default()
    }
}

#[tokio::test]
async fn the_pages_that_hold_a_table_are_named_before_any_page_is_sent() {
    let harness = common::start().await;
    let events = harness
        .parse(&field_report(), asking())
        .await
        .expect("the fixture should parse");
    assert_eq!(common::table_pages(&events), Some(&[2, 4, 6][..]));
    let mut expected = vec!["info", "table_pages"];
    expected.extend(["page"; 6]);
    expected.push("status");
    assert_eq!(common::shape(&events), expected);
}

#[tokio::test]
async fn a_document_without_a_table_is_told_so() {
    let harness = common::start().await;
    let pages = document([
        prose_page(),
        two_column_page(),
        list_page(),
        dialogue_page(),
    ]);
    let events = harness.parse(&pages, asking()).await.expect("it parses");
    assert_eq!(
        common::table_pages(&events),
        Some(&[][..]),
        "an empty answer, so that no answer can mean nobody looked"
    );
}

#[test]
fn a_page_that_only_looks_like_it_is_measured_and_turned_down() {
    for (name, content) in [
        ("two columns", two_column_page()),
        ("a dialogue", dialogue_page()),
        (
            "columns that part with the page's",
            table_across_two_columns_page(false),
        ),
    ] {
        let found = measured(content);
        assert!(!found.is_empty(), "{name}: nothing here to turn down");
        assert!(!found.iter().any(Candidate::is_table), "{name}: {found:?}");
    }
}

#[tokio::test]
async fn a_table_only_one_look_can_see_is_seen() {
    let harness = common::start().await;
    // The first is lost among the other column's lines until its own column
    // is read alone. The second has nothing but the rules above and below
    // it, the third nothing but the cells its rules close.
    let pages = document([
        table_in_one_column_page(),
        table_across_two_columns_page(true),
        strip_page(true),
    ]);
    let events = harness.parse(&pages, asking()).await.expect("it parses");
    assert_eq!(common::table_pages(&events), Some(&[1, 2, 3][..]));

    // The same pages without what gives each away.
    let pages = document([
        two_column_page(),
        table_across_two_columns_page(false),
        strip_page(false),
    ]);
    let events = harness.parse(&pages, asking()).await.expect("it parses");
    assert_eq!(common::table_pages(&events), Some(&[][..]));
}

#[test]
fn a_rectangle_no_number_can_hold_is_no_rule() {
    // Forty digits are more than a coordinate can hold, and so is what two
    // scalings of eighteen digits come to. The first has one edge on the
    // page, the second is not even painted.
    let written = format!("72 500 300 {}.0 re S\n", "9".repeat(40));
    let far = "1000000000000000000";
    let scaled = format!("q 1 0 0 {far} 0 0 cm 1 0 0 {far} 0 0 cm 72 0 300 {far} re n Q\n");
    for drawn in [written, scaled] {
        let found = measured(borderless_table_page() + &drawn);
        assert!(found.iter().any(Candidate::is_table), "{drawn}: {found:?}");
    }
}

#[tokio::test]
async fn a_page_too_crowded_to_judge_is_told_from_one_without_a_table() {
    let harness = common::start().await;
    let pages = common::framed_pages_pdf(vec![
        plain(prose_page()),
        frames_in_frames_page(),
        plain(borderless_table_page()),
        frames_in_frames_page(),
    ]);
    let events = harness.parse(&pages, asking()).await.expect("it parses");
    let named = events.iter().find_map(|event| match event {
        pb::parse_pdf_response::Event::TablePages(named) => Some(named.clone()),
        _ => None,
    });
    let expected = pb::TablePages {
        pages: vec![3],
        not_judged: vec![2, 4],
    };
    assert_eq!(named, Some(expected));
}

#[tokio::test]
async fn nobody_who_did_not_ask_is_told() {
    let harness = common::start().await;
    let events = harness.parse_ok(&field_report()).await;
    assert_eq!(common::table_pages(&events), None);
}

#[tokio::test]
async fn only_the_selected_pages_are_named_in_the_order_they_were_asked_for() {
    let harness = common::start().await;
    let options = pb::PdfOptions {
        pages: vec![6, 1, 2],
        ..asking()
    };
    let events = harness
        .parse(&field_report(), options)
        .await
        .expect("it parses");
    assert_eq!(common::table_pages(&events), Some(&[6, 2][..]));
}

#[tokio::test]
async fn it_follows_the_metadata_and_comes_before_what_a_page_is_made_of() {
    let harness = common::start().await;
    let options = pb::PdfOptions {
        emit_metadata: true,
        emit_tables: true,
        emit_spans: true,
        ..asking()
    };
    let events = harness
        .parse(&document([grid_page()]), options)
        .await
        .expect("it parses");
    assert_eq!(
        common::shape(&events),
        [
            "info",
            "metadata",
            "table_pages",
            "tables",
            "spans",
            "page",
            "status"
        ]
    );
}

#[tokio::test]
async fn a_table_on_a_page_set_sideways_is_seen() {
    // Text drawn at a quarter turn, on a sheet the file says to turn back.
    let content = format!("0 1 -1 0 612 0 cm\n{}", borderless_table_page());
    let sideways = common::framed_pages_pdf(vec![FramedPage {
        content,
        media_box: [0, 0, 612, 792],
        rotate: Some(90.into()),
        ..FramedPage::default()
    }]);
    let harness = common::start().await;
    let events = harness.parse(&sideways, asking()).await.expect("it parses");
    assert_eq!(common::table_pages(&events), Some(&[1][..]));
}

#[tokio::test]
async fn modes_that_read_no_page_name_none() {
    let harness = common::start().await;
    for mode in [pb::ProcessMode::DetectOnly, pb::ProcessMode::Analyze] {
        let options = pb::PdfOptions {
            mode: mode.into(),
            ..asking()
        };
        let events = harness
            .parse(&field_report(), options)
            .await
            .expect("it parses");
        assert_eq!(common::table_pages(&events), None, "{mode:?}");
    }
    let scan = harness
        .parse(&common::image_pdf(2), asking())
        .await
        .expect("it parses");
    assert_eq!(
        common::table_pages(&scan),
        None,
        "a scan has nothing to judge"
    );
}

/// Everything the server says of a document, its tables twice: as grids and
/// in the Document.
async fn all_of(pages: Vec<FramedPage>) -> Vec<pb::parse_pdf_response::Event> {
    let options = pb::PdfOptions {
        emit_tables: true,
        emit_document: true,
        ..asking()
    };
    let harness = common::start().await;
    let document = common::framed_pages_pdf(pages);
    harness.parse(&document, options).await.expect("it parses")
}

#[tokio::test]
async fn people_side_by_side_are_read_one_after_the_other() {
    let events = all_of(vec![plain(people_page())]).await;
    assert_eq!(common::table_pages(&events), Some(&[][..]));
    assert!(common::tables(&events).is_empty());
    let document = common::documents(&events)[0];
    assert!(document.tables.is_empty(), "{:?}", document.tables);
    let markdown = &common::pages(&events)[0].markdown;
    for person in PEOPLE {
        assert_eq!(markdown.matches(&person.join(" ")).count(), 3, "{markdown}");
    }
}

#[tokio::test]
async fn a_table_on_a_page_too_crowded_to_judge_is_still_found() {
    let mut page = frames_in_frames_page();
    let tools = [
        ["Tool", "Kept in"],
        ["Rods", "The hut"],
        ["Bags", "The van"],
        ["Pencils", "The box"],
    ];
    for (row, cells) in (0u32..).zip(tools) {
        for (x, cell) in [1200, 1300].into_iter().zip(cells) {
            let y = 480 - 20 * row;
            page.content += &format!("{x} {y} 100 20 re S\n");
            page.content += &text(x + 5, y + 6, 10, cell);
        }
    }
    let events = all_of(vec![page]).await;
    let judged = events.iter().find_map(|event| match event {
        pb::parse_pdf_response::Event::TablePages(pages) => Some(pages),
        _ => None,
    });
    assert_eq!(judged.expect("the table pages").not_judged, [1]);
    let found = common::tables(&events);
    assert_eq!(
        (found.len(), found[0].page_no, found[0].tables.len()),
        (1, 1, 1)
    );
    let document = common::documents(&events)[0];
    assert_eq!(document.tables.len(), 1);
    let grid = document.tables[0].data.as_ref().expect("the cells");
    assert_eq!((grid.num_rows, grid.num_cols), (4, 2));
    let cells: Vec<&str> = grid
        .table_cells
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(cells, tools.concat());
}
