// SPDX-License-Identifier: Apache-2.0

//! Pages drawn from content streams a test writes itself, under the boxes
//! and the rotation it says.

use lopdf::{Document, Object, Stream, dictionary};

/// A one-page document drawing `content` on a letter sheet, with the font
/// `F1` (Helvetica) available, an optional crop box and an optional
/// `/Rotate`: the fixture for everything about where a box lands on the
/// page a reader sees.
#[must_use]
pub fn framed_pdf(content: &str, crop_box: Option<[i64; 4]>, rotate: Option<i64>) -> Vec<u8> {
    framed_pdf_with(FramedPage {
        content: content.to_owned(),
        crop_box,
        rotate: rotate.map(Object::Integer),
        ..FramedPage::default()
    })
}

/// What [`framed_pdf_with`] builds.
#[derive(Debug, Clone)]
pub struct FramedPage {
    /// The page's content stream.
    pub content: String,
    /// The media box, letter when not said.
    pub media_box: [i64; 4],
    /// The crop box, when the page declares one.
    pub crop_box: Option<[i64; 4]>,
    /// `/Rotate`, as whatever object the fixture wants to write.
    pub rotate: Option<Object>,
}

impl Default for FramedPage {
    fn default() -> Self {
        Self {
            content: String::new(),
            media_box: [0, 0, 612, 792],
            crop_box: None,
            rotate: None,
        }
    }
}

/// A one-page document drawing `page.content` with the font `F1`
/// (Helvetica) available, under the boxes and rotation the page says.
#[must_use]
pub fn framed_pdf_with(page: FramedPage) -> Vec<u8> {
    framed_pages_pdf(vec![page])
}

/// A document of `pages`, each as [`framed_pdf_with`] draws it.
#[must_use]
pub fn framed_pages_pdf(pages: Vec<FramedPage>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let numbers = |corners: [i64; 4]| corners.map(Object::Integer).to_vec();
    let mut kids = Vec::new();
    for page in pages {
        let content = Stream::new(dictionary! {}, page.content.into_bytes());
        let content_id = doc.add_object(content);
        let mut drawn = dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => numbers(page.media_box),
            "Resources" => dictionary! {
                "Font" => dictionary! { "F1" => font_id },
            },
            "Contents" => content_id,
        };
        if let Some(crop) = page.crop_box {
            drawn.set("CropBox", numbers(crop));
        }
        if let Some(rotate) = page.rotate {
            drawn.set("Rotate", rotate);
        }
        kids.push(Object::Reference(doc.add_object(drawn)));
    }
    let count = i64::try_from(kids.len()).expect("a page count");
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("serialize fixture");
    bytes
}
