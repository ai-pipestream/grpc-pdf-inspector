// SPDX-License-Identifier: Apache-2.0

use super::super::Line;
use super::super::made::{At, At::*, SHEET, level, prose, rows, run, shade, upright};
use super::*;

#[test]
fn a_caption_begins_with_a_word_and_a_number() {
    for (text, subject, is_sure) in [
        ("Table 1: Sales", Subject::Table, true),
        ("TABLE IV", Subject::Table, true),
        ("Tab. 3.2 | Costs", Subject::Table, true),
        ("Table A1. Taxes", Subject::Table, true),
        ("Tableau 2 montre", Subject::Table, false),
        ("Fig. 3 shows the way", Subject::Figure, false),
        ("Figure 7", Subject::Figure, true),
        ("Рис. 5: Дом", Subject::Figure, true),
        ("Algorithm 2: Sort", Subject::Listing, true),
    ] {
        assert_eq!(subject_of(text), Some((subject, is_sure)), "{text}");
    }
    for text in [
        "Table of contents",
        "Tables 1",
        "The table 1",
        "Figure",
        "Table ABC1: no",
        "1 Table",
        "",
    ] {
        assert_eq!(subject_of(text), None, "{text}");
    }
}

fn page(runs: Vec<Run>, lines: Vec<Line>) -> Page {
    Page::new(runs, lines, Vec::new(), SHEET)
}

/// The heights of the lines of each caption of a page.
fn lines_of_captions(page: &Page) -> Vec<Vec<f64>> {
    let captions = Captions::of(page);
    captions
        .all
        .iter()
        .map(|caption| caption.lines.iter().map(|line| line.base).collect())
        .collect()
}

#[test]
fn a_caption_goes_on_as_far_as_its_lines_are_full() {
    let caption = run(
        72.0,
        700.0,
        "Table 1: What the company sold in all these years, and to",
    );
    let more = run(
        72.0,
        688.0,
        "whom, by the kind of what was sold and the country where",
    );
    let last = run(72.0, 676.0, "it was sold.");
    let below = run(
        72.0,
        664.0,
        "What stands here is another text that begins below it.",
    );
    let all = [caption.clone(), more.clone(), last.clone(), below.clone()];
    assert_eq!(
        lines_of_captions(&page(all.to_vec(), Vec::new())),
        [[700.0, 688.0, 676.0]]
    );
    // A rule, letters of another size and a wider space end it as well.
    let rule = vec![level(698.0, 72.0, 400.0)];
    assert_eq!(
        lines_of_captions(&page(vec![caption.clone(), more.clone()], rule)),
        [[700.0]]
    );
    let small = Run {
        size: 8.0,
        ..more.clone()
    };
    assert_eq!(
        lines_of_captions(&page(vec![caption.clone(), small], Vec::new())),
        [[700.0]]
    );
    let far = Run {
        y: 684.0,
        ..more.clone()
    };
    assert_eq!(
        lines_of_captions(&page(vec![caption.clone(), far], Vec::new())),
        [[700.0]]
    );
    // The lines of a text beside it stand between its own.
    let beside = prose(706.0, 400.0, 4, 7);
    let columns = [beside, vec![caption.clone(), more.clone()]].concat();
    assert_eq!(
        lines_of_captions(&page(columns, Vec::new())),
        [[700.0, 688.0]]
    );
    // A text that may only name a table has no lines of its own.
    let named = run(
        72.0,
        700.0,
        "Table 1 shows what the company sold in all these years",
    );
    assert_eq!(
        lines_of_captions(&page(vec![named], Vec::new())),
        [[0.0; 0]]
    );
}

#[test]
fn a_page_is_left_without_its_captions() {
    let runs = vec![
        run(72.0, 700.0, "Table 1:"),
        run(120.0, 700.0, "What was sold"),
        run(72.0, 680.0, "Item"),
    ];
    let page = page(runs, Vec::new());
    let left = Captions::of(&page).left_out_of(&page);
    assert_eq!(
        left.runs
            .iter()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        ["Item"]
    );
}

const COLUMNS: [At; 3] = [From(80.0), From(180.0), From(280.0)];
const FRAME: Area = Area {
    left: 72.0,
    bottom: 635.0,
    right: 380.0,
    top: 700.0,
};

