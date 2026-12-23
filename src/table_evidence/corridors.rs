// SPDX-License-Identifier: Apache-2.0

//! Corridors: gaps between runs that stay open down consecutive rows.

use super::rows::{GAP, Row, Run};
use super::share;

/// How far a corridor may reach past a row that does not have it, in font
/// sizes.
const REACH: f32 = 3.4;

/// The space between two runs of a row.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gap {
    pub(super) row: usize,
    pub(super) left: Run,
    pub(super) right: Run,
}

/// Gaps that share a stretch of the page's width down consecutive rows.
#[derive(Clone, Debug)]
pub(super) struct Corridor {
    pub(super) gaps: Vec<Gap>,
    /// How wide it stays, in font sizes.
    pub(super) width: f32,
}

/// A corridor with its gaps sorted by what they part.
pub(super) struct Scored {
    pub(super) corridor: Corridor,
    /// The gaps that can part cells, as indices into `corridor.gaps`.
    pub(super) counted: Vec<usize>,
    /// Gaps between two lines of prose: a gutter.
    pub(super) wide: usize,
    /// The largest share of right-hand runs that line up.
    pub(super) aligned: f32,
    /// Heights of the first and last counted gap.
    pub(super) top: f32,
    pub(super) bottom: f32,
}

/// The gaps of a list of rows, from the top down and from left to right.
struct GapList<'a> {
    rows: &'a [Row],
    gaps: Vec<Gap>,
    /// Where each row's gaps start in `gaps`, and one past the last row's.
    starts: Vec<usize>,
}

impl<'a> GapList<'a> {
    fn of(rows: &'a [Row]) -> Self {
        let mut gaps = Vec::new();
        let mut starts = Vec::with_capacity(rows.len() + 1);
        for (row, on) in rows.iter().enumerate() {
            starts.push(gaps.len());
            gaps.extend(on.runs.windows(2).map(|pair| Gap {
                row,
                left: pair[0],
                right: pair[1],
            }));
        }
        starts.push(gaps.len());
        Self { rows, gaps, starts }
    }

    /// Follow one gap down the page for as long as it stays open.
    fn follow(&self, used: &mut [bool], start: usize) -> Option<Corridor> {
        let Self { rows, gaps, starts } = self;
        let mut members = vec![start];
        let (mut from, mut to) = (gaps[start].left.x1, gaps[start].right.x0);
        let mut tail = gaps[start].row;
        for (row, below) in rows.iter().enumerate().skip(tail + 1) {
            let above = &rows[tail];
            let apart = above.y - below.y;
            // No row from here down is in reach, whatever it is set in.
            if apart > REACH * Row::LARGEST {
                break;
            }
            let (first, end) = (starts[row], starts[row + 1]);
            if first == end {
                continue;
            }
            if apart > REACH * above.size.max(below.size) {
                break;
            }
            // The gaps left of the corridor are passed over at once.
            let first = first + gaps[first..end].partition_point(|gap| gap.right.x0 < from - 1.0);
            let still_open = (first..end)
                .take_while(|next| gaps[*next].left.x1 <= to + 1.0)
                .find_map(|next| {
                    let gap = &gaps[next];
                    let (left, right) = (from.max(gap.left.x1), to.min(gap.right.x0));
                    // A printed rule is a boundary however little space is
                    // around it.
                    let needed = if gap.right.after_rule {
                        -1.0
                    } else {
                        0.5 * GAP * below.size
                    };
                    (!used[next] && right - left >= needed).then_some((next, left, right))
                });
            let Some((next, left, right)) = still_open else {
                continue;
            };
            // One row may run across it: a heading over part of the table.
            let across = rows[tail + 1..row]
                .iter()
                .filter(|row| row.covers(left, right))
                .count();
            if across > 1 {
                break;
            }
            (from, to) = (left, right);
            used[next] = true;
            members.push(next);
            tail = row;
        }
        (members.len() >= 2).then(|| Corridor {
            width: (to - from) / rows[gaps[start].row].size,
            gaps: members.into_iter().map(|member| gaps[member]).collect(),
        })
    }
}

