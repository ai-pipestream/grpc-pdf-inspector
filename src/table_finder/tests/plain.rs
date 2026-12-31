// SPDX-License-Identifier: Apache-2.0

//! Tables that only the places of their texts show, with a rule or two.

use super::super::Area;
use super::super::made::{At, At::*, Made, bold, level, prose, run, run_over, sized};

const COLUMNS: [At; 4] = [From(72.0), To(230.0), To(300.0), To(370.0)];

const ROWS: [&str; 5] = [
    "Item|2021|2022|2023",
    "Net sales|11|12|13",
    "Costs|21|22|23",
    "Taxes|31|32|33",
    "Interest|41|42|43",
];

const TABLE: [&str; 6] = [
    "Item|2021|2022|2023",
    "=",
    "Net sales|11|12|13",
    "Costs|21|22|23",
    "Taxes|31|32|33",
    "Interest|41|42|43",
];

#[test]
fn texts_in_rows_and_columns_are_a_table() {
    Made::default()
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .has(&[&TABLE]);
}

#[test]
fn prose_around_a_table_is_not_of_it() {
    Made::default()
        .texts(prose(740.0, 72.0, 3, 12))
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .texts(prose(610.0, 72.0, 5, 12))
        .has(&[&TABLE]);
}

#[test]
fn a_table_beside_a_column_of_text_is_one_of_its_own() {
    // The page is set in two columns, and the lines of the right one stand
    // as high as the rows of the table in the left one.
    let columns = [From(54.0), To(170.0), To(220.0), To(270.0)];
    let made = Made::default()
        .texts(prose(740.0, 54.0, 4, 10))
        .rows(686.0, 12.0, &columns, &ROWS)
        .texts(prose(620.0, 54.0, 12, 10))
        .texts(prose(740.0, 320.0, 22, 10));
    made.has(&[&TABLE]);
}

#[test]
fn two_tables_of_the_same_names_side_by_side_are_two() {
    let columns = [
        From(72.0),
        To(170.0),
        To(220.0),
        From(300.0),
        To(390.0),
        To(440.0),
    ];
    let made = Made::default().rows(
        686.0,
        14.0,
        &columns,
        &[
            "Item|2022|2023|Item|2022|2023",
            "Net sales|11|12|Rent|51|52",
            "Costs|21|22|Wages|61|62",
            "Taxes|31|32|Paper|71|72",
            "Interest|41|42|Power|81|82",
        ],
    );
    made.has(&[
        &[
            "Item|2022|2023",
            "=",
            "Net sales|11|12",
            "Costs|21|22",
            "Taxes|31|32",
            "Interest|41|42",
        ],
        &[
            "Item|2022|2023",
            "=",
            "Rent|51|52",
            "Wages|61|62",
            "Paper|71|72",
            "Power|81|82",
        ],
    ]);
}

#[test]
fn names_that_come_again_further_down_begin_another_table() {
    let first = [
        "Item|2021|2022|2023",
        "Net sales|11|12|13",
        "Costs|21|22|23",
        "Taxes|31|32|33",
    ];
    let rows = ["Rent|51|52|53", "Wages|61|62|63", "Paper|71|72|73"];
    // The same names, or others with nothing over the labels.
    for names in ["Item|2021|2022|2023", "|North|South|West"] {
        let made = Made::default()
            .rows(686.0, 14.0, &COLUMNS, &first)
            .rows(630.0, 14.0, &COLUMNS, &[names])
            .rows(616.0, 14.0, &COLUMNS, &rows);
        made.has(&[
            &[first[0], "=", first[1], first[2], first[3]],
            &[names, "=", rows[0], rows[1], rows[2]],
        ]);
    }
}

#[test]
fn a_wide_space_parts_two_tables() {
    let made = Made::default().rows(686.0, 14.0, &COLUMNS, &ROWS).rows(
        560.0,
        14.0,
        &[From(72.0), To(230.0), To(300.0)],
        &["City|Rain|Sun", "Oslo|51|52", "Rome|61|62", "Bern|71|72"],
    );
    made.has(&[
        &TABLE,
        &[
            "City|Rain|Sun",
            "=",
            "Oslo|51|52",
            "Rome|61|62",
            "Bern|71|72",
        ],
    ]);
}

