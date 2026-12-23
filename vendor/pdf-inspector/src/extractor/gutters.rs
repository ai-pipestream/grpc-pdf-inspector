//! What a page holds over every stretch of its width, and on either side of
//! every gutter in it.
//!
//! A wide page can have about as many gutters as it has runs, so each run is
//! looked at once and not once for every gutter.

use crate::text_utils::effective_width;
use crate::types::TextItem;

/// How many of `spans` lie over each of `bins` bins. A span reaches from its
/// first bin to the one before its second; one that ends before it begins
/// lies over none.
pub(super) fn coverage(spans: impl Iterator<Item = (usize, usize)>, bins: usize) -> Vec<u32> {
    // One more where a span begins and one less where it ends, added up from
    // the left.
    let mut changes = vec![0i32; bins + 1];
    for (start, end) in spans {
        if start < end {
            changes[start] += 1;
            changes[end] -= 1;
        }
    }
    let mut over = 0u32;
    changes[..bins]
        .iter()
        .map(|&change| {
            over = over.wrapping_add_signed(change);
            over
        })
        .collect()
}

/// What lies on one side of a gutter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Side {
    pub(super) items: usize,
    list_markers: usize,
    pub(super) y_min: f32,
    pub(super) y_max: f32,
}

impl Side {
    const NOTHING: Self = Self {
        items: 0,
        list_markers: 0,
        y_min: f32::INFINITY,
        y_max: f32::NEG_INFINITY,
    };

    fn of(item: &TextItem) -> Self {
        Self {
            items: 1,
            list_markers: usize::from(is_list_marker(item)),
            // An item without a height has no part in the extent.
            y_min: f32::INFINITY.min(item.y),
            y_max: f32::NEG_INFINITY.max(item.y),
        }
    }

    fn and(self, other: Self) -> Self {
        Self {
            items: self.items + other.items,
            list_markers: self.list_markers + other.list_markers,
            y_min: self.y_min.min(other.y_min),
            y_max: self.y_max.max(other.y_max),
        }
    }

    /// Whether this side consists predominantly of list-marker glyphs. A
    /// column of bullets on the left margin creates a spurious histogram
    /// valley between the bullet and the content. Treating it as a real
    /// column splits each list item's text across two "columns," so we
    /// reject these candidates.
    pub(super) fn is_list_marker_column(&self) -> bool {
        // Require ≥80% of items on this side to be standalone markers. A
        // handful of non-marker items (stray page numbers, footnote refs)
        // shouldn't defeat the check.
        self.items > 0 && self.list_markers as f32 / self.items as f32 >= 0.8
    }
}

/// Whether the item is one list-marker glyph (•, ●, ○, ◦, ▪, ▫, ◆, ◇, ■, □)
/// and nothing else.
fn is_list_marker(item: &TextItem) -> bool {
    const LIST_MARKERS: &[char] = &['•', '●', '○', '◦', '▪', '▫', '◆', '◇', '■', '□'];
    let mut chars = item.text.trim().chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => LIST_MARKERS.contains(&c),
        _ => false,
    }
}

