// SPDX-License-Identifier: Apache-2.0

use super::super::made::{At::*, found_in, level, rows, run, run_over, run_to};
use super::super::{Line, Run};

/// Four columns of numbers behind their labels, from 640 down.
fn body() -> Vec<Run> {
    let columns = [From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)];
    rows(
        640.0,
        14.0,
        &columns,
        &[
            "Net sales|11|12|13|14",
            "Costs|21|22|23|24",
            "Taxes|31|32|33|34",
        ],
    )
}

const BODY: [&str; 3] = [
    "Net sales|11|12|13|14",
    "Costs|21|22|23|24",
    "Taxes|31|32|33|34",
];

#[track_caller]
fn check(names: &[&str], over: Vec<Run>, lines: Vec<Line>) {
    let runs = over.into_iter().chain(body()).collect();
    let (count, table) = found_in(runs, lines, false).expect("a table");
    let all: Vec<&str> = names.iter().chain(&BODY).copied().collect();
    assert_eq!(table, all);
    assert_eq!(count, names.len());
}

/// The names of the four columns, 14 above their values.
fn of_each(texts: &str) -> Vec<Run> {
    rows(
        654.0,
        14.0,
        &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
        &[texts],
    )
}

#[test]
fn a_name_is_over_the_columns_that_the_rule_under_it_goes_over() {
    // Both names stand at the left end of their rules.
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.extend([run(180.0, 668.0, "Sales"), run(300.0, 668.0, "Costs")]);
    let rules = vec![level(665.0, 178.0, 262.0), level(665.0, 298.0, 382.0)];
    // A name with none over it is as high as all of them.
    check(
        &["Item|Sales|<|Costs|<", "^|2022|2023|2022|2023"],
        names,
        rules,
    );
}

#[test]
fn the_nearest_rule_says_what_a_name_is_over() {
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.push(run(180.0, 668.0, "Sales"));
    let rules = vec![level(661.0, 178.0, 322.0), level(666.0, 178.0, 262.0)];
    let read = ["Item|Sales|<|2024|2025", "^|2022|2023|^|^"];
    check(&read, names.clone(), rules);
    // The same with the nearest one in pieces.
    let rules = vec![
        level(661.0, 178.0, 322.0),
        level(666.0, 178.0, 218.0),
        level(666.0, 218.0, 262.0),
    ];
    check(&read, names, rules);
    // And with a second name, so that the nearest one is under both.
    let rules = vec![
        level(661.0, 178.0, 322.0),
        level(666.0, 178.0, 262.0),
        level(666.0, 262.0, 382.0),
    ];
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.extend([run(180.0, 668.0, "Sales"), run(350.0, 668.0, "Costs")]);
    let read = ["Item|Sales|<|Costs|<", "^|2022|2023|2024|2025"];
    check(&read, names, rules);
}

#[test]
fn a_rule_in_pieces_is_the_whole_one_that_the_page_shows() {
    // A piece for each column, one a little higher than the others, and the
    // whole rule once more over them, whichever is drawn first.
    let pieces = vec![
        level(665.0, 178.0, 261.7),
        level(665.2, 262.0, 321.7),
        level(665.0, 322.0, 382.0),
    ];
    let mut both = pieces.clone();
    both.push(level(665.0, 178.0, 382.0));
    let in_turn = both.iter().rev().copied().collect();
    for rules in [pieces, both, in_turn] {
        let mut names = of_each("Item|2022|2023|2024|2025");
        names.push(run(270.0, 668.0, "Sales"));
        let read = ["Item|Sales|<|<|<", "^|2022|2023|2024|2025"];
        check(&read, names, rules);
    }
}

#[test]
fn the_rules_of_two_names_may_meet() {
    // They are the lower edges of two cells. A file may draw those of the
    // cells below as well, and all of them once more as one.
    let edge = |left, right| level(665.0, left, right);
    let cells = [(178.0, 218.0), (218.0, 261.0), (261.0, 321.0)].map(|(a, b)| edge(a, b));
    let whole = [edge(60.0, 382.0)];
    for gap in [0.0, 0.4, 0.5, 2.0] {
        let edges = [edge(178.0, 261.0), edge(261.0 + gap, 382.0)];
        for more in [&[][..], &cells, &whole] {
            let mut rules = [&edges, more].concat();
            for _ in 0..2 {
                rules.reverse();
                let mut names = of_each("Item|2022|2023|2024|2025");
                names.extend([run(200.0, 668.0, "Sales"), run(320.0, 668.0, "Costs")]);
                let read = ["Item|Sales|<|Costs|<", "^|2022|2023|2024|2025"];
                check(&read, names, rules.clone());
            }
        }
    }
}

