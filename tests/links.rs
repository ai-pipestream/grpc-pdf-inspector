// SPDX-License-Identifier: Apache-2.0

//! The link layer: the annotations the file actually carries, rather than
//! URLs spotted in the visible text.
//!
//! A `/Link` annotation is a rectangle and a target. The words under that
//! rectangle are the anchor, and they are frequently not a URL — "click
//! here", a figure number, a person's name. Reading the annotation layer is
//! the only way to see those, and the only way to avoid inventing a link
//! for a bare URL that nobody linked.

mod common;

use grpc_pdf_inspector::proto::ai::pipestream::document::v1 as doc;
use grpc_pdf_inspector::proto::v1 as pb;
use lopdf::{Document, Object, dictionary};

const TARGET: &str = "https://example.invalid/target";

/// The base of any text item the fold makes.
fn base_of(item: &doc::BaseTextItem) -> &doc::TextItemBase {
    match item.item.as_ref().expect("a variant") {
        doc::base_text_item::Item::Text(text) => text.base.as_ref().expect("a base"),
        doc::base_text_item::Item::SectionHeader(header) => header.base.as_ref().expect("a base"),
        other => panic!("the fold makes paragraphs and section headers, got {other:?}"),
    }
}

#[tokio::test]
async fn a_link_annotation_reaches_the_wire_as_a_run_with_its_target() {
    let harness = common::start().await;
    let pdf = common::link_pdf("click here", TARGET);

    let events = harness
        .parse(
            &pdf,
            pb::PdfOptions {
                emit_spans: true,
                ..Default::default()
            },
        )
        .await
        .expect("the document should parse");

    let spans = common::spans(&events);
    let link = spans[0]
        .spans
        .iter()
        .find(|span| span.kind == pb::SpanKind::Link as i32)
        .expect("the annotation is one of the page's runs");
    assert_eq!(link.link_uri, TARGET);

    let rect = link.bbox.as_ref().expect("an annotation has a rectangle");
    assert!(rect.width > 0.0 && rect.height > 0.0, "{rect:?}");
}

#[tokio::test]
async fn the_anchored_text_carries_the_link_as_an_inline_span() {
    let harness = common::start().await;
    let pdf = common::link_pdf("click here", TARGET);

    let events = harness
        .parse(
            &pdf,
            pb::PdfOptions {
                emit_document: true,
                ..Default::default()
            },
        )
        .await
        .expect("the document should parse");

    let document = common::documents(&events)[0];
    let anchored = document
        .texts
        .iter()
        .map(base_of)
        .find(|base| !base.spans.is_empty())
        .expect("some item carries a link run");

    assert_eq!(anchored.spans.len(), 1, "one annotation, one run");
    let span = &anchored.spans[0];
    assert_eq!(span.hyperlink.as_deref(), Some(TARGET));

    let range = span.range.as_ref().expect("a run names its characters");
    let text: Vec<char> = anchored.text.chars().collect();
    let start = usize::try_from(range.start).expect("a non-negative start");
    let end = usize::try_from(range.end).expect("a non-negative end");
    assert!(end <= text.len(), "the range is inside the text: {range:?}");
    let linked: String = text[start..end].iter().collect();
    assert!(
        linked.contains("click here"),
        "the run covers the anchor text, not the whole page: {linked:?}"
    );
}

#[tokio::test]
async fn an_item_that_is_entirely_one_link_says_so_at_item_level_too() {
    let harness = common::start().await;
    let pdf = common::link_pdf("click here", TARGET);

    let events = harness
        .parse(
            &pdf,
            pb::PdfOptions {
                emit_document: true,
                ..Default::default()
            },
        )
        .await
        .expect("the document should parse");

    let document = common::documents(&events)[0];
    let anchored = document
        .texts
        .iter()
        .map(base_of)
        .find(|base| base.text.trim() == "click here")
        .expect("the anchor line is its own block");
    assert_eq!(
        anchored.hyperlink.as_deref(),
        Some(TARGET),
        "a block that is entirely a link is a link in the upstream dialect too"
    );
}

