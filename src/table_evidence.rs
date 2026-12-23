// SPDX-License-Identifier: Apache-2.0

//! Which pages hold a table, judged from where the text and the rules sit.
//!
//! The detectors in [`crate::tables`] answer a harder question: where a
//! table's rows and columns are. They must be sure before they answer, and a
//! page whose table they could not take apart reads as a page without one.
//! A caller that can hand such a page to something heavier needs the easier
//! answer, "is there a table here at all", with few pages missed and few
//! pages named for nothing. This module gives it, from the runs, rectangles
//! and line segments the walk already read, without running the detectors.
//!
//! It works in three steps.
//!
//! 1. **Rows.** Runs that share a baseline are a row, split wherever a wide
//!    space, a dot leader or a printed vertical rule stands between them.
//! 2. **Candidates.** A gap that stays open down consecutive rows is a
//!    corridor, and corridors side by side bound a candidate. So do ruled
//!    cells that share an edge, and a family of horizontal rules of one
//!    length with text between them.
//! 3. **Weighing.** Every candidate is measured the same way ([`Measure`]),
//!    and the measures are weighed together ([`Candidate::is_table`]).
//!
//! No single measure decides. Two columns of prose have a corridor too, a
//! list has one between its markers and its text, a form has ruled cells,
//! and a chart has more rules than any table.

use std::collections::BTreeMap;

use pdf_inspector::extractor::{ColumnRegion, detect_columns};
use pdf_inspector::types::ItemType;
use pdf_inspector::{PdfLine, PdfRect, TextItem};

use crate::frame::raw_rect;
use crate::proto::v1 as pb;

mod corridors;
mod model;
mod rows;
mod rules;

use corridors::{Gap, Scored, corridors, side_by_side};
use rows::{Row, rows_inside, rows_of};
use rules::{Cell, Rules, cell_groups, cells_of, grid_of, rule_families, rules_of};

/// The most text a page may hold and still be judged, in bytes, and the most
/// runs. The fullest of the pages this was fitted to and checked on holds
/// 200 KB in 15,539 runs, and the one after it 29 KB in 3,110. Past these it
/// is no page anyone reads, and what follows looks at its runs many times.
const MAX_TEXT: usize = 1 << 20;
const MAX_RUNS: usize = 20_000;

/// The most candidates of one page that are measured. None of those pages
/// has more than 105.
const MAX_CANDIDATES: usize = 200;

/// A box in the coordinates the runs are in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Left edge.
    pub left: f32,
    /// Bottom edge.
    pub bottom: f32,
    /// Right edge.
    pub right: f32,
    /// Top edge.
    pub top: f32,
}

impl Bounds {
    /// The box that holds nothing, which grows to whatever is added.
    const EMPTY: Self = Self {
        left: f32::MAX,
        bottom: f32::MAX,
        right: f32::MIN,
        top: f32::MIN,
    };

    fn add(&mut self, other: &Self) {
        self.left = self.left.min(other.left);
        self.bottom = self.bottom.min(other.bottom);
        self.right = self.right.max(other.right);
        self.top = self.top.max(other.top);
    }
}

impl From<Bounds> for pb::Rect {
    fn from(bounds: Bounds) -> Self {
        raw_rect(
            bounds.left,
            bounds.bottom,
            bounds.right - bounds.left,
            bounds.top - bounds.bottom,
        )
    }
}

/// What is measured of a candidate, in the order [`Candidate`] holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// Rows holding a counted gap.
    Rows,
    /// Counted gaps in a typical row that has any.
    Cols,
    /// Share of gaps with a number on either side.
    Numeric,
    /// Share of gaps with a number to the right.
    RightNumeric,
    /// Share of gaps a dot leader fills.
    Leaders,
    /// Share of all gaps that part two lines of prose.
    Wide,
    /// Share of gaps in front of something written like a list marker: an
    /// equation's number.
    Tagged,
    /// How many of a corridor's right-hand runs line up, at best on the
    /// left, the right or the middle.
    Aligned,
    /// The narrowest corridor, in font sizes.
    Corridor,
    /// Characters in a run beside a counted gap.
    RunChars,
    /// Characters in the longest such run.
    Longest,
    /// Characters right of a counted gap.
    RightChars,
    /// Width of the run right of a gap, as a share of the page's.
    RightWidth,
    /// Distance from one row to the next, in font sizes.
    Pitch,
    /// The typical font size.
    Font,
    /// Width of the box as a share of the page's.
    Width,
    /// Height of the box as a share of the page's.
    Height,
    /// Level rules in the box.
    LevelRules,
    /// Level rules about as wide as the box.
    WideRules,
    /// Level rules under half its width.
    ShortRules,
    /// Upright rules in the box.
    UprightRules,
    /// Closed ruled cells in the box that hold text.
    Cells,
    /// The most such cells side by side.
    CellCols,
    /// The most such cells one above another.
    CellRows,
    /// Rows of text on the page.
    PageRows,
    /// Text columns on the page.
    Columns,
    /// Images on the page.
    Images,
}