#[test]
fn a_line_under_one_name_alone_is_all_of_it_that_names() {
    // The pieces are the upper edges of cells below that have no names here,
    // and the name stands over the first of them.
    let edge = |left, right| level(665.0, left, right);
    let two = [(178.0, 261.0), (261.4, 382.0)].map(|(a, b)| edge(a, b));
    let three = [(178.0, 261.0), (261.0, 321.0), (321.5, 382.0)].map(|(a, b)| edge(a, b));
    for pieces in [&two[..], &three] {
        for left in [180.0, 200.0, 262.0] {
            for rules in [pieces.to_vec(), pieces.iter().rev().copied().collect()] {
                let mut names = of_each("Item|2022|2023|2024|2025");
                names.push(run(left, 668.0, "Sales"));
                let read = ["Item|Sales|<|<|<", "^|2022|2023|2024|2025"];
                check(&read, names, rules);
            }
        }
    }
}

#[test]
fn the_edge_of_a_cell_is_under_all_of_its_name_and_its_columns() {
    let edge = |left, right| level(665.0, left, right);
    // The widest one, if a file draws those of the cells below as well.
    let rules = vec![edge(178.0, 262.0), edge(178.0, 322.0), edge(322.0, 382.0)];
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.extend([run(180.0, 668.0, "Sales"), run(350.0, 668.0, "Costs")]);
    let read = ["Item|Sales|<|<|Costs 2025", "^|2022|2023|2024|^"];
    check(&read, names, rules);
    // A name over the end of one is over the line that both of them make.
    let rules = vec![edge(178.0, 262.0), edge(262.0, 382.0)];
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.push(run_over(280.0, 668.0, "Sales of all goods"));
    let read = ["Item|Sales of all goods|<|<|<", "^|2022|2023|2024|2025"];
    check(&read, names, rules);
    // With another name over that line, it is over what is around its middle:
    // the piece under most of it goes under its first two columns alone.
    let rules = vec![edge(178.0, 275.0), edge(275.0, 322.0), edge(322.0, 382.0)];
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.push(run_over(259.5, 668.0, "Three months until December"));
    names.push(run(361.0, 668.0, "Year"));
    let read = [
        "Item|Three months until December|<|<|Year 2025",
        "^|2022|2023|2024|^",
    ];
    check(&read, names, rules);
    // One that ends within the texts of the next column is not over it.
    let columns = [From(72.0), From(180.0), From(262.0)];
    let mut runs = rows(
        640.0,
        14.0,
        &columns,
        &[
            "Net sales|goods|all that was sold in a year",
            "Costs|work|all that was paid for that",
            "Taxes|state|all that was paid upon it",
        ],
    );
    runs.extend([
        run(72.0, 654.0, "Item"),
        run(180.0, 654.0, "Kind"),
        run_to(382.0, 654.0, "Meaning"),
    ]);
    let edge = |left, right| level(652.0, left, right);
    let rules = vec![edge(60.0, 178.0), edge(178.0, 335.0), edge(335.0, 390.0)];
    let table = found_in(runs, rules, true).expect("a table").1;
    assert_eq!(table[0], "Item|Kind|Meaning");
}

#[test]
fn a_name_may_be_over_the_first_column_and_others() {
    // The first and the last day of each have columns of their own.
    let columns = [From(72.0), From(160.0), To(320.0), To(380.0)];
    let mut runs = rows(
        640.0,
        14.0,
        &columns,
        &[
            "01.05.2023|31.05.2023|213|17.28",
            "01.06.2023|30.06.2023|118|16.10",
            "01.07.2023|31.07.2023|307|18.55",
        ],
    );
    runs.extend([
        run_over(150.0, 654.0, "Period"),
        run_to(320.0, 654.0, "Shares"),
        run_to(380.0, 654.0, "Price"),
    ]);
    let edge = |left, right| level(652.0, left, right);
    let others = [edge(263.0, 330.0), edge(333.0, 382.0)];
    let one = [edge(70.0, 260.0), edge(260.0, 330.0), edge(330.0, 382.0)];
    let two = [edge(70.0, 160.0), edge(160.0, 260.0), others[0], others[1]];
    for rules in [&one[..], &two] {
        let table = found_in(runs.clone(), rules.to_vec(), true).expect("a table");
        assert_eq!(table.1[0], "Period|<|Shares|Price");
    }
}

