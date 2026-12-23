// SPDX-License-Identifier: Apache-2.0

//! Documents that are deep, or have a block that is long, all the way.
//!
//! What a file nests, or shows piece by piece, can go on for as long as the
//! file does. Followed by a function that calls itself it needs a stack as
//! deep, a parse runs on a thread with two megabytes of it, and one that
//! runs out takes the process and every other parse in it along.

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use grpc_pdf_inspector::proto::ai::pipestream::document::v1 as doc;
use grpc_pdf_inspector::proto::v1 as pb;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

/// Longer than any of these documents takes to read, and shorter than what
/// going through a block again for each of its runs costs.
const BUDGET: Duration = Duration::from_secs(20);

/// The text page every deep document is built around.
const MARKER: &str = "deep down";

/// `text_pdf`'s page with what `change` makes of the document around it,
/// given the id of the page.
fn around_a_page(change: impl FnOnce(&mut Document, ObjectId)) -> Vec<u8> {
    let mut document = Document::load_mem(&common::text_pdf(1, 40, MARKER)).expect("reload");
    let page = document.page_iter().next().expect("the page");
    change(&mut document, page);
    let mut bytes = Vec::new();
    document.save_to(&mut bytes).expect("serialize fixture");
    bytes
}

/// Parse `pdf`, find the page's text in it, and find the server still there
/// for the next caller.
async fn is_read(pdf: &[u8]) {
    let harness = common::start().await;
    let started = Instant::now();
    let events = harness.parse_ok(pdf).await;
    let took = started.elapsed();
    assert!(took < BUDGET, "{took:?}");
    let pages = common::pages(&events);
    assert_eq!(pages.len(), 1);
    assert!(pages[0].markdown.contains(MARKER), "{events:?}");
    let next = harness
        .parse_ok(&common::text_pdf(2, 20, "aftermath"))
        .await;
    assert_eq!(common::pages(&next).len(), 2);
}

#[tokio::test]
async fn forms_that_draw_forms_are_read_however_many_there_are() {
    is_read(&around_a_page(|document, page| {
        let mut resources = Dictionary::new();
        for _ in 0..8_000 {
            let form = dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Resources" => resources,
            };
            let form = document.add_object(Stream::new(form, b"/Fx Do".to_vec()));
            resources = dictionary! { "XObject" => dictionary! { "Fx" => form } };
        }
        let page = document.get_dictionary_mut(page).expect("the page");
        let drawn = page.get_mut(b"Resources").and_then(Object::as_dict_mut);
        drawn.expect("its resources").extend(&resources);
    }))
    .await;
}

#[tokio::test]
async fn a_page_under_as_many_nodes_as_the_file_holds_is_read() {
    is_read(&around_a_page(|document, page| {
        let top = document.catalog().and_then(|catalog| catalog.get(b"Pages"));
        let top = top.and_then(Object::as_reference).expect("the page tree");
        let mut above = top;
        for _ in 0..16_000 {
            let node = document.add_object(dictionary! {
                "Type" => "Pages",
                "Parent" => above,
                "Count" => 1,
            });
            let parent = document.get_dictionary_mut(above).expect("the node above");
            parent.set("Kids", vec![Object::Reference(node)]);
            above = node;
        }
        let last = document.get_dictionary_mut(above).expect("the last node");
        last.set("Kids", vec![Object::Reference(page)]);
        let page = document.get_dictionary_mut(page).expect("the page");
        page.set("Parent", above);
    }))
    .await;
}

#[tokio::test]
async fn a_block_of_nine_thousand_runs_is_found() {
    // Every line begins a little further in than the one above, so no
    // column forms, and the words are too far apart to be one run.
    let mut content = String::from("BT /F1 10 Tf\n");
    for line in 0..90 {
        for word in 0..100 {
            let (x, y) = (72 + 40 * word + 7 * (line % 5), 1140 - 12 * line);
            writeln!(content, "1 0 0 1 {x} {y} Tm (ab) Tj").expect("a string takes any text");
        }
    }
    content.push_str("ET\n");
    let pdf = common::framed_pdf_with(common::FramedPage {
        content,
        media_box: [0, 0, 4200, 1240],
        ..common::FramedPage::default()
    });

    let harness = common::start().await;
    let started = Instant::now();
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
        .expect("the document parses");
    let took = started.elapsed();
    assert!(took < BUDGET, "{took:?}");
    assert_eq!(common::spans(&events)[0].spans.len(), 9_000);

    let [item] = &common::documents(&events)[0].texts[..] else {
        panic!("the words are one block");
    };
    let Some(doc::base_text_item::Item::Text(text)) = &item.item else {
        panic!("the block is text: {item:?}");
    };
    let base = text.base.as_ref().expect("an item has a base");
    assert_eq!(base.text, vec!["ab"; 9_000].join(" "));
    let bbox = base.prov[0].bbox.as_ref().expect("its runs were found");
    assert!((bbox.l - 72.0).abs() < 1.0, "{bbox:?}");
    assert!((bbox.r - 4071.0).abs() < 1.0, "{bbox:?}");
    assert!(bbox.b <= 72.0 && bbox.t >= 1140.0, "{bbox:?}");
}