/// Three rows of a table below the names, from 686 down.
fn table() -> Vec<Run> {
    rows(
        686.0,
        14.0,
        &COLUMNS,
        &[
            "Name|Place|Work",
            "Anna|Oslo|writes",
            "Bert|Rome|cooks",
            "Cora|Bern|sings",
        ],
    )
}

fn rules(ys: &[f64]) -> Vec<Line> {
    ys.iter().map(|&y| level(y, 72.0, 380.0)).collect()
}

fn frames_on(runs: Vec<Run>, lines: Vec<Line>) -> Vec<Area> {
    let page = page(runs, lines);
    frames(&page, &Captions::of(&page))
}

#[test]
fn a_table_goes_from_the_first_rule_beside_its_caption_to_the_last() {
    let below = [vec![run(72.0, 712.0, "Table 1: People")], table()].concat();
    assert_eq!(
        frames_on(below.clone(), rules(&[700.0, 682.0, 635.0])),
        [FRAME]
    );
    let above = [vec![run(72.0, 622.0, "Table 1: People")], table()].concat();
    assert_eq!(frames_on(above, rules(&[700.0, 682.0, 635.0])), [FRAME]);
    // One rule bounds nothing, nor do rules of two widths, nor any without
    // a caption.
    assert_eq!(frames_on(below.clone(), rules(&[700.0])), []);
    let mut other = rules(&[700.0]);
    other.push(level(635.0, 72.0, 370.0));
    assert_eq!(frames_on(below, other), []);
    assert_eq!(frames_on(table(), rules(&[700.0, 682.0, 635.0])), []);
}

#[test]
fn a_rule_in_pieces_is_one_rule() {
    let runs = [vec![run(72.0, 712.0, "Table 1: People")], table()].concat();
    let pieces = |y: f64| {
        [
            level(y, 72.0, 170.0),
            level(y + 0.4, 172.0, 300.0),
            level(y, 301.0, 380.0),
        ]
    };
    let lines = [700.0, 682.0, 635.0].into_iter().flat_map(pieces).collect();
    assert_eq!(frames_on(runs.clone(), lines).len(), 1);
    let apart = |y: f64| [level(y, 72.0, 170.0), level(y, 180.0, 380.0)];
    assert_eq!(
        frames_on(
            runs,
            [700.0, 682.0, 635.0].into_iter().flat_map(apart).collect()
        ),
        []
    );
}

#[test]
fn a_line_under_the_words_of_a_caption_is_no_rule_of_the_table() {
    let runs = [vec![run(72.0, 703.0, "Table 1: People")], table()].concat();
    // The first one is 2 below the baseline of the caption.
    assert_eq!(
        frames_on(runs, rules(&[701.0, 697.0, 682.0, 635.0])),
        [Area {
            top: 697.0,
            ..FRAME
        }]
    );
}

#[test]
fn the_nearer_rule_is_of_the_table_of_a_caption_between_two() {
    // The upper table has a caption of its own above it.
    let lower = rows(
        566.0,
        14.0,
        &COLUMNS,
        &["Name|Place|Work", "Dave|Cork|drives", "Emma|Lyon|paints"],
    );
    let runs = [
        vec![run(72.0, 712.0, "Table 1: People")],
        table(),
        vec![run(72.0, 600.0, "Table 2: Others")],
        lower,
    ]
    .concat();
    let lines = rules(&[700.0, 682.0, 635.0, 580.0, 562.0, 530.0]);
    let second = Area {
        bottom: 530.0,
        top: 580.0,
        ..FRAME
    };
    assert_eq!(frames_on(runs.clone(), lines.clone()), [FRAME, second]);
    // Without it the caption between them is of the one it is nearer to.
    let nearer = |y: f64, is_first_there: bool| {
        let runs = runs.iter().filter(|run| is_first_there || run.y != 712.0);
        let runs = runs.map(|run| {
            if run.y == 600.0 {
                Run { y, ..run.clone() }
            } else {
                run.clone()
            }
        });
        frames_on(runs.collect(), lines.clone())
    };
    assert_eq!(nearer(622.0, false), [FRAME]);
    assert_eq!(nearer(592.0, false), [second]);
    // A table has one caption, however near another one is.
    assert_eq!(nearer(622.0, true), [FRAME, second]);
}

