// SPDX-License-Identifier: Apache-2.0

use super::super::grid::Span;
use super::super::made::{
    At, At::*, grid, lattice, page, prose, read, region, rows, run, run_over,
};
use super::super::{Line as Drawn, Run, drawn as lines_of_page, refine};
use super::*;

const COLUMNS: [At; 4] = [From(72.0), To(230.0), To(300.0), To(370.0)];

const ROWS: [&str; 4] = [
    "Item|2021|2022|2023",
    "Net sales|11|12|13",
    "Costs|21|22|23",
    "Taxes|31|32|33",
];

/// The tables found in one region of a page, and what is left of the grids
/// that were drawn on it.
fn found_on(
    page: &Page,
    area: Area,
    known: &[Grid],
    mut drawn: Vec<Grid>,
) -> (Vec<Vec<String>>, usize) {
    let regions = [Region {
        area,
        rows: 5.0,
        columns: 2.0,
    }];
    let found = tables_by_text(page, &regions, known, &mut drawn);
    (found.iter().map(read).collect(), drawn.len())
}

/// The tables that the places of some texts show.
fn by_text(runs: Vec<Run>) -> Vec<Vec<String>> {
    let area = region(&runs, 1.0, 1.0).area;
    found_on(&page(runs, Vec::new()), area, &[], Vec::new()).0
}

/// Checks that some more lines around or in a table leave it as it is.
#[track_caller]
fn stays(more: Vec<Run>) {
    assert_eq!(
        by_text([rows(686.0, 14.0, &COLUMNS, &ROWS), more].concat()),
        [ROWS]
    );
}

#[test]
fn prose_ends_a_table() {
    stays(prose(630.0, 72.0, 3, 12));
    // So does its last line, however short, and one that begins a little
    // to the side.
    stays([prose(630.0, 72.0, 2, 12), vec![run(72.0, 606.0, "a text.")]].concat());
    stays(prose(710.0, 82.0, 1, 14));
}

#[test]
fn long_texts_in_the_columns_of_a_table_are_cells() {
    // The names and the values of the last column are as long as a line of
    // the text around it.
    let columns = [From(72.0), From(130.0), From(180.0)];
    let long = "what was sold in all of the shops of the company that year";
    let texts = [
        "Item|2022|Note",
        "Net|11|sold",
        "Costs|21|paid",
        "Taxes|31|paid",
    ];
    let mut runs = rows(686.0, 14.0, &columns, &texts);
    runs.push(run(180.0, 630.0, long));
    runs.push(run(72.0, 630.0, "Rent"));
    runs.push(run(130.0, 630.0, "41"));
    assert_eq!(
        by_text(runs),
        [[
            texts[0],
            texts[1],
            texts[2],
            texts[3],
            &format!("Rent|41|{long}")
        ]]
    );
}

#[test]
fn a_long_label_between_rows_of_values_is_of_the_table() {
    let label = "All that was paid by the company for the goods of the year";
    let texts = [ROWS[0], ROWS[1], ROWS[2], "|||", ROWS[3], "Rent|41|42|43"];
    let runs = [
        rows(686.0, 14.0, &COLUMNS, &texts),
        vec![run(72.0, 644.0, label)],
    ]
    .concat();
    let found = by_text(runs);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), 6, "{found:?}");
    assert_eq!(found[0][4..], ["Taxes|31|32|33", "Rent|41|42|43"]);
}

#[test]
fn names_that_follow_values_begin_another_table() {
    let upper = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let on = |lower: &[&str]| by_text([upper.clone(), rows(630.0, 14.0, &COLUMNS, lower)].concat());
    // The same names again.
    let again = [ROWS[0], "Rent|51|52|53", "Wages|61|62|63"];
    assert_eq!(on(&again), [&ROWS[..], &again]);
    // Texts or years over the values, with nothing over the labels.
    for names in ["|North|South|West", "|2024|2025|2026"] {
        let others = [names, "Rent|51|52|53", "Wages|61|62|63"];
        assert_eq!(on(&others), [&ROWS[..], &others]);
    }
    // A label over them goes with them when the names come again.
    let named = ["Later on|||", ROWS[0], "Rent|51|52|53", "Wages|61|62|63"];
    assert_eq!(on(&named).len(), 2);
    // What no values follow is of no table.
    assert_eq!(on(&["|North|South|West"]), [ROWS]);
}

