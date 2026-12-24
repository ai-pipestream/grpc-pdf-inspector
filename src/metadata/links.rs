// SPDX-License-Identifier: Apache-2.0

//! The document's `/Link` annotations.

use super::{Reader, rect};
use crate::frame::PageFrame;
use crate::proto::v1 as pb;

impl Reader<'_> {
    /// Every `/Link` annotation in the document, with its target resolved and
    /// its rectangle where the page shows it. `pages` are the document's, in
    /// order.
    pub(super) fn links(
        &self,
        destinations: &[(String, u32)],
        pages: &[pb::PageGeometry],
    ) -> Vec<pb::LinkTarget> {
        let mut links = Vec::new();
        for ((page_no, page_id), geometry) in self.page_ids.iter().zip(pages) {
            let Some(annotations) = self
                .doc
                .get_dictionary(*page_id)
                .ok()
                .and_then(|page| page.get_deref(b"Annots", self.doc).ok())
                .and_then(|object| object.as_array().ok())
            else {
                continue;
            };
            // The file gives the rectangle in user space, where the page's
            // own boxes are.
            let frame = PageFrame::new(geometry, false);
            for annotation in annotations {
                let Some(annotation) = self
                    .doc
                    .dereference(annotation)
                    .ok()
                    .and_then(|(_, object)| object.as_dict().ok())
                else {
                    continue;
                };
                if annotation
                    .get(b"Subtype")
                    .ok()
                    .and_then(|s| s.as_name().ok())
                    != Some(b"Link")
                {
                    continue;
                }
                let (dest_page_no, dest_name, uri) = self.action_target(annotation, destinations);
                let drawn = annotation.get_deref(b"Rect", self.doc).ok().and_then(rect);
                links.push(pb::LinkTarget {
                    page_no: *page_no,
                    rect: drawn.map(|drawn| match &frame {
                        Some(frame) => frame.place_rect(&drawn),
                        None => drawn,
                    }),
                    uri,
                    dest_page_no,
                    dest_name,
                });
            }
        }
        links
    }
}