impl Measure {
    /// How many there are.
    pub const COUNT: usize = Self::Images as usize + 1;

    /// Every measure, in order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Rows,
        Self::Cols,
        Self::Numeric,
        Self::RightNumeric,
        Self::Leaders,
        Self::Wide,
        Self::Tagged,
        Self::Aligned,
        Self::Corridor,
        Self::RunChars,
        Self::Longest,
        Self::RightChars,
        Self::RightWidth,
        Self::Pitch,
        Self::Font,
        Self::Width,
        Self::Height,
        Self::LevelRules,
        Self::WideRules,
        Self::ShortRules,
        Self::UprightRules,
        Self::Cells,
        Self::CellCols,
        Self::CellRows,
        Self::PageRows,
        Self::Columns,
        Self::Images,
    ];
}

/// The measures of one candidate, in [`Measure`] order.
pub type Measures = [f32; Measure::COUNT];

/// A stretch of a page that could be a table.
#[derive(Clone, Debug)]
pub struct Candidate {
    /// Where it is, in the coordinates the runs are in.
    pub bounds: Bounds,
    /// What was measured of it.
    pub measures: Measures,
}

impl Candidate {
    /// Whether the measures, weighed together, say table.
    #[must_use]
    pub fn is_table(&self) -> bool {
        model::weigh(&self.measures) >= model::CUT
    }
}

/// Whether a table is anywhere on the page.
///
/// Fitted to the tables people marked on 29,613 pages of DocLayNet, and
/// checked on 4,996 pages of documents the fit never saw: it names 91 of 100
/// pages that hold a table and 8 of 100 that do not. What it misses is
/// mostly text that is not in the file (a scanned table) and options with
/// their meanings, which some mark as a table and some as a list.
/// `tools/table_pages` has the fit.
#[must_use]
pub fn holds_table(page: &Page<'_>) -> bool {
    Evidence::of(page)
        .is_some_and(|evidence| evidence.candidates().any(|candidate| candidate.is_table()))
}

/// One page as the walk read it.
#[derive(Clone, Copy, Debug)]
pub struct Page<'a> {
    /// The page's number.
    pub page_no: u32,
    /// The page's runs.
    pub items: &'a [TextItem],
    /// The page's rectangles.
    pub rects: &'a [PdfRect],
    /// The page's line segments.
    pub lines: &'a [PdfLine],
    /// The page's width in the coordinates the runs are in.
    pub width: f32,
    /// The page's height in the same coordinates.
    pub height: f32,
}

/// Every candidate on the page, measured. A page with more text or more runs
/// than any page people read has none.
#[must_use]
pub fn candidates(page: &Page<'_>) -> Vec<Candidate> {
    Evidence::of(page).map_or_else(Vec::new, |evidence| evidence.candidates().collect())
}

/// What a page shows, read once for all its candidates.
struct Evidence<'a> {
    page: &'a Page<'a>,
    texts: Vec<&'a TextItem>,
    rows: Vec<Row>,
    rules: Rules,
    cells: Vec<Cell>,
    columns: Vec<ColumnRegion>,
    images: usize,
}

impl<'a> Evidence<'a> {
    /// `None` when the page has nothing to judge, or more than can be judged
    /// in the time a page may take.
    fn of(page: &'a Page<'a>) -> Option<Self> {
        let placed = |item: &&TextItem| {
            [item.x, item.y, item.width, item.height, item.font_size]
                .iter()
                .all(|number| number.is_finite())
        };
        let texts: Vec<&TextItem> = page
            .items
            .iter()
            .filter(|item| matches!(item.item_type, ItemType::Text | ItemType::FormField))
            .filter(|item| !item.text.trim().is_empty())
            .filter(placed)
            .collect();
        let has_size = |side: f32| side.is_finite() && side > 0.0;
        if texts.len() < 2 || !has_size(page.width) || !has_size(page.height) {
            return None;
        }
        let bytes: usize = texts.iter().map(|item| item.text.len()).sum();
        if texts.len() > MAX_RUNS || bytes > MAX_TEXT {
            return None;
        }
        let rules = rules_of(page);
        let rows = rows_of(&texts, &rules.upright);
        // One string can be cut into many runs.
        if rows.iter().map(|row| row.runs.len()).sum::<usize>() > MAX_RUNS {
            return None;
        }
        Some(Self {
            page,
            cells: cells_of(&rows, &rules),
            columns: detect_columns(page.items, page.page_no, false),
            images: page
                .items
                .iter()
                .filter(|item| matches!(item.item_type, ItemType::Image))
                .count(),
            texts,
            rows,
            rules,
        })
    }