#[test]
fn rows_further_down_without_names_go_on_with_the_table() {
    let made = Made::default().rows(686.0, 14.0, &COLUMNS, &ROWS).rows(
        588.0,
        14.0,
        &COLUMNS,
        &["Rent|51|52|53", "Wages|61|62|63"],
    );
    let mut table = TABLE.to_vec();
    table.extend(["Rent|51|52|53", "Wages|61|62|63"]);
    made.has(&[&table]);
}

#[test]
fn a_column_far_from_the_others_is_of_the_table() {
    let columns = [From(72.0), To(230.0), To(300.0), To(520.0)];
    Made::default()
        .rows(686.0, 14.0, &columns, &ROWS)
        .has(&[&TABLE]);
}

#[test]
fn a_table_of_words_has_the_names_that_are_bold() {
    let columns = [From(72.0), From(200.0), From(330.0)];
    let made = Made::default()
        .texts([
            bold(run(72.0, 700.0, "Name")),
            bold(run(200.0, 700.0, "Place")),
            bold(run(330.0, 700.0, "Work")),
        ])
        .rows(
            686.0,
            14.0,
            &columns,
            &[
                "Anna|Oslo|writes",
                "Bert|Rome|cooks",
                "Cora|Bern|sings",
                "Dave|Cork|drives",
            ],
        );
    made.has(&[&[
        "Name|Place|Work",
        "=",
        "Anna|Oslo|writes",
        "Bert|Rome|cooks",
        "Cora|Bern|sings",
        "Dave|Cork|drives",
    ]]);
}

#[test]
fn words_on_the_left_of_ruled_values_are_their_labels() {
    // The rules go over the values alone.
    let made = Made::default().rows(686.0, 14.0, &COLUMNS, &ROWS);
    made.ruled(&[697.0, 682.0, 626.0], 200.0, 372.0)
        .has(&[&TABLE]);
}

#[test]
fn names_under_a_name_over_a_rule_are_two_rows() {
    let made = Made::default()
        .texts([run_over(330.0, 700.0, "Plan")])
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .lines([level(697.0, 270.0, 372.0)]);
    made.has(&[&[
        "Item|2021|Plan|<",
        "^|^|2022|2023",
        "=",
        "Net sales|11|12|13",
        "Costs|21|22|23",
        "Taxes|31|32|33",
        "Interest|41|42|43",
    ]]);
}

#[test]
fn each_place_that_may_hold_a_table_is_looked_at() {
    let towns = ["City|Rain|Sun", "Oslo|51|52", "Rome|61|62", "Bern|71|72"];
    let made = Made::default()
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .rows(300.0, 14.0, &[From(72.0), To(230.0), To(300.0)], &towns)
        .region(Area {
            left: 72.0,
            bottom: 258.0,
            right: 300.0,
            top: 310.0,
        })
        .region(Area {
            left: 72.0,
            bottom: 630.0,
            right: 370.0,
            top: 696.0,
        });
    made.has(&[&TABLE, &[towns[0], "=", towns[1], towns[2], towns[3]]]);
}

#[test]
fn a_place_over_two_columns_of_the_page_is_looked_at_in_each() {
    // In the right column of the page only one line stands in that place.
    let columns = [From(54.0), To(170.0), To(220.0), To(270.0)];
    let made = Made::default()
        .texts(prose(740.0, 54.0, 4, 10))
        .rows(686.0, 12.0, &columns, &ROWS)
        .texts(prose(620.0, 54.0, 12, 10))
        .texts(prose(740.0, 320.0, 4, 10))
        .texts(prose(640.0, 320.0, 14, 10))
        .region(Area {
            left: 54.0,
            bottom: 636.0,
            right: 540.0,
            top: 696.0,
        });
    made.has(&[&TABLE]);
}

#[test]
fn a_section_in_the_middle_is_a_row_over_all_columns() {
    let more = ["Rent|51|52|53", "Wages|61|62|63"];
    // Between two rules, and without any.
    for rules in [&[626.0, 608.0][..], &[]] {
        let made = Made::default()
            .rows(686.0, 14.0, &COLUMNS, &ROWS)
            .texts([run_over(221.0, 613.0, "Paid to others")])
            .rows(596.0, 14.0, &COLUMNS, &more)
            .ruled(&[700.0, 682.0, 575.0], 72.0, 372.0)
            .ruled(rules, 72.0, 372.0);
        let mut table = TABLE.to_vec();
        table.extend(["Paid to others|<|<|<", more[0], more[1]]);
        made.has(&[&table]);
    }
}

