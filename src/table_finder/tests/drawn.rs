// SPDX-License-Identifier: Apache-2.0

//! Tables that a page draws lines or boxes for.

use super::super::made::{At::*, Made, lattice, level, run, run_over, shade, upright};

/// Where the texts of a grid of three columns begin.
const COLUMNS: [super::super::made::At; 3] = [From(76.0), From(204.0), From(304.0)];

/// The upright lines of that grid.
const XS: [f64; 4] = [72.0, 200.0, 300.0, 400.0];

const ROWS: [&str; 4] = [
    "Item|2022|2023",
    "Net sales|11|12",
    "Costs|21|22",
    "Taxes|31|32",
];

const TABLE: [&str; 5] = [
    "Item|2022|2023",
    "=",
    "Net sales|11|12",
    "Costs|21|22",
    "Taxes|31|32",
];

#[test]
fn a_grid_of_lines_has_a_cell_between_each_two_of_them() {
    let made = Made::default().rows(686.0, 20.0, &COLUMNS, &ROWS);
    made.lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]))
        .has(&[&TABLE]);
}

#[test]
fn a_cell_goes_over_the_columns_and_rows_that_no_line_parts() {
    // The name of the first column is in two rows, and one over the values in
    // two columns.
    let made = Made::default()
        .texts([run(76.0, 696.0, "Item"), run_over(300.0, 706.0, "Sales")])
        .rows(
            686.0,
            20.0,
            &COLUMNS,
            &["|2022|2023", "Net|11|12", "Costs|21|22"],
        )
        .ruled(&[720.0, 680.0, 660.0, 640.0], 72.0, 400.0)
        .ruled(&[700.0], 200.0, 400.0)
        .lines([72.0, 200.0, 400.0].map(|x| upright(x, 640.0, 720.0)))
        .lines([upright(300.0, 640.0, 700.0)]);
    made.has(&[&[
        "Item|Sales|<",
        "^|2022|2023",
        "=",
        "Net|11|12",
        "Costs|21|22",
    ]]);
}

#[test]
fn rows_without_lines_between_them_are_parted_by_their_texts() {
    // Only the names have a line under them.
    let made = Made::default().rows(686.0, 14.0, &COLUMNS, &ROWS);
    made.lines(lattice(&XS, &[700.0, 680.0, 640.0]))
        .has(&[&TABLE]);
}

#[test]
fn columns_without_lines_between_them_are_parted_by_their_texts() {
    let made = Made::default().rows(686.0, 20.0, &COLUMNS, &ROWS);
    made.lines(lattice(
        &[72.0, 400.0],
        &[700.0, 680.0, 660.0, 640.0, 620.0],
    ))
    .has(&[&TABLE]);
}

#[test]
fn a_cell_with_two_lines_of_text_is_one() {
    let made = Made::default()
        .rows(
            690.0,
            20.0,
            &COLUMNS,
            &["Item|2022|2023", "Net sales|11|12", "Costs|21|22"],
        )
        .texts([run(76.0, 639.0, "of all")]);
    made.lines(lattice(&XS, &[706.0, 686.0, 665.0, 632.0]))
        .has(&[&[
            "Item|2022|2023",
            "=",
            "Net sales|11|12",
            "Costs of all|21|22",
        ]]);
}

#[test]
fn names_above_a_grid_are_of_its_columns() {
    let made = Made::default().rows(706.0, 20.0, &COLUMNS, &ROWS);
    made.lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0]))
        .has(&[&TABLE]);
}

#[test]
fn names_drawn_apart_from_the_values_are_of_them() {
    // A grid with nothing but names stands over rows without lines.
    let made = Made::default().rows(686.0, 14.0, &COLUMNS, &ROWS);
    made.lines(lattice(&XS, &[700.0, 682.0])).has(&[&TABLE]);
}

#[test]
fn grids_with_the_same_columns_are_one_table() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .rows(596.0, 20.0, &COLUMNS, &["Interest|41|42", "Other|51|52"])
        .lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]))
        .lines(lattice(&XS, &[610.0, 590.0, 570.0]));
    let mut table = TABLE.to_vec();
    table.extend(["Interest|41|42", "Other|51|52"]);
    made.has(&[&table]);
}

#[test]
fn a_grid_with_names_of_its_own_is_a_table_of_its_own() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .rows(
            596.0,
            20.0,
            &COLUMNS,
            &["Item|2022|2023", "Interest|41|42", "Other|51|52"],
        )
        .lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]))
        .lines(lattice(&XS, &[610.0, 590.0, 570.0, 550.0]));
    made.has(&[
        &TABLE,
        &["Item|2022|2023", "=", "Interest|41|42", "Other|51|52"],
    ]);
}

