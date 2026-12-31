// SPDX-License-Identifier: Apache-2.0

//! The columns before the one that says what each row is about: their texts
//! are about several rows, a group of them, and stand beside the middle of
//! the group or beside its first row.

use super::by_text::Row;
use super::grid::{Cell, Span};
use super::names::{NEAR_FOR_ALL, TableColumns};
use super::runs::{by, median};
use super::segments::{GUTTER, Segment, spaces_between};

/// The lines that part the first column of a table into those of groups and
/// that of the rows. Few rows have a text about their group, so either the
/// names above say that there are such columns: two of them stand in one line
/// over what looks like one column, and no text goes over the space between
/// them. Or the rows do ([`are_of_groups`]).
pub(super) fn lines_between_labels(
    rows: &[Row],
    first: usize,
    columns: &TableColumns<'_>,
) -> Vec<f64> {
    let own = |row: &Row| -> Vec<Segment> {
        row.texts
            .iter()
            .filter(|text| columns.under(text) == Span::one(0))
            .cloned()
            .collect()
    };
    let mut below = rows[first].base;
    let mut names: Vec<Vec<Segment>> = Vec::new();
    for row in rows[..first].iter().rev() {
        if row.base - below > NEAR_FOR_ALL * columns.size {
            break;
        }
        below = row.base;
        names.push(own(row));
    }
    names.retain(|texts| texts.len() >= 2);
    let body: Vec<Vec<Segment>> = rows[first..].iter().map(own).collect();
    let are_beside = |texts: &[Segment], (end, begin): (f64, f64)| {
        texts.iter().any(|text| text.right <= end) && texts.iter().any(|text| text.left >= begin)
    };
    let mut lines = Vec::new();
    let mut from = f64::MIN;
    let texts: usize = rows.iter().map(|row| 1 + row.texts.len()).sum();
    for space in spaces_between(
        names.iter().chain(&body).flatten(),
        GUTTER * columns.size,
        0.0,
    ) {
        if !columns.page.looks.take(texts) {
            return Vec::new();
        }
        let (end, begin) = space;
        let is_named = names.iter().any(|texts| are_beside(texts, space));
        let has_groups = body
            .iter()
            .flatten()
            .any(|text| text.left >= from && text.right <= end);
        let about_rows = body
            .iter()
            .filter(|texts| texts.iter().any(|text| text.left >= begin))
            .count();
        let has_columns = is_named && has_groups && about_rows >= 2
            || begin - end >= columns.size
                && are_of_groups(&rows[first..], &body, (from, end), columns);
        if has_columns {
            lines.push((end + begin) / 2.0);
            from = begin;
        }
    }
    lines
}

/// Whether what the lines of a body have between two places are texts about
/// groups of rows: several, each beside a row that has a label of its own, or
/// between two rows that have no space for one more line. `own` are the texts
/// of the lines in the first column.
fn are_of_groups(
    rows: &[Row],
    own: &[Vec<Segment>],
    (from, end): (f64, f64),
    columns: &TableColumns<'_>,
) -> bool {
    let is_about_group = |text: &Segment| text.left >= from && text.right <= end;
    let has_values = |row: &Row| row.texts.iter().any(|text| columns.under(text).first > 0);
    let of_values: Vec<f64> = rows
        .iter()
        .filter(|row| has_values(row))
        .map(|row| row.base)
        .collect();
    let Some(usual) = median(of_values.windows(2).map(|pair| pair[0] - pair[1])) else {
        return false;
    };
    let has_no_space = |base: f64| {
        let next = of_values.partition_point(|&other| other > base);
        next > 0 && next < of_values.len() && of_values[next - 1] - of_values[next] <= 1.3 * usual
    };
    let mut labels = 0;
    let mut without_own = 0;
    for (row, own) in rows.iter().zip(own) {
        let about_group = own.iter().filter(|text| is_about_group(text)).count();
        let has_own = own.iter().any(|text| text.left > end);
        if has_values(row) {
            without_own += usize::from(!has_own);
            if about_group > 0 && !has_own {
                return false;
            }
        } else if about_group > 0 && !has_own && !has_no_space(row.base) {
            return false;
        }
        labels += usize::from(about_group > 0);
    }
    labels >= 2 && 5 * without_own <= of_values.len()
}

/// A text about a group of rows.
pub(super) struct Label {
    column: usize,
    pub(super) base: f64,
    text: Segment,
}

