//! A grid that lines of text go across is not a table.
//!
//! Boxes around paragraphs, a frame in a frame, the bands of colour behind a
//! page: their edges make a grid as well, and it has nothing to do with the
//! text. A table made of it shows every line in pieces, or a whole page in one
//! cell. In most tables the lines keep to their columns, and what goes across
//! them is a heading, or a cell of a line or two.
//!
//! Three lines in a cell over several columns look the same as a paragraph,
//! and their table is left out too. On 4,999 labelled pages 105 grids are left
//! out, and 8 of them are such tables.

use super::highlight::{joined, PageRows, Span};

/// The fewest lines, one under the other, that have to go across the edge
/// between the same two columns.
const LINES: usize = 3;

/// The widest space there is between two words of a line, and the furthest
/// that the next line of the same text is away. Both in heights of a letter.
const WORD_SPACE: f32 = 1.0;
const LINE_DISTANCE: f32 = 2.0;

/// What all the lines leave free is the gap between two columns from this
/// width on, in points.
const COLUMN_GAP: f32 = 0.1;

/// What a table has in one row of the page.
struct Line {
    y: f32,
    /// The height of its tallest run.
    height: f32,
    runs: Vec<Span>,
    /// The runs again, with words that follow each other taken together.
    text: Vec<Span>,
}

impl PageRows<'_> {
    /// Whether the text of a table goes across its columns: its items are at
    /// the places `claimed`, in order, and the middles of its columns at
    /// `columns`.
    ///
    /// Short cells may stand as close to each other as words. They leave the
    /// same place free in every line, which words do not.
    pub(super) fn is_crossed(&self, claimed: &[usize], columns: &[f32]) -> bool {
        self.lines_of(claimed).windows(LINES).any(|lines| {
            let are_apart =
                |two: &[Line]| two[0].y - two[1].y > LINE_DISTANCE * two[1].height;
            if lines.windows(2).any(are_apart) {
                return false;
            }
            let mut runs: Vec<Span> = lines.iter().flat_map(|line| &line.runs).copied().collect();
            runs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let covered = joined(&runs, COLUMN_GAP);
            columns.windows(2).any(|middles| {
                let goes_across = |spans: &[Span]| reaches(spans, middles[0], middles[1]);
                goes_across(&covered) && lines.iter().all(|line| goes_across(&line.text))
            })
        })
    }

    /// The rows that hold one of the items `claimed`, with only those.
    fn lines_of(&self, claimed: &[usize]) -> Vec<Line> {
        let ys = claimed.iter().filter_map(|&index| Some(self.items.get(index)?.y));
        let top = ys.clone().fold(f32::MIN, f32::max);
        let bottom = ys.fold(f32::MAX, f32::min);
        let first = self.rows.partition_point(|row| row.y > top + self.tallest);
        self.rows[first..]
            .iter()
            .take_while(|row| row.y >= bottom)
            .filter_map(|row| {
                let own = row.runs.iter().filter(|run| claimed.binary_search(&run.2).is_ok());
                let height = own.clone().map(|run| self.items[run.2].height).reduce(f32::max)?;
                let runs: Vec<Span> = own.map(|run| (run.0, run.1)).collect();
                let text = joined(&runs, WORD_SPACE * height);
                Some(Line { y: row.y, height, runs, text })
            })
            .collect()
    }
}

/// Whether one of `spans`, which stand apart from left to right, goes from
/// `left` to `right`.
fn reaches(spans: &[Span], left: f32, right: f32) -> bool {
    let at = spans.partition_point(|span| span.1 < right);
    spans.get(at).is_some_and(|span| span.0 <= left)
}

#[cfg(test)]
mod tests {
    use super::super::detect_tables_from_rects;
    use super::*;
    use crate::types::{ItemType, PdfRect, TextItem};

    /// The middles of two columns, and of a third.
    const MIDDLES: [f32; 3] = [150.0, 300.0, 450.0];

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

