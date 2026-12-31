// SPDX-License-Identifier: Apache-2.0

use super::super::Line;
use super::super::made::{At::*, SHEET, level, prose, rows, run, run_over};
use super::*;

/// How many texts each part of a page has.
fn parts(runs: Vec<Run>, lines: Vec<Line>, drawn: &[Area]) -> Vec<usize> {
    let page = Page::new(runs, lines, Vec::new(), SHEET);
    PageColumns::of(&page, drawn)
        .all()
        .map(|part| part.runs.len())
        .collect()
}

/// Two columns of text, from 72 and from 322.
fn columns(top: f64, lines: usize) -> Vec<Run> {
    [
        prose(top, 72.0, lines, 10),
        prose(top - 5.0, 322.0, lines, 10),
    ]
    .concat()
}

#[test]
fn a_page_of_one_column_is_one_page() {
    let page = Page::new(prose(700.0, 72.0, 20, 10), Vec::new(), Vec::new(), SHEET);
    let columns = PageColumns::of(&page, &[]);
    assert!(columns.is_one());
    assert_eq!(
        columns
            .all()
            .map(|part| part.runs.len())
            .collect::<Vec<_>>(),
        [20]
    );
    // The same with lines over all of the page.
    assert_eq!(parts(prose(700.0, 72.0, 20, 19), Vec::new(), &[]), [20]);
}

#[test]
fn each_column_of_text_is_a_page_of_its_own() {
    // A heading over both, and what is drawn in one of them.
    let mut runs = columns(700.0, 10);
    runs.push(run_over(
        312.0,
        720.0,
        "What this text is about, said over both of the columns",
    ));
    let page = Page::new(runs, vec![level(500.0, 72.0, 200.0)], Vec::new(), SHEET);
    let columns = PageColumns::of(&page, &[]);
    assert!(!columns.is_one());
    assert_eq!(
        (
            columns.at(100.0, 650.0).runs.len(),
            columns.at(400.0, 650.0).runs.len()
        ),
        (10, 10)
    );
    assert_eq!(
        (
            columns.at(100.0, 650.0).lines.len(),
            columns.at(400.0, 650.0).lines.len()
        ),
        (1, 0)
    );
    assert!(
        std::ptr::eq(columns.at(100.0, 725.0), columns.at(400.0, 725.0)),
        "the page is one above them"
    );
    assert_eq!(columns.at(100.0, 725.0).runs.len(), 1);
    assert_eq!(columns.at(100.0, 100.0).runs.len(), 10);
}

#[test]
fn a_few_lines_beside_each_other_are_no_columns() {
    assert_eq!(parts(columns(700.0, 2), Vec::new(), &[]), [4]);
    // Five lines on each side are not enough either, six are.
    let one_side =
        |lines: usize| [prose(700.0, 72.0, lines, 10), prose(695.0, 322.0, 3, 10)].concat();
    assert_eq!(parts(one_side(3), Vec::new(), &[]).len(), 2);
    assert_eq!(parts(one_side(2), Vec::new(), &[]).len(), 1);
}

#[test]
fn a_column_without_prose_is_as_wide_as_the_one_beside_it() {
    // Short lines and a table on the right, prose on the left.
    let mut runs = prose(700.0, 72.0, 12, 10);
    runs.extend(rows(
        690.0,
        14.0,
        &[From(322.0), To(480.0), To(552.0)],
        &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
    ));
    assert_eq!(parts(runs, Vec::new(), &[]), [12, 12]);
    // The same on the other side.
    let mut runs = prose(700.0, 322.0, 12, 10);
    runs.extend(rows(
        690.0,
        14.0,
        &[From(72.0), To(230.0), To(302.0)],
        &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
    ));
    assert_eq!(parts(runs, Vec::new(), &[]), [12, 12]);
}

/// Two columns of text over and under the rows of a table that is as wide
/// as both.
fn around(rows: Vec<Run>) -> Vec<Run> {
    [columns(700.0, 8), rows, columns(480.0, 8)].concat()
}

fn wide_table() -> Vec<Run> {
    let columns = [From(72.0), To(250.0), To(350.0), To(450.0), To(552.0)];
    rows(
        580.0,
        14.0,
        &columns,
        &[
            "Item|2021|2022|2023|2024",
            "Net sales|11|12|13|14",
            "Costs|21|22|23|24",
            "Taxes|31|32|33|34",
        ],
    )
}

