//! A table as the detectors find it.

use super::is_table_of_contents;

/// What kind of structure a detected `Table` represents. Classification is
/// computed once at construction so consumers don't have to re-analyze the
/// cells (and stay consistent across detection backends).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TableKind {
    /// A real data table — renders as markdown table syntax.
    #[default]
    Data,
    /// A table of contents — renders as a flat list with tab-aligned page
    /// numbers via `format_toc_as_list`. Detected through the table pipeline
    /// because TOCs share row/column structure with tables, but they are not
    /// data tables and shouldn't appear in `pages_with_tables` etc.
    Toc,
}

/// A detected table.
#[derive(Debug, Clone)]
pub struct Table {
    /// Column boundaries (x positions)
    pub columns: Vec<f32>,
    /// Row boundaries (y positions, descending order)
    pub rows: Vec<f32>,
    /// Cell contents indexed by (row, col)
    pub cells: Vec<Vec<String>>,
    /// Items that belong to this table
    pub item_indices: Vec<usize>,
    /// Data table vs TOC. Set by `Table::new` from `cells`.
    pub kind: TableKind,
    /// The lines its cells lie between, when boxes or rules on the page show
    /// them. What `columns` and `rows` hold is another thing in each
    /// detector: where the text begins, the middle, or the line on one side.
    pub edges: Option<TableEdges>,
}

/// The lines a table's cells lie between: strokes or the sides of boxes, and
/// where those show the rows alone, the middle of the room between the text
/// of two columns.
#[derive(Debug, Clone, PartialEq)]
pub struct TableEdges {
    /// From left to right, with the outer two: one more than columns.
    pub x: Vec<f32>,
    /// From the top down, with the outer two: one more than rows.
    pub y: Vec<f32>,
}

impl Table {
    /// Build a table and classify it (data vs TOC) from its cells.
    pub fn new(
        columns: Vec<f32>,
        rows: Vec<f32>,
        cells: Vec<Vec<String>>,
        item_indices: Vec<usize>,
    ) -> Self {
        let kind = if is_table_of_contents(&cells) {
            TableKind::Toc
        } else {
            TableKind::Data
        };
        Self {
            columns,
            rows,
            cells,
            item_indices,
            kind,
            edges: None,
        }
    }

    /// Build a table whose cells lie between these lines. Its columns and
    /// rows are the middles between them.
    pub(crate) fn between(
        x: Vec<f32>,
        y: Vec<f32>,
        cells: Vec<Vec<String>>,
        item_indices: Vec<usize>,
    ) -> Self {
        let middles = |lines: &[f32]| -> Vec<f32> {
            lines.windows(2).map(|pair| (pair[0] + pair[1]) / 2.0).collect()
        };
        Self::new(middles(&x), middles(&y), cells, item_indices).with_edges(x, y)
    }

    /// The same table, with the lines around its cells.
    pub(crate) fn with_edges(mut self, x: Vec<f32>, y: Vec<f32>) -> Self {
        self.edges = Some(TableEdges { x, y });
        self
    }
}
