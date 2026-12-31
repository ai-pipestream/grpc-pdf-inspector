// SPDX-License-Identifier: Apache-2.0

use std::rc::Rc;

use super::super::made::{At::*, SHEET, bold, grid, read, rows, run};
use super::super::{Page, Run};
use super::*;

/// A grid further down or to the right.
fn moved(table: Grid, right: f64, down: f64) -> Grid {
    let shift = |run: &Rc<Run>| {
        Rc::new(Run {
            x: run.x + right,
            y: run.y - down,
            ..(**run).clone()
        })
    };
    let cells = table.cells.iter().map(|cell| Cell {
        runs: cell.runs.iter().map(shift).collect(),
        ..cell.clone()
    });
    Grid::between(
        table.xs.iter().map(|x| x + right).collect(),
        table.ys.iter().map(|y| y - down).collect(),
        cells.collect(),
    )
}

/// Grids whose texts are those of one page, and that page with some more.
fn on_a_page(grids: Vec<Grid>, more: Vec<Run>) -> (Vec<Grid>, Page) {
    let own = grids
        .iter()
        .flat_map(|grid| &grid.cells)
        .flat_map(|cell| &cell.runs);
    let page = Page::new(
        own.map(|run| (**run).clone()).chain(more).collect(),
        Vec::new(),
        Vec::new(),
        SHEET,
    );
    let find = |run: &Rc<Run>| {
        let is_it = |other: &&Rc<Run>| other.x == run.x && other.y == run.y;
        Rc::clone(page.runs.iter().find(is_it).expect("a text of the page"))
    };
    let grids = grids
        .into_iter()
        .map(|mut grid| {
            for cell in &mut grid.cells {
                cell.runs = cell.runs.iter().map(find).collect();
            }
            grid
        })
        .collect();
    (grids, page)
}

fn all(grids: &[Grid]) -> Vec<Vec<String>> {
    grids.iter().map(read).collect()
}

const UPPER: [&str; 3] = ["Item|2022|2023", "Net|11|12", "Costs|21|22"];

#[test]
fn of_two_grids_over_each_other_the_fuller_one_stays() {
    let looks = Looks::default();
    let fuller = grid(&["a|b", "c|d", "e|f"]);
    let other = grid(&["a|b", "c|", "e|f"]);
    let apart = moved(grid(&["g|h", "i|j"]), 0.0, 200.0);
    let kept = once(vec![other, apart, fuller], &looks);
    assert_eq!(all(&kept), [&["g|h", "i|j"][..], &["a|b", "c|d", "e|f"]]);
}

#[test]
fn what_two_grids_have_above_them_is_of_the_upper_one() {
    // The lower grid took the last row of the upper one for its names.
    let (upper, lower) = (
        grid(&UPPER),
        moved(grid(&["Rent|51|52", "Wages|61|62"]), 0.0, 42.0),
    );
    let taken: Vec<Cell> = upper.cells[6..]
        .iter()
        .map(|cell| Cell {
            rows: Span::one(0),
            ..cell.clone()
        })
        .collect();
    let own = lower.cells.iter().map(|cell| Cell {
        rows: cell.rows.behind(1),
        ..cell.clone()
    });
    let cells = taken.into_iter().chain(own).collect();
    let ys = vec![672.0, 658.0, 644.0, 630.0];
    let lower = Grid {
        crown: 1,
        ..Grid::between(lower.xs.clone(), ys, cells)
    };
    let (grids, _) = on_a_page(vec![lower, upper], Vec::new());
    let apart = crowns_apart(grids);
    assert_eq!(all(&apart), [&["Rent|51|52", "Wages|61|62"][..], &UPPER]);
    assert_eq!((apart[0].crown, apart[0].area.top), (0, 658.0));
    // What no other grid has stays.
    let named = Grid {
        crown: 1,
        ..grid(&UPPER)
    };
    assert_eq!(all(&crowns_apart(vec![named])), [UPPER]);
}