#[tokio::test]
async fn unlinked_prose_gets_no_link() {
    let harness = common::start().await;
    let pdf = common::link_pdf("click here", TARGET);

    let events = harness
        .parse(
            &pdf,
            pb::PdfOptions {
                emit_document: true,
                ..Default::default()
            },
        )
        .await
        .expect("the document should parse");

    let document = common::documents(&events)[0];
    for base in document.texts.iter().map(base_of) {
        if base.text.contains("click here") {
            continue;
        }
        assert!(
            base.spans.is_empty(),
            "prose outside the annotation is not linked: {:?}",
            base.text
        );
        assert!(base.hyperlink.is_none(), "{:?}", base.text);
    }
}

#[tokio::test]
async fn a_document_with_no_annotations_carries_no_link_runs() {
    let harness = common::start().await;
    let pdf = common::text_pdf(2, 20, "unlinked-marker");

    let events = harness
        .parse(
            &pdf,
            pb::PdfOptions {
                emit_document: true,
                emit_spans: true,
                ..Default::default()
            },
        )
        .await
        .expect("the document should parse");

    for page in common::spans(&events) {
        assert!(
            page.spans
                .iter()
                .all(|span| span.kind != pb::SpanKind::Link as i32),
            "no annotations, no link runs"
        );
    }
    let document = common::documents(&events)[0];
    for base in document.texts.iter().map(base_of) {
        assert!(base.spans.is_empty());
        assert!(base.hyperlink.is_none());
    }
}

/// A page that is shown otherwise than the file draws it, with words on it
/// and a rectangle around them.
struct Shown {
    page: common::FramedPage,
    words: &'static str,
    /// The rectangle's corners in the file.
    corners: [i64; 4],
    /// Left, bottom, width and height of what the page shows of it.
    shown: [f64; 4],
}

fn pages_shown_otherwise() -> Vec<Shown> {
    let page = |content: &str| common::FramedPage {
        content: content.to_owned(),
        ..common::FramedPage::default()
    };
    vec![
        // The visible page begins 36 points into the sheet.
        Shown {
            page: common::FramedPage {
                crop_box: Some([36, 20, 432, 396]),
                ..page("BT /F1 12 Tf 1 0 0 1 100 300 Tm (cropped sheet) Tj ET")
            },
            words: "cropped sheet",
            corners: [98, 296, 190, 314],
            shown: [62.0, 276.0, 92.0, 18.0],
        },
        // Turned a quarter clockwise, 792 points wide and 612 high.
        Shown {
            page: common::FramedPage {
                rotate: Some(90.into()),
                ..page("BT /F1 1 Tf 0 11 -11 0 60 54 Tm (The analytical engine) Tj ET")
            },
            words: "The analytical engine",
            corners: [47, 50, 63, 170],
            shown: [50.0, 549.0, 120.0, 16.0],
        },
        // Upside down.
        Shown {
            page: common::FramedPage {
                rotate: Some(180.into()),
                ..page("BT /F1 12 Tf 1 0 0 1 100 700 Tm (upside down) Tj ET")
            },
            words: "upside down",
            corners: [98, 696, 190, 714],
            shown: [422.0, 78.0, 92.0, 18.0],
        },
        // Turned a quarter anticlockwise.
        Shown {
            page: common::FramedPage {
                rotate: Some(270.into()),
                ..page("BT /F1 1 Tf 0 -11 11 0 500 762 Tm (reading down the sheet) Tj ET")
            },
            words: "reading down the sheet",
            corners: [498, 630, 513, 766],
            shown: [26.0, 498.0, 136.0, 15.0],
        },
        // Over the edge of an upright page, its corners the other way around.
        Shown {
            page: page("BT /F1 12 Tf 1 0 0 1 500 500 Tm (near the edge) Tj ET"),
            words: "near the edge",
            corners: [700, 514, 498, 496],
            shown: [498.0, 496.0, 114.0, 18.0],
        },
    ]
}

