// SPDX-License-Identifier: Apache-2.0

//! Numbers in old-style digits and names in small capitals.
//!
//! An expert font holds such letters, and Adobe's list gives their names
//! characters of the private use area. The numbers of an annual report came
//! out as empty boxes, and its pages went to OCR as garbled.

mod common;

use lopdf::{Document, Object, Stream, dictionary};

/// How the expert font says what its codes are.
#[derive(Clone, Copy, Debug)]
enum Says {
    Names,
    ToUnicode,
}

/// A page of a report with `$`, the digits and the names of the company in an
/// expert font. What stands between `|` is set in it.
fn report(says: Says, lines: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let mut expert = dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "ABCDEF+AGaramondExp-Regular",
        "FirstChar" => 32,
        "LastChar" => 126,
        "Widths" => vec![Object::Integer(500); 95],
    };
    match says {
        Says::Names => {
            let digits = [
                "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
            ];
            let named = |name: String| Object::Name(name.into_bytes());
            let mut names: Vec<Object> = vec![36.into(), named("dollaroldstyle".into()), 48.into()];
            names.extend(digits.iter().map(|digit| named(format!("{digit}oldstyle"))));
            names.push(97.into());
            names.extend(('A'..='Z').map(|letter| named(format!("{letter}small"))));
            expert.set(
                "Encoding",
                dictionary! { "Type" => "Encoding", "Differences" => names },
            );
        }
        Says::ToUnicode => {
            let map = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                       1 begincodespacerange <00> <FF> endcodespacerange\n\
                       1 beginbfchar <24> <F724> endbfchar\n\
                       2 beginbfrange <30> <39> <F730> <61> <7A> <F761> endbfrange\n\
                       endcmap CMapName currentdict /CMap defineresource pop end end\n";
            let map = Stream::new(dictionary! {}, map.as_bytes().to_vec());
            expert.set("ToUnicode", doc.add_object(map));
        }
    }
    let expert = doc.add_object(expert);
    let plain = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    let mut content = String::from("BT 72 720 Td\n");
    for line in lines {
        for (at, text) in line.split('|').enumerate() {
            content += &format!("/F{} 12 Tf ({text}) Tj ", at % 2);
        }
        content += "0 -16 Td\n";
    }
    content += "ET";
    let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Resources" => dictionary! { "Font" => dictionary! { "F0" => plain, "F1" => expert } },
        "Contents" => content,
    });
    doc.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes)
        .expect("the document should serialize");
    bytes
}

#[tokio::test]
async fn numbers_in_old_style_digits_are_numbers() {
    let lines = [
        "In |2003| the company bought |38| centers for |$572| million,",
        "which is |$14| million more than it had set aside for them.",
        "The shares of M|iller| G|roup| closed at |$22| in December of |1993|.",
    ];
    for says in [Says::Names, Says::ToUnicode] {
        let harness = common::start().await;
        let events = harness.parse_ok(&report(says, &lines)).await;
        let page = common::pages(&events)[0];
        let text = page.markdown.replace("\\$", "$").replace('\n', " ");
        for line in lines {
            let line = line.replace('|', "");
            assert!(text.contains(&line), "{says:?}: {line:?} in {text:?}");
        }
        assert!(
            !page.needs_ocr && !page.encoding_issues,
            "{says:?}: {page:?}"
        );
    }
}