#[test]
fn a_rule_over_all_values_is_of_a_name_however_narrow_the_labels_are() {
    // It goes over more than nine tenths of the table, but not over all of it.
    let columns = [From(72.0), To(100.0), To(200.0), To(300.0), To(380.0)];
    let edge = |left, right| level(665.0, left, right);
    let whole = vec![edge(78.0, 382.0)];
    let strokes = vec![edge(78.0, 170.0), edge(170.4, 382.0)];
    let item = || run(52.0, 668.0, "Item");
    let lines = ["a|11|12|13|14", "b|21|22|23|24", "c|31|32|33|34"];
    for rules in [whole, strokes] {
        // Also a name in the middle of the table is no title there.
        for (names, first) in [
            (vec![item(), run(262.0, 668.0, "Sales")], "Item|Sales|<|<|<"),
            (vec![run_over(230.0, 668.0, "Sales")], "|Sales|<|<|<"),
        ] {
            let mut runs = rows(640.0, 14.0, &columns, &lines);
            runs.extend(rows(654.0, 14.0, &columns, &["|2022|2023|2024|2025"]));
            runs.extend(names);
            let table = found_in(runs, rules.clone(), false).expect("a table").1;
            assert_eq!(table[0], first);
            assert!(table[1].ends_with("|2022|2023|2024|2025"));
        }
    }
}

#[test]
fn a_name_right_of_the_first_column_leaves_that_one_out_of_its_rule() {
    let edge = |left, right| level(665.0, left, right);
    let whole = || vec![edge(60.0, 382.0)];
    let strokes = || vec![edge(60.0, 262.0), edge(262.0, 382.0)];
    let columns = [
        From(72.0),
        To(200.0),
        To(260.0),
        To(320.0),
        To(380.0),
        To(440.0),
        To(500.0),
    ];
    let page = |left: f64, rules: Vec<Line>| {
        let lines = ["Net|11|12|13|14|15|16", "Costs|21|22|23|24|25|26"];
        let mut runs = rows(640.0, 14.0, &columns, &lines);
        let names = "Item|2022|2023|2024|2025|2026|2027";
        runs.extend(rows(654.0, 14.0, &columns, &[names]));
        runs.push(run(left, 668.0, "Sales"));
        found_in(runs, rules, false).expect("a table").1
    };
    for rules in [whole(), strokes()] {
        for left in [180.0, 194.0, 240.0] {
            let table = page(left, rules.clone());
            assert_eq!(table[0], "Item|Sales|<|<|<|2026|2027");
            assert_eq!(table[1], "^|2022|2023|2024|2025|^|^");
        }
    }
    // Over the second stroke alone it has that one for its edge.
    let table = page(300.0, strokes());
    assert_eq!(table[0], "Item|2022|2023|Sales|<|2026|2027");
    // In the middle of its line, and at its left end, it is over all that the
    // line goes over.
    for left in [72.0, 208.0] {
        let table = page(left, whole());
        assert_eq!(table[0], "Sales|<|<|<|<|2026|2027");
        assert_eq!(table[1], "Item|2022|2023|2024|2025|^|^");
    }
}

#[test]
fn a_name_in_the_middle_of_its_rule_is_over_the_first_column_as_well() {
    // The numbers stand at the left ends of their columns, so that the middle
    // of the rule is not the middle of what stands below it.
    let columns = [From(72.0), From(200.0), From(340.0), From(460.0)];
    let mut runs = rows(
        640.0,
        14.0,
        &columns,
        &[
            "Net|Rate|Net|Rate",
            "11|12|13|14",
            "21|22|23|24",
            "31|32|33|34",
        ],
    );
    runs.extend([
        run_over(200.0, 654.0, "2019"),
        run_over(449.0, 654.0, "2018"),
    ]);
    let rules = vec![level(651.0, 70.0, 330.0), level(651.0, 338.0, 560.0)];
    let table = found_in(runs, rules, false).expect("a table").1;
    assert_eq!(table[..2], ["2019|<|2018|<", "Net|Rate|Net|Rate"]);
}