#[test]
fn a_text_in_two_tables_is_of_the_one_with_more() {
    let more = grid(&["Item|2022|2023", "Net|11|12", "Costs|21|22", "Tax|31|32"]);
    let mut less = moved(
        grid(&["Rent|51|52", "Wages|61|62", "Costs|21|22"]),
        0.0,
        200.0,
    );
    // The third row of both is the same.
    for k in 6..9 {
        less.cells[k].runs = more.cells[k].runs.clone();
    }
    let (grids, _) = on_a_page(vec![less, more.clone()], Vec::new());
    let apart = each_text_once(grids);
    assert_eq!(
        all(&apart),
        [
            vec!["Rent|51|52".to_owned(), "Wages|61|62".to_owned()],
            read(&more)
        ]
    );
    assert_eq!(apart[0].area.bottom, 700.0 - 200.0 - 28.0);
}

#[test]
fn what_a_table_holds_twice_is_where_it_is_first() {
    let rows = ["Item|2022|2023", "Net|11|12", "Costs|21|22", "Tax|31|32"];
    let mut table = grid(&[rows[0], rows[1], rows[2], rows[2], rows[3]]);
    for k in 9..12 {
        table.cells[k].runs = table.cells[k - 3].runs.clone();
    }
    let (grids, _) = on_a_page(vec![table], Vec::new());
    assert_eq!(all(&each_text_once(grids)), [rows]);
}

#[test]
fn grids_one_under_the_other_are_one_with_the_rows_between_them() {
    let (upper, lower) = (
        grid(&UPPER),
        moved(grid(&["Rent|51|52", "Wages|61|62"]), 0.0, 56.0),
    );
    let columns = [From(52.0), From(152.0), From(252.0)];
    let (grids, page) = on_a_page(
        vec![lower.clone(), upper.clone()],
        rows(647.0, 14.0, &columns, &["Tax|31|32"]),
    );
    let table = stacked(grids, &page);
    assert_eq!(
        all(&table),
        [[
            "Item|2022|2023",
            "Net|11|12",
            "Costs|21|22",
            "Tax|31|32",
            "Rent|51|52",
            "Wages|61|62"
        ]]
    );
    assert!(table[0].ys.is_sorted_by(|a, b| a >= b), "{:?}", table[0].ys);
    assert_eq!((table[0].area.top, table[0].area.bottom), (700.0, 616.0));
    // A text alone between them, or one over the lines, parts them.
    for text in ["Tax||", "a text that goes over the columns||32"] {
        let (grids, page) = on_a_page(
            vec![lower.clone(), upper.clone()],
            rows(647.0, 14.0, &columns, &[text]),
        );
        assert_eq!(stacked(grids, &page).len(), 2, "{text}");
    }
    // So does a wide space.
    let far = moved(grid(&["Rent|51|52", "Wages|61|62"]), 0.0, 42.0 + 27.0);
    let (grids, page) = on_a_page(vec![upper, far], Vec::new());
    assert_eq!(stacked(grids, &page).len(), 2);
}

#[test]
fn a_lower_grid_with_names_is_a_table_of_its_own() {
    let upper = grid(&UPPER);
    // The same names, others over numbers, a name over several columns,
    // and nothing but labels.
    for named in [
        &["Item|2022|2023", "Rent|51|52"][..],
        &["Paid|North|South", "Rent|51|52", "Wages|61|62"],
        &["|Sales|<", "Rent|51|52"],
        &["Rent||", "Wages||"],
    ] {
        assert!(repeats_names(&upper, &grid(named)), "{named:?}");
    }
    for plain in [
        &["Rent|51|52", "Wages|61|62"][..],
        &["Paid||", "Rent|51|52"],
        &["Paid|North|South", "Rent|yes|no"],
    ] {
        assert!(!repeats_names(&upper, &grid(plain)), "{plain:?}");
    }
    let mut names = grid(&["Paid|North|South", "Rent|yes|no"]);
    for cell in &mut names.cells[..3] {
        cell.runs = vec![Rc::new(bold((*cell.runs[0]).clone()))];
    }
    assert!(repeats_names(&upper, &names), "bold over plain");
}

