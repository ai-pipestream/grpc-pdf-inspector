//! The lines between the cells of a table whose boxes show only the rows.
//!
//! Where its columns are is read off the text, and a run belongs to the column
//! its middle is in. The lines used for that are half way between the places
//! where the text of two columns begins. A long run reaches past them, so they
//! are no sides for its cell.

use crate::tables::Table;
use crate::types::TextItem;

/// A table with columns that only the text shows. Its runs were put between
/// the lines `x`, from left to right, and `y`, from the top down.
pub(super) fn table_of_text_columns(
    items: &[TextItem],
    x: Vec<f32>,
    y: Vec<f32>,
    cells: Vec<Vec<String>>,
    item_indices: Vec<usize>,
) -> Table {
    let beside = beside_text(items, &x, &item_indices);
    Table::between(x, y.clone(), cells, item_indices).with_edges(beside, y)
}

/// The lines `x` moved into the middle of the room that the runs `claimed`
/// leave between two columns. A line stays where they leave none.
pub(super) fn beside_text(items: &[TextItem], x: &[f32], claimed: &[usize]) -> Vec<f32> {
    let inner = 1..x.len().saturating_sub(1);
    // How far the text of each column goes to the left and to the right.
    let mut reach = vec![(f32::MAX, f32::MIN); x.len()];
    for item in claimed.iter().filter_map(|&index| items.get(index)) {
        let (left, right) = (item.x, item.x + item.width);
        let column = x[inner.clone()].partition_point(|line| *line < (left + right) / 2.0);
        reach[column].0 = reach[column].0.min(left);
        reach[column].1 = reach[column].1.max(right);
    }
    let mut lines = x.to_vec();
    for line in inner {
        let (end, start) = (reach[line - 1].1, reach[line].0);
        if end > f32::MIN && start < f32::MAX && end <= start {
            lines[line] = (end + start) / 2.0;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    //! Each way to a table from rectangles, with cells of uneven sizes whose
    //! text stands near one corner: what a table says of its lines has to hold
    //! it.

    use super::super::*;
    use super::beside_text;
    use crate::tables::TableEdges;
    use crate::types::ItemType;

    /// The lines around the columns of a page's table, and around its rows. No
    /// two rows are of one height, so none can stand for the next.
    const X: [f32; 4] = [60.0, 130.0, 290.0, 500.0];
    const Y: [f32; 8] = [700.0, 660.0, 648.0, 604.0, 590.0, 536.0, 512.0, 480.0];

    type Box = (f32, f32, f32, f32);

    /// The text of a cell, just below its top line.
    fn words(row: usize, left: f32, top: f32) -> TextItem {
        TextItem { hull: None,
            text: format!("{row}x{left}"),
            x: left + 4.0,
            y: top - 10.0,
            width: 36.0,
            height: 8.0,
            font: "F1".into(),
            font_tag: String::new(),
            font_size: 8.0,
            page: 1,
            is_bold: false,
            is_italic: false,
            is_underline: false,
            is_strikeout: false,
            item_type: ItemType::Text,
            mcid: None,
        }
    }

    /// One cell between each two of the lines `x` in every row between `Y`.
    fn cells(x: &[f32]) -> Vec<Box> {
        let rows = Y.windows(2);
        rows.flat_map(|y| x.windows(2).map(|x| (x[0], y[1], x[1] - x[0], y[0] - y[1]))).collect()
    }

    /// The text of a table with columns that begin at `x`, row by row.
    fn text(x: &[f32]) -> Vec<TextItem> {
        let rows = Y[..Y.len() - 1].iter().enumerate();
        rows.flat_map(|(row, top)| x.iter().map(move |left| words(row, *left, *top))).collect()
    }

    /// The lines of `table`, from left to right and from the top down, after a
    /// look at each of `items`: it has to stand between those of its cell.
    fn lines(table: Table, items: &[TextItem]) -> (Vec<f32>, Vec<f32>) {
        let TableEdges { x, y } = table.edges.expect("its lines");
        assert_eq!((y.len(), x.len()), (table.cells.len() + 1, table.cells[0].len() + 1));
        let mut found = 0;
        for (row, cells) in table.cells.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                for item in items.iter().filter(|item| cell.contains(&item.text)) {
                    found += 1;
                    assert!(x[column] <= item.x && item.x + item.width <= x[column + 1], "{}", item.text);
                    assert!(y[row + 1] <= item.y && item.y + item.height <= y[row], "{}", item.text);
                }
            }
        }
        assert_eq!(found, items.len(), "every text is in one cell");
        (x, y)
    }

    fn page_rects(boxes: &[Box]) -> Vec<PdfRect> {
        boxes.iter().map(|&(x, y, width, height)| PdfRect { x, y, width, height, page: 1 }).collect()
    }

    /// The only table of a page with these boxes.
    fn only_table(items: &[TextItem], boxes: &[Box]) -> Table {
        let mut tables = detect_tables_from_rects(items, &page_rects(boxes), 1).0;
        assert_eq!(tables.len(), 1);
        tables.remove(0)
    }

    #[test]
    fn a_grid_of_boxes() {
        let items = text(&X[..3]);
        assert_eq!(lines(only_table(&items, &cells(&X)), &items), (X.to_vec(), Y.to_vec()));
    }

    #[test]
    fn a_grid_without_its_empty_outer_columns() {
        let boxes = cells(&[40.0, 60.0, 130.0, 290.0, 500.0, 530.0]);
        let items = text(&X[..3]);
        assert_eq!(lines(only_table(&items, &boxes), &items), (X.to_vec(), Y.to_vec()));
    }

    #[test]
    fn bands_behind_the_rows() {
        let bands = cells(&[60.0, 500.0]);
        let items = text(&X[..3]);
        let table = detect_row_stripe_table(&items, &bands, 1).expect("a table");
        assert_eq!(lines(table, &items).1, Y);
    }

    #[test]
    fn boxes_that_show_the_rows_alone() {
        let items = text(&X[..3]);
        let bands = cells(&[60.0, 500.0]);
        let table = detect_row_stripe_table_from_cell_rects(&items, &bands, 1).expect("a table");
        assert_eq!(lines(table, &items).1, Y);
        let table = detect_merged_cluster_table(&items, &cells(&X), 1).expect("a table");
        assert_eq!(lines(table, &items).1, Y);
    }

    #[test]
    fn a_head_of_boxes_over_rows_without_any() {
        // The head is filled and framed, and one frame goes round the body: the
        // rows are where the text is.
        let head = X.windows(2).map(|x| (x[0], 680.0, x[1] - x[0], 20.0));
        let mut boxes: Vec<Box> = head.clone().chain(head).collect();
        boxes.push((60.0, 480.0, 440.0, 200.0));
        let tops = [698.0, 670.0, 650.0, 618.0, 598.0, 560.0];
        let rows = tops.iter().enumerate();
        let items: Vec<TextItem> =
            rows.flat_map(|(row, top)| X[..3].iter().map(move |left| words(row, *left, *top))).collect();
        let table = detect_row_stripe_table_from_cell_rects(&items, &boxes, 1).expect("a table");
        assert_eq!(lines(table, &items).0, X);
    }

    #[test]
    fn a_stack_of_boxes_with_gaps() {
        let rows = [(600.0, 30.0), (560.0, 36.0), (516.0, 32.0), (480.0, 30.0)];
        let boxes: Vec<Box> = rows.iter().map(|row| (100.0, row.0, 300.0, row.1)).collect();
        let items: Vec<TextItem> =
            rows.iter().enumerate().map(|(row, (y, height))| words(row, 100.0, y + height)).collect();
        let table = detect_stacked_box_table(&items, &boxes, 1).expect("a table");
        // From 560 + 36 to 600 there is nothing drawn, and so on.
        let y = vec![630.0, 598.0, 554.0, 513.0, 480.0];
        assert_eq!(lines(table, &items), (vec![100.0, 400.0], y));
    }

    #[test]
    fn a_line_goes_where_the_text_leaves_room() {
        let run = |x: f32, width: f32| TextItem { width, ..words(0, x - 4.0, 0.0) };
        let x = [0.0, 100.0, 200.0, 300.0];
        // The first column reaches past its line, the second ends before it.
        let items = [run(10.0, 120.0), run(150.0, 20.0), run(150.0, 30.0), run(240.0, 20.0)];
        assert_eq!(beside_text(&items, &x, &[0, 1, 2, 3]), [0.0, 140.0, 210.0, 300.0]);
        assert_eq!(beside_text(&items, &x, &[0, 1, 3]), [0.0, 140.0, 205.0, 300.0], "of the table alone");
        // A heading over two columns, and a column without text.
        let items = [run(10.0, 170.0), run(150.0, 20.0), run(240.0, 20.0)];
        assert_eq!(beside_text(&items, &x, &[0, 1, 2]), [0.0, 100.0, 205.0, 300.0]);
        assert_eq!(beside_text(&items, &x, &[0, 2]), x);
        assert_eq!(beside_text(&items, &x[..2], &[0]), [0.0, 100.0], "one column has no inner line");
        // A run that begins in front of the line of its column, and one that
        // ends behind the last line.
        let items = [run(10.0, 40.0), run(95.0, 60.0), run(240.0, 20.0), run(290.0, 40.0)];
        assert_eq!(beside_text(&items, &x, &[0, 1, 2, 3]), [0.0, 72.5, 197.5, 300.0]);
    }
}