/// The document of `page` with a link on it, to `uri` or, without one, to the
/// page itself. `rect` makes the object that says where the link is.
fn linked_page(
    page: &common::FramedPage,
    uri: Option<&str>,
    rect: impl FnOnce(&mut Document) -> Object,
) -> Vec<u8> {
    let mut pdf =
        Document::load_mem(&common::framed_pdf_with(page.clone())).expect("reload the page");
    let page_id = pdf.page_iter().next().expect("one page");
    let rect = rect(&mut pdf);
    let mut link = dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => rect };
    match uri {
        Some(uri) => link.set(
            "A",
            dictionary! { "S" => "URI", "URI" => Object::string_literal(uri) },
        ),
        None => link.set("Dest", vec![Object::Reference(page_id), "Fit".into()]),
    }
    let link_id = pdf.add_object(link);
    pdf.get_dictionary_mut(page_id)
        .expect("the page")
        .set("Annots", vec![Object::Reference(link_id)]);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).expect("serialize the page");
    bytes
}

fn corners(of: [i64; 4]) -> Object {
    Object::Array(of.map(Object::Integer).to_vec())
}

/// Where the document's metadata says its one link is, as left, bottom,
/// width and height.
async fn listed_rect(pdf: &[u8]) -> [f64; 4] {
    let options = pb::PdfOptions {
        mode: pb::ProcessMode::DetectOnly.into(),
        emit_metadata: true,
        ..Default::default()
    };
    let harness = common::start().await;
    let events = harness.parse(pdf, options).await.expect("it should parse");
    let links = &common::metadata(&events).links;
    assert_eq!(links.len(), 1, "{links:?}");
    let rect = links[0].rect.as_ref().expect("a link has a rectangle");
    [rect.x, rect.y, rect.width, rect.height]
}

fn assert_near(rect: [f64; 4], shown: [f64; 4], words: &str) {
    let near = rect
        .iter()
        .zip(shown)
        .all(|(side, other)| (side - other).abs() < 0.01);
    assert!(near, "{words}: {rect:?}, and the page shows {shown:?}");
}

#[tokio::test]
async fn a_link_is_measured_on_the_page_as_it_is_shown() {
    for case in pages_shown_otherwise() {
        for uri in [Some(TARGET), None] {
            let pdf = linked_page(&case.page, uri, |_| corners(case.corners));
            assert_near(listed_rect(&pdf).await, case.shown, case.words);
        }
    }
}

#[tokio::test]
async fn a_link_to_a_page_is_on_its_words_however_the_page_is_shown() {
    for case in pages_shown_otherwise() {
        let pdf = linked_page(&case.page, None, |_| corners(case.corners));
        let options = pb::PdfOptions {
            emit_document: true,
            ..Default::default()
        };
        let harness = common::start().await;
        let events = harness.parse(&pdf, options).await.expect("it should parse");
        let document = common::documents(&events)[0];
        let base = document.texts.iter().map(base_of).next().expect("a text");
        assert_eq!(base.text, case.words);
        let targets: Vec<Option<&str>> = base
            .spans
            .iter()
            .map(|span| span.target.as_ref().map(|target| target.r#ref.as_str()))
            .collect();
        assert_eq!(targets, [Some("#/pages/1")], "{}", case.words);
    }
}

#[tokio::test]
async fn a_rectangle_that_is_an_object_of_its_own_is_read() {
    let case = &pages_shown_otherwise()[0];
    let pdf = linked_page(&case.page, Some(TARGET), |pdf| {
        Object::Reference(pdf.add_object(corners(case.corners)))
    });
    assert_near(listed_rect(&pdf).await, case.shown, case.words);
}
