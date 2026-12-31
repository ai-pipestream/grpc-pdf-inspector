// SPDX-License-Identifier: Apache-2.0

use super::super::made::{
    At::*, bold, found_in, grid, level, page, read, region, rows, run, run_to,
};
use super::super::runs::Run;
use super::super::{Line, Shade};
use super::*;

const COLUMNS: [super::super::made::At; 3] = [From(72.0), To(240.0), To(320.0)];

#[track_caller]
fn check(names: usize, table: &[&str], runs: Vec<Run>, lines: Vec<Line>, with_words: bool) {
    let (found_names, found) = found_in(runs, lines, with_words).expect("a table");
    assert_eq!(found, table);
    assert_eq!(found_names, names);
}

#[test]
fn columns_are_parted_where_no_value_goes() {
    let texts = [
        "Item|2023|2024",
        "Net sales|1,200|1,100",
        "Costs|(900)|(850)",
        "Taxes|—|20",
    ];
    check(
        1,
        &texts,
        rows(700.0, 14.0, &COLUMNS, &texts),
        Vec::new(),
        false,
    );
    // Without names the first row is one of values.
    check(
        0,
        &texts[1..],
        rows(700.0, 14.0, &COLUMNS, &texts[1..]),
        Vec::new(),
        false,
    );
}

#[test]
fn four_texts_and_two_columns_are_the_least() {
    assert_eq!(
        found_in(
            rows(700.0, 14.0, &COLUMNS, &["Net|1|", "|2|"]),
            Vec::new(),
            true
        ),
        None
    );
    let one = [From(72.0)];
    assert_eq!(
        found_in(
            rows(700.0, 14.0, &one, &["1", "2", "3", "4", "5"]),
            Vec::new(),
            true
        ),
        None
    );
}