#[test]
fn a_rule_from_the_first_column_on_is_not_all_of_one_name() {
    // The first cell has no name, and the edge under it goes on under the next.
    let edge = |left, right| level(652.0, left, right);
    let rules = vec![edge(60.0, 222.0), edge(222.0, 262.0), edge(262.0, 382.0)];
    let names = of_each("|2022|2023|2024|2025");
    check(&["|2022|2023|2024|2025"], names, rules);
    // A name in the first column says what the rows are about.
    let edge = |left, right| level(665.0, left, right);
    let rules = vec![edge(60.0, 222.0), edge(222.0, 322.0), edge(322.0, 382.0)];
    let mut names = of_each("|2022|2023|2024|2025");
    names.extend([run(72.0, 668.0, "Item"), run(262.0, 668.0, "Sales")]);
    let read = ["Item|2022|Sales|<|2025", "^|^|2023|2024|^"];
    check(&read, names, rules);
    // The edge under the first cell goes on under the first name alone.
    let rules = vec![edge(60.0, 178.0), edge(178.0, 260.0), edge(263.0, 382.0)];
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.extend([run(200.0, 668.0, "Sales"), run(320.0, 668.0, "Costs")]);
    let read = ["Item|Sales|<|Costs|<", "^|2022|2023|2024|2025"];
    check(&read, names, rules);
}

#[test]
fn a_name_that_goes_over_some_columns_is_over_all_around_its_middle() {
    // The values of the first column are wide, so that the middle of the
    // name is not over the two columns that it goes over, but over three.
    let columns = [From(72.0), To(200.0), To(260.0), To(340.0), To(400.0)];
    let page = |names: &str, over: Vec<Run>| {
        let mut runs = rows(
            654.0,
            14.0,
            &columns,
            &[names, "Net|1,000,000|12|13|14", "Costs|2,000,000|22|23|24"],
        );
        runs.extend(over);
        found_in(runs, Vec::new(), false).expect("a table").1
    };
    let name = || run_over(247.5, 668.0, "All sales by kind of goods");
    let table = page("Item|2021|2022|2023|2024", vec![name()]);
    assert_eq!(table[0], "Item|All sales by kind of goods|<|<|2024");
    // Unless another name is over one of them.
    let table = page(
        "Item|2021|2022||2024",
        vec![name(), run_to(340.0, 668.0, "2023")],
    );
    assert_eq!(table[0], "Item|All sales by kind of goods|<|2023|2024");
}

#[test]
fn a_name_as_wide_as_two_columns_is_over_both() {
    // It begins where the values of the first of them do as well.
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.extend([
        run_over(225.0, 668.0, "Sales"),
        run_over(345.0, 668.0, "Costs of goods"),
    ]);
    check(
        &["Item|Sales|<|Costs of goods|<", "^|2022|2023|2022|2023"],
        names,
        Vec::new(),
    );
}

#[test]
fn two_names_over_one_column_share_no_place() {
    // The values of the second column are so wide that both names go over
    // some of them.
    let columns = [From(72.0), To(200.0), To(265.0), To(320.0), To(380.0)];
    let mut runs = rows(
        654.0,
        14.0,
        &columns,
        &[
            "Item|2021|2022|2023|2024",
            "Net|11|1,000,000|13|14",
            "Costs|21|2,000,000|23|24",
        ],
    );
    runs.extend([
        run(192.0, 668.0, "All sales"),
        run(248.5, 668.0, "All of the costs"),
    ]);
    let (_, table) = found_in(runs, Vec::new(), false).expect("a table");
    assert_eq!(
        table[..2],
        [
            "Item|All sales|<|All of the costs|2024",
            "^|2021|2022|2023|^"
        ]
    );
}

#[test]
fn names_a_little_higher_than_others_are_in_one_row_with_them() {
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.extend([
        run_over(225.0, 670.0, "Sales"),
        run_over(345.0, 664.5, "Costs"),
    ]);
    check(
        &["Item|Sales|<|Costs|<", "^|2022|2023|2022|2023"],
        names,
        Vec::new(),
    );
}

#[test]
fn a_name_stands_over_the_middle_of_its_columns() {
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.extend([
        run_over(220.0, 668.0, "Sales"),
        run_over(340.0, 668.0, "Costs"),
    ]);
    check(
        &["Item|Sales|<|Costs|<", "^|2022|2023|2022|2023"],
        names,
        Vec::new(),
    );
    // One over two columns and one over the next, with nothing over the
    // last.
    let mut names = of_each("Item|2022|2023|2024|2025");
    names.extend([
        run_over(225.0, 668.0, "Sales"),
        run_over(315.0, 668.0, "Costs"),
    ]);
    check(
        &["Item|Sales|<|Costs 2024|2025", "^|2022|2023|^|^"],
        names,
        Vec::new(),
    );
}

