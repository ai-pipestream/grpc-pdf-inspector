// SPDX-License-Identifier: Apache-2.0

//! How many rows at the top of a table name what is below them, told from
//! the texts of its cells and what they span.

use std::collections::BTreeSet;

use super::grid::{Grid, Span};
use super::values::{is_number, is_numbered, is_sequence, is_value};

/// The most rows of names.
const MOST: usize = 6;

/// The most rows the name of the first column goes over.
const TALLEST_NAME: usize = 4;

/// A cell with its text.
struct Named {
    row: Span,
    column: Span,
    text: String,
}

/// What the rows of names told so far.
#[derive(Default)]
struct SoFar {
    /// A row had texts for two columns.
    names_columns: bool,
    /// How many columns the name of the first column is over.
    label_columns: usize,
    /// A name was over several columns.
    has_spans: bool,
    /// Every column has its name.
    is_complete: bool,
    /// The most columns behind the first one that a row had names for.
    most_named: usize,
}

/// The columns that hold numbers in most of their rows.
fn columns_of_numbers(grid: &Grid) -> Vec<bool> {
    let mut counts = vec![(0_usize, 0_usize); grid.count_columns()];
    for cell in grid.full().filter(|cell| cell.columns.is_one()) {
        let (numbers, all) = &mut counts[cell.columns.first];
        *numbers += usize::from(is_value(&cell.text()));
        *all += 1;
    }
    counts
        .into_iter()
        .map(|(numbers, all)| numbers >= 2 && 5 * numbers >= 3 * all)
        .collect()
}

/// How many rows at the top of a grid are names, none when it begins with a
/// row of values.
pub(super) fn header_rows(grid: &Grid) -> usize {
    let (rows, columns) = (grid.count_rows(), grid.count_columns());
    if columns < 2 {
        return 1;
    }
    let mut by_row: Vec<Vec<Named>> = (0..rows).map(|_| Vec::new()).collect();
    for cell in &grid.cells {
        by_row[cell.rows.first].push(Named {
            row: cell.rows,
            column: cell.columns,
            text: cell.text(),
        });
    }
    let of_numbers = columns_of_numbers(grid);
    let (mut count, mut covered) = (0, 0);
    let mut so_far = SoFar::default();
    for row in 0..rows.min(MOST) {
        let own: Vec<&Named> = by_row[row]
            .iter()
            .filter(|cell| !cell.text.is_empty())
            .collect();
        let above = if row > 0 {
            by_row[row - 1].as_slice()
        } else {
            &[]
        };
        if row > 0
            && row >= covered
            && !are_words_over_numbers(&own, &of_numbers)
            && (own.is_empty() || !is_name_row(&own, above, columns, &so_far))
        {
            break;
        }
        count = row + 1;
        let first = own.first().filter(|cell| cell.column.first == 0);
        if let Some(first) = first
            && (2..=TALLEST_NAME).contains(&first.row.count())
            && row + first.row.count() < rows
        {
            covered = covered.max(row + first.row.count());
        }
        if row == 0
            && let Some(corner) = by_row[0].first()
            && corner.text.is_empty()
            && (2..=TALLEST_NAME).contains(&corner.row.count())
        {
            covered = corner.row.count().min(rows - 1);
        }
        so_far.add(&own, columns);
    }
    if !so_far.names_columns {
        return 1;
    }
    count = count.min(rows - 1).max(1);
    if count == 1 && begins_with_values(&by_row) {
        return 0;
    }
    // Over two columns a single text is a title, unless a row of names
    // follows it.
    let texts = |row: &[Named]| row.iter().filter(|cell| !cell.text.is_empty()).count();
    if columns == 2 && count == 2 && texts(&by_row[0]) == 1 {
        let below = by_row.get(2).and_then(|row| {
            row.iter()
                .find(|cell| !cell.text.is_empty() && cell.column.first > 0)
        });
        if !below.is_some_and(|cell| is_value(&cell.text)) {
            return 1;
        }
    }
    count
}

impl SoFar {
    /// Takes note of a row of names.
    fn add(&mut self, own: &[&Named], columns: usize) {
        let first = own.first().filter(|cell| cell.column.first == 0);
        let rest = own.len() - usize::from(first.is_some());
        if own.len() < 2 || is_numbering(&own[own.len() - rest..]) {
            return;
        }
        self.names_columns = true;
        if self.label_columns == 0 {
            self.label_columns = first.map_or(0, |cell| cell.column.count());
        }
        self.has_spans |= own.iter().any(|cell| !cell.column.is_one());
        self.most_named = self.most_named.max(rest);
        self.is_complete |= own.len() == columns
            && own
                .iter()
                .all(|cell| cell.row.is_one() && cell.column.is_one());
    }
}

