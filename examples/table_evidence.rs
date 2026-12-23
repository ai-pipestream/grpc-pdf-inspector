// SPDX-License-Identifier: Apache-2.0

//! Every candidate's measures, as tab-separated lines, for fitting the
//! weights in `src/table_evidence/model.rs` (see `tools/table_pages`).
//!
//! ```text
//! ls pages/*.pdf | cargo run --release --example table_evidence > measures.tsv
//! ```
//!
//! Each page has one line with `page` in the `what` column and no measures,
//! so a page without a candidate is still counted, and one `candidate` line
//! for each candidate. Boxes are shares of the page as its text reads.

use std::collections::BTreeMap;
use std::error::Error;
use std::io::{BufRead, Write};

use grpc_pdf_inspector::frame::PageFrame;
use grpc_pdf_inspector::table_evidence::{Measure, Page, candidates};
use pdf_inspector::{PdfLine, PdfRect, TextItem};

/// What the walk read of one page.
#[derive(Default)]
struct Read {
    items: Vec<TextItem>,
    rects: Vec<PdfRect>,
    lines: Vec<PdfLine>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    write!(out, "file\tpage\tmicros\twhat\tleft\tbottom\tright\ttop")?;
    for measure in Measure::ALL {
        write!(out, "\t{measure:?}")?;
    }
    writeln!(out)?;
    for path in std::io::stdin().lock().lines() {
        let path = path?;
        if let Err(error) = page_lines(&path, &mut out) {
            eprintln!("{path}: {error}");
        }
    }
    Ok(())
}

/// Write one file's lines.
fn page_lines(path: &str, out: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let bytes = std::fs::read(path)?;
    let walk = pdf_inspector::extract_text_with_positions_rects_and_forms_mem_with_ocr_layer(
        &bytes, None,
    )?;
    let frames = PageFrame::of_pages(&walk.page_boxes, &walk.rotated_pages, &walk.downward_pages);
    let mut pages: BTreeMap<u32, Read> = BTreeMap::new();
    let (items, rects, lines) = walk.extraction;
    for item in items {
        pages.entry(item.page).or_default().items.push(item);
    }
    for rect in rects {
        pages.entry(rect.page).or_default().rects.push(rect);
    }
    for line in lines {
        pages.entry(line.page).or_default().lines.push(line);
    }
    let name = std::path::Path::new(path)
        .file_name()
        .map_or_else(|| path.into(), std::ffi::OsStr::to_string_lossy);
    for (page_no, frame) in &frames {
        let read = pages.remove(page_no).unwrap_or_default();
        let (width, height) = frame.layout_size();
        let page = Page {
            page_no: *page_no,
            items: &read.items,
            rects: &read.rects,
            lines: &read.lines,
            width,
            height,
        };
        // The fastest of three runs, so that a busy machine does not set it.
        let mut micros = u128::MAX;
        let mut found = Vec::new();
        for _ in 0..3 {
            let started = std::time::Instant::now();
            found = candidates(&page);
            micros = micros.min(started.elapsed().as_micros());
        }
        let head = format!("{name}\t{page_no}\t{micros}");
        writeln!(out, "{head}\tpage{}", "\t0".repeat(4 + Measure::COUNT))?;
        for candidate in &found {
            let shown = frame.place_rect(&candidate.bounds.into());
            let (across, up) = frame.size();
            write!(
                out,
                "{head}\tcandidate\t{:.4}\t{:.4}\t{:.4}\t{:.4}",
                shown.x / across,
                shown.y / up,
                (shown.x + shown.width) / across,
                (shown.y + shown.height) / up,
            )?;
            for measure in candidate.measures {
                write!(out, "\t{measure}")?;
            }
            writeln!(out)?;
        }
    }
    Ok(())
}