#[test]
fn a_short_name_right_between_two_columns_is_over_both() {
    // The space between the first two values goes from 200 to 250, and the
    // name stands in it without a letter over one of them.
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.push(run_over(225.0, 668.0, "All"));
    check(
        &["Item|All|<|2022|2023", "^|2022|2023|^|^"],
        names,
        Vec::new(),
    );
    // One nearer to the first of them is a line of its name.
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.push(run_over(195.0, 666.0, "All"));
    check(&["Item|All 2022|2023|2022|2023"], names, Vec::new());
}

#[test]
fn the_first_line_of_a_name_is_over_its_own_column_only() {
    // The names of the second and the fourth column have two lines. The
    // second one stands in the middle of the last three columns.
    let mut names = of_each("Item|cost|2023|cost|2024");
    names.extend([
        run_over(190.0, 666.0, "Net"),
        run_over(310.0, 666.0, "Full"),
    ]);
    check(&["Item|Net cost|2023|Full cost|2024"], names, Vec::new());
}

#[test]
fn names_written_in_one_go_are_parted_over_their_columns() {
    // The spaces between them are those between two words.
    let mut names = vec![run(72.0, 654.0, "Item"), run(180.0, 654.0, "2021")];
    names.push(Run {
        places: vec![[240.0, 260.0], [264.0, 316.0], [320.0, 380.0]],
        width: 140.0,
        ..run(240.0, 654.0, "2022 2023 2024")
    });
    let (_, table) =
        found_in(names.into_iter().chain(body()).collect(), Vec::new(), false).unwrap();
    assert_eq!(table[0], "Item|2021|2022|2023|2024");
}

#[test]
fn a_title_over_columns_that_have_their_names_stays_whole() {
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.push(run_over(
        280.0,
        668.0,
        "Amounts in all of the two years by their kind",
    ));
    let title = "Item|Amounts in all of the two years by their kind|<|<|<";
    check(&[title, "^|2022|2023|2022|2023"], names, Vec::new());
}

#[test]
fn a_name_of_several_lines_is_one_text() {
    let mut names = of_each("Item|of|2023|of|2023");
    names.extend(rows(
        665.0,
        11.0,
        &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
        &["|End||End|"],
    ));
    check(&["Item|End of|2023|End of|2023"], names, Vec::new());
    // The same for one over several columns.
    let mut names = of_each("Item|2022|2023|2022|2023");
    names.extend([
        run_over(220.0, 668.0, "sold"),
        run_over(340.0, 668.0, "made"),
    ]);
    names.extend([
        run_over(220.0, 680.0, "All cars"),
        run_over(340.0, 680.0, "All cars"),
    ]);
    check(
        &[
            "Item|All cars sold|<|All cars made|<",
            "^|2022|2023|2022|2023",
        ],
        names.clone(),
        Vec::new(),
    );
    // A rule between the two lines makes them two names.
    let rules = vec![level(677.0, 188.0, 262.0), level(677.0, 308.0, 382.0)];
    let own = "^|2022|2023|2022|2023";
    check(
        &["Item|All cars|<|All cars|<", "^|sold|<|made|<", own],
        names,
        rules,
    );
}

#[test]
fn what_is_said_right_above_the_values_is_a_row_of_them() {
    // The first label names the rows below it.
    let mut names = of_each("Assets||||");
    names.extend(rows(
        668.0,
        14.0,
        &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
        &["Item|2021|2022|2023|2024"],
    ));
    check(
        &["Item|2021|2022|2023|2024", "Assets||||"],
        names,
        Vec::new(),
    );
}

#[test]
fn a_text_under_a_long_rule_is_said_of_the_rows_below_it() {
    let mut names = vec![run_over(226.0, 654.0, "Of the parent company")];
    names.extend(rows(
        668.0,
        14.0,
        &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
        &["Item|2021|2022|2023|2024"],
    ));
    let said = "Of the parent company|<|<|<|<";
    check(
        &["Item|2021|2022|2023|2024", said],
        names,
        vec![level(664.0, 72.0, 380.0)],
    );
}

#[test]
fn a_unit_is_said_of_all_values() {
    let mut names = vec![run_over(280.0, 654.0, "(in millions)")];
    names.extend(rows(
        668.0,
        14.0,
        &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
        &["Item|2021|2022|2023|2024"],
    ));
    check(
        &["Item|2021|2022|2023|2024", "|(in millions)|<|<|<"],
        names,
        Vec::new(),
    );
}