/// Whether the first row holds a label and values that are written like those
/// below them.
fn begins_with_values(by_row: &[Vec<Named>]) -> bool {
    let [first, others @ ..] = by_row else {
        return false;
    };
    let mut own = first.iter().filter(|cell| !cell.text.is_empty());
    let has_label = own
        .next()
        .is_some_and(|cell| cell.column.first == 0 && is_of_words(&cell.text));
    let values: Vec<&Named> = own.collect();
    let texts: Vec<&str> = values.iter().map(|cell| cell.text.as_str()).collect();
    if !has_label || !texts.iter().all(|text| is_number(text)) || is_sequence(&texts) {
        return false;
    }
    let goes_on = |value: &&&Named| {
        let below = others.iter().flatten().filter(|cell| {
            cell.column == value.column && cell.text.contains(|c: char| c.is_ascii_digit())
        });
        let (alike, others): (Vec<&Named>, Vec<&Named>) =
            below.partition(|cell| are_alike(&value.text, &cell.text));
        alike.len() > others.len()
    };
    2 * values.iter().filter(goes_on).count() > values.len()
}

/// Whether two numbers have as many decimals, and both or neither of them a
/// percent sign and signs between their thousands.
fn are_alike(a: &str, b: &str) -> bool {
    let digits = |text: &str| text.chars().take_while(char::is_ascii_digit).count();
    let decimals = |text: &str| text.rsplit_once('.').map_or(0, |(_, end)| digits(end));
    let is_long = |text: &str| {
        text.split(|c: char| !c.is_ascii_digit())
            .any(|part| part.len() > 3)
    };
    let is_parted = |text: &str| text.contains(',');
    decimals(a) == decimals(b)
        && a.contains('%') == b.contains('%')
        && !(is_long(a) && is_parted(b) || is_parted(a) && is_long(b))
}

/// Whether a row has words in most of the columns that hold numbers.
fn are_words_over_numbers(own: &[&Named], of_numbers: &[bool]) -> bool {
    let is_over = |cell: &&&Named| cell.column.is_one() && of_numbers[cell.column.first];
    let words = own
        .iter()
        .filter(is_over)
        .filter(|cell| is_of_words(&cell.text))
        .count();
    words >= 2 && 5 * words >= 4 * of_numbers.iter().filter(|&&is| is).count()
}

/// Whether a text is no value, and begins with a letter or has no more digits
/// than letters.
fn is_of_words(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let begins = text
        .chars()
        .find(|c| c.is_alphanumeric())
        .is_some_and(char::is_alphabetic);
    !is_value(text) && letters > 0 && (begins || letters >= digits)
}

/// Whether a row only numbers the columns: `(1)`, `(2)`, `(3) = (1) + (2)`.
fn is_numbering(rest: &[&Named]) -> bool {
    let numbered = rest.iter().filter(|cell| is_numbered(&cell.text)).count();
    rest.len() > 1 && 2 * numbered > rest.len()
}

/// Whether a row below the first one still names columns. `above` is the row
/// over it.
fn is_name_row(own: &[&Named], above: &[Named], columns: usize, so_far: &SoFar) -> bool {
    let first = own.first().filter(|cell| cell.column.first == 0);
    let rest = &own[usize::from(first.is_some())..];
    let spans: Vec<&Named> = above
        .iter()
        .filter(|cell| {
            !cell.text.is_empty() && !cell.column.is_one() && cell.column.count() < columns
        })
        .collect();
    // Numbers that go up under one name are the limits and years it is
    // divided into.
    let is_divided = |span: &&Named| {
        let under = rest
            .iter()
            .filter(|cell| span.column.has(cell.column.first));
        let texts: Vec<&str> = under.map(|cell| cell.text.as_str()).collect();
        span.column.count() >= 3 && is_sequence(&texts)
    };
    if is_numbering(rest) || spans.iter().any(is_divided) {
        return true;
    }
    if so_far.is_complete || so_far.names_columns && own.len() <= 1 {
        // The body, a section of it, or the unit of all of it.
        return false;
    }
    if let Some(first) = first {
        let spanned: usize = spans
            .iter()
            .filter(|span| span.column.first > 0)
            .map(|span| span.column.count())
            .sum();
        let under_all = 5 * spanned >= 4 * (columns - 1);
        // A second label names a row, unless it divides the first one.
        let is_label =
            so_far.label_columns > 0 && first.column.count() >= so_far.label_columns && !under_all
                || !so_far.has_spans && so_far.most_named >= columns - 1;
        if so_far.names_columns && is_label {
            return false;
        }
        let is_count = is_value(&first.text) || is_numbered(&first.text);
        let is_beside_rows = first.row.is_one() && rest.iter().any(|cell| !cell.row.is_one());
        if !rest.is_empty() && is_count || is_beside_rows || first.row.count() > TALLEST_NAME {
            return false;
        }
    }
    let said = if rest.is_empty() { own } else { rest };
    let numbers = said.iter().filter(|cell| is_number(&cell.text)).count();
    if 2 * numbers >= rest.len().max(1) {
        return false;
    }
    // One text cannot name several columns.
    let different: BTreeSet<&str> = rest.iter().map(|cell| cell.text.as_str()).collect();
    !(so_far.names_columns && rest.len() > 1 && different.len() == 1)
}

#[cfg(test)]
mod tests {
    use super::super::made::grid;
    use super::*;

    #[track_caller]
    fn check(names: usize, rows: &[&str]) {
        assert_eq!(header_rows(&grid(rows)), names, "{rows:#?}");
    }

