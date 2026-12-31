// SPDX-License-Identifier: Apache-2.0

use super::super::made::{
    At::*, SHEET, lattice, level, page, read, rows, run, run_over, shade, sized, upright,
};
use super::super::{Line, Shade};
use super::*;

const XS: [f64; 4] = [100.0, 200.0, 300.0, 400.0];
const YS: [f64; 4] = [700.0, 680.0, 660.0, 640.0];

/// Texts in the middle of the nine places between [`XS`] and [`YS`].
fn nine() -> Vec<Run> {
    rows(
        686.0,
        20.0,
        &[Over(150.0), Over(250.0), Over(350.0)],
        &["a|b|c", "d|e|f", "g|h|i"],
    )
}

fn by_lines(runs: Vec<Run>, lines: Vec<Line>) -> Vec<Vec<String>> {
    grids_of(&page(runs, lines), false)
        .iter()
        .map(read)
        .collect()
}

fn by_boxes(runs: Vec<Run>, boxes: Vec<Shade>) -> Vec<Vec<String>> {
    let page = Page::new(runs, Vec::new(), boxes, SHEET);
    rows_joined(grids_of(&page, true), &page.looks)
        .iter()
        .map(read)
        .collect()
}

#[test]
fn lines_that_cross_are_a_grid() {
    assert_eq!(
        by_lines(nine(), lattice(&XS, &YS)),
        [["a|b|c", "d|e|f", "g|h|i"]]
    );
    // Two grids that do not meet are two, each with its own texts.
    let mut lines = lattice(&XS[..2], &YS[..2]);
    lines.extend(lattice(&XS[..2], &YS[2..]));
    lines.extend([upright(150.0, 680.0, 700.0), upright(140.0, 640.0, 660.0)]);
    let texts = vec![
        run(110.0, 686.0, "a"),
        run(160.0, 686.0, "b"),
        run(110.0, 646.0, "c"),
        run(160.0, 646.0, "d"),
    ];
    let mut read = by_lines(texts, lines);
    read.sort();
    assert_eq!(read, [["a|b"], ["c|d"]]);
}

#[test]
fn places_without_a_line_between_them_are_one_cell() {
    // No line parts the first two places of the first row, and none the
    // last two of the last column.
    let mut lines: Vec<Line> = YS
        .iter()
        .filter(|y| **y != 660.0)
        .map(|&y| level(y, 100.0, 400.0))
        .collect();
    lines.push(level(660.0, 100.0, 300.0));
    lines.extend([100.0, 300.0, 400.0].map(|x| upright(x, 640.0, 700.0)));
    lines.push(upright(200.0, 640.0, 680.0));
    let texts = vec![
        run_over(200.0, 686.0, "ab"),
        run(340.0, 686.0, "c"),
        run(140.0, 666.0, "d"),
        run(240.0, 666.0, "e"),
        run(340.0, 656.0, "fi"),
        run(140.0, 646.0, "g"),
        run(240.0, 646.0, "h"),
    ];
    assert_eq!(by_lines(texts, lines), [["ab|<|c", "d|e|fi", "g|h|^"]]);
}

#[test]
fn places_that_are_one_but_no_rectangle_are_cells_row_by_row() {
    // The first place of the second row and all of the first one.
    let mut lines = vec![
        level(700.0, 100.0, 300.0),
        level(680.0, 200.0, 300.0),
        level(660.0, 100.0, 300.0),
    ];
    lines.extend([
        upright(100.0, 660.0, 700.0),
        upright(300.0, 660.0, 700.0),
        upright(200.0, 660.0, 680.0),
    ]);
    let texts = vec![
        run_over(200.0, 686.0, "ab"),
        run(140.0, 666.0, "c"),
        run(240.0, 666.0, "d"),
    ];
    assert_eq!(by_lines(texts, lines), [["ab|<", "c|d"]]);
}

#[test]
fn a_table_without_its_outer_lines_ends_where_the_others_end() {
    let mut lines: Vec<Line> = YS[1..3].iter().map(|&y| level(y, 100.0, 400.0)).collect();
    lines.extend(XS[1..3].iter().map(|&x| upright(x, 640.0, 700.0)));
    assert_eq!(by_lines(nine(), lines), [["a|b|c", "d|e|f", "g|h|i"]]);
}

#[test]
fn a_line_may_be_drawn_in_pieces_and_a_little_beside_itself() {
    let mut lines = lattice(&XS, &YS[..3]);
    // The last line in three pieces, one of them two points lower.
    lines.extend([
        level(640.0, 100.0, 199.0),
        level(638.0, 201.0, 300.0),
        level(640.0, 302.0, 400.0),
    ]);
    lines.extend(XS.map(|x| upright(x, 640.0, 662.0)));
    assert_eq!(by_lines(nine(), lines), [["a|b|c", "d|e|f", "g|h|i"]]);
}

#[test]
fn a_line_that_leans_or_goes_on_to_the_edge_of_the_page_is_none_of_a_grid() {
    let mut lines = lattice(&XS, &YS);
    lines.push(Line {
        x1: 100.0,
        y1: 640.0,
        x2: 400.0,
        y2: 700.0,
    });
    lines.push(level(670.0, 0.0, 612.0));
    lines.push(upright(250.0, 0.0, 792.0));
    assert_eq!(by_lines(nine(), lines), [["a|b|c", "d|e|f", "g|h|i"]]);
}

