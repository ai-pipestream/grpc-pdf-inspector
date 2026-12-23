//! The page tree, walked without believing what it says about its size.
//!
//! lopdf's page iterator reports the `/Count` of every `/Pages` node still
//! ahead of it as its size hint, and [`Document::get_pages`] collects that
//! iterator through a `Vec` that reserves the hinted length before it has
//! seen a second page. A node claiming 2^40 descendants therefore asks the
//! allocator for terabytes, which aborts the process, and a node claiming
//! 2^60 overflows the capacity arithmetic, which panics. Neither number is
//! read for any other purpose, so the walk here inserts pages one at a time
//! and costs what the tree actually holds.
//!
//! What a page inherits is found by going up from it. lopdf does that with a
//! function that calls itself for every node above the page, and a tree can
//! be as deep as the file has nodes: some ten thousand of them run a thread
//! with two megabytes of stack out of it, which ends the process. The way up
//! is a loop here.

use std::collections::{BTreeMap, HashSet};

use lopdf::{Dictionary, Document, Error, Object, ObjectId, Result};

/// Every page of `doc`, numbered from 1 in page-tree order.
///
/// The bounded counterpart of [`Document::get_pages`]: the same pages in
/// the same order, found by the same iterator, without the up-front
/// reservation its size hint invites.
pub fn pages(doc: &Document) -> BTreeMap<u32, ObjectId> {
    let mut pages = BTreeMap::new();
    for (index, page_id) in doc.page_iter().enumerate() {
        pages.insert(index as u32 + 1, page_id);
    }
    pages
}

/// The resources written into the page, and the ids of those it and the
/// nodes above it refer to, the nearest first.
///
/// The counterpart of [`Document::get_page_resources`], with the same
/// answer for every tree that one can climb.
pub fn page_resources(
    doc: &Document,
    page_id: ObjectId,
) -> Result<(Option<&Dictionary>, Vec<ObjectId>)> {
    let mut resource_ids = Vec::new();
    let Ok(page) = doc.get_dictionary(page_id) else {
        return Ok((None, resource_ids));
    };
    let mut seen = HashSet::new();
    let mut node = page;
    loop {
        if let Ok(id) = node.get(b"Resources").and_then(Object::as_reference) {
            resource_ids.push(id);
        }
        let Ok(parent_id) = node.get(b"Parent").and_then(Object::as_reference) else {
            break;
        };
        if !seen.insert(parent_id) {
            return Err(Error::ReferenceCycle(parent_id));
        }
        node = doc.get_dictionary(parent_id)?;
    }
    let resource_dict = page.get(b"Resources").and_then(Object::as_dict).ok();
    Ok((resource_dict, resource_ids))
}