    #[test]
    fn a_row_of_names_is_over_rows_of_values() {
        check(1, &["Item|2023|2024", "Net|1|2", "Costs|3|4"]);
        check(1, &["|2023|2024", "Net|1|2", "Costs|3|4"]);
        check(1, &["Name|City|State", "Ann|Paris|x", "Bob|Rome|y"]);
        // A number before words counts the rows.
        check(1, &["1|Oslo|first", "2|Rome|second", "3|Bern|third"]);
        check(1, &["No.|Place|Prize", "1|Oslo|first", "2|Rome|second"]);
        check(
            1,
            &["Prizes of the year|<|<", "1|Oslo|first", "2|Rome|second"],
        );
        check(1, &["Sales of the year|<|<", "Net|1|2", "Costs|3|4"]);
    }

    #[test]
    fn a_table_that_begins_with_values_has_no_names() {
        check(0, &["Net|1|2", "Costs|3|4"]);
        check(
            0,
            &[
                "Net sales|$ 1,234.50|6%",
                "Costs|$ 21.00|12%",
                "Taxes|(3.10)|—",
            ],
        );
        check(0, &["Net sales|28||", "Costs||12|", "Taxes|31|13|14"]);
        // Values that are written in another way say what those below are for.
        check(1, &["Deductible|$500", "Net|$39.00", "Costs|$33.00"]);
        check(1, &["Net|250|500", "Costs|6%|7%", "Taxes|8%|9%"]);
        check(
            1,
            &["Paid|20104|20114", "Net|1,747|3,787", "Costs|1,337|2,605"],
        );
        check(1, &["Paid|10|5|7", "Net|6.5|5|1.5", "Costs|7.5|4|2.5"]);
        check(1, &["Place|12|Prize", "Oslo|31|first", "Rome|22|second"]);
        check(
            1,
            &["Place|31|12|Prize", "Oslo|22|14|first", "Rome|12|7|second"],
        );
        // Months, ages and limits only go up, and years are no values.
        check(1, &["Months|10|20|30", "Net|4|2|3", "Costs|7|5|6"]);
        check(1, &["Year|2023|2024", "Net|2100|2230", "Costs|1900|1800"]);
        // Nothing says what the first of these is.
        check(1, &["|10|20", "Net|4|2", "Costs|7|5"]);
    }

    #[test]
    fn names_over_several_columns_have_names_under_them() {
        check(
            2,
            &[
                "Item|Sales|<|Costs|<",
                "^|2023|2024|2023|2024",
                "Net|1|2|3|4",
            ],
        );
        check(
            2,
            &[
                "|Sales|<|Costs|<",
                "Item|2023|2024|2023|2024",
                "Net|1|2|3|4",
            ],
        );
        check(
            3,
            &[
                "|Sales|<|Costs|<",
                "|2023|2024|2023|2024",
                "Item|tons|tons|kg|kg",
                "Net|1|2|3|4",
            ],
        );
        // An empty corner is as high as the names beside it.
        check(2, &["|Sales|<", "^|2023|2024", "Net|1|2"]);
    }

    #[test]
    fn years_and_limits_under_one_name_divide_it() {
        check(
            2,
            &[
                "Item|Days late|<|<",
                "|30|60|90",
                "Net|1|2|3",
                "Costs|4|5|6",
            ],
        );
        // The same numbers under names of their own are the first values.
        check(1, &["Item|A|B|C", "Net|30|60|90", "Costs|4|5|6"]);
    }

    #[test]
    fn a_row_that_numbers_the_columns_is_one_of_names() {
        check(2, &["Item|Sales|Costs", "(1)|(2)|(3)", "Net|1|2"]);
        check(2, &["|Sales|Costs", "|(a)|(b) = (a) - 1", "Net|1|2"]);
    }

    #[test]
    fn a_section_of_the_body_is_no_row_of_names() {
        check(1, &["Item|2023|2024", "Assets|<|<", "Cash|1|2"]);
        check(1, &["Item|Kind|Colour", "First group||", "Car|big|red"]);
    }

    #[test]
    fn a_title_over_all_of_a_table_comes_before_its_names() {
        check(2, &["Sales by region|<|<", "Item|2023|2024", "Net|1|2"]);
        // Over two columns only when a row of names follows it.
        check(2, &["Sales by region|<", "Item|Amount", "Net|1"]);
        check(1, &["Sales by region|<", "Item|Amount", "Net|small"]);
    }

    #[test]
    fn words_over_columns_of_numbers_name_them() {
        check(
            2,
            &[
                "Item|First|Second",
                "of all|quarter|quarter",
                "Net|1|2",
                "Costs|3|4",
                "Tax|5|6",
                "Rest|7|8",
            ],
        );
        check(
            1,
            &["Item|First|Second", "Net|small|quarter", "Costs|big|b"],
        );
    }

    #[test]
    fn some_rows_are_always_left_for_the_body() {
        check(1, &["a", "b"]);
        check(1, &["Item|A|B", "^|C|D"]);
        check(1, &["Only a title|<|<", "Another one|<|<"]);
    }
}