#[test]
fn a_few_titles_over_the_values_of_a_section_are_no_names() {
    let upper = grid(&["Item|2021|2022|2023", "Net|11|12|13"]);
    let section = grid(&["Paid|North||", "Rent|53|51|52", "Wages|61|62|63"]);
    assert!(!repeats_names(&upper, &section));
    // Numbers that only go up are names, and so are those of the upper
    // grid.
    let years = grid(&["Paid|North||", "Rent|1|2|3", "Wages|61|62|63"]);
    assert!(repeats_names(&upper, &years));
    let again = grid(&["Paid|North||", "Rent|13|12|11", "Wages|61|62|63"]);
    assert!(repeats_names(&upper, &again));
    // A name for each column.
    let named = grid(&["Paid|North|South|West", "Rent|51|52|53"]);
    assert!(repeats_names(&upper, &named));
}

#[test]
fn the_same_names_side_by_side_are_of_two_tables() {
    let looks = Looks::default();
    let rows = ["Net|11|Rent|51", "Costs|21|Wages|61", "||Paper|71"];
    // The columns of a grid are all 100 wide, so the second half is moved.
    let halves_of = |names: &str, space: f64| {
        let mut table = grid(&[&[names], &rows[..]].concat());
        for cell in table
            .cells
            .iter_mut()
            .filter(|cell| cell.columns.first >= 2)
        {
            cell.runs = cell
                .runs
                .iter()
                .map(|run| {
                    Rc::new(Run {
                        x: run.x + space,
                        ..(**run).clone()
                    })
                })
                .collect();
        }
        table.xs[3] += space;
        table.xs[4] += space;
        Grid {
            names: Some(1),
            ..table
        }
    };
    let halves = |space: f64| halves_of("Item|2022|Item|2022", space);
    let parts = parted_beside(halves(60.0), &looks);
    assert_eq!(
        all(&parts),
        [
            &["Item|2022", "Net|11", "Costs|21"][..],
            &["Item|2022", "Rent|51", "Wages|61", "Paper|71"]
        ]
    );
    assert_eq!(
        parts.iter().map(|part| part.names).collect::<Vec<_>>(),
        [Some(1), Some(1)]
    );
    // With the same space everywhere, or in a frame, it is one.
    assert_eq!(parted_beside(halves(0.0), &looks).len(), 1);
    assert_eq!(
        parted_beside(
            Grid {
                is_framed: true,
                ..halves(60.0)
            },
            &looks
        )
        .len(),
        1
    );
    // And where the names differ, one is missing, or all are the same.
    for names in [
        "Item|2022|Item|2023",
        "Item|2022||2022",
        "2022|2022|2022|2022",
    ] {
        assert_eq!(
            parted_beside(halves_of(names, 60.0), &looks).len(),
            1,
            "{names}"
        );
    }
}

#[test]
fn names_of_two_rows_are_the_same_when_both_are() {
    let looks = Looks::default();
    let mut table = grid(&[
        "Item|Year|Item|Year",
        "|2022||2022",
        "Net|11|Rent|51",
        "Costs|21|Wages|61",
    ]);
    for cell in table
        .cells
        .iter_mut()
        .filter(|cell| cell.columns.first >= 2)
    {
        cell.runs = cell
            .runs
            .iter()
            .map(|run| {
                Rc::new(Run {
                    x: run.x + 70.0,
                    ..(**run).clone()
                })
            })
            .collect();
    }
    let table = Grid {
        names: Some(2),
        ..table
    };
    assert_eq!(parted_beside(table, &looks).len(), 2);
}

/// A table by text, as it is parted where its names come again.
fn below(rows: &[&str]) -> Vec<Vec<String>> {
    let table = Grid {
        by_text: true,
        names: Some(1),
        ..grid(rows)
    };
    all(&parted_below(table, &Looks::default()))
}