    /// The page's candidates. Each is measured when it is asked for, so a
    /// caller that stops at the first table pays for no more.
    fn candidates(&self) -> impl Iterator<Item = Candidate> {
        // A table inside one column of a page has other text beside it, whose
        // rows run into its own when the page is read as a whole.
        let columns = if self.columns.len() >= 2 {
            &self.columns[..]
        } else {
            &[]
        };
        self.between_gaps(&self.rows)
            .chain(columns.iter().flat_map(|column| {
                let inside: Vec<&TextItem> = self
                    .texts
                    .iter()
                    .copied()
                    .filter(|item| {
                        let centre = item.x + item.width / 2.0;
                        centre >= column.x_min - 2.0 && centre <= column.x_max + 2.0
                    })
                    .collect();
                let rows = rows_of(&inside, &self.rules.upright);
                let found = self.between_gaps(&rows).take(MAX_CANDIDATES);
                found.collect::<Vec<_>>()
            }))
            .chain(std::iter::once_with(|| self.between_rules()).flatten())
            .take(MAX_CANDIDATES)
    }

    /// The candidates that gaps between runs give away.
    fn between_gaps(&self, rows: &[Row]) -> impl Iterator<Item = Candidate> {
        side_by_side(corridors(rows, self.page.width))
            .into_iter()
            .map(move |group| self.measure(rows, &group, None))
    }

    /// The candidates that printed rules give away.
    fn between_rules(&self) -> impl Iterator<Item = Candidate> {
        cell_groups(&self.cells)
            .into_iter()
            .chain(rule_families(&self.rules.level))
            .filter_map(|bounds| {
                let inside = rows_inside(&self.rows, &bounds);
                // One line between two rules is a running head, a page number
                // or an underlined title.
                (inside.len() >= 2).then(|| {
                    let found = corridors(&inside, self.page.width);
                    self.measure(&inside, &found, Some(bounds))
                })
            })
    }
}

/// Counts as measures. A page cannot hold enough of anything to lose
/// precision that matters.
#[allow(clippy::cast_precision_loss)]
const fn count(n: usize) -> f32 {
    n as f32
}

fn share(part: usize, whole: usize) -> f32 {
    count(part) / count(whole.max(1))
}