#[test]
fn a_line_under_words_is_none_of_a_grid() {
    let mut lines = lattice(&XS, &YS);
    lines.push(level(665.0, 300.0, 400.0));
    let mut runs = nine();
    runs[5] = run(300.0, 666.0, "f as wide as it can ");
    assert_eq!(
        by_lines(runs, lines.clone()),
        [["a|b|c", "d|e|f as wide as it can", "g|h|i"]]
    );
    // The same one with a shorter text over it is a line.
    let more = by_lines(nine(), lines);
    assert_eq!(more[0].len(), 4, "{more:?}");
}

#[test]
fn a_text_over_a_line_goes_into_the_cells_of_its_words() {
    let mut runs = nine();
    runs[3..5].fill(run(170.0, 666.0, ""));
    runs.push(run(172.0, 666.0, "left right"));
    assert_eq!(
        by_lines(runs, lattice(&XS, &YS)),
        [["a|b|c", "left|right|f", "g|h|i"]]
    );
    // One word stays whole, and so does what hangs over a little.
    let mut runs = nine();
    runs.extend([
        run(175.0, 660.0, "over"),
        run_over(251.0, 692.0, "a text of twenty 20"),
    ]);
    let read = by_lines(runs, lattice(&XS, &YS));
    assert_eq!(read[0][0], "a|a text of twenty 20 b|c");
}

#[test]
fn sides_of_boxes_are_lines() {
    let mut boxes = Vec::new();
    for y in [680.0, 660.0, 640.0] {
        boxes.extend(XS[..3].iter().map(|&x| shade(x, y, 100.0, 20.0)));
    }
    assert_eq!(
        by_boxes(nine(), boxes.clone()),
        [["a|b|c", "d|e|f", "g|h|i"]]
    );
    // The ground that the page's texts stand on is none of them, and
    // neither is a box that goes on to the edge of the page.
    boxes.extend([
        shade(50.0, 300.0, 500.0, 450.0),
        shade(0.0, 600.0, 612.0, 150.0),
    ]);
    assert_eq!(by_boxes(nine(), boxes), [["a|b|c", "d|e|f", "g|h|i"]]);
}

#[test]
fn rows_that_are_boxes_of_their_own_are_one_table() {
    let row = |y: f64| XS[..3].iter().map(move |&x| shade(x, y, 100.0, 18.0));
    let boxes = |ys: &[f64]| ys.iter().copied().flat_map(row).collect::<Vec<_>>();
    assert_eq!(
        by_boxes(nine(), boxes(&[681.0, 661.0, 641.0])),
        [["a|b|c", "d|e|f", "g|h|i"]]
    );
    // The same with more space between them, and with one box for the last
    // two places of the last row.
    let row = |y: f64| XS[..3].iter().map(move |&x| shade(x, y, 100.0, 15.0));
    let more: Vec<Shade> = row(683.0)
        .chain(row(662.0))
        .chain([
            shade(100.0, 641.0, 100.0, 15.0),
            shade(200.0, 641.0, 200.0, 15.0),
        ])
        .collect();
    let mut runs = nine();
    runs.truncate(7);
    runs.push(run_over(300.0, 646.0, "hi"));
    assert_eq!(by_boxes(runs, more), [["a|b|c", "d|e|f", "g|hi|<"]]);
    // One far below is a table of its own.
    let mut runs = nine();
    runs.push(run_over(150.0, 606.0, "k"));
    let apart = by_boxes(runs, boxes(&[681.0, 661.0, 641.0, 601.0]));
    assert_eq!(apart, [vec!["a|b|c", "d|e|f", "g|h|i"], vec!["k||"]]);
}

#[test]
fn close_values_are_one_and_many_beside_each_other_are_not() {
    assert_eq!(means(vec![1.0, 2.0, 10.0, 3.0], 3.0), [2.0, 10.0]);
    let scale: Vec<f64> = (0..30).map(|k| f64::from(k) * 2.0).collect();
    let kept = means(scale, 3.0);
    assert!(kept.len() >= 10, "{kept:?}");
    assert!(kept.windows(2).all(|pair| pair[0] < pair[1]), "{kept:?}");
}

#[test]
fn a_pattern_of_lines_is_no_grid() {
    let xs: Vec<f64> = (0..101).map(|k| 50.0 + 5.0 * f64::from(k)).collect();
    let ys: Vec<f64> = (0..101).map(|k| 700.0 - 5.0 * f64::from(k)).collect();
    assert_eq!(by_lines(nine(), lattice(&xs, &ys[..100])).len(), 1);
    let wide: Vec<f64> = (0..142)
        .map(|k| 40.0 + 4.0 * f64::from(k))
        .map(|x| x * 1.02)
        .collect();
    let high: Vec<f64> = (0..151).map(|k| 760.0 - 4.1 * f64::from(k)).collect();
    assert!(by_lines(nine(), lattice(&wide, &high)).is_empty());
}

#[test]
fn the_smaller_one_of_two_grids_has_the_text_that_is_in_both() {
    let mut lines = lattice(&[80.0, 420.0], &[720.0, 560.0]);
    lines.push(level(600.0, 80.0, 420.0));
    lines.extend(lattice(&XS, &YS));
    let mut runs = nine();
    runs.push(run(90.0, 580.0, "below"));
    let read = by_lines(runs, lines);
    assert_eq!(read, [vec!["a|b|c", "d|e|f", "g|h|i"], vec!["", "below"]]);
}

#[test]
fn small_letters_have_lines_close_under_them() {
    let small = sized(run(150.0, 690.0, "note"), 5.0);
    let page = page(
        vec![small],
        vec![level(689.0, 150.0, 160.0), level(685.0, 150.0, 160.0)],
    );
    let levels = level_lines(&page);
    assert_eq!(
        levels,
        [(685.0, 150.0, 160.0)],
        "the other one is under the word"
    );
}
