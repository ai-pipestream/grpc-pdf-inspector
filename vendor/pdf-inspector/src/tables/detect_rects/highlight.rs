//! A highlight is not a table.
//!
//! A table that shades some of its rows often draws a rectangle behind every
//! cell of them. Those rectangles are a grid, so the shaded rows were taken
//! for a small table of their own, or for the place to look for one, and the
//! table they belong to lost them. The text above and below tells the two
//! apart: where it goes on row after row in the same columns, the boxes mark
//! rows of something larger.

use super::RectHintRegion;
use crate::tables::Table;
use crate::types::TextItem;

/// How many of its own row distances away a table's next row may stand.
const ROW_REACH: f32 = 1.8;

/// The fewest columns that say anything about the rows around them. Two
/// columns of text are found next to each other all over a page.
const MIN_COLUMNS: usize = 3;

/// The fewest rows that have to go on outside. Two may be the header of a
/// table whose body alone is drawn as boxes.
const MIN_ROWS_OUTSIDE: usize = 3;

/// The left and the right end of something on the page.
pub(super) type Span = (f32, f32);

/// The runs that share a baseline, from left to right.
pub(super) struct Row {
    pub(super) y: f32,
    /// Left and right end of each run, and its place in the page's items.
    pub(super) runs: Vec<(f32, f32, usize)>,
    /// How far right the runs up to and including this one get.
    reach: Vec<f32>,
}

/// A page's text in rows, from the top down.
pub(crate) struct PageRows<'a> {
    pub(super) items: &'a [TextItem],
    pub(super) rows: Vec<Row>,
    /// The height of its tallest item.
    pub(super) tallest: f32,
}

/// The rows a table has besides the ones a detector was shown.
struct Beyond {
    /// How many it was shown, and how many there are outside of them.
    shown: usize,
    outside: usize,
    /// The baselines of the lowest and the highest row of them all.
    lowest: f32,
    highest: f32,
}

/// `tables` and `hints` without the ones that are only the shaded rows of a
/// larger table, and without the tables that lines of text go across.
pub(super) fn without_false_tables(
    mut tables: Vec<Table>,
    mut hints: Vec<RectHintRegion>,
    items: &[TextItem],
    page: u32,
) -> (Vec<Table>, Vec<RectHintRegion>) {
    if tables.is_empty() && hints.is_empty() {
        return (tables, hints);
    }
    let page = PageRows::new(items, page);
    tables.retain(|table| {
        let mut own = table.item_indices.clone();
        own.sort_unstable();
        !page.is_highlight(&own) && !page.is_crossed(&own, &table.columns)
    });
    hints.retain(|hint| {
        let own = page.inside((hint.x_left, hint.y_bottom, hint.x_right, hint.y_top));
        !page.is_highlight(&own)
    });
    (tables, hints)
}

impl<'a> PageRows<'a> {
    /// The rows of one page. `items` may hold those of others too.
    pub(crate) fn new(items: &'a [TextItem], page: u32) -> Self {
        let mut order: Vec<usize> = (0..items.len()).filter(|&at| items[at].page == page).collect();
        order.sort_by(|&a, &b| items[b].y.total_cmp(&items[a].y));
        let tallest = order.iter().map(|&at| items[at].height).fold(0.0, f32::max);
        let mut rows: Vec<Row> = Vec::new();
        for index in order {
            let item = &items[index];
            let run = (item.x, item.x + item.width, index);
            // A subscript stands a little off the baseline of its row.
            match rows.last_mut() {
                Some(row) if row.y - item.y <= (item.height / 3.0).max(2.0) => row.runs.push(run),
                _ => rows.push(Row {
                    y: item.y,
                    runs: vec![run],
                    reach: Vec::new(),
                }),
            }
        }
        for row in &mut rows {
            row.runs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut reach = f32::MIN;
            row.reach.extend(row.runs.iter().map(|run| {
                reach = reach.max(run.1);
                reach
            }));
        }
        Self {
            items,
            rows,
            tallest,
        }
    }

    /// From where to where, up the page, the table goes whose boxes are in
    /// this region (left, bottom, right and top). That is further than the
    /// region where the boxes are only behind some of its rows.
    pub(crate) fn extent_of_table(&self, region: (f32, f32, f32, f32)) -> (f32, f32) {
        let (_, bottom, _, top) = region;
        match self.beyond(&self.inside(region), usize::MAX) {
            Some(table) => (table.lowest.min(bottom), table.highest.max(top)),
            None => (bottom, top),
        }
    }