/// The middle value, or `otherwise` when there is none.
fn median(mut values: Vec<f32>, otherwise: f32) -> f32 {
    if values.is_empty() {
        return otherwise;
    }
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

impl Evidence<'_> {
    /// Measure one candidate. Its box is `given`, or the extent of its own
    /// gaps' runs.
    fn measure(&self, rows: &[Row], corridors: &[Scored], given: Option<Bounds>) -> Candidate {
        let gaps = Gaps::of(corridors, rows);
        let mut bounds = given.unwrap_or(gaps.bounds);
        let inside: Vec<&Row> = rows
            .iter()
            .filter(|row| row.y <= bounds.top + 0.5 && row.y >= bounds.bottom - 0.5)
            .filter(|row| row.covers(bounds.left, bounds.right))
            .collect();
        let font = median(inside.iter().map(|row| row.size).collect(), 10.0);
        let pitch = median(
            inside
                .windows(2)
                .map(|pair| pair[0].y - pair[1].y)
                .collect(),
            0.0,
        ) / font;
        // The rules that belong to it reach a little past its text.
        let reach = if given.is_some() {
            (bounds.bottom - 2.0, bounds.top + 2.0)
        } else {
            (bounds.bottom - 1.6 * font, bounds.top + 2.2 * font)
        };
        let ruled = self.rules.around(&bounds, reach, font);
        let cells: Vec<&Bounds> = self
            .cells
            .iter()
            .map(|cell| &cell.bounds)
            .filter(|cell| {
                let x = f32::midpoint(cell.left, cell.right);
                let y = f32::midpoint(cell.bottom, cell.top);
                x > bounds.left
                    && x < bounds.right
                    && y > bounds.bottom - font
                    && y < bounds.top + font
            })
            .collect();
        let (cell_cols, cell_rows) = grid_of(&cells);
        if given.is_none() {
            // The runs' heights are baselines, and the first row has a body.
            bounds.top += font;
        }

        let per_gap = |sum: f32| sum / count(gaps.counted.max(1));
        let mut measures = [0.0; Measure::COUNT];
        let mut set = |measure: Measure, value: f32| measures[measure as usize] = value;
        set(Measure::Rows, count(gaps.in_row.len()));
        set(
            Measure::Cols,
            median(gaps.in_row.values().map(|n| count(*n)).collect(), 0.0),
        );
        set(Measure::Numeric, share(gaps.numeric, gaps.counted));
        set(
            Measure::RightNumeric,
            share(gaps.right_numeric, gaps.counted),
        );
        set(Measure::Leaders, share(gaps.leaders, gaps.counted));
        set(Measure::Wide, share(gaps.wide, gaps.counted + gaps.wide));
        set(Measure::Tagged, share(gaps.tagged, gaps.counted));
        set(Measure::Aligned, per_gap(gaps.aligned));
        set(Measure::Corridor, gaps.narrowest);
        set(
            Measure::RunChars,
            per_gap(gaps.left_chars + gaps.right_chars) / 2.0,
        );
        set(Measure::Longest, gaps.longest);
        set(Measure::RightChars, per_gap(gaps.right_chars));
        set(
            Measure::RightWidth,
            per_gap(gaps.right_width) / self.page.width,
        );
        set(Measure::Pitch, pitch);
        set(Measure::Font, font);
        set(
            Measure::Width,
            (bounds.right - bounds.left) / self.page.width,
        );
        set(
            Measure::Height,
            (bounds.top - bounds.bottom) / self.page.height,
        );
        set(Measure::LevelRules, count(ruled.level));
        set(Measure::WideRules, count(ruled.wide));
        set(Measure::ShortRules, count(ruled.short));
        set(Measure::UprightRules, count(ruled.upright));
        set(Measure::Cells, count(cells.len()));
        set(Measure::CellCols, count(cell_cols));
        set(Measure::CellRows, count(cell_rows));
        set(Measure::PageRows, count(self.rows.len()));
        set(Measure::Columns, count(self.columns.len()));
        set(Measure::Images, count(self.images));
        Candidate { bounds, measures }
    }
}

/// A candidate's gaps, added up.
struct Gaps {
    /// The box around the runs beside them, by their baselines.
    bounds: Bounds,
    /// Gaps that can part cells.
    counted: usize,
    /// How many of those each row has.
    in_row: BTreeMap<usize, usize>,
    /// Those with a number on either side, and to the right.
    numeric: usize,
    right_numeric: usize,
    /// Those a dot leader fills.
    leaders: usize,
    /// Those in front of something written like a list marker.
    tagged: usize,
    /// Gaps that part two lines of prose, which are not counted.
    wide: usize,
    /// The corridors' alignment, each weighed by its counted gaps.
    aligned: f32,
    /// The narrowest corridor, in font sizes.
    narrowest: f32,
    /// Characters beside the counted gaps, and in the longest run there.
    left_chars: f32,
    right_chars: f32,
    longest: f32,
    /// The widths of the runs to their right.
    right_width: f32,
}