#[test]
fn one_long_text_may_go_over_a_space_between_columns() {
    let names: Vec<String> = (11..26)
        .map(|k| format!("Name {k}|{k}|{}", k + 20))
        .collect();
    let mut runs = rows(
        700.0,
        14.0,
        &COLUMNS,
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    // It ends in the second column, whose number is further to the right.
    runs.retain(|run| run.y != 700.0 - 14.0 * 5.0);
    runs.extend([
        run(72.0, 630.0, "A name that goes over the space here"),
        run_to(320.0, 630.0, "36"),
    ]);
    let (_, table) = found_in(runs.clone(), Vec::new(), false).expect("a table");
    assert_eq!(table[5], "A name that goes over the space here|<|36");
    assert_eq!(
        (table.len(), table[0].as_str(), table[14].as_str()),
        (15, "Name 11|11|31", "Name 25|25|45")
    );
    // In a shorter table the space is taken for none.
    runs.retain(|run| run.y >= 600.0);
    let (_, table) = found_in(runs, Vec::new(), false).expect("a table");
    assert_eq!(table[0], "Name 11 11|31");
}

#[test]
fn one_row_of_values_has_a_name_above_each() {
    let texts = ["Revenue|Costs|Profit", "120|90|30"];
    let columns = [From(72.0), From(172.0), From(272.0)];
    check(
        1,
        &texts,
        rows(700.0, 14.0, &columns, &texts),
        Vec::new(),
        true,
    );
    assert_eq!(
        found_in(rows(700.0, 14.0, &columns, &texts), Vec::new(), false),
        None
    );
    // The names have to be over the values, and near.
    let beside = [From(72.0), From(172.0), From(272.0), From(372.0)];
    let texts = ["Revenue|Costs|Profit|", "|90|30|7"];
    assert_eq!(
        found_in(rows(700.0, 14.0, &beside, &texts), Vec::new(), true),
        None
    );
    let texts = ["Revenue|Costs|Profit", "120|90|30"];
    assert_eq!(
        found_in(rows(700.0, 40.0, &columns, &texts), Vec::new(), true),
        None
    );
}

#[test]
fn a_table_of_words_has_rows_with_as_many_texts() {
    let texts = [
        "First|Home|Main",
        "name|town|colour",
        "Ann|Paris|red",
        "Bob|Rome|blue",
        "Carl|Oslo|green",
    ];
    let columns = [From(72.0), From(172.0), From(272.0)];
    let made = || rows(700.0, 14.0, &columns, &texts);
    check(1, &texts, made(), Vec::new(), true);
    assert_eq!(found_in(made(), Vec::new(), false), None);
    // Bold rows name the others, and so do those above a rule.
    let mut named = vec!["First name|Home town|Main colour"];
    named.extend(&texts[2..]);
    let runs = made()
        .into_iter()
        .map(|run| if run.y > 680.0 { bold(run) } else { run })
        .collect();
    check(1, &named, runs, Vec::new(), true);
    check(1, &named, made(), vec![level(682.0, 72.0, 300.0)], true);
    check(1, &texts, made(), vec![level(682.0, 72.0, 100.0)], true);
}

#[test]
fn a_label_goes_on_in_the_next_line() {
    let lines = [
        "Item|2023|2024",
        "Net sales of the|1,200|1,100",
        "company||",
        "Costs|900|850",
        "Taxes that will be|30|20",
        "Paid next year||",
        "Assets:||",
        "cash|7|8",
    ];
    let table = [
        "Item|2023|2024",
        "Net sales of the company|1,200|1,100",
        "Costs|900|850",
        // It begins with a capital letter, but has no place behind the
        // line above it.
        "Taxes that will be Paid next year|30|20",
        "Assets:||",
        "cash|7|8",
    ];
    check(
        1,
        &table,
        rows(700.0, 12.0, &COLUMNS, &lines),
        Vec::new(),
        false,
    );
    // Far below it is a row of its own.
    let (_, far) = found_in(rows(700.0, 16.0, &COLUMNS, &lines[..4]), Vec::new(), false).unwrap();
    assert_eq!(far[2], "company||");
    // And one in other letters is as well.
    let runs = rows(700.0, 12.0, &COLUMNS, &lines[..4]);
    let runs = runs
        .into_iter()
        .map(|run| {
            if run.text == "company" {
                bold(run)
            } else {
                run
            }
        })
        .collect();
    assert_eq!(found_in(runs, Vec::new(), false).unwrap().1[2], "company||");
}

#[test]
fn lines_closer_than_rows_are_one_row() {
    let columns = [From(72.0), From(172.0), From(302.0)];
    let mut runs = rows(700.0, 14.0, &columns, &["Name|What it does|Colour"]);
    for (k, name) in ["First", "Second", "Third", "Fourth"].iter().enumerate() {
        let y = 680.0 - 32.0 * k as f64;
        runs.extend(rows(
            y,
            11.0,
            &columns,
            &[&format!("{name}|opens the door|red"), "|and closes it|"],
        ));
    }
    let table: Vec<String> = ["First", "Second", "Third", "Fourth"]
        .iter()
        .map(|name| format!("{name}|opens the door and closes it|red"))
        .collect();
    let (names, found) = found_in(runs.clone(), Vec::new(), true).expect("a table");
    assert_eq!((names, &found[1..]), (1, &table[..]));
    // What stands further below the last row is none of the table.
    runs.push(run(172.0, 700.0 - 14.0 - 32.0 * 4.0, "a note"));
    assert_eq!(
        found_in(runs, Vec::new(), true).expect("a table").1[1..],
        table
    );
}

#[test]
fn what_is_between_two_rules_is_one_row() {
    let lines = [
        "Item|2023|2024",
        "First|1|2",
        "Of all||",
        "Second|3|4",
        "Part||",
        "Third|5|6",
        "Fourth|7|8",
        "Fifth|9|10",
    ];
    let runs = || rows(700.0, 14.0, &COLUMNS, &lines);
    // Under every second line, and so in one block with two rows as well.
    // Two numbers of one column are two rows, whatever the rules say.
    let rules = [0.0, 2.0, 4.0, 6.0].map(|k| level(696.0 - 14.0 * k, 72.0, 320.0));
    let table = [
        "Item|2023|2024",
        "First Of all|1|2",
        "Second Part|3|4",
        "Third|5|6",
        "Fourth|7|8",
        "Fifth|9|10",
    ];
    check(1, &table, runs(), rules.to_vec(), false);
    // Without them each line is a row.
    check(1, &lines, runs(), Vec::new(), false);
}

#[test]
fn lines_of_a_drawn_grid_part_columns_that_texts_go_over() {
    // One value is as wide as both columns.
    let mut runs = rows(
        700.0,
        14.0,
        &COLUMNS,
        &["Item|2023|2024", "Net|1|2", "Costs|3|4", "Taxes||"],
    );
    runs.push(run(222.0, 658.0, "1,000.00 – 2,000.00"));
    let area = region(&runs, 0.0, 0.0).area;
    let page = page(runs, Vec::new());
    let mut drawn = grid(&["|||"]);
    drawn.xs = vec![70.0, 200.0, 260.0, 322.0, 400.0];
    let table = |grid| {
        table_in(
            &page,
            &area,
            Hints {
                grid,
                with_words: false,
            },
        )
    };
    let with = table(Some(&drawn)).expect("a table");
    // The last line has nothing behind it.
    assert_eq!(with.xs[1..with.xs.len() - 1], [200.0, 260.0]);
    assert_eq!(
        read(&with),
        [
            "Item|2023|2024",
            "Net|1|2",
            "Costs|3|4",
            "Taxes|1,000.00 – 2,000.00|<"
        ]
    );
    assert_eq!(read(&table(None).expect("a table"))[1], "Net|1 2");
}

#[test]
fn a_table_is_where_its_region_is_and_has_lines_between_its_rows() {
    let texts = ["Item|2023|2024", "Net|1|2", "Costs|3|4"];
    let runs = rows(700.0, 14.0, &COLUMNS, &texts);
    let area = Area {
        left: 60.0,
        bottom: 660.0,
        right: 330.0,
        top: 720.0,
    };
    let table = table_in(&page(runs, Vec::new()), &area, Hints::default()).expect("a table");
    assert_eq!(table.area, area);
    assert_eq!(table.ys, [720.0, 696.5, 682.5, 660.0]);
    assert_eq!((table.xs[0], table.xs[3]), (71.0, 321.0));
    assert!(table.is_by_text());
}

#[test]
fn each_place_of_a_table_has_one_cell() {
    let text = |text: &str| vec![std::rc::Rc::new(run(0.0, 0.0, text))];
    let cells = vec![
        Cell::new(Span::new(0, 1), Span::one(0), text("a")),
        Cell::new(Span::one(0), Span::new(1, 2), text("b")),
        // Its place is taken by the first two.
        Cell::new(Span::one(1), Span::new(0, 1), text("c")),
    ];
    let cells = one_in_each_place(cells, 2, 3);
    let table = Grid::between(vec![0.0, 1.0, 2.0, 3.0], vec![2.0, 1.0, 0.0], cells);
    assert_eq!(read(&table), ["ac|b|<", "^||"]);
}

#[test]
fn a_row_has_one_text_for_each_column_and_a_long_one_the_rest() {
    let made = page(Vec::new(), Vec::new());
    let columns = TableColumns::new(vec![0.0, 100.0, 200.0, 300.0], &made, 10.0, 1.0);
    let row = |texts: &[Run]| {
        let texts = texts
            .iter()
            .filter_map(|run| Segment::of(vec![std::rc::Rc::new(run.clone())]));
        Row::of(texts.collect()).expect("a row")
    };
    let upper = row(&[run(10.0, 50.0, "net"), run(210.0, 50.0, "7")]);
    let lower = row(&[run(
        10.0,
        39.0,
        "a text over all of the three columns, it is so long",
    )]);
    let placed = [Placed::new(&upper, &columns), Placed::new(&lower, &columns)];
    let mut cells = Vec::new();
    put_row(
        &mut cells,
        4,
        &placed.iter().collect::<Vec<_>>(),
        &made.looks,
    );
    let read: Vec<(usize, Span, String)> = cells
        .iter()
        .map(|cell| (cell.rows.first, cell.columns, cell.text()))
        .collect();
    assert_eq!(
        read[..2],
        [
            (4, Span::one(0), "net".into()),
            (4, Span::one(2), "7".into())
        ]
    );
    assert_eq!((read.len(), read[2].1), (3, Span::one(1)));
}

#[test]
fn lines_between_columns_go_up_whatever_the_texts_do() {
    // A text that is as wide as nothing, and goes back.
    let back = |x: f64, width: f64| Run {
        width,
        ..run(x, 686.0, "12")
    };
    let mut runs = rows(
        700.0,
        14.0,
        &[From(72.0), From(172.0), From(272.0)],
        &["Revenue|Costs|Profit"],
    );
    runs.extend([
        back(72.0, 10.0),
        back(182.0, -40.0),
        back(180.0, 10.0),
        back(272.0, 10.0),
    ]);
    let area = Area {
        left: 60.0,
        bottom: 680.0,
        right: 330.0,
        top: 712.0,
    };
    let hints = Hints {
        grid: None,
        with_words: true,
    };
    let table = table_in(&page(runs, Vec::new()), &area, hints).expect("a table");
    assert!(
        table.xs.windows(2).all(|pair| pair[0] <= pair[1]),
        "{:?}",
        table.xs
    );
}

#[test]
fn a_page_with_too_many_places_gets_no_table() {
    let texts = ["Item|2023|2024", "Net|1|2", "Costs|3|4"];
    let page = Page::new(
        rows(700.0, 14.0, &COLUMNS, &texts),
        Vec::new(),
        Vec::<Shade>::new(),
        super::super::made::SHEET,
    );
    assert!(page.looks.take_places(199_995));
    let area = Area {
        left: 60.0,
        bottom: 660.0,
        right: 330.0,
        top: 720.0,
    };
    assert!(table_in(&page, &area, Hints::default()).is_none());
    assert!(page.looks.are_spent());
}

#[test]
fn what_stands_below_a_single_row_is_none_of_the_table() {
    let columns = [Over(100.0), Over(200.0), Over(300.0)];
    let texts = ["Revenue|Costs|Profit", "120|90|30"];
    let below = |lines: &[&str]| {
        [
            rows(700.0, 14.0, &columns, &texts),
            rows(660.0, 14.0, &[From(72.0)], lines),
        ]
        .concat()
    };
    check(
        1,
        &texts,
        below(&["All amounts in millions"]),
        Vec::new(),
        true,
    );
    check(
        1,
        &texts,
        below(&[
            "All amounts in millions",
            "of dollars, as of the",
            "end of the year",
        ]),
        Vec::new(),
        true,
    );
}

#[test]
fn a_name_may_be_over_two_values_of_a_single_row() {
    let columns = [From(100.0), From(160.0), From(300.0)];
    let runs = rows(
        700.0,
        14.0,
        &columns,
        &["Paid in all those years||Profit", "1,200|900|300"],
    );
    check(
        1,
        &["Paid in all those years|<|Profit", "1,200|900|300"],
        runs,
        Vec::new(),
        true,
    );
}

#[test]
fn second_lines_of_rows_that_stand_apart_are_of_these() {
    let columns = [From(72.0), From(142.0), To(320.0)];
    let mut runs = rows(700.0, 14.0, &columns, &["Item|What it is for|2023"]);
    for (k, row) in [
        "Rent|for the rooms|11",
        "Wages|for all people|21",
        "Paper|for the books|31",
    ]
    .iter()
    .enumerate()
    {
        let y = 680.0 - 31.0 * k as f64;
        runs.extend(rows(
            y,
            11.0,
            &columns,
            &[
                *row,
                ["|of the shop|", "|who work there|", "|and the bags|"][k],
            ],
        ));
    }
    runs.extend(rows(
        587.0,
        20.0,
        &columns,
        &[
            "Cars|for the goods|41",
            "Fuel|for the cars|51",
            "Oil|for them too|61",
        ],
    ));
    let table = [
        "Item|What it is for|2023",
        "Rent|for the rooms of the shop|11",
        "Wages|for all people who work there|21",
        "Paper|for the books and the bags|31",
        "Cars|for the goods|41",
        "Fuel|for the cars|51",
        "Oil|for them too|61",
    ];
    check(1, &table, runs.clone(), Vec::new(), false);
    // One with a text in every column is a row of its own, however near.
    runs.extend(rows(
        527.0,
        11.0,
        &columns,
        &["Gas|for the kitchen|71", "Tax|for the state|low"],
    ));
    runs.extend(rows(496.0, 20.0, &columns, &["Paint|for the walls|81"]));
    let (_, more) = found_in(runs, Vec::new(), false).expect("a table");
    assert_eq!(more[..7], table);
    assert_eq!(
        more[7..],
        [
            "Gas|for the kitchen|71",
            "Tax|for the state|low",
            "Paint|for the walls|81"
        ]
    );
}

#[test]
fn rows_with_a_code_each_are_rows_however_near_they_stand() {
    let columns = [From(72.0), From(142.0), From(302.0)];
    let made = |names: [&str; 8]| {
        let mut runs = rows(700.0, 14.0, &columns, &["Name|What it does|Colour"]);
        for (k, pair) in names.chunks(2).enumerate() {
            let y = 680.0 - 32.0 * k as f64;
            let own = [
                format!("{}|opens the door|red", pair[0]),
                format!("{}|closes it|blue", pair[1]),
            ];
            runs.extend(rows(y, 11.0, &columns, &[&own[0], &own[1]]));
        }
        found_in(runs, Vec::new(), true).expect("a table").1
    };
    let coded = made(["A1", "A2", "B1", "B2", "C1", "C2", "D1", "D2"]);
    assert_eq!(
        (coded.len(), coded[1].as_str(), coded[2].as_str()),
        (9, "A1|opens the door|red", "A2|closes it|blue")
    );
    // Words go on in every column.
    let named = made(["Ann", "Bell", "Bob", "Cole", "Carl", "Dean", "Dora", "East"]);
    assert_eq!(
        (named.len(), named[1].as_str()),
        (5, "Ann Bell|opens the door closes it|red blue")
    );
    // So does what has nothing in the first column above it.
    let bare = made(["", "Bell", "Bob", "Cole", "Carl", "Dean", "Dora", "East"]);
    assert_eq!(
        (bare.len(), bare[1].as_str()),
        (5, "Bell|opens the door closes it|red blue")
    );
}

#[test]
fn a_label_that_goes_on_over_the_values_is_one_text() {
    let made = page(Vec::new(), Vec::new());
    let mut columns = TableColumns::new(vec![0.0, 100.0, 200.0, 300.0], &made, 10.0, 1.0);
    columns.labels = 1;
    let row = |texts: &[Run]| {
        let texts = texts
            .iter()
            .filter_map(|run| Segment::of(vec![std::rc::Rc::new(run.clone())]));
        Row::of(texts.collect()).expect("a row")
    };
    let spans = |row: &Row| -> Vec<(Span, usize)> {
        Placed::new(row, &columns)
            .texts
            .iter()
            .map(|(span, own)| (*span, own.len()))
            .collect()
    };
    let label = run(110.0, 50.0, "Sales of all that was made here");
    let long = row(&[run(10.0, 50.0, "North"), label.clone()]);
    assert_eq!(spans(&long), [(Span::new(0, 2), 2)]);
    assert!(Placed::new(&long, &columns).goes_over_values());
    // Not when a value stands behind them.
    let valued = row(&[
        run(10.0, 50.0, "North"),
        run(110.0, 50.0, "Sales"),
        run(250.0, 50.0, "12"),
    ]);
    assert_eq!(
        spans(&valued),
        [(Span::one(0), 1), (Span::one(1), 1), (Span::one(2), 1)]
    );
    assert!(!Placed::new(&valued, &columns).goes_over_values());
}

#[test]
fn a_long_text_with_no_place_left_goes_to_the_first_one_it_is_over() {
    let made = page(Vec::new(), Vec::new());
    let columns = TableColumns::new(vec![0.0, 100.0, 200.0], &made, 10.0, 1.0);
    let row = |texts: &[Run]| {
        let texts = texts
            .iter()
            .filter_map(|run| Segment::of(vec![std::rc::Rc::new(run.clone())]));
        Row::of(texts.collect()).expect("a row")
    };
    let upper = row(&[run(10.0, 50.0, "net"), run(110.0, 50.0, "7")]);
    let lower = row(&[run(10.0, 39.0, "a text over both of the columns")]);
    let placed = [Placed::new(&upper, &columns), Placed::new(&lower, &columns)];
    let mut cells = Vec::new();
    put_row(
        &mut cells,
        0,
        &placed.iter().collect::<Vec<_>>(),
        &made.looks,
    );
    let read: Vec<(Span, String)> = cells
        .iter()
        .map(|cell| (cell.columns, cell.text()))
        .collect();
    assert_eq!(
        read,
        [
            (Span::one(0), "net a text over both of the columns".into()),
            (Span::one(1), "7".into())
        ]
    );
}