#[test]
fn every_second_row_on_a_ground_of_its_own_is_one_table() {
    let rows = [
        "Item|2022|2023",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
        "Interest|41|42",
        "Other|51|52",
    ];
    let made = Made::default().rows(686.0, 20.0, &COLUMNS, &rows);
    let grounds = [680.0, 640.0, 600.0].into_iter().flat_map(|y| {
        XS.windows(2)
            .map(move |pair| shade(pair[0], y, pair[1] - pair[0], 20.0))
    });
    made.boxes(grounds.collect::<Vec<_>>()).has(&[&[
        "Item|2022|2023",
        "=",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
        "Interest|41|42",
        "Other|51|52",
    ]]);
}

#[test]
fn a_sign_in_a_column_of_its_own_is_of_the_number_beside_it() {
    let columns = [From(76.0), From(190.0), To(260.0), From(290.0), To(360.0)];
    let made = Made::default().rows(
        686.0,
        20.0,
        &columns,
        &[
            "Item||2022||2023",
            "Net sales|$|1,100|$|1,200",
            "Costs|$|2,100|$|2,200",
        ],
    );
    made.lines(lattice(
        &[72.0, 186.0, 200.0, 286.0, 300.0, 370.0],
        &[700.0, 680.0, 660.0, 640.0],
    ))
    .has(&[&[
        "Item|2022|2023",
        "=",
        "Net sales|$1,100|$1,200",
        "Costs|$2,100|$2,200",
    ]]);
}

#[test]
fn a_text_that_hangs_over_the_side_of_a_grid_is_in_it_once() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS[..3])
        .rows(
            626.0,
            20.0,
            &[From(60.0), From(204.0), From(304.0)],
            &["Taxes on it|31|32"],
        );
    let table = [
        "Item|2022|2023",
        "=",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes on it|31|32",
    ];
    made.lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]))
        .has(&[&table]);
}

#[test]
fn a_text_on_the_line_between_two_grids_is_in_one_of_them() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .rows(596.0, 20.0, &COLUMNS, &["Interest|41|42", "Other|51|52"])
        .texts([run(76.0, 611.0, "All")])
        .lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 615.0]))
        .lines(lattice(&XS, &[615.0, 590.0, 570.0]));
    let found = made.found();
    let words: Vec<(usize, usize)> = found.grids.iter().flat_map(|grid| grid.words()).collect();
    let mut once = words.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), words.len());
    assert_eq!(once.len(), 3 * 6 + 2, "no text is lost");
}

#[test]
fn a_dashed_line_is_a_line() {
    let dashes = |y: f64| {
        (0..41).map(move |k| level(y, 72.0 + 8.0 * f64::from(k), 77.0 + 8.0 * f64::from(k)))
    };
    let made = Made::default().rows(686.0, 20.0, &COLUMNS, &ROWS);
    let lines = [700.0, 680.0, 660.0, 640.0, 620.0]
        .into_iter()
        .flat_map(dashes);
    made.lines(lines.collect::<Vec<_>>())
        .lines(XS.map(|x| upright(x, 620.0, 700.0)))
        .has(&[&TABLE]);
}

#[test]
fn names_drawn_as_a_grid_of_their_own_are_of_the_one_below() {
    // Two rows of names in a grid, a small space, and the values in another.
    let made = Made::default()
        .rows(
            686.0,
            20.0,
            &COLUMNS,
            &["Item|Paid|Owed", "of all|in a year|at its end"],
        )
        .rows(643.0, 20.0, &COLUMNS, &ROWS[1..])
        .lines(lattice(&XS, &[700.0, 680.0, 660.0]))
        .lines(lattice(&XS, &[657.0, 637.0, 617.0, 597.0]));
    made.has(&[&[
        "Item|Paid|Owed",
        "of all|in a year|at its end",
        "=",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
    ]]);
}

#[test]
fn a_grid_of_names_a_little_above_the_values_is_no_table_of_its_own() {
    // A title over all columns and their names, and the values further down
    // than the next row of the same grid would be.
    let made = Made::default()
        .texts([run_over(236.0, 686.0, "Sales of the year")])
        .rows(666.0, 20.0, &COLUMNS, &ROWS[..1])
        .rows(639.0, 20.0, &COLUMNS, &ROWS[1..])
        .ruled(&[700.0, 680.0, 660.0], 72.0, 400.0)
        .lines([72.0, 400.0].map(|x| upright(x, 660.0, 700.0)))
        .lines([200.0, 300.0].map(|x| upright(x, 660.0, 680.0)))
        .lines(lattice(&XS, &[653.0, 633.0, 613.0, 593.0]));
    // The title is said of the table, and is a text of the page.
    made.has(&[&TABLE]);
}