#[test]
fn a_space_between_rules_ends_a_table_and_so_does_running_text() {
    let runs = [vec![run(72.0, 712.0, "Table 1: People")], table()].concat();
    let own = [700.0, 682.0, 635.0];
    // More rules below: two close to each other are one double rule.
    let double = [&own[..], &[632.0]].concat();
    assert_eq!(
        frames_on(runs.clone(), rules(&double)),
        [Area {
            bottom: 632.0,
            ..FRAME
        }]
    );
    let gap = [&own[..], &[625.0, 560.0]].concat();
    assert_eq!(frames_on(runs.clone(), rules(&gap)), [FRAME]);
    // Text between the last rule and one further down the page.
    let more = [runs.clone(), prose(620.0, 72.0, 4, 13)].concat();
    assert_eq!(
        frames_on(more, rules(&[&own[..], &[560.0]].concat())),
        [FRAME]
    );
    // The same in two columns.
    let more = [
        runs.clone(),
        prose(620.0, 72.0, 4, 6),
        prose(620.0, 240.0, 4, 6),
    ]
    .concat();
    assert_eq!(
        frames_on(more, rules(&[&own[..], &[560.0]].concat())),
        [FRAME]
    );
    // Rows between them are of the table.
    let row = rows(
        620.0,
        14.0,
        &COLUMNS,
        &["Dave|Cork|drives", "Emma|Lyon|paints"],
    );
    let more = [runs, row].concat();
    assert_eq!(
        frames_on(more, rules(&[&own[..], &[600.0]].concat())),
        [Area {
            bottom: 600.0,
            ..FRAME
        }]
    );
}

#[test]
fn a_title_with_the_names_again_below_it_begins_another_table() {
    let lower = |names: &str| {
        rows(
            588.0,
            14.0,
            &COLUMNS,
            &[names, "Dave|Cork|drives", "Emma|Lyon|paints"],
        )
    };
    let page = |names: &str| {
        [
            vec![
                run(72.0, 712.0, "Table 1: People"),
                run(180.0, 620.0, "Those who came later"),
            ],
            table(),
            lower(names),
        ]
        .concat()
    };
    let lines = rules(&[700.0, 682.0, 635.0, 612.0, 584.0, 550.0]);
    let second = Area {
        bottom: 550.0,
        top: 612.0,
        ..FRAME
    };
    assert_eq!(
        frames_on(page("Name|Place|Work"), lines.clone()),
        [FRAME, second]
    );
    // With other names it is a title in the one table.
    assert_eq!(
        frames_on(page("Fay|Kiel|sails"), lines),
        [Area {
            bottom: 550.0,
            ..FRAME
        }]
    );
}

#[test]
fn a_text_between_two_boxes_is_in_none_of_them() {
    let lower = rows(
        586.0,
        14.0,
        &COLUMNS,
        &["Dave|Cork|drives", "Emma|Lyon|paints"],
    );
    let runs = [
        vec![
            run(72.0, 712.0, "Table 1: People"),
            run(180.0, 615.0, "Those who came later"),
        ],
        table(),
        lower,
    ]
    .concat();
    let sides = |low: f64, high: f64| [72.0, 380.0].map(|x| upright(x, low, high));
    let lines = [
        rules(&[700.0, 682.0, 635.0, 600.0, 566.0]),
        sides(635.0, 700.0).to_vec(),
        sides(566.0, 600.0).to_vec(),
    ]
    .concat();
    assert_eq!(frames_on(runs.clone(), lines), [FRAME]);
    let without = rules(&[700.0, 682.0, 635.0, 600.0, 566.0]);
    assert_eq!(
        frames_on(runs, without),
        [Area {
            bottom: 566.0,
            ..FRAME
        }]
    );
}

