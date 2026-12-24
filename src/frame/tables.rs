// SPDX-License-Identifier: Apache-2.0

//! A page's tables, on the page a reader sees.

use std::cmp::Ordering;

use super::PageFrame;
use crate::proto::v1 as pb;

impl PageFrame {
    /// Move a page's grids onto the displayed page: their extents, their
    /// column edges, their row edges and their cells.
    ///
    /// The wire's lists are the contract's: `column_boundaries` says where
    /// each column starts, ascending, the last column closed by the
    /// extent's right edge; `row_boundaries` says where each row's band
    /// ends at the bottom, descending, the first row closed by the
    /// extent's top. Neither is a bare list of lines: a turn that mirrors
    /// an axis makes a start edge an end edge, and a quarter turn makes a
    /// column edge a row edge. So each column and each row is taken as
    /// the band between two edges in the frame the grid was read in, each
    /// cell as the crossing of its column's band and its row's, every edge
    /// is placed, and the lists and the cells are rebuilt from where the
    /// bands lie on the displayed page.
    ///
    /// On a page the library read sideways whose text reads down the
    /// sheet, its frame is a half turn from the way the text reads: the
    /// text runs towards smaller x in that frame, so a column's start is
    /// the far end of its glyphs and its band reaches back to the previous
    /// start, and a row's bottom is its top. The bands are cut that way
    /// there. It is the text's direction that decides this, not the
    /// page's `/Rotate`: a table turned clockwise on a portrait page reads
    /// down with no `/Rotate` at all, and text reading up stays in step
    /// with the frame whichever way the page is shown.
    ///
    /// Where the page draws the lines of a table, its cells come with their
    /// boxes, and there is nothing to cut ([`Self::place_drawn`]).
    pub fn place_tables(&self, tables: &mut pb::PageTables) {
        let reversed = self.reads_down;
        for table in &mut tables.tables {
            if table.rows.iter().any(|row| !row.boxes.is_empty()) {
                self.place_drawn(table);
                continue;
            }
            let extent = table.bbox;
            let starts = table.column_boundaries.clone();
            let bottoms = table.row_boundaries.clone();
            // The edges closing the last column and the first row (the
            // first column and the last row on a reversed page): the
            // extent's, unless the list already reaches past it (a ruled
            // table reports its outer rule as one more edge, and the
            // extent is measured from the runs inside it).
            let far_x = extent
                .as_ref()
                .map(|rect| rect.x + rect.width)
                .into_iter()
                .chain(starts.last().copied())
                .reduce(f64::max);
            let far_y = extent
                .as_ref()
                .map(|rect| rect.y + rect.height)
                .into_iter()
                .chain(bottoms.first().copied())
                .reduce(f64::max);
            let near_x = extent
                .as_ref()
                .map(|rect| rect.x)
                .into_iter()
                .chain(starts.first().copied())
                .reduce(f64::min);
            let near_y = extent
                .as_ref()
                .map(|rect| rect.y)
                .into_iter()
                .chain(bottoms.last().copied())
                .reduce(f64::min);
            let column_band = |index: usize| -> Option<(f64, f64)> {
                let start = *starts.get(index)?;
                let other = if reversed {
                    index
                        .checked_sub(1)
                        .and_then(|previous| starts.get(previous).copied())
                        .or(near_x)
                } else {
                    starts.get(index + 1).copied().or(far_x)
                };
                Some((start, other.unwrap_or(start)))
            };
            let row_band = |index: usize| -> Option<(f64, f64)> {
                let bottom = *bottoms.get(index)?;
                let other = if reversed {
                    bottoms.get(index + 1).copied().or(near_y)
                } else {
                    index
                        .checked_sub(1)
                        .and_then(|previous| bottoms.get(previous).copied())
                        .or(far_y)
                };
                Some((bottom, other.unwrap_or(bottom)))
            };
            // A list that already names its outer edge (a ruled table's)
            // is a list of fences, and every fence is kept: both ends of
            // every band go in, so a mirrored axis keeps the far fence.
            let fences_x = !reversed
                && far_x.is_some_and(|far| starts.last().is_some_and(|last| *last >= far - 1e-6));
            let fences_y = !reversed
                && far_y
                    .is_some_and(|far| bottoms.first().is_some_and(|first| *first >= far - 1e-6));
            let mut columns: Vec<f64> = Vec::new();
            let mut rows: Vec<f64> = Vec::new();
            let mut land = |near: Edge, far: Edge, fences: bool| {
                let (axis, a) = self.place_edge(near);
                let (_, b) = self.place_edge(far);
                let list = match axis {
                    Axis::Column => &mut columns,
                    Axis::Row => &mut rows,
                };
                list.push(a.min(b));
                if fences {
                    list.push(a.max(b));
                }
            };
            for index in 0..starts.len() {
                let (a, b) = column_band(index).expect("an index of the list");
                land(Edge::X(a), Edge::X(b), fences_x);
            }
            for index in 0..bottoms.len() {
                let (a, b) = row_band(index).expect("an index of the list");
                land(Edge::Y(a), Edge::Y(b), fences_y);
            }
            table.column_boundaries = in_order(columns, f64::total_cmp);
            table.row_boundaries = in_order(rows, |a, b| b.total_cmp(a));
            // Each cell is the crossing of its bands, cut in the frame the
            // grid was read in and placed with it, so it keeps its text
            // whichever way the page is shown. A table with no extent
            // places no cells.
            for (row_index, row) in table.rows.iter_mut().enumerate() {
                row.boxes = if extent.is_some() {
                    (0..row.cells.len())
                        .filter_map(|column| {
                            let (x0, x1) = column_band(column)?;
                            let (y0, y1) = row_band(row_index)?;
                            Some(self.place_rect(&pb::Rect {
                                x: x0.min(x1),
                                y: y0.min(y1),
                                width: (x1 - x0).abs(),
                                height: (y1 - y0).abs(),
                            }))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
            }
            if let Some(rect) = table.bbox.as_mut() {
                *rect = self.place_rect(rect);
            }
        }
    }

    /// Move a grid whose cells have their boxes. Its edges are the sides of
    /// those, all of them for the columns, and for the rows all but the one
    /// on top: that is for the boxes of the first row to say.
    fn place_drawn(&self, table: &mut pb::TableRegion) {
        let (mut columns, mut rows) = (Vec::new(), Vec::new());
        for cell in table.rows.iter_mut().flat_map(|row| &mut row.boxes) {
            for side in [
                Edge::X(cell.x),
                Edge::X(cell.x + cell.width),
                Edge::Y(cell.y),
                Edge::Y(cell.y + cell.height),
            ] {
                match self.place_edge(side) {
                    (Axis::Column, place) => columns.push(place),
                    (Axis::Row, place) => rows.push(place),
                }
            }
            *cell = self.place_rect(cell);
        }
        table.column_boundaries = in_order(columns, f64::total_cmp);
        table.row_boundaries = in_order(rows, |a, b| b.total_cmp(a)).split_off(1);
        if let Some(rect) = table.bbox.as_mut() {
            *rect = self.place_rect(rect);
        }
    }

    /// Where a line of constant x or y in the library's frame lands: on
    /// which displayed axis (a column edge is a line of constant displayed
    /// x, a row edge of constant displayed y) and at what value.
    fn place_edge(&self, edge: Edge) -> (Axis, f64) {
        // In user space the line is X = c or Y = c.
        let (vertical, c) = match (edge, self.turned) {
            (Edge::X(c), false) => (true, c),
            (Edge::Y(c), false) => (false, c),
            // The library's x is the user-space Y, its y the negated X.
            (Edge::X(c), true) => (false, c),
            (Edge::Y(c), true) => (true, -c),
        };
        let [x0, y0, x1, y1] = self.crop;
        let quarter = self.rotation == 90 || self.rotation == 270;
        let value = match (vertical, self.rotation) {
            (true, 90) => x1 - c,
            (true, 180) => x1 - c,
            (true, 270) => c - x0,
            (true, _) => c - x0,
            (false, 90) => c - y0,
            (false, 180) => y1 - c,
            (false, 270) => y1 - c,
            (false, _) => c - y0,
        };
        let axis = if vertical != quarter {
            Axis::Column
        } else {
            Axis::Row
        };
        (axis, value)
    }
}

/// A line of constant x or y in the library's frame.
#[derive(Clone, Copy)]
enum Edge {
    X(f64),
    Y(f64),
}

/// The displayed axis an edge lies across.
#[derive(Clone, Copy)]
enum Axis {
    Column,
    Row,
}

/// `edges` in this order, each once.
fn in_order(mut edges: Vec<f64>, order: impl Fn(&f64, &f64) -> Ordering) -> Vec<f64> {
    edges.sort_by(order);
    edges.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    edges
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LETTER, close, frame};
    use super::*;

    #[test]
    fn a_grid_moves_with_its_edges() {
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![pb::TableRegion {
                bbox: Some(pb::Rect {
                    x: 100.0,
                    y: -300.0,
                    width: 200.0,
                    height: 100.0,
                }),
                column_boundaries: vec![100.0, 200.0],
                row_boundaries: vec![-220.0, -260.0],
                ..Default::default()
            }],
        };
        frame(90, LETTER, true).place_tables(&mut tables);
        let table = &tables.tables[0];
        assert!(close(
            table.bbox.as_ref().expect("a box"),
            100.0,
            312.0,
            200.0,
            100.0
        ));
        assert_eq!(table.column_boundaries, [100.0, 200.0]);
        assert_eq!(table.row_boundaries, [392.0, 352.0]);
    }

    #[test]
    fn a_grid_drawn_upright_on_a_turned_sheet_exchanges_its_edges() {
        // A table drawn upright in user space on a /Rotate 90 page: its
        // column edges (constant X) are shown as rows, its row edges as
        // columns.
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![pb::TableRegion {
                bbox: Some(pb::Rect {
                    x: 100.0,
                    y: 500.0,
                    width: 200.0,
                    height: 100.0,
                }),
                column_boundaries: vec![100.0, 200.0],
                row_boundaries: vec![550.0, 500.0],
                ..Default::default()
            }],
        };
        frame(90, LETTER, false).place_tables(&mut tables);
        let table = &tables.tables[0];
        assert!(close(
            table.bbox.as_ref().expect("a box"),
            500.0,
            312.0,
            100.0,
            200.0
        ));
        // The row bands 550..600 and 500..550 lie across displayed x and
        // start at 500 and 550; the column bands 100..200 and 200..300 lie
        // across displayed y as 412..512 and 312..412, ending at 412 and
        // 312. Each list keeps the contract's order and meaning, so a
        // consumer closing the last column with the extent's right edge
        // (600) and the first row with its top (512) gets every cell.
        assert_eq!(table.column_boundaries, [500.0, 550.0]);
        assert_eq!(table.row_boundaries, [412.0, 312.0]);
    }

