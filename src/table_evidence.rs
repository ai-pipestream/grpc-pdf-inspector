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
//! All of it is held to one budget a page, and a page that uses it up is
//! said to be [`TooCrowded`] to judge.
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

mod budget;
mod corridors;
mod model;
mod rows;
mod rules;

pub use budget::TooCrowded;

use budget::Budget;
use corridors::{Gap, Scored, corridors, side_by_side};
use rows::{Row, rows_inside, rows_of};
use rules::{Cell, Rules, cell_groups, cells_of, grid_of, rule_families, rules_of};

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
///
/// # Errors
///
/// When the page uses up its looks before a table is found on it.
pub fn holds_table(page: &Page<'_>) -> Result<bool, TooCrowded> {
    any_candidate(page, &mut |candidate| candidate.is_table())
}

/// Every candidate on the page, measured.
///
/// # Errors
///
/// When the page uses up its looks before the last one is measured.
pub fn candidates(page: &Page<'_>) -> Result<Vec<Candidate>, TooCrowded> {
    let mut all = Vec::new();
    any_candidate(page, &mut |candidate| {
        all.push(candidate);
        false
    })?;
    Ok(all)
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

/// What is asked of each candidate in turn.
type Wanted<'w> = &'w mut dyn FnMut(Candidate) -> bool;

/// Whether any of the page's candidates is `wanted`. Each is measured when
/// its turn comes, and none after the first that is.
fn any_candidate(page: &Page<'_>, wanted: Wanted<'_>) -> Result<bool, TooCrowded> {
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
        return Ok(false);
    }
    let mut budget = Budget::of_page(texts.iter().map(|item| item.text.len()).sum())?;
    Evidence::of(page, texts, &mut budget)?.any(wanted, &mut budget)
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
    fn of(
        page: &'a Page<'a>,
        texts: Vec<&'a TextItem>,
        budget: &mut Budget,
    ) -> Result<Self, TooCrowded> {
        let rules = rules_of(page);
        let rows = rows_of(&texts, &rules.upright, budget)?;
        Ok(Self {
            page,
            cells: cells_of(&rows, &rules, budget)?,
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

    fn any(&self, wanted: Wanted<'_>, budget: &mut Budget) -> Result<bool, TooCrowded> {
        if self.any_between_gaps(&self.rows, wanted, budget)? {
            return Ok(true);
        }
        // A table inside one column of a page has other text beside it, whose
        // rows run into its own when the page is read as a whole.
        if self.columns.len() >= 2 {
            for column in &self.columns {
                let inside: Vec<&TextItem> = self
                    .texts
                    .iter()
                    .copied()
                    .filter(|item| {
                        let centre = item.x + item.width / 2.0;
                        centre >= column.x_min - 2.0 && centre <= column.x_max + 2.0
                    })
                    .collect();
                let rows = rows_of(&inside, &self.rules.upright, budget)?;
                if self.any_between_gaps(&rows, wanted, budget)? {
                    return Ok(true);
                }
            }
        }
        self.any_between_rules(wanted, budget)
    }

    /// Whether any candidate that gaps between runs give away is `wanted`.
    fn any_between_gaps(
        &self,
        rows: &[Row],
        wanted: Wanted<'_>,
        budget: &mut Budget,
    ) -> Result<bool, TooCrowded> {
        for group in side_by_side(corridors(rows, self.page.width, budget)?) {
            if wanted(self.measure(rows, &group, None, budget)?) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether any candidate that printed rules give away is `wanted`.
    fn any_between_rules(
        &self,
        wanted: Wanted<'_>,
        budget: &mut Budget,
    ) -> Result<bool, TooCrowded> {
        let boxes = cell_groups(&self.cells, budget)?;
        for bounds in boxes.into_iter().chain(rule_families(&self.rules.level)) {
            let inside = rows_inside(&self.rows, &bounds, budget)?;
            // One line between two rules is a running head, a page number or
            // an underlined title.
            if inside.len() < 2 {
                continue;
            }
            let found = corridors(&inside, self.page.width, budget)?;
            if wanted(self.measure(&inside, &found, Some(bounds), budget)?) {
                return Ok(true);
            }
        }
        Ok(false)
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
    /// gaps' runs. Every row and every cell of the page is a look.
    fn measure(
        &self,
        rows: &[Row],
        corridors: &[Scored],
        given: Option<Bounds>,
        budget: &mut Budget,
    ) -> Result<Candidate, TooCrowded> {
        budget.spend(rows.len() + self.cells.len())?;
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
        let ruled = self.rules.around(&bounds, reach, font, budget)?;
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
        let (cell_cols, cell_rows) = grid_of(&cells, budget)?;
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
        Ok(Candidate { bounds, measures })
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

    /// `rows` rows of `columns` numbers.
    fn sheet(rows: usize, columns: usize) -> Vec<TextItem> {
        (0..rows * columns)
            .map(|at| {
                let (row, column) = (at / columns, at % columns);
                item("128", 30.0 * count(column), 12.0 * count(row))
            })
            .collect()
    }

    /// A page as large as what is drawn on it.
    fn page_around<'a>(items: &'a [TextItem], rects: &'a [PdfRect]) -> Page<'a> {
        let right = items.iter().map(|item| item.x + item.width);
        let top = items.iter().map(|item| item.y + item.height);
        Page {
            width: right.fold(0.0, f32::max),
            height: top.fold(0.0, f32::max),
            ..page(items, rects)
        }
    }

    #[test]
    fn a_page_with_no_size_or_no_text_holds_nothing() {
        let items = [item("Terrace", 72.0, 700.0), item("128", 300.0, 700.0)];
        let flat = Page {
            width: 0.0,
            ..page(&items, &[])
        };
        assert_eq!(holds_table(&flat), Ok(false));
        assert_eq!(holds_table(&page(&items[..1], &[])), Ok(false));
    }

    #[test]
    fn a_sheet_is_judged_however_many_cells_it_has() {
        let items = sheet(500, 100);
        let sheet = page_around(&items, &[]);
        assert_eq!(holds_table(&sheet), Ok(true));

        // Closed by rules on every side, and with every candidate measured.
        let level = (0..=500).map(|row| rect(-5.0, 12.0 * count(row) - 2.0, 3000.0, 0.5));
        let upright = (0..=100).map(|column| rect(30.0 * count(column) - 5.0, -2.0, 0.5, 6000.5));
        let ruled: Vec<PdfRect> = level.chain(upright).collect();
        let ruled = page_around(&items, &ruled);
        assert_eq!(holds_table(&ruled), Ok(true));
        let found = candidates(&ruled).expect("a sheet is not too crowded");
        assert!(found.iter().any(|candidate| {
            let measured = |measure: Measure| candidate.measures[measure as usize];
            [Measure::CellCols, Measure::CellRows].map(measured) == [100.0, 500.0]
        }));

        // A line drawn as one string is as many cells as it is cut into.
        let line = "128   ".repeat(52);
        let lines: Vec<TextItem> = (0..400)
            .map(|row| item(&line, 0.0, 12.0 * count(row)))
            .collect();
        assert_eq!(holds_table(&page_around(&lines, &[])), Ok(true));
    }

    #[test]
    fn a_sheet_with_some_of_its_cells_shaded_is_judged() {
        // Nothing else is drawn. The edges of the shaded cells are rules, and
        // most runs have hundreds of them beside them and none that closes
        // their cell.
        let items = sheet(178, 45);
        let shaded: Vec<PdfRect> = (0..items.len())
            .filter(|at| (at.wrapping_mul(2_654_435_761) >> 7) % 1024 < 102)
            .map(|at| rect(items[at].x - 5.0, items[at].y - 2.0, 30.0, 12.0))
            .collect();
        assert!((700..900).contains(&shaded.len()), "{}", shaded.len());
        assert_eq!(holds_table(&page_around(&items, &shaded)), Ok(true));
    }

    #[test]
    fn a_page_with_more_text_than_may_be_judged_is_given_up() {
        let mut wordy = sheet(6, 3);
        assert!(holds_table(&page_around(&wordy, &[])).is_ok());
        wordy.push(item(&"a".repeat(budget::MAX_TEXT), 72.0, 100.0));
        assert_eq!(holds_table(&page_around(&wordy, &[])), Err(TooCrowded));
    }

    #[test]
    fn one_budget_holds_for_all_the_candidates_of_a_page() {
        // A sheet in frames in frames. Each frame is as high as the page, and
        // the strip it has left of the next one is parted into two cells.
        let framed = |frames: usize| {
            let mut items = sheet(300, 24);
            let mut rects = Vec::new();
            for frame in 0..frames {
                let (left, low) = (-30.0 * count(frame + 1), -2.0 * count(frame + 1));
                let line = 12.0 * count(frame);
                items.extend([2.0, 20.0].map(|x| item("a", left + x, line)));
                rects.push(rect(left + 13.0, line - 1.0, 0.5, 8.0));
                rects.extend([low, 3600.0 - low].map(|y| rect(left, y, 720.0 - left, 0.5)));
            }
            (items, rects)
        };
        let (items, rects) = framed(10);
        let few = candidates(&page_around(&items, &rects)).expect("ten looks at one sheet");
        assert!(few.len() > 10, "{} candidates", few.len());

        let (items, rects) = framed(250);
        let sheet = page_around(&items, &rects);
        assert!(candidates(&sheet).is_err(), "250 looks at one sheet");
        // The sheet is seen before the first of its frames is.
        assert_eq!(holds_table(&sheet), Ok(true));
    }

    #[test]
    fn measuring_a_candidate_looks_at_every_row_and_every_cell() {
        let items = sheet(30, 4);
        let boxes = [0.0, 30.0, 60.0].map(|x| rect(x - 5.0, 118.0, 30.0, 12.0));
        let page = page_around(&items, &boxes);
        let read = |budget: &mut Budget| Evidence::of(&page, items.iter().collect(), budget);
        let (evidence, _) = budget::counted(read);
        assert_eq!((evidence.rows.len(), evidence.cells.len()), (30, 3));
        // Above everything, so nothing else is looked at.
        let bounds = Bounds {
            left: 0.0,
            bottom: 900.0,
            right: 100.0,
            top: 950.0,
        };
        let measure =
            |budget: &mut Budget| evidence.measure(&evidence.rows, &[], Some(bounds), budget);
        assert_eq!(budget::counted(measure).1, 30 + 3 + 4);
    }

    #[test]
    fn a_run_or_a_page_placed_nowhere_is_not_measured() {
        let mut items = Vec::new();
        for row in 0_u8..6 {
            let y = 700.0 - 12.0 * f32::from(row);
            items.extend([item("Terrace", 72.0, y), item("128", 300.0, y)]);
        }
        let found = |page: &Page<'_>| candidates(page).expect("a few lines");
        let whole = found(&page(&items, &[]));
        assert_eq!(whole.len(), 1);
        for nowhere in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let endless = Page {
                width: nowhere,
                ..page(&items, &[])
            };
            assert!(found(&endless).is_empty(), "{nowhere}");
            let mut stray = items.clone();
            stray.push(item("Terrace", nowhere, 700.0));
            stray.push(item("Terrace", 72.0, nowhere));
            let among_strays = found(&page(&stray, &[]));
            assert_eq!(among_strays.len(), 1, "{nowhere}");
            assert_eq!(among_strays[0].measures, whole[0].measures, "{nowhere}");
        }
    }
}