    /// Whether a table of all these runs, given line by line from the top, is
    /// crossed by them. The lines are 12 points apart.
    fn crossed(lines: &[&[(f32, f32)]]) -> bool {
        crossed_at(lines, 12.0)
    }

    fn crossed_at(lines: &[&[(f32, f32)]], distance: f32) -> bool {
        let items: Vec<TextItem> = lines
            .iter()
            .enumerate()
            .flat_map(|(line, runs)| {
                runs.iter()
                    .map(move |&(left, right)| run(left, 600.0 - distance * line as f32, right - left))
            })
            .collect();
        let claimed: Vec<usize> = (0..items.len()).collect();
        PageRows::new(&items, 1).is_crossed(&claimed, &MIDDLES)
    }

    #[test]
    fn a_paragraph_goes_across() {
        let line: &[(f32, f32)] = &[(80.0, 500.0)];
        assert!(crossed(&[line, line, line]), "whole lines");
        let last: &[(f32, f32)] = &[(80.0, 310.0)];
        assert!(crossed(&[line, line, last]), "the last one shorter");
        let words: [&[(f32, f32)]; 3] = [
            &[(80.0, 130.0), (133.0, 190.0), (193.0, 260.0), (263.0, 340.0)],
            &[(80.0, 150.0), (153.0, 210.0), (213.0, 240.0), (243.0, 320.0)],
            &[(80.0, 110.0), (113.0, 170.0), (173.0, 225.0), (228.0, 310.0)],
        ];
        assert!(crossed(&words), "word by word");
        let touching: &[(f32, f32)] = &[(80.0, 200.0), (200.0, 320.0)];
        assert!(crossed(&[touching, touching, touching]), "with a run that ends where the next begins");
    }

    #[test]
    fn cells_as_close_as_words_do_not() {
        // The gaps are less wide than a letter is high, and at the same places.
        let row: &[(f32, f32)] = &[(100.0, 145.0), (152.0, 200.0), (207.0, 255.0), (262.0, 310.0)];
        assert!(!crossed(&[row, row, row, row]));
        // One word over one of the gaps leaves the others.
        let heading: &[(f32, f32)] = &[(100.0, 145.0), (152.0, 255.0), (262.0, 310.0)];
        assert!(!crossed(&[heading, row, row]));
        assert!(!crossed(&[heading, heading, heading]));
    }

    #[test]
    fn a_heading_over_two_columns_does_not() {
        let across: &[(f32, f32)] = &[(80.0, 500.0)];
        let row: &[(f32, f32)] = &[(100.0, 200.0), (250.0, 350.0), (400.0, 500.0)];
        assert!(!crossed(&[across, across, row, row]), "two lines of it");
        assert!(!crossed(&[across, row, across, row, across]), "one line now and then");
        assert!(crossed(&[row, across, across, across]), "three lines are a text");
    }

    #[test]
    fn a_line_that_ends_in_the_next_column_does_not() {
        let line: &[(f32, f32)] = &[(80.0, 299.0)];
        assert!(!crossed(&[line, line, line]), "before its middle");
        let line: &[(f32, f32)] = &[(151.0, 440.0)];
        assert!(!crossed(&[line, line, line]), "or begins after the middle of the first");
        let line: &[(f32, f32)] = &[(150.0, 300.0)];
        assert!(crossed(&[line, line, line]), "from one middle to the next");
        let line: &[(f32, f32)] = &[(200.0, 455.0)];
        assert!(crossed(&[line, line, line]), "the second and the third column");
    }

    #[test]
    fn lines_have_to_follow_each_other() {
        let line: &[(f32, f32)] = &[(80.0, 500.0)];
        assert!(crossed_at(&[line, line, line], 20.0), "two heights apart");
        assert!(!crossed_at(&[line, line, line], 21.0), "further apart");
        // Three lines that go across, but not the same edge.
        let left: &[(f32, f32)] = &[(80.0, 310.0)];
        let right: &[(f32, f32)] = &[(290.0, 500.0)];
        assert!(!crossed(&[left, right, left, right]));
    }