    /// The places, in order, of the items whose middle is in this region.
    fn inside(&self, (left, bottom, right, top): (f32, f32, f32, f32)) -> Vec<usize> {
        let is_inside = |item: &TextItem| {
            let (x, y) = (item.x + item.width / 2.0, item.y + item.height / 2.0);
            (left..=right).contains(&x) && (bottom..=top).contains(&y)
        };
        let first = self.rows.partition_point(|row| row.y > top);
        let mut own: Vec<usize> = self.rows[first..]
            .iter()
            .take_while(|row| row.y >= bottom - self.tallest)
            .flat_map(|row| row.runs.iter().map(|run| run.2))
            .filter(|&index| is_inside(&self.items[index]))
            .collect();
        own.sort_unstable();
        own
    }

    /// Whether the rows that hold the items `claimed` go on in the same
    /// columns outside of them, half as often as inside at least.
    fn is_highlight(&self, claimed: &[usize]) -> bool {
        self.beyond(claimed, claimed.len().max(MIN_ROWS_OUTSIDE))
            .is_some_and(|table| {
                table.outside >= MIN_ROWS_OUTSIDE.max(table.shown.div_ceil(2))
            })
    }

    /// How the rows that hold the items `claimed` (their places, in order) go
    /// on in the same columns: between them, and up to `most` rows above and
    /// below. `None` when they are no rows of a table that could.
    fn beyond(&self, claimed: &[usize], most: usize) -> Option<Beyond> {
        let is_own = |row: &Row| {
            row.runs
                .iter()
                .any(|run| claimed.binary_search(&run.2).is_ok())
        };
        let ys = || {
            claimed
                .iter()
                .filter_map(|&index| Some(self.items.get(index)?.y))
        };
        let (top, bottom) = (ys().reduce(f32::max)?, ys().reduce(f32::min)?);
        // The rows from the table's first to its last.
        let first = self.rows.partition_point(|row| row.y > top + 2.0);
        let last = self.rows.partition_point(|row| row.y >= bottom);
        let first = first.min(last);
        let (own, between): (Vec<&Row>, Vec<&Row>) =
            self.rows[first..last].iter().partition(|row| is_own(row));
        let columns = columns_of(&own, claimed);
        let (highest, lowest) = (own.first()?, own.last()?);
        if columns.len() < MIN_COLUMNS {
            return None;
        }
        let mut distances: Vec<f32> = own.windows(2).map(|pair| pair[0].y - pair[1].y).collect();
        distances.sort_by(f32::total_cmp);
        let distance = match distances.get(distances.len() / 2) {
            Some(&distance) => distance,
            None => 2.0 * self.items[highest.runs[0].2].height,
        };

        // The rows that follow each other away from the table.
        let follow = |rows: &mut dyn Iterator<Item = &Row>, edge: f32| {
            let mut edge = edge;
            let mut count = 0;
            for row in rows.take(most) {
                if (row.y - edge).abs() > distance * ROW_REACH || !fits(row, &columns) {
                    break;
                }
                edge = row.y;
                count += 1;
            }
            (count, edge)
        };
        let (above, highest) = follow(&mut self.rows[..first].iter().rev(), highest.y);
        let (below, lowest) = follow(&mut self.rows[last..].iter(), lowest.y);
        let between = between.iter().filter(|row| fits(row, &columns)).count();
        Some(Beyond {
            shown: own.len(),
            outside: above + between + below,
            lowest,
            highest,
        })
    }
}

/// Where the columns of these rows are: the stretches their claimed runs
/// cover, with whatever overlaps taken together.
fn columns_of(own: &[&Row], claimed: &[usize]) -> Vec<Span> {
    let mut runs: Vec<Span> = own
        .iter()
        .flat_map(|row| &row.runs)
        .filter(|run| claimed.binary_search(&run.2).is_ok())
        .map(|run| (run.0, run.1))
        .collect();
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    joined(&runs, 0.0)
}

/// `runs`, given from left to right, with those taken together that have less
/// than `space` between them.
pub(super) fn joined(runs: &[Span], space: f32) -> Vec<Span> {
    let mut joined: Vec<Span> = Vec::new();
    for &(left, right) in runs {
        match joined.last_mut() {
            Some(last) if left - last.1 < space => last.1 = last.1.max(right),
            _ => joined.push((left, right)),
        }
    }
    joined
}