#[test]
fn names_that_come_again_begin_another_table() {
    let rows = [
        "Item|Low|High",
        "Net|11|12",
        "Costs|21|22",
        "Item|Low|High",
        "Rent|51|52",
        "Wages|61|62",
    ];
    assert_eq!(below(&rows), [rows[..3].to_vec(), rows[3..].to_vec()]);
    // The label over them goes with them, and so do the names of several
    // columns that are the same.
    let label = [&rows[..3], &["Later||"], &rows[3..]].concat();
    assert_eq!(below(&label), [label[..3].to_vec(), label[3..].to_vec()]);
    let spanned = [
        "|Sales|<", rows[0], rows[1], rows[2], "|Sales|<", rows[3], rows[4], rows[5],
    ];
    assert_eq!(
        below(&spanned),
        [spanned[..4].to_vec(), spanned[4..].to_vec()]
    );
    let twice = [
        "|Q1|<|Q2|<",
        "Item|Low|High|Low|High",
        "Net|11|12|13|14",
        "Rent|21|22|23|24",
        "|Q1|<|Q2|<",
        "Item|Low|High|Low|High",
        "Wages|31|32|33|34",
    ];
    assert_eq!(below(&twice), [twice[..4].to_vec(), twice[4..].to_vec()]);
    // Values above them do not.
    let values = [&rows[..3], &["Other|91|92"], &rows[3..]].concat();
    assert_eq!(below(&values), [values[..4].to_vec(), values[4..].to_vec()]);
}

#[test]
fn a_table_stays_whole_where_a_cell_goes_over_the_cut() {
    let rows = [
        "Item|Low|High",
        "Net|11|12",
        "Costs|21|22",
        "^|Low|High",
        "Rent|51|52",
    ];
    assert_eq!(below(&rows).len(), 1);
    let rows = ["Item|Low|High", "Net|11|12", "Item|Low|High", "Rent|51|52"];
    assert_eq!(below(&rows).len(), 2);
    // The same with lines around it is one table.
    let table = Grid {
        is_framed: true,
        by_text: true,
        ..grid(&rows)
    };
    assert_eq!(parted_below(table, &Looks::default()).len(), 1);
    assert_eq!(parted_below(grid(&rows), &Looks::default()).len(), 1);
    // Numbers name nothing.
    assert_eq!(
        below(&["Net|11|12", "Net|11|12", "Net|11|12", "Net|11|12"]).len(),
        1
    );
}

#[test]
fn a_page_of_one_text_is_left_as_it_is() {
    let (grids, page) = on_a_page(vec![grid(&UPPER)], vec![run(50.0, 500.0, "alone")]);
    assert_eq!(all(&stacked(grids, &page)), [UPPER]);
}

#[test]
fn rows_without_lines_go_on_with_a_drawn_grid_that_has_their_columns() {
    let by_text = |texts: &[&str], down: f64| Grid {
        by_text: true,
        ..moved(grid(texts), 0.0, down)
    };
    let on = |upper: Grid, lower: Grid| {
        let (grids, page) = on_a_page(vec![lower, upper], Vec::new());
        stacked(grids, &page)
    };
    let rest = ["Rent|51|52", "Wages|61|62"];
    let table = [&UPPER[..], &rest].concat();
    let below = on(grid(&UPPER), by_text(&rest, 50.0));
    assert_eq!(all(&below), std::slice::from_ref(&table));
    assert_eq!(
        (below[0].xs.clone(), below[0].by_text),
        (grid(&UPPER).xs, false)
    );
    // Or the drawn one goes on with them.
    assert_eq!(
        all(&on(by_text(&UPPER, 0.0), moved(grid(&rest), 0.0, 50.0))),
        [table]
    );
    // Their texts have to stand in its columns, one in each.
    let beside = Grid {
        by_text: true,
        ..moved(grid(&rest), 90.0, 50.0)
    };
    assert_eq!(on(grid(&UPPER), beside).len(), 2);
    assert_eq!(
        on(grid(&UPPER), by_text(&["Rent|51", "Wages|61"], 50.0)).len(),
        2
    );
    // Names begin another table.
    let named = ["Paid|North|South", "Rent|51|52", "Wages|61|62"];
    assert_eq!(on(grid(&UPPER), by_text(&named, 50.0)).len(), 2);
}