    #[test]
    fn a_wide_space_parts_a_line() {
        let near: &[(f32, f32)] = &[(80.0, 200.0), (209.0, 320.0)];
        let apart: &[(f32, f32)] = &[(80.0, 210.0), (221.0, 320.0)];
        let line: &[(f32, f32)] = &[(80.0, 320.0)];
        assert!(crossed(&[near, line, line]));
        assert!(!crossed(&[apart, line, line]));
    }

    #[test]
    fn the_spaces_of_large_print_are_wide() {
        // Seven tenths of a letter, and at another place in the second line.
        let spaces = [(205.0, 219.0), (220.0, 234.0), (205.0, 219.0)];
        let items: Vec<TextItem> = spaces
            .into_iter()
            .enumerate()
            .flat_map(|(line, (left, right))| {
                let y = 600.0 - 38.0 * line as f32;
                [run(80.0, y, left - 80.0), run(right, y, 320.0 - right)]
            })
            .map(|item| TextItem { height: 20.0, ..item })
            .collect();
        let claimed: Vec<usize> = (0..items.len()).collect();
        assert!(PageRows::new(&items, 1).is_crossed(&claimed, &MIDDLES));
    }

    #[test]
    fn boxes_behind_a_text_are_no_table() {
        let boxes: Vec<PdfRect> = [500.0, 540.0, 580.0]
            .into_iter()
            .flat_map(|y| [72.0, 222.0, 372.0].map(|x| PdfRect { x, y, width: 150.0, height: 40.0, page: 1 }))
            .collect();
        // Nine words in each of nine lines, 8 points from one to the next.
        let tables = |shift: fn(usize) -> f32| {
            let words = (0..81).map(|word| {
                let (line, place) = (word / 9, word % 9);
                run(80.0 + 48.0 * place as f32 + shift(line), 606.0 - 13.0 * line as f32, 40.0)
            });
            detect_tables_from_rects(&words.collect::<Vec<_>>(), &boxes, 1).0.len()
        };
        assert_eq!(tables(|_| 0.0), 1, "the words stand in columns");
        assert_eq!(tables(|line| 9.0 * (line % 3) as f32), 0, "a text");
    }

    #[test]
    fn only_the_text_of_the_table_counts() {
        // A paragraph next to a table of one column stands in the same rows.
        let items: Vec<TextItem> = (0..6)
            .flat_map(|line| {
                let y = 600.0 - 12.0 * line as f32;
                [run(80.0, y, 60.0), run(142.0, y, 350.0)]
            })
            .collect();
        let rows = PageRows::new(&items, 1);
        let every: Vec<usize> = (0..items.len()).collect();
        assert!(rows.is_crossed(&every, &MIDDLES));
        let table: Vec<usize> = (0..items.len()).step_by(2).collect();
        assert!(!rows.is_crossed(&table, &MIDDLES));
        assert!(!rows.is_crossed(&[], &MIDDLES), "none at all");
        assert!(!rows.is_crossed(&every, &MIDDLES[..1]), "one column has no edge");
        assert!(!rows.is_crossed(&[900], &MIDDLES), "an item that is not there");
    }

    #[test]
    fn a_line_begins_where_the_table_does() {
        // A raised mark, not of the table, begins the row of its first line.
        let line = |y: f32| run(80.0, y, 420.0);
        let items = [run(510.0, 603.0, 4.0), line(600.0), line(588.0), line(576.0), line(560.0)];
        let rows = PageRows::new(&items, 1);
        assert!(rows.is_crossed(&[1, 2, 3], &MIDDLES));
        assert!(!rows.is_crossed(&[1, 2], &MIDDLES), "the third line is not in it");
    }
}