/// Whether the part of `row` that stands over or under `columns` keeps to
/// them: every run in one column, and half of the columns with a run at least.
fn fits(row: &Row, columns: &[Span]) -> bool {
    let (Some(first), Some(last)) = (columns.first(), columns.last()) else {
        return false;
    };
    // A run may be wider than the ones in the column and start before it.
    let from = row
        .runs
        .partition_point(|run| run.0 < first.0 - (first.1 - first.0));
    if from > 0 && row.reach[from - 1] > first.0 {
        return false;
    }
    let mut filled = 0;
    let mut at = 0;
    let mut in_column = None;
    for &(left, right, _) in row.runs[from..].iter().take_while(|run| run.0 < last.1) {
        while at < columns.len() && columns[at].1 <= left {
            at += 1;
        }
        if at == columns.len() || columns[at].0 >= right {
            // Before the first column nothing is asked of a run; between two
            // of them there is nothing for it to stand in.
            if right <= first.0 {
                continue;
            }
            return false;
        }
        if columns.get(at + 1).is_some_and(|next| next.0 < right) {
            return false;
        }
        if in_column != Some(at) {
            filled += 1;
            in_column = Some(at);
        }
    }
    2 * filled >= columns.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ItemType;

    /// Where the columns of the tables below start, and how wide their text is.
    const COLUMNS: [(f32, f32); 4] = [(72.0, 60.0), (160.0, 30.0), (230.0, 30.0), (300.0, 40.0)];

    fn run(x: f32, y: f32, width: f32) -> TextItem {
        TextItem {
            text: "text".into(),
            x,
            y,
            width,
            height: 10.0,
            font: "F1".into(),
            font_tag: String::new(),
            font_size: 10.0,
            page: 1,
            is_bold: false,
            is_italic: false,
            is_underline: false,
            is_strikeout: false,
            item_type: ItemType::Text,
            mcid: None,
            hull: None,
        }
    }

    /// The top row of a page's table, and the row `number` rows below it.
    fn baseline(number: usize) -> f32 {
        600.0 - 14.0 * number as f32
    }

    /// A page with this many rows in the first `columns` of [`COLUMNS`].
    fn page(rows: usize, columns: usize) -> Vec<TextItem> {
        (0..rows)
            .flat_map(|row| {
                COLUMNS[..columns]
                    .iter()
                    .map(move |&(x, width)| run(x, baseline(row), width))
            })
            .collect()
    }

    /// The table a detector makes of these rows of [`page`].
    fn table(rows: impl IntoIterator<Item = usize>, columns: usize) -> Table {
        let rows: Vec<usize> = rows.into_iter().collect();
        Table::new(
            COLUMNS[..columns].iter().map(|column| column.0).collect(),
            rows.iter().map(|&row| baseline(row)).collect(),
            vec![vec!["text".into(); columns]; rows.len()],
            rows.iter()
                .flat_map(|row| row * columns..(row + 1) * columns)
                .collect(),
        )
    }

    /// The place a detector says to look for a table over these rows.
    fn hint(rows: std::ops::Range<usize>) -> RectHintRegion {
        RectHintRegion {
            y_top: baseline(rows.start) + 11.0,
            y_bottom: baseline(rows.end - 1) - 3.0,
            x_left: 70.0,
            x_right: 345.0,
            cluster_rects: Vec::new(),
        }
    }

    /// Whether a table of these rows is still one on this page.
    fn stays(rows: impl IntoIterator<Item = usize>, columns: usize, items: &[TextItem]) -> bool {
        let (tables, _) = without_false_tables(vec![table(rows, columns)], Vec::new(), items, 1);
        !tables.is_empty()
    }

    #[test]
    fn the_shaded_rows_of_a_table_are_no_table() {
        let items = page(12, 4);
        assert!(!stays(4..6, 4, &items), "two rows in the middle");
        assert!(!stays(9..12, 4, &items), "three rows at the end");
        assert!(!stays(0..3, 4, &items), "three rows at the start");
        assert!(!stays(0..2, 4, &items), "the header");
        assert!(!stays([5], 4, &items), "one row");
        let (tables, hints) = without_false_tables(Vec::new(), vec![hint(4..6), hint(0..12)], &items, 1);
        assert!(tables.is_empty());
        assert_eq!(hints.len(), 1, "nor is the place of two of them");
        assert_eq!(hints[0].y_top, baseline(0) + 11.0, "the whole table's is");
    }

    #[test]
    fn a_table_reaches_as_far_as_its_rows_go_on() {
        let items = page(12, 4);
        let rows = PageRows::new(&items, 1);
        let region = |first: usize, last: usize| (70.0, baseline(last) - 3.0, 345.0, baseline(first) + 11.0);
        let (_, bottom, _, top) = region(0, 11);
        assert_eq!(rows.extent_of_table(region(0, 11)), (bottom, top), "all are boxed");
        let (lowest, highest) = (baseline(11), baseline(0));
        assert_eq!(rows.extent_of_table(region(4, 5)), (lowest, highest), "two in the middle");
        assert_eq!(rows.extent_of_table(region(0, 2)), (lowest, top), "the first three");
        assert_eq!(rows.extent_of_table(region(20, 22)), (region(20, 22).1, region(20, 22).3), "none");
    }

    #[test]
    fn every_other_row_shaded_is_no_table() {
        assert!(!stays((1..12).step_by(2), 4, &page(12, 4)));
    }

    #[test]
    fn a_table_drawn_as_boxes_stays_one() {
        assert!(stays(0..8, 4, &page(8, 4)), "with nothing around it");
        assert!(stays(2..10, 4, &page(10, 4)), "with a header of two rows");
        assert!(stays(3..12, 4, &page(12, 4)), "with fewer rows outside than half of its own");
    }

    #[test]
    fn a_table_next_to_text_that_is_not_in_its_columns_stays_one() {
        // Lines over the whole measure above and below it.
        let mut items = page(8, 4);
        for line in 0..6 {
            items.push(run(72.0, baseline(0) + 14.0 * (line + 1) as f32, 400.0));
            items.push(run(72.0, baseline(7) - 14.0 * (line + 1) as f32, 400.0));
        }
        assert!(stays(0..8, 4, &items), "running text");

        // The runs of other columns, each across the gap between two of its.
        let mut items = page(4, 4);
        for row in 4..12 {
            for (x, width) in [(110.0, 70.0), (200.0, 60.0), (280.0, 60.0)] {
                items.push(run(x, baseline(row), width));
            }
        }
        assert!(stays(0..4, 4, &items), "another table");
    }

    #[test]
    fn the_text_of_another_page_says_nothing() {
        // Eight rows on this page, and more in the same columns on the next.
        let mut items = page(8, 4);
        items.extend(page(24, 4).into_iter().map(|item| TextItem {
            y: item.y - 14.0 * 8.0,
            page: 2,
            ..item
        }));
        assert!(stays(0..8, 4, &items));
        assert_eq!(PageRows::new(&items, 1).rows.len(), 8);
        // It is no taller for a title on the next page either.
        items.push(TextItem { height: 80.0, page: 2, ..run(72.0, 700.0, 300.0) });
        assert_eq!(PageRows::new(&items, 1).tallest, items[0].height);
    }

    #[test]
    fn a_table_further_away_is_another_one() {
        let mut items = page(4, 4);
        items.extend(page(8, 4).into_iter().map(|item| TextItem {
            y: item.y - 14.0 * 6.0,
            ..item
        }));
        assert!(stays(0..4, 4, &items));
    }

    #[test]
    fn two_columns_say_nothing() {
        assert!(stays(4..6, 2, &page(12, 2)));
        assert!(!stays(4..6, 3, &page(12, 3)));
    }

    #[test]
    fn columns_a_point_apart_are_columns() {
        let mut items = page(12, 3);
        for item in &mut items {
            item.width = if item.x == COLUMNS[0].0 { 87.0 } else { 69.0 };
        }
        assert!(!stays(4..6, 3, &items));
    }

    #[test]
    fn a_row_with_most_of_its_cells_empty_does_not_go_on() {
        let mut items = page(3, 4);
        for row in 3..9 {
            items.push(run(COLUMNS[0].0, baseline(row), COLUMNS[0].1));
        }
        assert!(stays(0..3, 4, &items));
    }

    #[test]
    fn a_subscript_is_in_the_row_of_its_letter() {
        // Each row has one, two points under the baseline and past its cell.
        let mut items = page(12, 4);
        for row in 0..12 {
            items.push(TextItem {
                height: 6.0,
                ..run(132.0, baseline(row) - 2.0, 4.0)
            });
        }
        let (_, hints) = without_false_tables(Vec::new(), vec![hint(4..6)], &items, 1);
        assert!(hints.is_empty());
    }

    #[test]
    fn a_table_without_text_is_left_as_it_is() {
        let empty = Table::new(vec![72.0], vec![600.0], vec![vec![String::new()]], Vec::new());
        let (tables, hints) = without_false_tables(vec![empty], vec![hint(20..22)], &page(3, 4), 1);
        assert_eq!((tables.len(), hints.len()), (1, 1));
    }
}