/// The lines of a body without the texts about groups, and those texts.
pub(super) fn split(rows: &[Row], columns: &TableColumns<'_>) -> (Vec<Row>, Vec<Label>) {
    let mut labels = Vec::new();
    let mut rest = Vec::new();
    for row in rows {
        let (own, texts): (Vec<Segment>, Vec<Segment>) = row
            .texts
            .iter()
            .cloned()
            .partition(|text| columns.under(text).last < columns.labels);
        for text in own {
            let base = median(text.runs.iter().map(|run| run.y)).unwrap_or(row.base);
            labels.push(Label {
                column: columns.under(&text).first,
                base,
                text,
            });
        }
        rest.extend(Row::of(texts));
    }
    (rest, labels)
}

/// The first baseline and the last one of a row or of several.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lines {
    pub(super) top: f64,
    pub(super) bottom: f64,
}

impl Lines {
    fn middle(self) -> f64 {
        (self.top + self.bottom) / 2.0
    }
}

/// One label, however many lines it takes.
struct Block<'a> {
    lines: Lines,
    labels: Vec<&'a Label>,
}

impl Block<'_> {
    /// How many lines it has.
    fn count_lines(&self, size: f64) -> usize {
        1 + self
            .labels
            .windows(2)
            .filter(|pair| pair[0].base - pair[1].base > 0.3 * size)
            .count()
    }
}

/// The cells of the labels, over the rows of their groups, and whether each
/// stands beside the middle of its own. `rows` are those of the body, from
/// the top.
pub(super) fn cells_of(
    labels: &[Label],
    rows: &[Lines],
    columns: &TableColumns<'_>,
) -> (Vec<Cell>, bool) {
    let looks = &columns.page.looks;
    let mut cells = Vec::new();
    if rows.is_empty() {
        return (cells, false);
    }
    let (mut are_centred, mut is_beside_none) = (true, false);
    for column in 0..columns.labels {
        let own: Vec<&Label> = labels
            .iter()
            .filter(|label| label.column == column)
            .collect();
        let left = own
            .iter()
            .map(|label| label.text.left)
            .fold(f64::MAX, f64::min);
        let right = own
            .iter()
            .map(|label| label.text.right)
            .fold(f64::MIN, f64::max);
        let mut rules = columns.rules().to_vec();
        rules.retain(|rule| rule.shared(left, right) > 0.5 * (right - left));
        if !looks.take(labels.len() + rows.len() * rules.len()) {
            return (cells, false);
        }
        let is_ruled = |pair: &[Lines]| {
            rules.iter().any(|rule| {
                pair[1].top + 0.5 * columns.size < rule.y
                    && rule.y < pair[0].bottom + 0.2 * columns.size
            })
        };
        let ends: Vec<usize> = rows
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| is_ruled(pair))
            .map(|(k, _)| k)
            .chain([rows.len() - 1])
            .collect();
        let mut start = 0;
        for &end in &ends {
            // Each label is looked for among the rows of its group, twice.
            if !looks.take(own.len() * (2 + end - start)) {
                return (cells, false);
            }
            let above = if start == 0 {
                f64::MAX
            } else {
                (rows[start - 1].bottom + rows[start].top) / 2.0
            };
            let below = if end + 1 == rows.len() {
                f64::MIN
            } else {
                (rows[end].bottom + rows[end + 1].top) / 2.0
            };
            let within: Vec<&Label> = own
                .iter()
                .copied()
                .filter(|label| below < label.base && label.base <= above)
                .collect();
            let blocks = blocks_of(&within, &rows[start..=end], ends.len() > 1, columns.size);
            let (spans, is_centred) = placed(&blocks, &rows[start..=end], columns.size);
            // A label with a line for each row is several, and one beside the
            // first row may be about that one and those below it.
            let has_less = |(span, block): &(Span, &Block<'_>)| {
                span.is_one() || block.count_lines(columns.size) < span.count()
            };
            are_centred &= blocks.is_empty() || is_centred && spans.iter().all(has_less);
            is_beside_none |= is_centred && spans.first().is_some_and(|(span, _)| !span.is_one());
            for (span, block) in spans {
                let runs = block
                    .labels
                    .iter()
                    .flat_map(|label| &label.text.runs)
                    .cloned()
                    .collect();
                cells.push(Cell::new(span.behind(start), Span::one(column), runs));
            }
            start = end + 1;
        }
    }
    (cells, are_centred && is_beside_none)
}

