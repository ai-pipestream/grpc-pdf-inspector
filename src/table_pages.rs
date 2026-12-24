// SPDX-License-Identifier: Apache-2.0

//! Which pages of a document may hold a table.
//!
//! Text stands in rows and columns on many pages without a table: running
//! prose beside the boxes of its headings, a list with its markers, two
//! columns of references. The detectors find a table there, and prose cut
//! into cells reads worse than a table left as prose. On 4,999 pages of
//! DocLayNet, nine in ten of the tables found where [`table_evidence`] sees
//! none were none. So data is looked for only on a page that looks like it
//! holds a table, or that was too crowded to tell.

use std::collections::BTreeMap;

use pdf_inspector::{PdfLine, PdfRect, TextItem};

use crate::frame::PageFrame;
use crate::table_evidence::{Page, TooCrowded, holds_table};

/// The pages of a document, each judged once and not before anyone asks.
pub struct TablePages<'a> {
    frames: &'a BTreeMap<u32, PageFrame>,
    rects: &'a BTreeMap<u32, Vec<PdfRect>>,
    lines: &'a BTreeMap<u32, Vec<PdfLine>>,
    judged: BTreeMap<u32, Result<bool, TooCrowded>>,
}

impl<'a> TablePages<'a> {
    /// Nothing is judged yet. The rectangles and the lines are each page's
    /// own.
    #[must_use]
    pub fn new(
        frames: &'a BTreeMap<u32, PageFrame>,
        rects: &'a BTreeMap<u32, Vec<PdfRect>>,
        lines: &'a BTreeMap<u32, Vec<PdfLine>>,
    ) -> Self {
        Self {
            frames,
            rects,
            lines,
            judged: BTreeMap::new(),
        }
    }

    /// Whether the page looks like it holds a table. `items` are its runs.
    ///
    /// # Errors
    ///
    /// When there is too much on the page to tell.
    pub fn judge(&mut self, page_no: u32, items: &[TextItem]) -> Result<bool, TooCrowded> {
        *self.judged.entry(page_no).or_insert_with(|| {
            let (width, height) = self
                .frames
                .get(&page_no)
                .map_or((612.0, 792.0), PageFrame::layout_size);
            holds_table(&Page {
                page_no,
                items,
                rects: self.rects.get(&page_no).map_or(&[], Vec::as_slice),
                lines: self.lines.get(&page_no).map_or(&[], Vec::as_slice),
                width,
                height,
            })
        })
    }

    /// Whether data is to be looked for on the page: nobody can say that it
    /// holds no table.
    pub fn may_hold_data(&mut self, page_no: u32, items: &[TextItem]) -> bool {
        self.judge(page_no, items) != Ok(false)
    }
}