#[test]
fn the_letters_of_an_index_part_it() {
    let leaders = |y: f64, name: &str, page: &str| {
        [
            run(72.0, y, name),
            run(130.0, y, ". . . . . . . ."),
            run(212.0, y, page),
        ]
    };
    let mut runs = vec![run(72.0, 700.0, "A")];
    for (k, (name, page)) in [("Aim", "1"), ("Air", "5"), ("Art", "8")]
        .into_iter()
        .enumerate()
    {
        runs.extend(leaders(686.0 - 12.0 * k as f64, name, page));
    }
    runs.push(run(72.0, 650.0, "B"));
    for (k, (name, page)) in [("Bay", "2"), ("Bed", "6"), ("Bow", "9")]
        .into_iter()
        .enumerate()
    {
        runs.extend(leaders(638.0 - 12.0 * k as f64, name, page));
    }
    let found = by_text(runs);
    assert_eq!(
        found,
        [["Aim|1", "Air|5", "Art|8"], ["Bay|2", "Bed|6", "Bow|9"]]
    );
}

#[test]
fn a_table_goes_on_where_nothing_names_the_rows_further_down() {
    let upper = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let on = |top: f64, lower: &[&str]| {
        by_text([upper.clone(), rows(top, 14.0, &COLUMNS, lower)].concat())
    };
    let rest = ["Rent|51|52|53", "Wages|61|62|63"];
    assert_eq!(on(604.0, &rest), [[&ROWS[..], &rest].concat()]);
    // Too far, or with names, they are a table of their own.
    assert_eq!(on(580.0, &rest).len(), 2);
    assert_eq!(
        on(604.0, &["Paid|Low|Mean|High", rest[0], rest[1]]).len(),
        2
    );
}

#[test]
fn a_region_grows_to_the_labels_and_to_all_columns() {
    let runs = rows(686.0, 14.0, &COLUMNS, &ROWS);
    // Only the values of the two columns in the middle were seen.
    let area = Area {
        left: 210.0,
        bottom: 640.0,
        right: 300.0,
        top: 696.0,
    };
    let on = |runs: Vec<Run>| found_on(&page(runs, Vec::new()), area, &[], Vec::new()).0;
    assert_eq!(on(runs.clone()), [ROWS]);
    // A column of text on the right is no column of it.
    let text = prose(686.0, 400.0, 4, 8);
    assert_eq!(on([runs, text].concat()), [ROWS]);
}

/// The grid that is drawn under all or some of the values.
fn drawn(xs: &[f64], ys: &[f64], runs: &[Run]) -> (Page, Vec<Grid>) {
    drawn_by(lattice(xs, ys), runs)
}

/// The grids that some lines draw.
fn drawn_by(lines: Vec<Drawn>, runs: &[Run]) -> (Page, Vec<Grid>) {
    let page = page(runs.to_vec(), lines);
    let grids = lines_of_page::grids_of(&page, false);
    let grids = grids
        .into_iter()
        .map(|grid| refine::refined(grid, &page))
        .collect();
    (page, grids)
}

const ALL: Area = Area {
    left: 70.0,
    bottom: 560.0,
    right: 372.0,
    top: 700.0,
};

#[test]
fn a_grid_around_some_rows_of_a_table_is_a_piece_of_it() {
    let texts = [
        &ROWS[..],
        &["Rent|41|42|43", "Wages|51|52|53", "Paper|61|62|63"],
    ]
    .concat();
    let runs = rows(686.0, 14.0, &COLUMNS, &texts);
    let xs = [70.0, 180.0, 250.0, 320.0, 372.0];
    // Lines around the names and the first row.
    let (page, grids) = drawn(&xs, &[698.0, 682.0, 668.0], &runs);
    assert_eq!(grids.len(), 1);
    assert_eq!(
        found_on(&page, ALL, &[], grids),
        (vec![texts.iter().map(|&row| row.to_owned()).collect()], 0)
    );
    // Around all of them they are the table.
    let (page, grids) = drawn(
        &xs,
        &[698.0, 682.0, 668.0, 654.0, 640.0, 626.0, 612.0, 598.0],
        &runs,
    );
    assert_eq!(found_on(&page, ALL, &[], grids), (Vec::new(), 1));
}

/// The lines between the columns of [`ROWS`].
const XS: [f64; 5] = [70.0, 180.0, 250.0, 320.0, 372.0];

