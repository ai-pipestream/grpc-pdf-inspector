// SPDX-License-Identifier: Apache-2.0

//! Positioned text runs, from the library's items onto the wire.
//!
//! The extractor hands back one flat `Vec<TextItem>` for the whole
//! document, in page order, and each item knows its 1-indexed page. The
//! stream is per page, so the items are grouped here and nowhere else, and
//! the grouping is the only place that decides what "in order" means: the
//! extractor's own order, which is content-stream order plus the page's
//! link annotations and the document's form fields appended after them.
//!
//! Nothing in this module interprets a run. It converts, it groups, and it
//! leaves every judgement about what a run *means* to the markdown
//! renderer and the Document fold.

use std::collections::{BTreeMap, HashMap};

use pdf_inspector::types::ItemType;
use pdf_inspector::{PdfForm, TextItem};

use crate::frame::{PageFrame, raw_rect};
use crate::proto::v1 as pb;

/// Group what a walk of the whole document returned by the 1-indexed page
/// each piece says it is on, in the order the walk met them.
///
/// A `BTreeMap` rather than a `HashMap`: pages are emitted in ascending
/// order for the whole-document case, and a map that already knows its own
/// order is one less thing to sort.
#[must_use]
pub fn grouped<T>(pieces: Vec<T>, page: impl Fn(&T) -> u32) -> BTreeMap<u32, Vec<T>> {
    let mut pages: BTreeMap<u32, Vec<T>> = BTreeMap::new();
    for piece in pieces {
        pages.entry(page(&piece)).or_default().push(piece);
    }
    pages
}

/// Group the document's items by their 1-indexed page.
#[must_use]
pub fn by_page(items: Vec<TextItem>) -> BTreeMap<u32, Vec<TextItem>> {
    grouped(items, |item| item.page)
}

/// Group the document's Form XObject placements by their 1-indexed page.
#[must_use]
pub fn forms_by_page(forms: Vec<PdfForm>) -> BTreeMap<u32, Vec<PdfForm>> {
    grouped(forms, |form| form.page)
}

/// A Form XObject placement as the wire message, placed on the displayed
/// page when its page has a frame.
///
/// The text is a placeholder naming the resource, as an image run's is;
/// the box is the form's own bounding box under the transformation the
/// page invoked it with. A form has no face and no glyphs of its own, so
/// nothing else is said about it: its text, when it has any, arrives as
/// runs in its own right.
#[must_use]
pub fn form_span(form: &PdfForm, frame: Option<&PageFrame>) -> pb::TextSpan {
    pb::TextSpan {
        text: format!("[Form: {}]", form.name),
        bbox: Some(frame.map_or_else(
            || raw_rect(form.x, form.y, form.width, form.height),
            |frame| frame.place_form(form),
        )),
        kind: pb::SpanKind::Form.into(),
        ..pb::TextSpan::default()
    }
}