/// What lies left and right of each of `gutters`, which ascend.
///
/// With `by_center` an item is on the side its midpoint is on (better for
/// justified text). Without, it is on the side its edges are on, and one that
/// reaches over a gutter is on neither.
pub(super) fn sides_of(
    gutters: &[f32],
    items: &[&TextItem],
    by_center: bool,
) -> Vec<(Side, Side)> {
    // `left[n]` holds the items left of gutter `n` and of all after it but of
    // none before it, `right[n]` those right of the first `n` and of no other.
    let mut left = vec![Side::NOTHING; gutters.len() + 1];
    let mut right = left.clone();
    for item in items {
        let width = effective_width(item);
        // Both comparisons fail for an item with no place, which is then on
        // no side of any gutter.
        let (is_left, is_right): (usize, usize) = if by_center {
            let center = item.x + width / 2.0;
            (
                gutters.partition_point(|&gutter| !(center <= gutter)),
                gutters.partition_point(|&gutter| center > gutter),
            )
        } else {
            (
                gutters.partition_point(|&gutter| !(item.x + width <= gutter)),
                gutters.partition_point(|&gutter| item.x >= gutter),
            )
        };
        let one = Side::of(item);
        left[is_left] = left[is_left].and(one);
        right[is_right] = right[is_right].and(one);
    }
    for n in 1..gutters.len() {
        left[n] = left[n].and(left[n - 1]);
    }
    for n in (1..gutters.len()).rev() {
        right[n] = right[n].and(right[n + 1]);
    }
    left.into_iter().zip(right.into_iter().skip(1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extractor::detect_columns;
    use crate::types::ItemType;

    fn make_item(x: f32, y: f32, width: f32, text: &str) -> TextItem {
        TextItem {
            hull: None,
            text: text.to_string(),
            x,
            y,
            width,
            height: 12.0,
            font_size: 12.0,
            font: String::new(),
            font_tag: String::new(),
            page: 1,
            is_bold: false,
            is_italic: false,
            is_underline: false,
            is_strikeout: false,
            item_type: ItemType::Text,
            mcid: None,
        }
    }

    /// Numbers that look random and are the same on every run.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (self.0 >> 33) % limit
        }
    }

    #[test]
    fn coverage_is_what_counting_every_bin_gives() {
        let mut numbers = Numbers(1);
        for _ in 0..200 {
            let bins = 1 + numbers.below(40) as usize;
            let spans: Vec<(usize, usize)> = (0..numbers.below(30))
                .map(|_| {
                    (
                        numbers.below(bins as u64 + 1) as usize,
                        numbers.below(bins as u64 + 1) as usize,
                    )
                })
                .collect();
            let counted: Vec<u32> = (0..bins)
                .map(|bin| {
                    spans
                        .iter()
                        .filter(|(start, end)| *start <= bin && bin < *end)
                        .count() as u32
                })
                .collect();
            assert_eq!(coverage(spans.iter().copied(), bins), counted);
        }
    }

    /// The sides of one gutter, looking at every item for it.
    fn sides_by_looking(gutter: f32, items: &[&TextItem], by_center: bool) -> (Side, Side) {
        let all = |keep: &dyn Fn(&TextItem) -> bool| {
            let kept: Vec<&TextItem> = items.iter().copied().filter(|i| keep(i)).collect();
            Side {
                items: kept.len(),
                list_markers: kept.iter().filter(|i| is_list_marker(i)).count(),
                y_min: kept.iter().map(|i| i.y).fold(f32::INFINITY, f32::min),
                y_max: kept.iter().map(|i| i.y).fold(f32::NEG_INFINITY, f32::max),
            }
        };
        if by_center {
            (
                all(&|i| i.x + effective_width(i) / 2.0 <= gutter),
                all(&|i| i.x + effective_width(i) / 2.0 > gutter),
            )
        } else {
            (
                all(&|i| i.x + effective_width(i) <= gutter),
                all(&|i| i.x >= gutter),
            )
        }
    }

    #[test]
    fn the_sides_of_every_gutter_are_what_looking_at_every_item_gives() {
        let mut numbers = Numbers(2);
        for _ in 0..300 {
            // Coarse places, so that items often end or begin on a gutter.
            let mut place = |limit: u64| match numbers.below(60) {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                _ => numbers.below(limit) as f32 * 0.5,
            };
            let items: Vec<TextItem> = (0..40)
                .map(|n| {
                    let text = if n % 3 == 0 { " • " } else { "word" };
                    make_item(place(200), place(300), place(60), text)
                })
                .collect();
            let refs: Vec<&TextItem> = items.iter().collect();
            let mut gutters: Vec<f32> = (0..numbers.below(12))
                .map(|_| numbers.below(220) as f32 * 0.5)
                .collect();
            gutters.sort_by(f32::total_cmp);
            for by_center in [true, false] {
                let looked: Vec<(Side, Side)> = gutters
                    .iter()
                    .map(|&gutter| sides_by_looking(gutter, &refs, by_center))
                    .collect();
                assert_eq!(sides_of(&gutters, &refs, by_center), looked);
            }
        }
    }

    #[test]
    fn a_page_of_many_gutters_takes_no_look_at_every_run_for_each() {
        // 150,000 runs with 1,499 gutters between them.
        let items: Vec<TextItem> = (0..150_000)
            .map(|n| make_item(80.0 * (n / 100) as f32, 18.0 * (n % 100) as f32, 55.0, "ab"))
            .collect();
        let started = std::time::Instant::now();
        assert_eq!(detect_columns(&items, 1, false).len(), 4);
        let took = started.elapsed();
        // Under a second. A look at every run for each gutter takes over half
        // a minute.
        assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    }

    #[test]
    fn is_list_marker_column_detects_bullets() {
        let items: Vec<TextItem> = (0..4)
            .map(|row| make_item(90.0, 100.0 + row as f32 * 14.0, 6.0, "●"))
            .collect();
        let refs: Vec<&TextItem> = items.iter().collect();
        let (left, right) = sides_of(&[200.0], &refs, true)[0];
        assert!(left.is_list_marker_column());
        assert!(!right.is_list_marker_column(), "nothing is no column");
    }

    #[test]
    fn is_list_marker_column_rejects_prose() {
        let items: Vec<TextItem> = [
            "Regular prose line",
            "Another sentence",
            "Third line",
            "Fourth line",
        ]
        .iter()
        .enumerate()
        .map(|(row, text)| make_item(30.0, 100.0 + row as f32 * 14.0, 110.0, text))
        .collect();
        let refs: Vec<&TextItem> = items.iter().collect();
        assert!(!sides_of(&[200.0], &refs, true)[0].0.is_list_marker_column());
    }
}