#[test]
fn rules_that_leave_names_or_values_outside_bound_no_table() {
    let numbers = |top: f64| {
        rows(
            top,
            14.0,
            &[From(80.0), To(200.0), To(300.0)],
            &["Item|2022|2023", "Net|11|12", "Costs|21|22", "Taxes|31|32"],
        )
    };
    let caption = run(72.0, 712.0, "Table 1: Sales");
    let on = |top: f64| {
        frames_on(
            [vec![caption.clone()], numbers(top)].concat(),
            rules(&[700.0, 682.0, 635.0]),
        )
    };
    assert_eq!(on(686.0), [FRAME]);
    // One line up the names are over the first rule, one down the last
    // values are under the last one.
    let up = [vec![run(72.0, 730.0, "Table 1: Sales")], numbers(702.0)].concat();
    assert_eq!(frames_on(up, rules(&[700.0, 682.0, 645.0])), []);
    assert_eq!(on(670.0), []);
    // One text over the rule is no names, and neither are the values of
    // other rows.
    let values = rows(
        686.0,
        14.0,
        &[From(80.0), To(200.0), To(300.0)],
        &["Net|11|12", "Costs|21|22", "Taxes|31|32"],
    );
    for over in ["in millions||", "Rent|51|52"] {
        let line = rows(702.0, 14.0, &[From(80.0), To(200.0), To(300.0)], &[over]);
        let runs = [
            vec![run(72.0, 730.0, "Table 1: Sales")],
            line,
            values.clone(),
        ]
        .concat();
        assert_eq!(
            frames_on(runs, rules(&[700.0, 682.0, 645.0])).len(),
            1,
            "{over}"
        );
    }
}

#[test]
fn a_figure_has_its_caption_right_below_it() {
    let area = Area {
        left: 100.0,
        bottom: 600.0,
        right: 300.0,
        top: 700.0,
    };
    let is_figure = |runs: Vec<Run>| Captions::of(&page(runs, Vec::new())).is_figure(&area);
    let caption = || run(100.0, 570.0, "Figure 1: How it works");
    assert!(is_figure(vec![caption()]));
    // The names of its axis may stand between them, but no text.
    assert!(is_figure(vec![run(180.0, 590.0, "years"), caption()]));
    assert!(!is_figure(
        [
            prose(595.0, 100.0, 3, 5),
            vec![run(100.0, 555.0, "Figure 1: How it works")]
        ]
        .concat()
    ));
    assert!(
        !is_figure(vec![run(100.0, 530.0, "Figure 1: How it works")]),
        "too far below"
    );
    assert!(
        !is_figure(vec![run(400.0, 570.0, "Figure 1: How it works")]),
        "beside it"
    );
    assert!(
        !is_figure(vec![run(100.0, 570.0, "Figure 1 shows how it works")]),
        "a text about it"
    );
    assert!(
        !is_figure(vec![run(100.0, 710.0, "Table 1: Parts"), caption()]),
        "a table over another figure"
    );
}

#[test]
fn a_program_goes_down_to_the_next_rule_of_its_width() {
    let runs = vec![
        run(72.0, 700.0, "Algorithm 1: Find the best"),
        run(80.0, 680.0, "best = 0"),
        run(80.0, 666.0, "return best"),
    ];
    let find = |ys: &[f64]| {
        let page = page(runs.clone(), rules(ys));
        listings(&page, &Captions::of(&page))
    };
    assert_eq!(
        find(&[712.0, 696.0, 660.0]),
        [Area {
            left: 72.0,
            bottom: 660.0,
            right: 380.0,
            top: 700.0
        }]
    );
    assert_eq!(find(&[712.0, 660.0]), [], "no rule under the caption");
    assert_eq!(find(&[696.0]), [], "none below it");
    let page = page(
        runs.clone(),
        vec![level(696.0, 400.0, 560.0), level(660.0, 400.0, 560.0)],
    );
    assert_eq!(
        listings(&page, &Captions::of(&page)),
        [],
        "those beside it are not its own"
    );
}

#[test]
fn the_sides_of_boxes_are_upright_lines() {
    let page = Page::new(
        Vec::new(),
        vec![upright(50.0, 100.0, 200.0), level(100.0, 50.0, 90.0)],
        vec![shade(60.0, 100.0, 30.0, 40.0), shade(60.0, 90.0, 30.0, 1.0)],
        SHEET,
    );
    let xs: Vec<f64> = uprights_of(&page).iter().map(|upright| upright.x).collect();
    assert_eq!(xs, [50.0, 60.0, 90.0]);
}