#[test]
fn a_wide_table_has_the_lines_right_above_and_below_its_values() {
    // Names that are no years, set in from where the other column begins,
    // and a last line without values.
    let columns = [From(72.0), To(250.0), To(400.0), To(476.0), To(552.0)];
    let mut runs = rows(
        580.0,
        14.0,
        &columns,
        &[
            "Item|North|South|East|West",
            "Net sales|11|12|13|14",
            "Costs|21|22|23|24",
        ],
    );
    runs.push(run(72.0, 538.0, "Taxes not known"));
    let page = Page::new(around(runs), Vec::new(), Vec::new(), SHEET);
    let columns = PageColumns::of(&page, &[]);
    assert_eq!(columns.at(500.0, 565.0).runs.len(), 16);
    assert!(std::ptr::eq(
        columns.at(500.0, 565.0),
        columns.at(100.0, 541.5)
    ));
}

#[test]
fn a_table_as_wide_as_both_columns_is_not_cut() {
    let page = Page::new(around(wide_table()), Vec::new(), Vec::new(), SHEET);
    let columns = PageColumns::of(&page, &[]);
    let table = columns.at(100.0, 555.0);
    assert_eq!(table.runs.len(), 20);
    assert!(std::ptr::eq(table, columns.at(500.0, 555.0)));
    assert_eq!(columns.at(100.0, 650.0).runs.len(), 8);
    assert_eq!(columns.at(500.0, 450.0).runs.len(), 8);
}

#[test]
fn values_that_stand_alone_are_of_their_own_column() {
    // Numbers in the right column, some at the height of a line on the
    // left.
    let left = rows(
        580.0,
        14.0,
        &[From(72.0), From(72.0)],
        &["Net", "", "Costs", "", "Taxes", ""],
    );
    let right = rows(
        580.0,
        14.0,
        &[To(450.0)],
        &["11", "12", "13", "14", "15", "16"],
    );
    let page = Page::new(
        around([left, right].concat()),
        Vec::new(),
        Vec::new(),
        SHEET,
    );
    let columns = PageColumns::of(&page, &[]);
    assert!(!std::ptr::eq(
        columns.at(100.0, 555.0),
        columns.at(500.0, 555.0)
    ));
}

#[test]
fn a_grid_or_a_rule_over_both_columns_ends_them() {
    let page = Page::new(columns(700.0, 20), Vec::new(), Vec::new(), SHEET);
    let is_one_at =
        |columns: &PageColumns, y: f64| std::ptr::eq(columns.at(100.0, y), columns.at(500.0, y));
    let grid = Area {
        left: 100.0,
        bottom: 560.0,
        right: 500.0,
        top: 600.0,
    };
    let cut = PageColumns::of(&page, &[grid]);
    assert!(is_one_at(&cut, 580.0) && !is_one_at(&cut, 650.0) && !is_one_at(&cut, 500.0));
    // One in the left column parts nothing.
    let small = Area {
        right: 280.0,
        ..grid
    };
    assert!(!is_one_at(&PageColumns::of(&page, &[small]), 580.0));
    // Between three rules of one length are the rows of a table, and not
    // two columns of text.
    let rules = [610.0, 530.0, 450.0].map(|y| level(y, 72.0, 552.0));
    let ruled = Page::new(columns(700.0, 20), rules.to_vec(), Vec::new(), SHEET);
    let ruled = PageColumns::of(&ruled, &[]);
    assert!(is_one_at(&ruled, 570.0) && !is_one_at(&ruled, 650.0));
    // Two of them may stand over and under two columns.
    let two = Page::new(columns(700.0, 20), rules[..2].to_vec(), Vec::new(), SHEET);
    assert!(!is_one_at(&PageColumns::of(&two, &[]), 570.0));
}

#[test]
fn a_text_over_the_space_ends_the_columns() {
    let mut runs = columns(700.0, 10);
    runs.push(run(
        200.0,
        570.0,
        "a line that goes over the space between the two",
    ));
    runs.extend(columns(550.0, 10));
    assert_eq!(parts(runs, Vec::new(), &[]), [10, 10, 1, 10, 10]);
}

#[test]
fn the_lines_of_a_list_of_contents_are_prose() {
    let entry = |text: &str| Phrase::new((0.0, 10.0), (0.0, 230.0), text, 612.0).is_prose;
    assert!(entry("Costs ........................ 12") && entry("these words are some of those"));
    assert!(!entry("four words are few") && !entry("11 12 13 14 15 16 17"));
}