const MORE: [&str; 3] = ["Rent|41|42|43", "Wages|51|52|53", "Paper|61|62|63"];

/// Rows of text as a table is read.
fn all(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|&row| row.to_owned()).collect()
}

#[test]
fn rows_below_a_drawn_grid_go_on_with_it() {
    let ys = [698.0, 682.0, 668.0, 654.0, 640.0];
    let on = |below: &[&str]| {
        let (page, grids) = drawn(
            &XS,
            &ys,
            &rows(686.0, 14.0, &COLUMNS, &[&ROWS[..], below].concat()),
        );
        found_on(&page, ALL, &[], grids)
    };
    assert_eq!(on(&MORE), (vec![all(&[&ROWS[..], &MORE].concat())], 0));
    // One row says too little, and names begin another table.
    assert_eq!(on(&MORE[..1]), (Vec::new(), 1));
    let named = ["Paid|Low|Mean|High", MORE[0], MORE[1]];
    assert_eq!(on(&named), (vec![all(&named)], 1));
}

#[test]
fn grids_around_two_sections_of_a_table_are_pieces_of_it() {
    let sections = |upper: &[f64], lower: &[f64]| {
        let lines = [lattice(&XS, upper), lattice(&XS, lower)].concat();
        let (page, grids) = drawn_by(
            lines,
            &rows(686.0, 14.0, &COLUMNS, &[&ROWS[..], &MORE].concat()),
        );
        assert_eq!(grids.len(), 2);
        found_on(&page, ALL, &[], grids)
    };
    let table = all(&[&ROWS[..], &MORE].concat());
    assert_eq!(
        sections(&[698.0, 682.0, 668.0, 654.0], &[626.0, 612.0, 598.0]),
        (vec![table], 0)
    );
}

#[test]
fn a_grid_with_other_columns_is_no_piece_of_a_table() {
    // Of three columns, with a line through the numbers of the table.
    let runs = rows(686.0, 14.0, &COLUMNS, &[&ROWS[..], &MORE].concat());
    let (page, mut grids) = drawn(&XS, &[698.0, 682.0, 668.0], &runs);
    let other = grids.remove(0);
    let xs = vec![70.0, 180.0, 295.0, 372.0];
    let columns = [0, 1, 1, 2];
    let mut cells = other.cells.clone();
    cells
        .iter_mut()
        .for_each(|cell| cell.columns = Span::one(columns[cell.columns.first]));
    let other = other.with(xs, vec![698.0, 682.0, 668.0], cells);
    // The rows below it are a table of their own.
    let below = all(&[&ROWS[2..], &MORE].concat());
    assert_eq!(found_on(&page, ALL, &[], vec![other]), (vec![below], 1));
}

#[test]
fn rows_above_and_below_a_drawn_grid_may_be_tables() {
    // The drawn one has other columns than what stands around it.
    let own = ["Item|Price", "Rent|41", "Wages|51"];
    let columns = [From(72.0), To(280.0)];
    let on = |above: &[&str], below: &[&str]| {
        let top = 630.0 + 14.0 * above.len() as f64;
        let runs = [
            rows(top, 14.0, &COLUMNS, above),
            rows(630.0, 14.0, &columns, &own),
            rows(588.0, 14.0, &COLUMNS, below),
        ];
        let (page, grids) = drawn(
            &[70.0, 200.0, 290.0],
            &[640.0, 626.0, 612.0, 598.0],
            &runs.concat(),
        );
        found_on(&page, ALL, &[], grids)
    };
    assert_eq!(on(&ROWS, &MORE), (vec![all(&ROWS), all(&MORE)], 1));
    // One row of values is too little.
    assert_eq!(on(&ROWS[..2], &MORE[..1]), (Vec::new(), 1));
}

#[test]
fn a_table_with_one_line_in_a_region_is_not_what_was_seen_there() {
    let runs = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let on = |bottom: f64| {
        let area = Area {
            left: 70.0,
            bottom,
            right: 372.0,
            top: 697.0,
        };
        found_on(&page(runs.clone(), Vec::new()), area, &[], Vec::new()).0
    };
    assert_eq!(on(684.0), Vec::<Vec<String>>::new());
    assert_eq!(on(670.0), [ROWS]);
}