#[test]
fn a_text_alone_in_a_column_is_no_section() {
    let columns = [From(72.0), To(200.0), To(300.0)];
    let rows = [
        "Item|2021|2022",
        "Net sales|10,000|10,200",
        "Costs|n.a.|10,300",
        "|n.a.|",
        "Rent|10,100|10,400",
    ];
    // Its column is in the middle of the table, but it ends with the values.
    let made =
        Made::default()
            .rows(686.0, 14.0, &columns, &rows)
            .ruled(&[700.0, 682.0], 72.0, 302.0);
    made.has(&[&[rows[0], "=", rows[1], rows[2], rows[3], rows[4]]]);
}

#[test]
fn a_label_with_two_lines_is_of_the_values_beside_one_of_them() {
    let made = Made::default().rows(
        686.0,
        12.0,
        &COLUMNS,
        &[
            "Item|2021|2022|2023",
            "Net sales of|||",
            "all goods|11|12|13",
            "Costs|21|22|23",
            "Taxes that|31|32|33",
            "others owe|||",
            "Interest|41|42|43",
        ],
    );
    made.has(&[&[
        "Item|2021|2022|2023",
        "=",
        "Net sales of all goods|11|12|13",
        "Costs|21|22|23",
        "Taxes that others owe|31|32|33",
        "Interest|41|42|43",
    ]]);
}

#[test]
fn numbers_with_a_raised_sign_and_an_error_are_values() {
    let columns = [From(72.0), To(230.0), To(300.0)];
    let mut made = Made::default().rows(
        686.0,
        14.0,
        &columns,
        &[
            "Method|Speed|Memory",
            "First|1.52|20.1",
            "Second|1.61|19.8",
            "Third|1.75|18.9",
        ],
    );
    for row in 0..3 {
        // A small error behind the number, and a sign above the line.
        let y = 672.0 - 14.0 * f64::from(row);
        made = made.texts([
            sized(run(231.0, y, "±.02"), 6.0),
            sized(run(301.0, y + 4.0, "*"), 6.0),
        ]);
    }
    let found = made.found();
    assert_eq!(found.grids.len(), 1);
    let table = &found.grids[0];
    assert_eq!(
        (table.count_rows(), table.count_columns(), table.names),
        (4, 3, Some(1))
    );
}

#[test]
fn years_with_an_amount_each_are_a_table() {
    // Counted lines as well, but what stands beside them are values.
    let rows = [
        "Year|Amount",
        "2021|11,000",
        "2022|12,500",
        "2023|13,250",
        "2024|14,100",
    ];
    let made = Made::default().rows(686.0, 14.0, &[From(72.0), To(200.0)], &rows);
    made.ruled(&[682.0], 72.0, 202.0)
        .has(&[&[rows[0], "=", rows[1], rows[2], rows[3], rows[4]]]);
}

#[test]
fn words_over_the_values_beside_two_columns_of_labels_are_names() {
    let columns = [From(72.0), From(150.0), To(300.0), To(370.0)];
    let rows = [
        "Group|Item|Before|After",
        "First|Net sales|11|12",
        "|Costs|21|22",
        "Second|Net sales|31|32",
        "|Costs|41|42",
    ];
    let made = Made::default().rows(686.0, 14.0, &columns, &rows);
    made.has(&[&[rows[0], "=", rows[1], rows[2], rows[3], rows[4]]]);
}

#[test]
fn a_line_between_two_rows_of_values_that_goes_on_with_none_is_a_row() {
    let rows = [
        "Item|2021|2022|2023",
        "Net sales|11|12|13",
        "Costs|21|22|23",
        "Paid to others:|||",
        "Rent|31|32|33",
        "Wages|41|42|43",
    ];
    let made = Made::default().rows(686.0, 12.0, &COLUMNS, &rows);
    made.has(&[&[rows[0], "=", rows[1], rows[2], rows[3], rows[4], rows[5]]]);
}