/// The lines of labels, those of one label together. Where rules part the
/// groups, all lines close to each other are one; else two that stand each
/// beside a row are two.
fn blocks_of<'a>(
    labels: &[&'a Label],
    rows: &[Lines],
    is_ruled: bool,
    size: f64,
) -> Vec<Block<'a>> {
    let mut labels = labels.to_vec();
    labels.sort_by(|a, b| by(b.base, a.base).then(by(a.text.left, b.text.left)));
    let is_beside_row = |label: &Label| {
        rows.iter()
            .any(|row| (row.top - label.base).abs() <= 0.15 * size)
    };
    let mut blocks: Vec<Block<'a>> = Vec::new();
    for label in labels {
        if let Some(block) = blocks.last_mut() {
            let gap = block.lines.bottom - label.base;
            let is_beside =
                block.labels.last().is_some_and(|last| is_beside_row(last)) && is_beside_row(label);
            if gap <= 0.3 * size || gap <= 1.45 * size && (is_ruled || !is_beside) {
                block.lines.bottom = label.base;
                block.labels.push(label);
                continue;
            }
        }
        blocks.push(Block {
            lines: Lines {
                top: label.base,
                bottom: label.base,
            },
            labels: vec![label],
        });
    }
    blocks
}

/// Which rows each label is about: the group that it stands beside the
/// middle of, or from the row it stands beside to the next one that has a
/// label. Says whether it is the former.
fn placed<'b, 'a>(
    blocks: &'b [Block<'a>],
    rows: &[Lines],
    size: f64,
) -> (Vec<(Span, &'b Block<'a>)>, bool) {
    let last = rows.len() - 1;
    if let Some(spans) = centred(blocks, rows, size) {
        return (spans.into_iter().zip(blocks).collect(), true);
    }
    let nearest = |base: f64| {
        let distance = |row: &Lines| (row.top - base).abs().min((row.bottom - base).abs());
        (0..rows.len())
            .min_by(|&a, &b| by(distance(&rows[a]), distance(&rows[b])))
            .unwrap_or(last)
    };
    (
        blocks
            .iter()
            .map(|block| (Span::one(nearest(block.lines.top)), block))
            .collect(),
        false,
    )
}

