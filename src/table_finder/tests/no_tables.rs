// SPDX-License-Identifier: Apache-2.0

//! What stands in rows and columns and is no table, and pages that nothing
//! can be said of.

use super::super::looks::Looks;
use super::super::made::{
    At::*, Made, SHEET, lattice, level, run, run_over, shade, upright, written,
};
use super::super::{Line, Page, Run, tables};

#[test]
fn an_empty_page_has_no_tables() {
    let found = tables(&Page::default(), &[]);
    assert!(found.grids.is_empty() && !found.is_crowded);
    Made::default().has(&[]);
}

#[test]
fn a_list_is_no_table() {
    let made = Made::default().rows(
        686.0,
        14.0,
        &[From(72.0), From(90.0)],
        &[
            "1.|Read the first page",
            "2.|Write down what it says",
            "3.|Turn to the next",
            "4.|Do the same again",
        ],
    );
    made.has(&[]);
}

#[test]
fn the_authors_of_a_text_are_no_table() {
    let columns = [Over(150.0), Over(300.0), Over(450.0)];
    let made = Made::default().rows(
        686.0,
        12.0,
        &columns,
        &[
            "Anna Berg|Bert Lind|Cora Holm",
            "Oslo University|Rome University|Bern University",
            "anna@uio.no|bert@rome.it|cora@bern.ch",
        ],
    );
    made.has(&[]);
}

#[test]
fn a_form_is_no_table() {
    let made = Made::default().rows(
        686.0,
        20.0,
        &[From(76.0), From(204.0), From(304.0), From(404.0)],
        &[
            "Name:|Anna Berg|Town:|Oslo",
            "Street:|Long road|Land:|Norway",
            "Work:|writes|Since:|spring",
        ],
    );
    made.lines(lattice(
        &[72.0, 200.0, 300.0, 400.0, 500.0],
        &[700.0, 680.0, 660.0, 640.0],
    ))
    .has(&[]);
}

#[test]
fn a_chart_with_a_line_through_it_is_no_table() {
    // The steps of a scale, numbers beside them, and what the chart shows.
    let made = Made::default().rows(
        686.0,
        20.0,
        &[To(100.0), From(150.0), From(250.0)],
        &["40|North|South", "30|11|12", "20|21|22", "10|31|32"],
    );
    let slanted = |x1: f64, y1: f64, x2: f64, y2: f64| Line { x1, y1, x2, y2 };
    made.lines([
        slanted(110.0, 630.0, 200.0, 680.0),
        slanted(200.0, 680.0, 290.0, 640.0),
    ])
    .has(&[]);
}

#[test]
fn the_bars_of_a_chart_are_no_table() {
    // Eight bars of seven parts each, every part with its share in it, over a
    // table without lines.
    let mut made = Made::default().rows(
        360.0,
        16.0,
        &[From(76.0), From(210.0), From(330.0)],
        &[
            "Mill|Looms|Wheels",
            "Site 1|853|141",
            "Site 2|806|202",
            "Site 3|759|263",
        ],
    );
    for bar in 0..8 {
        let x = 80.0 + 46.0 * f64::from(bar);
        let mut y = 440.0;
        for part in 0..7 {
            let share = 24 + (2 * bar + 4 * part) % 5;
            let height = f64::from(share);
            made = made.boxes([shade(x, y, 32.0, height)]).texts([run(
                x + 6.0,
                y + height / 2.0 - 3.0,
                &format!("{share}%"),
            )]);
            y += height;
        }
    }
    made.has(&[&[
        "Mill|Looms|Wheels",
        "=",
        "Site 1|853|141",
        "Site 2|806|202",
        "Site 3|759|263",
    ]]);
}

#[test]
fn numbered_lines_beside_each_other_are_no_table() {
    // Two columns of short sentences, each line with its number at the side.
    let lines: Vec<String> = (1..=12)
        .map(|line| {
            format!("{line}|Note {line} is on how it was done.|Note {line} is on what came of it.")
        })
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let made = Made::default().rows(686.0, 16.0, &[From(40.0), From(72.0), From(320.0)], &lines);
    made.has(&[]);
}

#[test]
fn a_page_with_too_much_on_it_says_so() {
    // A line for each of very many dots.
    let lines: Vec<Line> = (0..7_000_000).map(|_| level(300.0, 100.0, 200.0)).collect();
    let runs = Made::default()
        .rows(
            686.0,
            14.0,
            &[From(72.0), To(200.0)],
            &["Net|11", "Costs|12"],
        )
        .runs;
    let found = tables(&Page::new(runs, lines, Vec::new(), SHEET), &[]);
    assert!(found.is_crowded && found.grids.is_empty());
}