/// The corridors that can part cells, from the top down.
pub(super) fn corridors(rows: &[Row], page_width: f32) -> Vec<Scored> {
    let list = GapList::of(rows);
    let mut used = vec![false; list.gaps.len()];
    let mut out = Vec::new();
    for start in 0..list.gaps.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        if let Some(scored) = list
            .follow(&mut used, start)
            .and_then(|corridor| score(corridor, rows, page_width))
        {
            out.push(scored);
        }
    }
    out.sort_by(|a, b| b.top.total_cmp(&a.top));
    out
}

/// Sort a corridor's gaps by what they part, and drop it when too few of
/// them can part cells.
fn score(corridor: Corridor, rows: &[Row], page_width: f32) -> Option<Scored> {
    let mut counted = Vec::new();
    let mut wide = 0;
    for (index, gap) in corridor.gaps.iter().enumerate() {
        if gap.left.is_prose(page_width) && gap.right.is_prose(page_width) {
            wide += 1;
            continue;
        }
        // A list's marker and its text.
        let listed = gap.left.is_marker() && gap.right.chars >= 12 && !gap.right.after_rule;
        if !listed {
            counted.push(index);
        }
    }
    if counted.len() < 2 {
        return None;
    }
    let edges = |edge: fn(&Run) -> f32| -> f32 {
        let mut values: Vec<f32> = counted
            .iter()
            .map(|index| edge(&corridor.gaps[*index].right))
            .collect();
        values.sort_by(f32::total_cmp);
        // The most values within 1.6 points of one of them.
        let best = values
            .iter()
            .map(|value| {
                values.partition_point(|other| *other <= value + 1.6)
                    - values.partition_point(|other| *other < value - 1.6)
            })
            .max()
            .unwrap_or(0);
        share(best, values.len())
    };
    let aligned = edges(|run| run.x0)
        .max(edges(|run| run.x1))
        .max(edges(Run::centre));
    let height = |index: usize| rows[corridor.gaps[index].row].y;
    let (top, bottom) = (height(counted[0]), height(counted[counted.len() - 1]));
    Some(Scored {
        corridor,
        counted,
        wide,
        aligned,
        top,
        bottom,
    })
}

/// Group corridors that overlap in height: the columns of one candidate.
pub(super) fn side_by_side(corridors: Vec<Scored>) -> Vec<Vec<Scored>> {
    let mut out: Vec<Vec<Scored>> = Vec::new();
    let mut bottom = f32::MAX;
    for corridor in corridors {
        match out.last_mut() {
            Some(group) if corridor.top >= bottom - 0.5 => {
                bottom = bottom.min(corridor.bottom);
                group.push(corridor);
            }
            _ => {
                bottom = corridor.bottom;
                out.push(vec![corridor]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use pdf_inspector::TextItem;

    use super::super::rows::rows_of;
    use super::super::tests::item;
    use super::*;

    #[test]
    fn a_gap_stays_open_past_one_row_across_it_and_not_past_two() {
        let mut items = Vec::new();
        for row in 0_u8..6 {
            let y = 700.0 - 12.0 * f32::from(row);
            items.push(item("Terrace", 72.0, y));
            items.push(item("128", 300.0, y));
        }
        let table = |items: &[TextItem]| -> usize {
            let texts: Vec<&TextItem> = items.iter().collect();
            corridors(&rows_of(&texts, &[]), 612.0).len()
        };
        assert_eq!(table(&items), 1);
        let across = "A heading that runs across the whole of the table's width";
        // Between the third row and the fourth, which stay 12 points apart.
        items.push(item(across, 72.0, 671.0));
        assert_eq!(table(&items), 1);
        items.push(item(across, 72.0, 667.0));
        assert_eq!(table(&items), 2);
    }

    #[test]
    fn a_gap_closes_where_the_text_stops_for_a_while() {
        // Three rows, a blank stretch, and three rows more.
        let found = |blank: f32| {
            let mut items = Vec::new();
            for row in 0_u8..6 {
                let y = 700.0 - 12.0 * f32::from(row) - if row < 3 { 0.0 } else { blank };
                items.push(item("Terrace", 72.0, y));
                items.push(item("128", 300.0, y));
            }
            let texts: Vec<&TextItem> = items.iter().collect();
            corridors(&rows_of(&texts, &[]), 612.0).len()
        };
        // The third row and the fourth are 33 points apart, then 35, and the
        // type is 10 points high.
        assert_eq!(found(21.0), 1);
        assert_eq!(found(23.0), 2);
    }
}
