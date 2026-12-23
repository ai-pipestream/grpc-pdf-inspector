// SPDX-License-Identifier: Apache-2.0

//! Which pages hold a table, said before any page is sent.
//!
//! A caller that reads tables with something heavier than this server wants
//! to start on the pages that have one while the others are still being
//! rendered. So the answer has to be early, and it has to be right about the
//! pages that only look like tables: columns of prose, lists, contents of a
//! figure.

mod common;

use common::FramedPage;
use grpc_pdf_inspector::proto::v1 as pb;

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

fn two_column_page() -> String {
    let half = |x: u32| -> String {
        (0u32..45)
            .zip(LINES.iter().cycle())
            .map(|(line, words)| {
                let cut = words
                    .char_indices()
                    .nth(44)
                    .map_or(words.len(), |(at, _)| at);
                text(x, 720 - 14 * line, 10, words[..cut].trim_end())
            })
            .collect()
    };
    half(60) + &half(320)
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

fn document(pages: impl IntoIterator<Item = String>) -> Vec<u8> {
    common::framed_pages_pdf(
        pages
            .into_iter()
            .map(|content| FramedPage {
                content,
                ..FramedPage::default()
            })
            .collect(),
    )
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
    let pages = document([prose_page(), two_column_page(), list_page()]);
    let events = harness.parse(&pages, asking()).await.expect("it parses");
    assert_eq!(
        common::table_pages(&events),
        Some(&[][..]),
        "an empty answer, so that no answer can mean nobody looked"
    );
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
