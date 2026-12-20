//! Table data built from rows of cell text: every grid row holds
//! `num_cols` cells, and rows a detected grid lacks get the part of the
//! pipe block's extent that lies past the grid.

use crate::proto::ai::pipestream::document::v1 as doc;

/// Rows of cell text as a `TableData`, every cell one row by one column.
///
/// The first `header_rows` rows are column headers, and `bbox` answers
/// each cell's box by row and column.
pub(crate) fn grid_data(
    rows: &[&[String]],
    header_rows: usize,
    bbox: impl Fn(usize, usize) -> Option<doc::BoundingBox>,
) -> doc::TableData {
    let columns = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let mut cells = Vec::new();
    let mut grid = Vec::new();
    for (row_index, row) in rows.iter().enumerate() {
        let mut row_cells = Vec::new();
        for (column_index, text) in row.iter().enumerate() {
            let cell = doc::TableCell {
                bbox: bbox(row_index, column_index),
                row_span: 1,
                col_span: 1,
                start_row_offset_idx: i32::try_from(row_index).unwrap_or(i32::MAX),
                end_row_offset_idx: i32::try_from(row_index + 1).unwrap_or(i32::MAX),
                start_col_offset_idx: i32::try_from(column_index).unwrap_or(i32::MAX),
                end_col_offset_idx: i32::try_from(column_index + 1).unwrap_or(i32::MAX),
                text: text.clone(),
                column_header: row_index < header_rows,
                ..doc::TableCell::default()
            };
            row_cells.push(cell.clone());
            cells.push(cell);
        }
        // A row printed with fewer cells than the widest one still spans
        // every column: the positions it leaves open are empty cells, so
        // each grid row holds num_cols cells and every position has one.
        for column_index in row.len()..columns {
            let cell = doc::TableCell {
                bbox: bbox(row_index, column_index),
                row_span: 1,
                col_span: 1,
                start_row_offset_idx: i32::try_from(row_index).unwrap_or(i32::MAX),
                end_row_offset_idx: i32::try_from(row_index + 1).unwrap_or(i32::MAX),
                start_col_offset_idx: i32::try_from(column_index).unwrap_or(i32::MAX),
                end_col_offset_idx: i32::try_from(column_index + 1).unwrap_or(i32::MAX),
                column_header: row_index < header_rows,
                ..doc::TableCell::default()
            };
            row_cells.push(cell.clone());
            cells.push(cell);
        }
        grid.push(doc::TableRow { cells: row_cells });
    }
    doc::TableData {
        table_cells: cells,
        num_rows: i32::try_from(rows.len()).unwrap_or(i32::MAX),
        num_cols: i32::try_from(columns).unwrap_or(i32::MAX),
        grid,
        ..doc::TableData::default()
    }
}

/// A table of plain rows: no cell boxes, no header, one cell per pipe
/// cell, short rows filled out to the widest.
pub(crate) fn rows_data(rows: &[Vec<String>]) -> doc::TableData {
    let rows: Vec<&[String]> = rows.iter().map(Vec::as_slice).collect();
    grid_data(&rows, 0, |_, _| None)
}

/// Where the rows of a pipe block that its grid lacks sit: the part of the
/// block's extent above or below the grid's. A block that runs past the
/// grid on both sides, or a grid with no extent, leaves the block's own.
pub(crate) fn outside_extent(
    block: Option<doc::BoundingBox>,
    grid: Option<doc::BoundingBox>,
) -> Option<doc::BoundingBox> {
    let block = block?;
    let Some(grid) = grid else {
        return Some(block);
    };
    // Bottom-left origin: t is above b.
    let above = block.t > grid.t;
    let below = block.b < grid.b;
    match (above, below) {
        (true, false) => Some(doc::BoundingBox {
            b: grid.t.max(block.b),
            ..block
        }),
        (false, true) => Some(doc::BoundingBox {
            t: grid.b.min(block.t),
            ..block
        }),
        _ => Some(block),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_row_is_filled_out_to_the_widest() {
        let rows = vec![
            vec!["PASTP".to_owned(), "0.689".to_owned(), "0.767".to_owned()],
            vec!["kappa".to_owned(), "1".to_owned()],
        ];
        let data = rows_data(&rows);
        assert_eq!((data.num_rows, data.num_cols), (2, 3));
        assert_eq!(data.table_cells.len(), 6, "every position has a cell");
        let last = &data.grid[1].cells[2];
        assert_eq!(
            (
                last.start_row_offset_idx,
                last.start_col_offset_idx,
                last.text.as_str()
            ),
            (1, 2, ""),
            "the open position is an empty cell"
        );
        assert!(data.grid.iter().all(|row| row.cells.len() == 3));
    }

    #[test]
    fn rows_outside_a_grid_take_the_part_of_the_block_past_it() {
        let block = doc::BoundingBox {
            l: 100.0,
            t: 700.0,
            r: 500.0,
            b: 400.0,
            ..doc::BoundingBox::default()
        };
        let grid = doc::BoundingBox {
            l: 100.0,
            t: 700.0,
            r: 500.0,
            b: 520.0,
            ..doc::BoundingBox::default()
        };
        let below = outside_extent(Some(block.clone()), Some(grid.clone())).expect("a box");
        assert_eq!((below.t, below.b), (520.0, 400.0), "rows under the grid");
        let raised = doc::BoundingBox {
            t: 600.0,
            b: 400.0,
            ..grid
        };
        let above = outside_extent(Some(block.clone()), Some(raised)).expect("a box");
        assert_eq!((above.t, above.b), (700.0, 600.0), "rows over the grid");
        assert!(
            outside_extent(None, Some(block)).is_none(),
            "no block, no box"
        );
    }
}
