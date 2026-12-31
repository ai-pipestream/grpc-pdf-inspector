// SPDX-License-Identifier: Apache-2.0

//! What the caption of a table, of a figure or of a program says of what
//! stands beside it.

use super::super::Line;
use super::super::made::{At, At::*, Made, lattice, level, prose, run, shade, upright};

const COLUMNS: [At; 3] = [From(80.0), From(180.0), From(280.0)];

const ROWS: [&str; 4] = [
    "Name|Place|Work",
    "Anna|Oslo|writes",
    "Bert|Rome|cooks",
    "Cora|Bern|sings",
];

const TABLE: [&str; 5] = [
    "Name|Place|Work",
    "=",
    "Anna|Oslo|writes",
    "Bert|Rome|cooks",
    "Cora|Bern|sings",
];

/// The rules of a table: over it, under its names and under its last row.
fn rules(ys: [f64; 3]) -> Vec<Line> {
    ys.map(|y| level(y, 72.0, 380.0)).to_vec()
}

#[test]
fn the_rules_below_a_caption_bound_its_table() {
    // The text under the last rule stands as close as a row.
    let made = Made::default()
        .texts([
            run(72.0, 712.0, "Table 1: People and what they do"),
            run(80.0, 620.0, "Note"),
        ])
        .texts([run(180.0, 620.0, "Names"), run(280.0, 620.0, "changed")])
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .lines(rules([700.0, 682.0, 635.0]));
    made.has(&[&TABLE]);
}

#[test]
fn a_caption_may_stand_under_its_table() {
    let made = Made::default()
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .lines(rules([700.0, 682.0, 635.0]))
        .texts([run(72.0, 622.0, "Table 1: People and what they do")]);
    made.has(&[&TABLE]);
}

#[test]
fn a_caption_of_several_lines_is_no_row() {
    let made = Made::default()
        .texts([
            run(72.0, 722.0, "Table 1: People who live in some town, and"),
            run(72.0, 710.0, "what they do"),
        ])
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .lines(rules([700.0, 682.0, 635.0]));
    made.has(&[&TABLE]);
}

#[test]
fn two_tables_between_rules_with_a_gap_are_two() {
    let made = Made::default()
        .texts([run(72.0, 712.0, "Table 1: People and what they do")])
        .rows(686.0, 14.0, &COLUMNS, &ROWS)
        .lines(rules([700.0, 682.0, 635.0]))
        .rows(
            616.0,
            14.0,
            &COLUMNS,
            &["Name|Place|Work", "Dave|Cork|drives", "Emma|Lyon|paints"],
        )
        .lines(rules([630.0, 612.0, 579.0]));
    made.has(&[
        &TABLE,
        &[
            "Name|Place|Work",
            "=",
            "Dave|Cork|drives",
            "Emma|Lyon|paints",
        ],
    ]);
}

#[test]
fn what_is_drawn_over_the_caption_of_a_figure_is_no_table() {
    // A diagram: boxes with words in them, in two rows of three.
    let words = Made::default()
        .rows(686.0, 40.0, &COLUMNS, &["Read|Sort|Join", "Load||Store"])
        .boxes(
            [
                (72.0, 680.0),
                (172.0, 680.0),
                (272.0, 680.0),
                (72.0, 640.0),
                (272.0, 640.0),
            ]
            .map(|(x, y)| shade(x, y, 80.0, 24.0)),
        )
        .texts([run(150.0, 610.0, "Figure 1: How the parts work")]);
    words.has(&[]);
}

#[test]
fn a_full_grid_is_a_table_whatever_its_caption_says() {
    let made = Made::default()
        .rows(686.0, 20.0, &COLUMNS, &ROWS)
        .lines(lattice(
            &[72.0, 172.0, 272.0, 380.0],
            &[700.0, 680.0, 660.0, 640.0, 620.0],
        ))
        .texts([run(72.0, 600.0, "Figure 1: People and what they do")]);
    made.has(&[&TABLE]);
}

#[test]
fn a_program_is_no_table() {
    let made = Made::default()
        .texts([run(72.0, 712.0, "Algorithm 1: Finding the best of them")])
        .rows(
            686.0,
            14.0,
            &[From(80.0), From(110.0), From(240.0)],
            &[
                "1|best = 0|start",
                "2|k = 1|first",
                "3|k = k + 1|next",
                "4|best = k|last",
            ],
        )
        .lines(rules([724.0, 706.0, 635.0]));
    made.has(&[]);
}

#[test]
fn a_running_text_that_names_a_table_is_no_caption() {
    let text = "Table 1 shows the people, the place that each of them lives in, and the work";
    let made = Made::default().texts([run(72.0, 706.0, text)]).rows(
        686.0,
        14.0,
        &[From(80.0), To(200.0), To(300.0)],
        &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
    );
    made.has(&[&[
        "Item|2022|2023",
        "=",
        "Net|11|12",
        "Costs|21|22",
        "Taxes|31|32",
    ]]);
}

#[test]
fn a_text_between_two_boxed_tables_is_in_none_of_them() {
    let frame = |top: f64, bottom: f64| [upright(72.0, bottom, top), upright(380.0, bottom, top)];
    let made = Made::default()
        .texts([run(72.0, 712.0, "Table 1: What was sold")])
        .rows(
            686.0,
            14.0,
            &COLUMNS,
            &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
        )
        .lines(rules([700.0, 682.0, 635.0]))
        .lines(frame(700.0, 635.0))
        .texts([run(80.0, 622.0, "All of it later")])
        .rows(
            600.0,
            14.0,
            &COLUMNS,
            &["Item|2022|2023", "Rent|51|52", "Wages|61|62"],
        )
        .lines(rules([614.0, 596.0, 563.0]))
        .lines(frame(614.0, 563.0));
    made.has(&[
        &[
            "Item|2022|2023",
            "=",
            "Net|11|12",
            "Costs|21|22",
            "Taxes|31|32",
        ],
        &["Item|2022|2023", "=", "Rent|51|52", "Wages|61|62"],
    ]);
}

#[test]
fn lines_of_text_between_the_rules_of_a_caption_are_no_table() {
    let made = Made::default()
        .texts([run(72.0, 712.0, "Table 1: What all of this is about")])
        .texts(prose(686.0, 80.0, 4, 11))
        .lines(rules([700.0, 0.0, 635.0]).into_iter().step_by(2));
    made.has(&[]);
}
