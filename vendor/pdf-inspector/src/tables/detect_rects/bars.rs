//! Whether rectangles are the bars of a chart.
//!
//! This is asked of every cluster of rectangles on a page, and the cells of a
//! large sheet are one as well as a chart is. So rectangles of one breadth are
//! gone through once, a family of cells is known by its first two, and what
//! the search takes at most does not depend on the page.

use std::cell::{Cell, OnceCell};
use std::collections::HashSet;

use crate::types::TextItem;

/// How many looks at a rectangle or a run one cluster gets. A cluster that
/// spends them is taken for no chart.
const MOST_LOOKS: usize = 4_000_000;

/// A rectangle as a bar.
struct Bar {
    /// Where it stands, and how much room it takes there.
    position: f32,
    breadth: f32,
    /// Where it begins in the direction it points, and how far it goes.
    along: f32,
    length: f32,
}

/// Recognize filled vertical or horizontal bars whose geometry and labels are
/// data-driven rather than uniform table cells.
pub(super) fn has_chart_bar_signature(
    items: &[TextItem],
    group_rects: &[(f32, f32, f32, f32)],
    page: u32,
) -> bool {
    let looks = Cell::new(MOST_LOOKS);
    // Any number of numeric data labels is chart-like; a single run of
    // word text inside means a table cell.
    let answers: Vec<OnceCell<bool>> = group_rects.iter().map(|_| OnceCell::new()).collect();
    let numeric_or_empty = |index: usize| {
        *answers[index].get_or_init(|| {
            looks.set(looks.get().saturating_sub(items.len()));
            let (rx, ry, rw, rh) = group_rects[index];
            items
                .iter()
                .filter(|it| {
                    let cx = it.x + it.width / 2.0;
                    it.page == page && cx >= rx && cx <= rx + rw && it.y >= ry && it.y <= ry + rh
                })
                .all(|it| {
                    let t = it.text.trim();
                    let data = t
                        .chars()
                        .filter(|c| c.is_ascii_digit() || ",.%-".contains(*c))
                        .count();
                    t.is_empty() || data * 2 >= t.chars().count()
                })
        })
    };

    let vertical = |&(x, y, width, height): &(f32, f32, f32, f32)| Bar {
        position: x,
        breadth: width,
        along: y,
        length: height,
    };
    let horizontal = |&(x, y, width, height): &(f32, f32, f32, f32)| Bar {
        position: y,
        breadth: height,
        along: x,
        length: width,
    };
    let vertical: Vec<Bar> = group_rects.iter().map(vertical).collect();
    let horizontal: Vec<Bar> = group_rects.iter().map(horizontal).collect();
    has_bar_family(&vertical, numeric_or_empty, &looks)
        || has_bar_family(&horizontal, numeric_or_empty, &looks)
}