impl Gaps {
    fn of(corridors: &[Scored], rows: &[Row]) -> Self {
        let mut out = Self {
            bounds: Bounds::EMPTY,
            counted: 0,
            in_row: BTreeMap::new(),
            numeric: 0,
            right_numeric: 0,
            leaders: 0,
            tagged: 0,
            wide: 0,
            aligned: 0.0,
            narrowest: f32::MAX,
            left_chars: 0.0,
            right_chars: 0.0,
            longest: 0.0,
            right_width: 0.0,
        };
        for scored in corridors {
            out.wide += scored.wide;
            out.aligned += scored.aligned * count(scored.counted.len());
            out.narrowest = out.narrowest.min(scored.corridor.width);
            for &index in &scored.counted {
                let Gap { row, left, right } = scored.corridor.gaps[index];
                out.counted += 1;
                *out.in_row.entry(row).or_default() += 1;
                out.numeric += usize::from(left.is_number() || right.is_number());
                out.right_numeric += usize::from(right.is_number());
                out.leaders += usize::from(right.after_leader);
                out.tagged += usize::from(right.is_marker());
                out.left_chars += count(left.chars);
                out.right_chars += count(right.chars);
                out.longest = out.longest.max(count(left.chars.max(right.chars)));
                out.right_width += right.x1 - right.x0;
                out.bounds.add(&Bounds {
                    left: left.x0,
                    bottom: rows[row].y,
                    right: right.x1,
                    top: rows[row].y,
                });
            }
        }
        if out.counted == 0 {
            out.narrowest = 0.0;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run half as wide as its type size for every character, which is
    /// about what Helvetica sets.
    pub(super) fn item(text: &str, x: f32, y: f32) -> TextItem {
        TextItem {
            hull: None,
            text: text.to_owned(),
            x,
            y,
            width: 5.0 * count(text.chars().count()),
            height: 10.0,
            font: "Helvetica".to_owned(),
            font_tag: "F1".to_owned(),
            font_size: 10.0,
            page: 1,
            is_bold: false,
            is_italic: false,
            is_underline: false,
            is_strikeout: false,
            item_type: ItemType::Text,
            mcid: None,
        }
    }

    pub(super) fn rect(x: f32, y: f32, width: f32, height: f32) -> PdfRect {
        PdfRect {
            x,
            y,
            width,
            height,
            page: 1,
        }
    }

    pub(super) const fn page<'a>(items: &'a [TextItem], rects: &'a [PdfRect]) -> Page<'a> {
        Page {
            page_no: 1,
            items,
            rects,
            lines: &[],
            width: 612.0,
            height: 792.0,
        }
    }

    #[test]
    fn measures_are_held_in_the_order_they_are_named() {
        for (at, measure) in Measure::ALL.into_iter().enumerate() {
            assert_eq!(measure as usize, at, "{measure:?}");
        }
    }

    #[test]
    fn a_page_with_no_size_or_no_text_holds_nothing() {
        let items = [item("Terrace", 72.0, 700.0), item("128", 300.0, 700.0)];
        let flat = Page {
            width: 0.0,
            ..page(&items, &[])
        };
        assert!(candidates(&flat).is_empty());
        assert!(candidates(&page(&items[..1], &[])).is_empty());
    }

    #[test]
    fn a_page_with_more_on_it_than_people_read_is_not_measured() {
        let measured = |items: &[TextItem]| {
            let tall = Page {
                height: 12.0 * count(MAX_RUNS),
                ..page(items, &[])
            };
            !candidates(&tall).is_empty()
        };
        let two_columns = |rows: usize| -> Vec<TextItem> {
            let row = |at| [("Terrace", 72.0), ("128", 300.0)].map(|(text, x)| (text, x, at));
            (0..rows)
                .flat_map(row)
                .map(|(text, x, at)| item(text, x, 12.0 * count(at)))
                .collect()
        };
        assert!(measured(&two_columns(MAX_RUNS / 2)));
        assert!(!measured(&two_columns(MAX_RUNS / 2 + 1)));

        // The runs a string is cut into count as if each had been drawn.
        let two_strings = |runs: usize| {
            let text = "ab    ".repeat(runs / 2);
            [item(&text, 72.0, 700.0), item(&text, 75.0, 688.0)]
        };
        assert!(measured(&two_strings(MAX_RUNS)));
        assert!(!measured(&two_strings(MAX_RUNS + 2)));

        let mut wordy = two_columns(6);
        assert!(measured(&wordy));
        wordy.push(item(&"a".repeat(MAX_TEXT), 72.0, 100.0));
        assert!(!measured(&wordy));
    }

    #[test]
    fn a_page_of_countless_little_grids_has_only_so_many_measured() {
        let mut items = Vec::new();
        let mut rects = Vec::new();
        for grid in 0..MAX_CANDIDATES + 50 {
            let (x, y) = (60.0 * count(grid % 20), 100.0 * count(grid / 20));
            for y in [y, y + 20.0] {
                items.push(item("ab", x + 5.0, y + 5.0));
                rects.push(rect(x, y, 40.0, 20.0));
            }
        }
        let sheet = Page {
            width: 1200.0,
            height: 1300.0,
            ..page(&items, &rects)
        };
        assert_eq!(candidates(&sheet).len(), MAX_CANDIDATES);
    }

    #[test]
    fn a_run_or_a_page_placed_nowhere_is_not_measured() {
        let mut items = Vec::new();
        for row in 0_u8..6 {
            let y = 700.0 - 12.0 * f32::from(row);
            items.extend([item("Terrace", 72.0, y), item("128", 300.0, y)]);
        }
        let whole = candidates(&page(&items, &[]));
        assert_eq!(whole.len(), 1);
        for nowhere in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let endless = Page {
                width: nowhere,
                ..page(&items, &[])
            };
            assert!(candidates(&endless).is_empty(), "{nowhere}");
            let mut stray = items.clone();
            stray.push(item("Terrace", nowhere, 700.0));
            stray.push(item("Terrace", 72.0, nowhere));
            let found = candidates(&page(&stray, &[]));
            assert_eq!(found.len(), 1, "{nowhere}");
            assert_eq!(found[0].measures, whole[0].measures, "{nowhere}");
        }
    }
}