#[test]
fn a_grid_of_values_gets_the_labels_beside_it() {
    let runs = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let (page, grids) = drawn(
        &[180.0, 250.0, 320.0, 372.0],
        &[698.0, 682.0, 668.0, 654.0, 640.0],
        &runs,
    );
    assert_eq!(
        found_on(&page, ALL, &[], grids.clone()),
        (vec![ROWS.map(str::to_owned).to_vec()], 0)
    );
    // The lines of a text beside it are no labels: each is as long as the
    // others.
    let values: Vec<Run> = runs.iter().filter(|run| run.x > 100.0).cloned().collect();
    let texts = [
        values,
        prose(686.0, 40.0, 1, 6),
        prose(672.0, 40.0, 1, 6),
        prose(658.0, 40.0, 1, 6),
        prose(644.0, 40.0, 1, 6),
    ]
    .concat();
    let page = super::super::made::page(texts, Vec::new());
    let lines = lines_on(&page);
    assert_eq!(left_of_labels(&grids[0], &lines, &page.looks), None);
}

#[test]
fn a_grid_with_words_in_its_first_column_has_its_labels() {
    let looks = Looks::default();
    let runs = vec![run(10.0, 689.0, "Total"), run(10.0, 675.0, "Other")];
    let lines = |grid: &Grid| {
        let own = grid
            .cells
            .iter()
            .flat_map(|cell| &cell.runs)
            .map(|run| (**run).clone());
        lines_on(&page(own.chain(runs.clone()).collect(), Vec::new()))
    };
    let values = grid(&["11|12", "21|22"]);
    assert_eq!(left_of_labels(&values, &lines(&values), &looks), Some(10.0));
    let named = grid(&["Net|12", "Costs|22"]);
    assert_eq!(left_of_labels(&named, &lines(&named), &looks), None);
    // One label is not enough.
    let more = grid(&["11|12", "21|22", "31|32", "41|42", "51|52"]);
    assert_eq!(left_of_labels(&more, &lines(&more), &looks), None);
}

#[test]
fn what_stands_in_a_known_table_is_in_no_other() {
    let runs = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let more = rows(
        560.0,
        14.0,
        &COLUMNS,
        &["Paid|Low|Mean|High", "Rent|51|52|53", "Wages|61|62|63"],
    );
    let page = page([runs, more].concat(), Vec::new());
    let known = Grid {
        area: Area {
            left: 60.0,
            bottom: 630.0,
            right: 380.0,
            top: 700.0,
        },
        ..grid(&["a|b", "c|d"])
    };
    let area = Area {
        bottom: 520.0,
        ..ALL
    };
    let (found, _) = found_on(&page, area, std::slice::from_ref(&known), Vec::new());
    assert_eq!(
        found,
        [["Paid|Low|Mean|High", "Rent|51|52|53", "Wages|61|62|63"]]
    );
    // A region that lies in it is known.
    let (found, _) = found_on(
        &page,
        Area {
            left: 70.0,
            bottom: 640.0,
            right: 372.0,
            top: 698.0,
        },
        &[known],
        Vec::new(),
    );
    assert!(found.is_empty());
}

#[test]
fn a_frame_holds_the_table_that_is_in_it() {
    let runs = rows(
        686.0,
        14.0,
        &[From(80.0), From(180.0)],
        &["Name|Place", "Anna|Oslo", "Bert|Rome"],
    );
    let page = page(runs, Vec::new());
    let frame = Area {
        left: 72.0,
        bottom: 640.0,
        right: 380.0,
        top: 700.0,
    };
    let table = framed_table(&page, &frame).expect("a table");
    assert_eq!(read(&table), ["Name|Place", "Anna|Oslo", "Bert|Rome"]);
    assert!(
        framed_table(
            &page,
            &Area {
                bottom: 680.0,
                ..frame
            }
        )
        .is_none(),
        "one row"
    );
}

#[test]
fn names_over_a_single_row_of_values_are_a_table() {
    let texts = ["Net|Gross|Paid", "11|12|13"];
    let columns = [Over(100.0), Over(200.0), Over(300.0)];
    assert_eq!(by_text(rows(686.0, 14.0, &columns, &texts)), [texts]);
    // Words over a single row of words are not, and neither are values
    // with a name over one of them.
    assert_eq!(
        by_text(rows(
            686.0,
            14.0,
            &columns,
            &["Net|Gross|Paid", "low|mean|high"]
        )),
        [[""; 0]; 0]
    );
    let few = [
        vec![run_over(100.0, 686.0, "Net")],
        rows(672.0, 14.0, &columns, &["11|12|13"]),
    ]
    .concat();
    assert_eq!(by_text(few), [[""; 0]; 0]);
}