/// The groups when each label stands beside the middle of its own.
fn centred(blocks: &[Block<'_>], rows: &[Lines], size: f64) -> Option<Vec<Span>> {
    let mut spans = Vec::new();
    let mut start = 0;
    for block in blocks {
        let top = rows.get(start)?.top;
        let off = |end: usize| {
            (Lines {
                top,
                bottom: rows[end].bottom,
            }
            .middle()
                - block.lines.middle())
            .abs()
        };
        let end = (start..rows.len()).min_by(|&a, &b| by(off(a), off(b)))?;
        if off(end) > 0.6 * size {
            return None;
        }
        spans.push(Span::new(start, end));
        start = end + 1;
    }
    (start == rows.len()).then_some(spans)
}

#[cfg(test)]
mod tests {
    use super::super::made::{At::*, found_in, level, rows, run};
    use super::super::{Line, Run};

    const COLUMNS: [super::super::made::At; 4] = [From(72.0), From(142.0), To(260.0), To(320.0)];

    #[track_caller]
    fn check(table: &[&str], runs: Vec<Run>, lines: Vec<Line>) {
        assert_eq!(found_in(runs, lines, false).expect("a table").1, table);
    }

    #[test]
    fn names_say_that_the_first_columns_are_about_groups() {
        let texts = [
            "Region|City|2023|2024",
            "North|Oslo|1|2",
            "|Bergen|3|4",
            "South|Rome|5|6",
            "|Bari|7|8",
        ];
        // Each label is beside the first row of its group.
        check(&texts, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
    }

    #[test]
    fn a_label_beside_the_middle_of_its_group_is_over_all_of_it() {
        let texts = [
            "Region|City|2023|2024",
            "|Oslo|1|2",
            "North|Bergen|3|4",
            "|Bodo|5|6",
            "|Rome|7|8",
            "South|Bari|9|10",
            "|Pisa|11|12",
        ];
        let table = [
            "Region|City|2023|2024",
            "North|Oslo|1|2",
            "^|Bergen|3|4",
            "^|Bodo|5|6",
            "South|Rome|7|8",
            "^|Bari|9|10",
            "^|Pisa|11|12",
        ];
        check(&table, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
    }

    #[test]
    fn a_label_in_each_row_or_beside_the_first_is_about_no_more() {
        // Two rows of a group each and one of the last.
        let texts = [
            "Region|City|2023|2024",
            "North|Oslo|1|2",
            "|Bergen|3|4",
            "South|Rome|5|6",
            "|Bari|7|8",
            "East|Kyiv|9|0",
        ];
        check(&texts, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
        // Labels a little off the lines of their rows.
        let texts = [
            "Region|City|2023|2024",
            "|Oslo|1|2",
            "|Rome|3|4",
            "|Kyiv|5|6",
        ];
        let mut runs = rows(700.0, 14.0, &COLUMNS, &texts);
        runs.extend(rows(684.0, 14.0, &COLUMNS, &["North", "South", "East"]));
        let table = [
            "Region|City|2023|2024",
            "North|Oslo|1|2",
            "South|Rome|3|4",
            "East|Kyiv|5|6",
        ];
        check(&table, runs, Vec::new());
    }

    #[test]
    fn a_label_may_stand_between_two_rows_of_its_group() {
        let texts = [
            "Region|City|2023|2024",
            "|Oslo|1|2",
            "|Bergen|3|4",
            "|Rome|5|6",
            "|Bari|7|8",
        ];
        let mut runs = rows(700.0, 14.0, &COLUMNS, &texts);
        runs.extend([run(72.0, 679.0, "North"), run(72.0, 651.0, "South")]);
        let table = [
            "Region|City|2023|2024",
            "North|Oslo|1|2",
            "^|Bergen|3|4",
            "South|Rome|5|6",
            "^|Bari|7|8",
        ];
        check(&table, runs, Vec::new());
    }

    #[test]
    fn rules_part_the_groups_whatever_their_labels_do() {
        // The label of the first group has two lines, and stands beside its
        // middle.
        let texts = [
            "Region|City|2023|2024",
            "|Oslo|1|2",
            "North|Bergen|3|4",
            "and west|Bodo|5|6",
            "|Moss|7|8",
            "South|Rome|9|10",
        ];
        let runs = rows(700.0, 12.0, &COLUMNS, &texts);
        let rules = vec![level(649.0, 72.0, 320.0)];
        let table = [
            "Region|City|2023|2024",
            "North and west|Oslo|1|2",
            "^|Bergen|3|4",
            "^|Bodo|5|6",
            "^|Moss|7|8",
            "South|Rome|9|10",
        ];
        check(&table, runs, rules);
    }

    #[test]
    fn labels_without_names_are_about_groups_when_the_rows_say_so() {
        let texts = [
            "||2023|2024",
            "|Oslo|1|2",
            "North|Bergen|3|4",
            "|Bodo|5|6",
            "|Rome|7|8",
            "South|Bari|9|10",
            "|Pisa|11|12",
        ];
        let table = [
            "||2023|2024",
            "North|Oslo|1|2",
            "^|Bergen|3|4",
            "^|Bodo|5|6",
            "South|Rome|7|8",
            "^|Bari|9|10",
            "^|Pisa|11|12",
        ];
        check(&table, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
    }

    #[test]
    fn a_few_labels_beside_many_rows_are_about_groups() {
        // So few that the space behind them is none between two columns by
        // itself.
        let texts = [
            "||2023|2024",
            "North|Oslo|1|2",
            "|Bergen|3|4",
            "|Bodo|5|6",
            "|Moss|7|8",
            "|Vik|9|10",
            "|Voss|11|12",
            "|Alta|13|14",
            "South|Rome|15|16",
            "|Bari|17|18",
            "|Pisa|19|20",
            "|Como|21|22",
            "|Asti|23|24",
            "|Lodi|25|26",
        ];
        check(&texts, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
        // One label says nothing of the others.
        let one = texts.map(|text| {
            if text.starts_with("South") {
                "|Rome|15|16"
            } else {
                text
            }
        });
        let table = found_in(rows(700.0, 14.0, &COLUMNS, &one), Vec::new(), false)
            .expect("a table")
            .1;
        assert_eq!(table[..3], ["|2023|2024", "North Oslo|1|2", "Bergen|3|4"]);
    }

    #[test]
    fn a_label_on_a_line_of_its_own_is_about_no_group_beside_it() {
        // Sections of a table whose rows are written further to the right.
        let texts = [
            "||2023|2024",
            "North|||",
            "|Oslo|1|2",
            "|Bergen|3|4",
            "South|||",
            "|Rome|5|6",
            "|Bari|7|8",
        ];
        let table = [
            "|2023|2024",
            "North||",
            "Oslo|1|2",
            "Bergen|3|4",
            "South||",
            "Rome|5|6",
            "Bari|7|8",
        ];
        check(&table, rows(700.0, 14.0, &COLUMNS, &texts), Vec::new());
    }

    #[test]
    fn two_labels_nearest_to_one_row_share_its_cell() {
        let texts = [
            "Region|City|2023|2024",
            "|Oslo|1|2",
            "|Bergen|3|4",
            "|Rome|5|6",
            "|Bari|7|8",
            "|Pisa|9|10",
        ];
        let mut runs = rows(700.0, 30.0, &COLUMNS, &texts);
        runs.extend([run(72.0, 653.0, "North"), run(72.0, 627.0, "South")]);
        let (_, table) = found_in(runs, Vec::new(), false).expect("a table");
        assert_eq!(
            table[1..],
            [
                "|Oslo|1|2",
                "North South|Bergen|3|4",
                "|Rome|5|6",
                "|Bari|7|8",
                "|Pisa|9|10"
            ]
        );
    }
}