/// The fonts of the page's resources by name, the nearest of each name.
///
/// The counterpart of [`Document::get_page_fonts`] on [`page_resources`].
pub fn page_fonts(doc: &Document, page_id: ObjectId) -> Result<BTreeMap<Vec<u8>, &Dictionary>> {
    let (resource_dict, resource_ids) = page_resources(doc, page_id)?;
    let referred = resource_ids
        .into_iter()
        .filter_map(|id| doc.get_dictionary(id).ok());
    let mut fonts = BTreeMap::new();
    for resources in resource_dict.into_iter().chain(referred) {
        let named = match resources.get(b"Font") {
            Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
            Ok(Object::Dictionary(dict)) => Some(dict),
            _ => None,
        };
        for (name, value) in named.into_iter().flatten() {
            let font = match value {
                Object::Reference(id) => doc.get_dictionary(*id).ok(),
                Object::Dictionary(dict) => Some(dict),
                _ => None,
            };
            if let Some(font) = font {
                fonts.entry(name.clone()).or_insert(font);
            }
        }
    }
    Ok(fonts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    /// One page, beside an empty `/Pages` node whose `/Count` is `count`.
    fn with_count_lie(count: i64) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        let liar_id = doc.add_object(dictionary! {
            "Type" => "Pages",
            "Parent" => pages_id,
            "Kids" => Vec::<Object>::new(),
            "Count" => count,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id), Object::Reference(liar_id)],
                "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    #[test]
    fn a_count_the_tree_does_not_hold_costs_nothing() {
        for count in [1i64 << 40, 1i64 << 60, i64::MAX] {
            let doc = with_count_lie(count);
            let pages = pages(&doc);
            assert_eq!(pages.len(), 1, "count {count}");
            assert_eq!(pages.keys().copied().collect::<Vec<_>>(), [1]);
        }
    }

    #[test]
    fn pages_are_numbered_from_one_in_tree_order() {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let kids: Vec<Object> = (0..3)
            .map(|_| {
                Object::Reference(doc.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                }))
            })
            .collect();
        let expected: Vec<ObjectId> = kids.iter().map(|kid| kid.as_reference().unwrap()).collect();
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 3 }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);

        let pages = pages(&doc);
        assert_eq!(pages.keys().copied().collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(pages.values().copied().collect::<Vec<_>>(), expected);
    }

    /// Every node of a made-up tree has a parent that need not lead anywhere
    /// but up, and resources of every kind a file can write.
    #[test]
    fn a_page_inherits_what_lopdf_says_it_does() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |limit: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_003) as u32 % limit
        };
        let (mut climbed, mut cycles, mut inherited) = (0, 0, 0);
        for _ in 0..3_000 {
            let mut doc = Document::with_version("1.5");
            // Objects 1 to 4 are fonts, 5 to 8 resources, 9 to 20 nodes.
            for id in 1..=4 {
                let font = dictionary! { "Type" => "Font", "Name" => i64::from(id) };
                doc.objects.insert((id, 0), font.into());
            }
            let fonts = |below: &mut dyn FnMut(u32) -> u32| {
                let mut named = Dictionary::new();
                for name in ["F1", "F2", "F3"] {
                    match below(4) {
                        0 => named.set(name, dictionary! { "Name" => "written here" }),
                        1 => named.set(name, i64::from(below(9))),
                        // The last one is not in the file.
                        2 => named.set(name, Object::Reference((1 + below(5), 0))),
                        _ => {}
                    }
                }
                named
            };
            for id in 5..=8 {
                let resources = match below(5) {
                    0 => Object::Null,
                    1 => Object::Dictionary(dictionary! { "Font" => (1 + below(4), 0) }),
                    _ => Object::Dictionary(dictionary! { "Font" => fonts(&mut below) }),
                };
                doc.objects.insert((id, 0), resources);
            }
            for id in 9..=20 {
                let mut node = Dictionary::new();
                match below(4) {
                    0 => node.set("Resources", dictionary! { "Font" => fonts(&mut below) }),
                    1 | 2 => node.set("Resources", Object::Reference((5 + below(5), 0))),
                    _ => {}
                }
                match below(12) {
                    0 => {}
                    1 => node.set("Parent", Object::Reference((9 + below(13), 0))),
                    _ => node.set("Parent", Object::Reference((id + 1 + below(2), 0))),
                }
                doc.objects.insert((id, 0), node.into());
            }
            for id in (9..=22).map(|id| (id, 0)) {
                let found = page_resources(&doc, id);
                let expected = doc.get_page_resources(id);
                assert_eq!(
                    format!("{found:?}"),
                    format!("{expected:?}"),
                    "{id:?} {doc:?}"
                );
                assert_eq!(
                    format!("{:?}", page_fonts(&doc, id)),
                    format!("{:?}", doc.get_page_fonts(id)),
                    "{id:?} {doc:?}"
                );
                climbed += usize::from(found.is_ok());
                cycles += usize::from(matches!(found, Err(Error::ReferenceCycle(_))));
                inherited += usize::from(found.is_ok_and(|(_, ids)| ids.len() > 1));
            }
        }
        assert!(
            climbed > 3_000 && cycles > 3_000 && inherited > 3_000,
            "{climbed} climbed, {cycles} cycles, {inherited} with several resources"
        );
    }

    #[test]
    fn a_page_under_a_line_of_nodes_needs_no_deeper_stack() {
        let mut doc = Document::with_version("1.5");
        let font = doc.add_object(dictionary! { "Type" => "Font" });
        let resources = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font },
        });
        let mut node = doc.add_object(dictionary! { "Resources" => resources });
        for _ in 0..50_000 {
            node = doc.add_object(dictionary! { "Parent" => node });
        }
        let climb = move || {
            assert_eq!(page_resources(&doc, node).unwrap().1, [resources]);
            page_fonts(&doc, node).unwrap().len()
        };
        let thread = std::thread::Builder::new().stack_size(128 * 1024);
        assert_eq!(thread.spawn(climb).unwrap().join().unwrap(), 1);
    }
}