#[test]
fn values_that_nothing_names_are_no_single_row() {
    let columns = [From(72.0), From(130.0), To(300.0), To(370.0)];
    let on = |names: &str| by_text(rows(686.0, 14.0, &columns, &[names, "Total||12|13"]));
    assert_eq!(on("||Paris|Rome").len(), 1);
    // These stand over the label, and here one value has no name.
    assert_eq!(on("Paris|Rome||"), [[""; 0]; 0]);
    assert_eq!(on("|||Rome"), [[""; 0]; 0]);
}

#[test]
fn a_form_is_no_table() {
    let on = |texts: &[&str]| by_text(rows(686.0, 14.0, &[From(72.0), From(200.0)], texts));
    let words = ["Name|Smith", "Street|Hill", "Town|York", "Shop|Station"];
    assert_eq!(on(&words), [words]);
    assert_eq!(
        on(&["Name:|Smith", "Street:|Hill", "Town:|York", "Shop:|Station"]),
        [[""; 0]; 0]
    );
}

#[test]
fn a_drawn_grid_keeps_the_column_that_is_empty_in_all_rows() {
    let texts = [
        "Item|Note|2022|2023",
        "Net||12|13",
        "Costs||22|23",
        "Taxes||32|33",
        "Rent||42|43",
        "Wages||52|53",
    ];
    let (page, grids) = drawn(
        &XS,
        &[698.0, 682.0, 668.0, 654.0, 640.0],
        &rows(686.0, 14.0, &COLUMNS, &texts),
    );
    println!(
        "{:?} {}",
        grids.iter().map(read).collect::<Vec<_>>(),
        grids[0].count_columns()
    );
    let found = found_on(&page, ALL, &[], grids);
    assert_eq!(found.1, 1, "{found:?}");
}

#[test]
fn a_page_without_looks_has_no_tables() {
    let runs = rows(686.0, 14.0, &COLUMNS, &ROWS);
    let page = page(runs, Vec::new());
    while page.looks.take(1_000_000) {}
    assert_eq!(found_on(&page, ALL, &[], Vec::new()), (Vec::new(), 0));
    assert!(framed_table(&page, &ALL).is_none());
}

/// What the lines of a page are taken for, from the top down.
fn kinds(texts: Vec<Run>) -> Vec<Kind> {
    let page = page(texts, Vec::new());
    let zone = Zone {
        left: 72.0,
        right: 372.0,
    };
    let mut lines = zone.lines(&lines_on(&page));
    look_around(&mut lines, 10.0, zone);
    lines.iter().map(|line| line.kind).collect()
}

#[test]
fn a_line_is_what_its_texts_and_the_lines_around_it_say() {
    let columns = [From(72.0), To(230.0), To(300.0)];
    let texts = ["Net|11|12", "|41|", "Costs||", "Low|Mean|High"];
    assert_eq!(
        kinds(rows(686.0, 14.0, &columns, &texts)),
        [Kind::Values, Kind::Value, Kind::Text, Kind::Names]
    );
    assert_eq!(kinds(prose(686.0, 72.0, 2, 10)), [Kind::Prose; 2]);
    // Several texts with the spaces of justified words between them.
    let spread = vec![
        run(72.0, 686.0, "these words"),
        run(141.0, 686.0, "are some of"),
        run(210.0, 686.0, "those that"),
    ];
    assert_eq!(kinds(spread.clone()), [Kind::Prose]);
    // Right under a row of values they are names.
    let under = [rows(700.0, 14.0, &columns, &["Net|11|12"]), spread].concat();
    assert_eq!(kinds(under), [Kind::Values, Kind::Names]);
}

#[test]
fn a_long_text_that_begins_where_a_column_does_is_a_cell() {
    let columns = [From(72.0), From(150.0), To(370.0)];
    let table = rows(
        686.0,
        14.0,
        &columns,
        &["Net|sold|11", "Costs|paid|21", "Rent|paid|31"],
    );
    let with = |x: f64| {
        kinds(
            [
                table.clone(),
                vec![run(x, 644.0, "some of those that make a text")],
            ]
            .concat(),
        )
    };
    assert_eq!(
        with(150.0),
        [Kind::Values, Kind::Values, Kind::Values, Kind::Text]
    );
    assert_eq!(with(130.0)[3], Kind::Prose);
}