#[test]
fn a_title_is_a_row_when_a_long_rule_is_above_it() {
    let over = || {
        let mut names = of_each("Item|2021|2022|2023|2024");
        names.push(run_over(
            226.0,
            668.0,
            "All sales of the company and all of its costs by year",
        ));
        names
    };
    check(&["Item|2021|2022|2023|2024"], over(), Vec::new());
    let title = "All sales of the company and all of its costs by year|<|<|<|<";
    check(
        &[title, "Item|2021|2022|2023|2024"],
        over(),
        vec![level(680.0, 72.0, 380.0)],
    );
}

#[test]
fn a_name_over_the_values_is_no_title_of_the_table() {
    // Reports draw one line under all of the table between "At December 31,"
    // and the years.
    let below = |names: &str, name: Run, rules: &[Line]| {
        let runs = [of_each(names), body(), vec![name]].concat();
        found_in(runs, rules.to_vec(), false).expect("a table").1
    };
    let page = |name: Run, rules: &[Line]| below("Item|2022|2023|2024|2025", name, rules);
    let edge = |left, right| level(665.0, left, right);
    let whole = [edge(60.0, 390.0)];
    let strokes = [edge(60.0, 225.0), edge(225.0, 390.0)];
    for rules in [&whole[..], &strokes] {
        let names = [
            run(180.0, 668.0, "Sales"),
            run_over(280.0, 668.0, "Sales"),
            run_over(280.0, 668.0, "At December 31,"),
        ];
        for name in names {
            let first = format!("Item|{}|<|<|<", name.text);
            let table = page(name, rules);
            assert_eq!(table[..2], [&first[..], "^|2022|2023|2024|2025"]);
        }
        // In the middle of the table, of its line, over its first column and
        // at its right end stands a title.
        let titles = [
            run_over(226.0, 668.0, "Sales"),
            run_over(230.0, 668.0, "Sales"),
            run(72.0, 668.0, "Sales"),
            run_to(380.0, 668.0, "2025"),
        ];
        for title in titles {
            assert_eq!(page(title, rules)[0], "Item|2022|2023|2024|2025");
        }
        // Where a column has no name of its own, what stands above may be that.
        let table = below("Item|2022||2024|2025", run(180.0, 668.0, "Sales"), rules);
        assert_eq!(table[0], "Item|2022||2024|2025");
    }
}

#[test]
fn a_name_over_the_only_values_needs_none_below_it() {
    let lines = [
        "2017 or earlier|22%",
        "2018 to 2020|28%",
        "2021 and later|50%",
    ];
    let columns = [From(72.0), To(380.0)];
    let mut runs = rows(640.0, 14.0, &columns, &lines);
    runs.extend([
        run(72.0, 654.0, "As of June"),
        run_to(380.0, 668.0, "Vintage"),
    ]);
    let table = found_in(runs, vec![level(665.0, 72.0, 380.0)], false);
    let table = table.expect("a table").1;
    assert_eq!(table[..2], ["|Vintage", "As of June|"]);
}

#[test]
fn what_stands_far_above_the_values_names_none() {
    let far = |step: f64| {
        rows(
            640.0 + step,
            14.0,
            &[From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)],
            &["Item|2021|2022|2023|2024"],
        )
    };
    check(&["Item|2021|2022|2023|2024"], far(35.0), Vec::new());
    check(&[], far(37.0), Vec::new());
    // One name alone has to be nearer.
    check(
        &["|||Year|"],
        vec![run_over(312.0, 665.0, "Year")],
        Vec::new(),
    );
    check(&[], vec![run_over(312.0, 667.0, "Year")], Vec::new());
}

#[test]
fn a_name_is_over_the_columns_that_it_stands_in_the_middle_of() {
    // The first value is as wide as three others and the spaces between them,
    // so that the name does not reach the last column.
    let columns = [From(72.0), To(200.0), To(260.0), To(320.0), To(380.0)];
    let mut runs = rows(
        654.0,
        14.0,
        &columns,
        &[
            "Item|2021|2022|2023|2024",
            "Net|1,000,000,000,000.50|12|13|14",
            "Costs|2,000,000,000,000.50|22|23|24",
        ],
    );
    let over = "All of what was sold in the year";
    runs.push(run_over(240.0, 668.0, over));
    let (_, table) = found_in(runs, Vec::new(), false).expect("a table");
    assert_eq!(
        table[..2],
        [
            format!("Item|{over}|<|<|<"),
            "^|2021|2022|2023|2024".to_owned()
        ]
    );
}