    #[test]
    fn a_turned_grid_shown_anticlockwise_keeps_its_columns_ascending() {
        // The library's frame for text reading down a /Rotate 270 page is a
        // half turn from the shown page, so a column's start edge becomes
        // its end edge.
        // Columns starting at 100 and 200 in an extent reaching 300 are
        // shown as bands 592..692 and 492..592: starts 492 and 592, with
        // the extent's right edge (692) closing the last.
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![pb::TableRegion {
                bbox: Some(pb::Rect {
                    x: 100.0,
                    y: -300.0,
                    width: 200.0,
                    height: 100.0,
                }),
                column_boundaries: vec![200.0, 300.0],
                row_boundaries: vec![-220.0, -260.0],
                rows: vec![pb::TableCells {
                    cells: vec!["a".to_owned(), "b".to_owned()],
                    boxes: Vec::new(),
                }],
                ..Default::default()
            }],
        };
        frame(270, LETTER, true)
            .reading_down(true)
            .place_tables(&mut tables);
        let table = &tables.tables[0];
        let rect = table.bbox.as_ref().expect("a box");
        assert!(close(rect, 492.0, 200.0, 200.0, 100.0), "{rect:?}");
        // The frame is a half turn from the page: a column's start (200,
        // 300) is the far end of its glyphs, so the bands are 100..200 and
        // 200..300, shown as 592..692 and 492..592.
        assert_eq!(table.column_boundaries, [492.0, 592.0]);
        // Rows ending at -220 and -260 are the tops of bands reaching to
        // the next bottom (-260) and the extent's bottom (-300): user
        // space x 220..260 and 260..300, shown as y 220..260 and 260..300,
        // descending bottoms 260 and 220.
        assert_eq!(table.row_boundaries, [260.0, 220.0]);
        let boxes = &table.rows[0].boxes;
        assert!(close(&boxes[0], 592.0, 220.0, 100.0, 40.0), "{boxes:?}");
        assert!(close(&boxes[1], 492.0, 220.0, 100.0, 40.0), "{boxes:?}");
    }

    #[test]
    fn an_upside_down_grid_rebuilds_both_lists_from_the_far_edges() {
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![pb::TableRegion {
                bbox: Some(pb::Rect {
                    x: 100.0,
                    y: 500.0,
                    width: 200.0,
                    height: 100.0,
                }),
                column_boundaries: vec![100.0, 200.0],
                row_boundaries: vec![550.0, 500.0],
                ..Default::default()
            }],
        };
        frame(180, LETTER, false).place_tables(&mut tables);
        let table = &tables.tables[0];
        let rect = table.bbox.as_ref().expect("a box");
        assert!(close(rect, 312.0, 192.0, 200.0, 100.0), "{rect:?}");
        assert_eq!(table.column_boundaries, [312.0, 412.0]);
        assert_eq!(table.row_boundaries, [242.0, 192.0]);
    }

    #[test]
    fn a_ruled_grid_keeps_its_outer_fence_when_mirrored() {
        // A ruled table names its outer edges: three fences for two
        // columns, three for two rows. Upside down, every fence is still
        // there, mirrored.
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![pb::TableRegion {
                bbox: Some(pb::Rect {
                    x: 100.0,
                    y: 500.0,
                    width: 200.0,
                    height: 100.0,
                }),
                column_boundaries: vec![100.0, 200.0, 300.0],
                row_boundaries: vec![550.0, 500.0],
                rows: vec![pb::TableCells {
                    cells: vec!["a".to_owned(), "b".to_owned()],
                    boxes: Vec::new(),
                }],
                ..Default::default()
            }],
        };
        frame(180, LETTER, false).place_tables(&mut tables);
        let table = &tables.tables[0];
        assert_eq!(table.column_boundaries, [312.0, 412.0, 512.0]);
        assert_eq!(table.row_boundaries, [242.0, 192.0]);
        // The cells turn with their text: the first cell, top left as
        // read, is bottom right as shown.
        let boxes = &table.rows[0].boxes;
        assert!(close(&boxes[0], 412.0, 192.0, 100.0, 50.0), "{boxes:?}");
        assert!(close(&boxes[1], 312.0, 192.0, 100.0, 50.0), "{boxes:?}");
    }

    /// A box with its corner at `x`, `y`.
    fn drawn_at(x: f64, y: f64, width: f64, height: f64) -> pb::Rect {
        pb::Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Two rows of two cells whose boxes are drawn, no two sides alike. The
    /// text fills less than the grid.
    fn drawn_grid() -> pb::TableRegion {
        let row = |y: f64, height: f64| pb::TableCells {
            cells: vec!["a".to_owned(), "b".to_owned()],
            boxes: vec![
                drawn_at(100.0, y, 80.0, height),
                drawn_at(180.0, y, 120.0, height),
            ],
        };
        pb::TableRegion {
            bbox: Some(drawn_at(110.0, 520.0, 150.0, 60.0)),
            column_boundaries: vec![100.0, 180.0, 300.0],
            row_boundaries: vec![570.0, 500.0],
            rows: vec![row(570.0, 30.0), row(500.0, 70.0)],
            ..Default::default()
        }
    }

    #[test]
    fn a_drawn_grid_is_where_its_boxes_are_shown() {
        // Rotation, the edges of the columns, the bottoms of the rows, and
        // where the first cell and the last one are shown.
        type Shown = (u32, [f64; 3], [f64; 2], [f64; 4], [f64; 4]);
        let shown: [Shown; 4] = [
            (
                0,
                [100.0, 180.0, 300.0],
                [570.0, 500.0],
                [100.0, 570.0, 80.0, 30.0],
                [180.0, 500.0, 120.0, 70.0],
            ),
            (
                90,
                [500.0, 570.0, 600.0],
                [432.0, 312.0],
                [570.0, 432.0, 30.0, 80.0],
                [500.0, 312.0, 70.0, 120.0],
            ),
            (
                180,
                [312.0, 432.0, 512.0],
                [222.0, 192.0],
                [432.0, 192.0, 80.0, 30.0],
                [312.0, 222.0, 120.0, 70.0],
            ),
            (
                270,
                [192.0, 222.0, 292.0],
                [180.0, 100.0],
                [192.0, 100.0, 30.0, 80.0],
                [222.0, 180.0, 70.0, 120.0],
            ),
        ];
        for (rotation, columns, rows, first, last) in shown {
            // Which way the text runs is no matter: the boxes say it all.
            for down in [false, true] {
                let mut tables = pb::PageTables {
                    page_no: 1,
                    tables: vec![drawn_grid()],
                };
                frame(rotation, LETTER, false)
                    .reading_down(down)
                    .place_tables(&mut tables);
                let table = &tables.tables[0];
                assert_eq!(table.column_boundaries, columns, "{rotation}");
                assert_eq!(table.row_boundaries, rows, "{rotation}");
                for (cell, [x, y, width, height]) in [
                    (&table.rows[0].boxes[0], first),
                    (&table.rows[1].boxes[1], last),
                ] {
                    assert!(close(cell, x, y, width, height), "{rotation}: {cell:?}");
                }
            }
        }
    }

    #[test]
    fn a_drawn_grid_read_sideways_is_where_its_boxes_are_shown() {
        // The same grid in the library's frame of a page it read sideways:
        // its x is the way up the sheet, its y the way back to the left.
        let mut grid = drawn_grid();
        for cell in grid.rows.iter_mut().flat_map(|row| &mut row.boxes) {
            cell.y -= 700.0;
        }
        grid.bbox = Some(drawn_at(110.0, -180.0, 150.0, 60.0));
        let mut tables = pb::PageTables {
            page_no: 1,
            tables: vec![grid],
        };
        frame(90, LETTER, true).place_tables(&mut tables);
        let table = &tables.tables[0];
        assert_eq!(table.column_boundaries, [100.0, 180.0, 300.0]);
        assert_eq!(table.row_boundaries, [482.0, 412.0]);
        let extent = table.bbox.as_ref().expect("a box");
        assert!(close(extent, 110.0, 432.0, 150.0, 60.0), "{extent:?}");
        let boxes = [&table.rows[0].boxes[0], &table.rows[1].boxes[1]];
        assert!(close(boxes[0], 100.0, 482.0, 80.0, 30.0), "{boxes:?}");
        assert!(close(boxes[1], 180.0, 412.0, 120.0, 70.0), "{boxes:?}");
    }
}