/// The runs an invisible-inclusive extraction produced that the visible one
/// did not.
///
/// The parser has one switch for the invisible layer and it governs the
/// whole walk, so the only way to separate hidden runs from visible ones is
/// to hold both walks side by side and take the difference. It is a
/// multiset difference, keyed on the page, the text and the box rounded to
/// a hundredth of a point: a page that draws the same word twice keeps both
/// copies on the visible side and neither is reported.
///
/// Both walks read the same operators in the same order and the skip branch
/// advances the text matrix exactly as the keep branch does, so a visible
/// run has the same text at the same coordinates in both. The exception is
/// a hidden run close enough to a visible one for the extractor to join
/// them into a single item: the joined item is not in the visible walk, so
/// it reads as invisible. Its box and its text are still exactly what the
/// page drew, and reporting it is the conservative direction.
///
/// Image placeholders, link rectangles and form values are dropped: they
/// are not text the page drew, so "invisible" says nothing about them.
#[must_use]
pub fn only_invisible(visible: &[TextItem], with_invisible: Vec<TextItem>) -> Vec<TextItem> {
    let mut seen: HashMap<Key, usize> = HashMap::new();
    for item in visible {
        *seen.entry(key(item)).or_default() += 1;
    }
    with_invisible
        .into_iter()
        .filter(|item| matches!(item.item_type, ItemType::Text) && !item.text.trim().is_empty())
        .filter(|item| match seen.get_mut(&key(item)) {
            Some(remaining) if *remaining > 0 => {
                *remaining -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

/// What makes two runs of two walks the same run.
type Key = (u32, String, i64, i64);

/// A run's identity for [`only_invisible`].
fn key(item: &TextItem) -> Key {
    let hundredths = |value: f32| (f64::from(value) * 100.0).round() as i64;
    (
        item.page,
        item.text.clone(),
        hundredths(item.x),
        hundredths(item.y),
    )
}

/// One page's runs as the wire message.
#[must_use]
pub fn page_spans(page_no: u32, items: &[TextItem], frame: Option<&PageFrame>) -> pb::PageSpans {
    page_spans_marking(page_no, items, frame, |_| false)
}

/// One page's runs as the wire message, the ones `is_chrome` names flagged
/// as page chrome. Every run goes out, chrome included: the event is the
/// page as drawn, and the flag is what says which runs the rendering was
/// not given.
pub fn page_spans_marking(
    page_no: u32,
    items: &[TextItem],
    frame: Option<&PageFrame>,
    is_chrome: impl Fn(&TextItem) -> bool,
) -> pb::PageSpans {
    pb::PageSpans {
        page_no,
        spans: items
            .iter()
            .map(|item| pb::TextSpan {
                chrome: is_chrome(item),
                ..span(item, frame)
            })
            .collect(),
    }
}

/// One run as the wire message, placed on the displayed page when its
/// page has a frame (`crate::frame`), else boxed as the library measured
/// it: a right-to-left or upward run can hand back a negative extent, and
/// the box is normalized so a consumer never has to wonder which corner
/// `x`/`y` names.
#[must_use]
pub fn span(item: &TextItem, frame: Option<&PageFrame>) -> pb::TextSpan {
    pb::TextSpan {
        text: item.text.clone(),
        bbox: Some(frame.map_or_else(
            || raw_rect(item.x, item.y, item.width, item.height),
            |frame| frame.place_item(item),
        )),
        font_family: item.font.clone(),
        font_tag: item.font_tag.clone(),
        font_size: item.font_size,
        bold: item.is_bold,
        italic: item.is_italic,
        underline: item.is_underline,
        strikeout: item.is_strikeout,
        mcid: item.mcid,
        kind: kind(&item.item_type).into(),
        link_uri: match &item.item_type {
            ItemType::Link(uri) => uri.clone(),
            _ => String::new(),
        },
        // Chrome is a verdict over the whole document, taken by the caller
        // that has it; one run on its own is never chrome.
        chrome: false,
    }
}

/// Map the library's item type onto the wire enum.
fn kind(item_type: &ItemType) -> pb::SpanKind {
    match item_type {
        ItemType::Text => pb::SpanKind::Text,
        ItemType::Image => pb::SpanKind::Image,
        ItemType::Link(_) => pb::SpanKind::Link,
        ItemType::FormField => pb::SpanKind::FormField,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(page: u32, text: &str) -> TextItem {
        TextItem {
            hull: None,
            text: text.to_owned(),
            x: 10.0,
            y: 700.0,
            width: 40.0,
            height: 12.0,
            font: "ABCDEF+Helvetica".to_owned(),
            font_tag: "F1".to_owned(),
            font_size: 12.0,
            page,
            is_bold: false,
            is_italic: false,
            is_underline: false,
            is_strikeout: false,
            item_type: ItemType::Text,
            mcid: Some(3),
        }
    }

    #[test]
    fn items_group_by_page_in_ascending_page_order() {
        let pages = by_page(vec![item(2, "b"), item(1, "a"), item(2, "c")]);
        let order: Vec<u32> = pages.keys().copied().collect();
        assert_eq!(order, [1, 2]);
        assert_eq!(pages[&2].len(), 2, "a page keeps every one of its runs");
        assert_eq!(pages[&2][0].text, "b", "extraction order is preserved");
    }

    #[test]
    fn a_run_carries_its_box_font_and_join_key() {
        let spans = page_spans(1, &[item(1, "hello")], None);
        assert_eq!(spans.page_no, 1);
        let span = &spans.spans[0];
        assert_eq!(span.text, "hello");
        let bbox = span.bbox.as_ref().expect("a box");
        assert!((bbox.x - 10.0).abs() < f64::EPSILON);
        assert!((bbox.y - 700.0).abs() < f64::EPSILON);
        assert!((bbox.width - 40.0).abs() < f64::EPSILON);
        assert_eq!(span.font_family, "ABCDEF+Helvetica");
        assert_eq!(span.font_tag, "F1");
        assert_eq!(span.mcid, Some(3));
        assert_eq!(span.kind, pb::SpanKind::Text as i32);
    }

    #[test]
    fn a_link_run_carries_its_target_and_kind() {
        let mut link = item(1, "https://example.invalid/x");
        link.item_type = ItemType::Link("https://example.invalid/x".to_owned());
        let span = span(&link, None);
        assert_eq!(span.kind, pb::SpanKind::Link as i32);
        assert_eq!(span.link_uri, "https://example.invalid/x");
    }

    #[test]
    fn a_form_placement_is_a_placed_run_with_no_face() {
        let span = form_span(
            &PdfForm {
                name: "Im3".to_owned(),
                x: 345.6,
                y: 447.9,
                width: 158.4,
                height: 116.1,
                page: 4,
            },
            None,
        );
        assert_eq!(span.kind, pb::SpanKind::Form as i32);
        assert_eq!(span.text, "[Form: Im3]");
        let bbox = span.bbox.as_ref().expect("a box");
        assert!((bbox.x - 345.6).abs() < 1e-3);
        assert!((bbox.height - 116.1).abs() < 1e-3);
        assert!(span.font_family.is_empty());
        assert_eq!(span.font_size, 0.0);
        let pages = forms_by_page(vec![
            PdfForm {
                name: "A".to_owned(),
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
                page: 2,
            },
            PdfForm {
                name: "B".to_owned(),
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
                page: 1,
            },
        ]);
        assert_eq!(pages.keys().copied().collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn a_negative_extent_becomes_an_origin_and_a_positive_extent() {
        let mut backwards = item(1, "x");
        backwards.width = -20.0;
        let span = span(&backwards, None);
        let bbox = span.bbox.as_ref().expect("a box");
        assert!((bbox.x - -10.0).abs() < f64::EPSILON);
        assert!((bbox.width - 20.0).abs() < f64::EPSILON);
    }
}
