// SPDX-License-Identifier: Apache-2.0

//! Pages with too much on them.

use std::rc::Rc;

use super::super::looks::Looks;
use super::super::made::{At::*, Made, lattice, prose, run, written};
use super::super::{Page, tables};

/// Checks what is found on a page with fewer and fewer looks: `all` while
/// there are enough of them, then what is `drawn` or between the rules of a
/// caption, and in the end nothing.
#[track_caller]
fn has_less_and_less(made: Made, all: &[&[&str]], drawn: &[&[&str]]) {
    let (page, regions) = made.made();
    let mut seen = Vec::new();
    let mut most = 4_000_000;
    while most > 0 {
        let page = Page {
            looks: Rc::new(Looks::of(most)),
            ..page.clone()
        };
        let found = tables(&page, &regions);
        let grids: Vec<Vec<String>> = found.grids.iter().map(written).collect();
        let what = match (grids, found.is_crowded) {
            (grids, false) if grids == all => "all",
            (grids, true) if grids.is_empty() => "none",
            (grids, true) if grids == drawn => "drawn",
            (grids, _) => panic!("with {most} looks: {grids:#?}"),
        };
        if seen.last() != Some(&what) {
            seen.push(what);
        }
        most = most * 49 / 50;
    }
    let wanted: &[&str] = if drawn.is_empty() {
        &["all", "none"]
    } else {
        &["all", "drawn", "none"]
    };
    assert_eq!(seen, wanted);
}

#[test]
fn a_page_with_too_much_on_it_has_what_it_draws() {
    let made = Made::default()
        .rows(
            686.0,
            20.0,
            &[From(76.0), From(204.0), From(304.0)],
            &["Item|2022|2023", "Net sales|11|12", "Costs|21|22"],
        )
        .lines(lattice(
            &[72.0, 200.0, 300.0, 400.0],
            &[700.0, 680.0, 660.0, 640.0],
        ))
        .rows(
            500.0,
            14.0,
            &[From(72.0), To(230.0), To(330.0)],
            &["Town|Men|Women", "Oslo|51|52", "Rome|61|62", "Bern|71|72"],
        );
    let drawn: &[&str] = &["Item|2022|2023", "=", "Net sales|11|12", "Costs|21|22"];
    let by_text: &[&str] = &[
        "Town|Men|Women",
        "=",
        "Oslo|51|52",
        "Rome|61|62",
        "Bern|71|72",
    ];
    has_less_and_less(made, &[drawn, by_text], &[drawn]);
}

#[test]
fn a_page_with_too_much_on_it_has_no_half_of_a_table_between_rules() {
    let columns = [From(54.0), To(170.0), To(220.0), To(270.0)];
    let rows = [
        "Item|2021|2022|2023",
        "Net sales|11|12|13",
        "Costs|21|22|23",
        "Taxes|31|32|33",
    ];
    let made = Made::default()
        .texts([run(54.0, 720.0, "Table 1: What was sold and paid")])
        .ruled(&[710.0, 692.0, 644.0], 54.0, 274.0)
        .rows(698.0, 14.0, &columns, &rows)
        .texts(prose(620.0, 54.0, 20, 9))
        .texts([run(320.0, 720.0, "Algorithm 1: What is done")])
        .ruled(&[730.0, 714.0, 640.0], 320.0, 550.0)
        .rows(
            700.0,
            12.0,
            &[From(322.0), From(340.0)],
            &[
                "1|n = 0",
                "2|for each row do",
                "3|n = n + 1",
                "4|end",
                "5|return n",
            ],
        )
        .texts(prose(620.0, 320.0, 20, 9));
    let table: &[&str] = &[rows[0], "=", rows[1], rows[2], rows[3]];
    has_less_and_less(made, &[table], &[table]);
}