#[test]
fn names_drawn_with_other_lines_than_the_values_are_no_table_of_their_own() {
    // The values have lines between their rows alone.
    let made = Made::default()
        .rows(
            686.0,
            20.0,
            &COLUMNS,
            &["Item|Paid|Owed", "of all|in a year|at its end"],
        )
        .rows(643.0, 20.0, &COLUMNS, &ROWS[1..])
        .lines(lattice(&XS, &[700.0, 680.0, 660.0]))
        .lines(lattice(&[72.0, 400.0], &[656.0, 637.0, 617.0, 597.0]));
    made.has(&[&[
        "Item|Paid|Owed",
        "of all|in a year|at its end",
        "=",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
    ]]);
}

#[test]
fn rows_without_lines_go_on_with_the_grid_above_them() {
    // The rows of a second year stand a little apart, and no lines are drawn
    // for them.
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .rows(
            597.0,
            20.0,
            &COLUMNS,
            &["Net sales|41|42", "Costs|51|52", "Taxes|61|62"],
        )
        .lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]));
    let mut table = TABLE.to_vec();
    table.extend(["Net sales|41|42", "Costs|51|52", "Taxes|61|62"]);
    made.has(&[&table]);
}

#[test]
fn a_table_right_below_a_grid_with_other_columns_is_found_as_well() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .rows(
            600.0,
            14.0,
            &[From(76.0), To(230.0), To(290.0), To(350.0)],
            &["Paid|Low|Mean|High", "Rent|51|52|53", "Wages|61|62|63"],
        )
        .lines(lattice(&XS, &[700.0, 680.0, 660.0, 640.0, 620.0]));
    made.has(&[
        &TABLE,
        &["Paid|Low|Mean|High", "=", "Rent|51|52|53", "Wages|61|62|63"],
    ]);
}

#[test]
fn a_name_over_the_second_column_alone_is_a_name() {
    // The column of the rows' names has none of its own, so the line of names
    // has one text, as a title has.
    let made = Made::default()
        .texts([run(360.0, 375.0, "Value")])
        .rows(
            320.0,
            100.0,
            &[From(60.0), From(360.0)],
            &["Pack|OCR body", "Application|Search"],
        )
        .ruled(&[360.0, 275.0, 170.0], 30.0, 590.0)
        .lines([upright(330.0, 168.0, 362.0)]);
    made.has(&[&["|Value", "=", "Pack|OCR body", "Application|Search"]]);
}

#[test]
fn titles_and_notes_around_a_grid_are_not_of_it() {
    // Each of them is a text alone in its line, like those of a first column.
    let made = Made::default()
        .rows(
            740.0,
            15.0,
            &[From(72.0)],
            &["The Company", "Program", "Land", "Edition of April"],
        )
        .rows(667.0, 17.0, &[From(88.0)], &["Type of home", "All forms"])
        .rows(
            636.0,
            15.0,
            &[Over(180.0), Over(256.0)],
            &["Type|Factor", "First|1.000", "Second|1.100", "Summer|1.200"],
        )
        .lines(lattice(
            &[142.0, 218.0, 294.0],
            &[647.0, 632.0, 617.0, 602.0, 587.0],
        ))
        .rows(
            570.0,
            15.0,
            &[From(72.0)],
            &["More of this is on the next page."],
        );
    made.has(&[&[
        "Type|Factor",
        "=",
        "First|1.000",
        "Second|1.100",
        "Summer|1.200",
    ]]);
}

#[test]
fn a_row_with_its_lines_or_its_ground_is_a_piece_of_the_table_around_it() {
    // Lines under the names, one row on a ground of its own, lines under the
    // last, and nothing around the others.
    let rows = [
        "Options|Number|Price|Value",
        "Held before|6,035|24.81|5,154",
        "Granted|1,005|23.64|1,021",
        "Forfeited|491|29.60|1,012",
        "Exercised|191|19.07|1,013",
        "Held after|6,358|24.43|25,878",
    ];
    let columns = [From(76.0), To(280.0), To(360.0), To(440.0)];
    let parts = [(72.0, 128.0), (200.0, 84.0), (284.0, 80.0), (364.0, 80.0)];
    let made =
        Made::default()
            .rows(686.0, 14.0, &columns, &rows)
            .lines(parts.iter().flat_map(|&(x, width)| {
                [682.0, 668.0, 626.0, 612.0].map(|y| level(y, x, x + width))
            }))
            .boxes(parts.iter().map(|&(x, width)| shade(x, 640.0, width, 14.0)));
    made.has(&[&[rows[0], "=", rows[1], rows[2], rows[3], rows[4], rows[5]]]);
}