/// Bars: the dominant equal-width family, arranged in >=2 spaced columns
/// (inter-column gap >= half a bar width — table cell rects touch), with
/// data-driven height variation (checkbox/cell grids are uniform).
fn has_bar_family(
    bars: &[Bar],
    numeric_or_empty: impl Fn(usize) -> bool,
    looks: &Cell<usize>,
) -> bool {
    let look = |number: usize| {
        looks.set(looks.get().saturating_sub(number));
        looks.get() > 0
    };
    // The breadth is all that tells one rectangle's family from another's.
    let mut seen: HashSet<u32> = HashSet::new();
    for anchor in bars {
        let bw = anchor.breadth;
        if bw <= 0.0 || !seen.insert(bw.to_bits()) {
            continue;
        }
        if !look(bars.len()) {
            return false;
        }
        let family: Vec<usize> = (0..bars.len())
            .filter(|&index| {
                let bar = &bars[index];
                (bar.breadth - bw).abs() <= (bw * 0.1).max(2.0)
                    && bar.length > 0.0
                    && bar.length < bw * 20.0
            })
            .collect();
        if family.len() < 4 {
            continue;
        }
        // Distinct positions along the axis (bar columns). Two that are too
        // close to each other settle it.
        let mut positions: Vec<f32> = Vec::new();
        let spaced = family.iter().all(|&index| {
            let p = bars[index].position;
            if !look(positions.len()) {
                return false;
            }
            if positions.iter().any(|&q| (q - p).abs() <= 2.0) {
                return true;
            }
            let near = positions.iter().any(|&q| (q - p).abs() - bw < bw * 0.5);
            positions.push(p);
            !near
        });
        if !spaced || positions.len() < 2 {
            continue;
        }
        // Data-driven variation along the bar direction.
        let lengths = || family.iter().map(|&index| bars[index].length);
        let len_min = lengths().fold(f32::INFINITY, f32::min);
        let len_max = lengths().fold(f32::NEG_INFINITY, f32::max);
        if len_max < len_min * 1.3 {
            continue;
        }
        // Grid rows disguise as bars: a table's cell rects have same-y,
        // same-height partners in other columns (uniform row heights).
        // Chart segments start where the previous datum ended, so their
        // extents rarely pair up across positions.
        let mut matched = 0;
        let is_grid = family.iter().any(|&index| {
            let bar = &bars[index];
            let partner = family.iter().position(|&other| {
                let other = &bars[other];
                (other.position - bar.position).abs() > 2.0
                    && (other.along - bar.along).abs() <= 3.0
                    && (other.length - bar.length).abs() <= 3.0
            });
            matched += usize::from(partner.is_some());
            !look(partner.unwrap_or(family.len())) || matched * 5 >= family.len() * 3
        });
        if is_grid {
            continue;
        }
        let numeric = family
            .iter()
            .filter(|&&index| looks.get() > 0 && numeric_or_empty(index));
        if numeric.count() * 3 >= family.len() * 2 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ItemType, PdfRect};
    use crate::{to_markdown_from_items_with_rects, MarkdownOptions};

    type Rect = (f32, f32, f32, f32);

    fn make_item(x: f32, y: f32, text: &str) -> TextItem {
        TextItem {
            hull: None,
            text: text.to_string(),
            x,
            y,
            width: 4.0,
            height: 8.0,
            font_size: 8.0,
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

    /// The answer as the crate had it: every rectangle's family is gone
    /// through, and a rectangle is compared with all others in it.
    fn by_every_rectangle(items: &[TextItem], group_rects: &[Rect]) -> bool {
        let numeric_or_empty = |(rx, ry, rw, rh): Rect| {
            items
                .iter()
                .filter(|it| {
                    let cx = it.x + it.width / 2.0;
                    it.page == 1 && cx >= rx && cx <= rx + rw && it.y >= ry && it.y <= ry + rh
                })
                .all(|it| {
                    let t = it.text.trim();
                    let data = t
                        .chars()
                        .filter(|c| c.is_ascii_digit() || ",.%-".contains(*c))
                        .count();
                    t.is_empty() || data * 2 >= t.chars().count()
                })
        };
        type Side = fn(&Rect) -> f32;
        let bar_family = |pos: Side, breadth: Side, length: Side, along: Side| {
            group_rects.iter().any(|anchor| {
                let bw = breadth(anchor);
                if bw <= 0.0 {
                    return false;
                }
                let family: Vec<&Rect> = group_rects
                    .iter()
                    .filter(|r| {
                        (breadth(r) - bw).abs() <= (bw * 0.1).max(2.0)
                            && length(r) > 0.0
                            && length(r) < bw * 20.0
                    })
                    .collect();
                if family.len() < 4 {
                    return false;
                }
                let mut positions: Vec<f32> = Vec::new();
                for r in &family {
                    let p = pos(r);
                    if !positions.iter().any(|&q| (q - p).abs() <= 2.0) {
                        positions.push(p);
                    }
                }
                if positions.len() < 2 {
                    return false;
                }
                positions.sort_by(|a, b| a.total_cmp(b));
                let min_gap = positions
                    .windows(2)
                    .map(|w| w[1] - w[0] - bw)
                    .fold(f32::INFINITY, f32::min);
                if min_gap < bw * 0.5 {
                    return false;
                }
                let len_min = family.iter().map(|r| length(r)).fold(f32::INFINITY, f32::min);
                let len_max = family
                    .iter()
                    .map(|r| length(r))
                    .fold(f32::NEG_INFINITY, f32::max);
                if len_max < len_min * 1.3 {
                    return false;
                }
                let matched = family
                    .iter()
                    .filter(|r| {
                        family.iter().any(|s| {
                            (pos(s) - pos(r)).abs() > 2.0
                                && (along(s) - along(r)).abs() <= 3.0
                                && (length(s) - length(r)).abs() <= 3.0
                        })
                    })
                    .count();
                if matched * 5 >= family.len() * 3 {
                    return false;
                }
                family.iter().filter(|r| numeric_or_empty(***r)).count() * 3 >= family.len() * 2
            })
        };
        bar_family(|r| r.0, |r| r.2, |r| r.3, |r| r.1)
            || bar_family(|r| r.1, |r| r.3, |r| r.2, |r| r.0)
    }

    #[test]
    fn the_answer_is_what_going_through_every_rectangle_gives() {
        let mut numbers = Numbers(1);
        let mut charts = 0;
        for round in 0..20_000 {
            // Columns of rectangles, from touching to far apart, with one end
            // or none in line; some of them as broad as another, or nearly.
            let gap = numbers.below(30) as f32;
            let in_line = numbers.below(4) > 0;
            let breadths = 1 + numbers.below(3);
            let words = numbers.below(6);
            let mut rects: Vec<Rect> = Vec::new();
            let mut items = Vec::new();
            for column in 0..1 + numbers.below(7) {
                for _ in 0..1 + numbers.below(4) {
                    let breadth = 12.0 + (numbers.below(breadths) * 3) as f32;
                    let mut position = column as f32 * (12.0 + gap) + numbers.below(3) as f32;
                    let mut length = 6.0 + (numbers.below(12) * 5) as f32;
                    let along = if in_line { 50.0 } else { numbers.below(90) as f32 };
                    match numbers.below(400) {
                        0 => position = f32::NAN,
                        1 => position = f32::INFINITY,
                        2 => length = 0.0,
                        3 => length = f32::INFINITY,
                        _ => {}
                    }
                    let text = if numbers.below(6) < words { "name" } else { "12.5" };
                    if round % 2 == 0 {
                        rects.push((position, along, breadth, length));
                        items.push(make_item(position + 2.0, along + 2.0, text));
                    } else {
                        rects.push((along, position, length, breadth));
                        items.push(make_item(along + 2.0, position + 2.0, text));
                    }
                }
            }
            let expected = by_every_rectangle(&items, &rects);
            charts += usize::from(expected);
            assert_eq!(has_chart_bar_signature(&items, &rects, 1), expected, "{rects:?}");
        }
        assert!((2_000..18_000).contains(&charts), "{charts} are charts");
    }

    #[test]
    fn the_days_of_two_months_are_columns_unless_boxes_are_only_for_tables() {
        // Each day in a box of its own, with its letter above.
        let days = || (0..2u8).flat_map(|month| (1..=31u8).map(move |day| (month, day)));
        let place = |(month, day)| (90.0 + 12.0 * f32::from(day), 684.0 - 80.0 * f32::from(month));
        let items = days().flat_map(|at| {
            let ((x, y), day) = (place(at), at.1);
            let letter = ["S", "M", "T", "W", "T", "F", "S"][usize::from(day % 7)];
            [make_item(x, y + 20.0, letter), make_item(x, y, &day.to_string())]
        });
        let boxes: Vec<PdfRect> = days()
            .map(place)
            .map(|(x, y)| PdfRect { x: x - 2.0, y: y - 3.0, width: 11.0, height: 12.0, page: 1 })
            .collect();
        for rects_only_for_tables in [false, true] {
            let options = MarkdownOptions { rects_only_for_tables, ..Default::default() };
            let text = to_markdown_from_items_with_rects(items.clone().collect(), options, &boxes);
            assert_eq!(text.contains("|1|2|3|4|5|6|7|"), !rects_only_for_tables, "{text}");
        }
    }

    #[test]
    fn a_large_cluster_takes_no_look_at_every_rectangle_for_each() {
        // A sheet of cells, and bars that differ in breadth from each other
        // and hold a word each.
        let sheet: Vec<Rect> = (0..4_000)
            .map(|n| (30.0 * (n % 40) as f32, 10.0 * (n / 40) as f32, 30.0, 10.0))
            .collect();
        let bars: Vec<Rect> = (0..4_000)
            .map(|n| (20.0 * n as f32, 0.0, 10.0 + n as f32 / 4_000.0, 20.0 + (7 * n % 160) as f32))
            .collect();
        let words: Vec<TextItem> = bars.iter().map(|bar| make_item(bar.0 + 1.0, 5.0, "name")).collect();
        let started = std::time::Instant::now();
        assert!(!has_chart_bar_signature(&[], &sheet, 1));
        assert!(!has_chart_bar_signature(&words, &bars, 1));
        let took = started.elapsed();
        // A fraction of a second, where going through every rectangle for
        // each other one takes minutes.
        assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    }
}