#[test]
fn what_is_at_no_place_a_page_has_is_left_out() {
    let rows = [
        "Item|2022|2023",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
    ];
    let columns = [From(76.0), From(204.0), From(304.0)];
    let nowhere = |x: f64, y: f64| Run {
        places: Vec::new(),
        ..run(x, y, "Lost")
    };
    let made = Made::default()
        .rows(686.0, 20.0, &columns, &rows)
        .lines(lattice(
            &[72.0, 200.0, 300.0, 400.0],
            &[700.0, 680.0, 660.0, 640.0, 620.0],
        ))
        .texts([
            nowhere(f64::NAN, 650.0),
            nowhere(100.0, f64::INFINITY),
            nowhere(1e300, 1e300),
        ])
        .lines([
            level(f64::NAN, 72.0, 400.0),
            level(650.0, f64::NEG_INFINITY, f64::INFINITY),
        ])
        .boxes([
            shade(f64::NAN, 1.0, 2.0, 3.0),
            shade(72.0, 640.0, 1e300, 1e300),
        ]);
    made.has(&[&[
        "Item|2022|2023",
        "=",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
    ]]);
}

#[test]
fn what_is_left_out_costs_no_looks() {
    // So many looks do for the table, and for nothing more.
    let (looks, many) = (100_000, 30_000);
    let own = || {
        Made::default()
            .rows(
                686.0,
                20.0,
                &[From(76.0), From(204.0)],
                &["Item|2022", "Net|11"],
            )
            .lines(lattice(&[72.0, 200.0, 300.0], &[700.0, 680.0, 660.0]))
    };
    let text = |x: f64| Run {
        places: Vec::new(),
        ..run(x, 50.0, &"x".repeat(many))
    };
    let (line, shade) = (
        |y: f64| level(y, 72.0, 90.0),
        |x: f64| shade(x, 50.0, 9.0, 9.0),
    );
    let more = |at: f64| {
        [
            own().texts([text(at)]),
            own().lines(vec![line(at); many]),
            own().boxes(vec![shade(at); many]),
        ]
    };
    let found = |made: Made| {
        let looks = Looks::of(looks);
        let page = Page::with_looks(looks, made.runs, made.lines, made.boxes, SHEET);
        tables(&page, &[])
    };
    for made in more(f64::NAN).into_iter().chain([own()]) {
        let found = found(made);
        assert!(!found.is_crowded);
        let found: Vec<Vec<String>> = found.grids.iter().map(written).collect();
        assert_eq!(found, [["Item|2022", "=", "Net|11"]]);
    }
    for made in more(80.0) {
        let found = found(made);
        assert!(found.is_crowded && found.grids.is_empty());
    }
}

#[test]
fn a_chart_that_goes_beyond_the_page_is_no_table() {
    // The lines of its background go on to the page's edge and over it, and
    // so do its bars.
    let mut made = Made::default().ruled(&[640.0, 600.0, 560.0, 520.0, 480.0], -40.0, 700.0);
    for bar in 0..12 {
        let x = -20.0 + 56.0 * f64::from(bar);
        made = made.boxes([shade(x, 470.0, 30.0, 30.0 + 11.0 * f64::from(bar % 5))]);
    }
    let marks = [To(60.0)];
    made.rows(637.0, 40.0, &marks, &["40", "30", "20", "10", "0"])
        .has(&[]);
}

#[test]
fn a_scale_with_many_steps_is_no_table() {
    let mut made = Made::default().ruled(&[600.0], 80.0, 480.0);
    for step in 0..=40 {
        let x = 80.0 + 10.0 * f64::from(step);
        let height = if step % 5 == 0 { 10.0 } else { 5.0 };
        made = made.lines([upright(x, 600.0, 600.0 + height)]);
        if step % 5 == 0 {
            made = made.texts([run_over(x, 588.0, &format!("{}", 10 * step))]);
        }
    }
    made.has(&[]);
}

#[test]
fn a_list_with_a_number_before_and_behind_each_line_is_no_table() {
    // Its lines are counted, and each says as much as a line of prose does.
    let made = Made::default().rows(
        686.0,
        14.0,
        &[From(72.0), From(100.0)],
        &[
            "1|The first thing that has to be done before all of the others",
            "2|The second thing, which nobody can do who has not done the first",
            "3|The third thing, and this one may as well be left out of it",
            "4|The fourth thing that is asked of all those who came this far",
            "5|The fifth thing, and with it everything there is to do is done",
        ],
    );
    made.has(&[]);
}
