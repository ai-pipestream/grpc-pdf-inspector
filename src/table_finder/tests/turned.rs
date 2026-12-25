// SPDX-License-Identifier: Apache-2.0

//! Tables with texts that are written up the page.

use super::super::made::{At::*, Made, level, run, run_up};

#[test]
fn labels_written_up_the_page_are_about_their_groups() {
    let columns = [From(100.0), To(250.0), To(320.0)];
    let rows = [
        "Item|2021|2022",
        "Net sales|11|12",
        "Costs|21|22",
        "Taxes|31|32",
        "Net sales|41|42",
        "Costs|51|52",
        "Taxes|61|62",
    ];
    let made = Made::default()
        .rows(686.0, 14.0, &columns, &rows)
        .texts([run_up(84.0, 650.0, "First"), run_up(84.0, 605.0, "Second")])
        .ruled(&[700.0, 682.0, 640.0, 598.0], 72.0, 322.0);
    made.has(&[&[
        "|Item|2021|2022",
        "=",
        "First|Net sales|11|12",
        "^|Costs|21|22",
        "^|Taxes|31|32",
        "Second|Net sales|41|42",
        "^|Costs|51|52",
        "^|Taxes|61|62",
    ]]);
}

#[test]
fn names_written_up_the_page_are_names() {
    let columns = [From(72.0), Over(196.0), Over(226.0), Over(256.0)];
    let rows = ["Oak|1.1|2.1|3.1", "Beech|1.2|2.2|3.2", "Birch|1.3|2.3|3.3"];
    let made = Made::default()
        .texts([
            run(72.0, 640.0, "Tree"),
            run_up(200.0, 640.0, "Weight"),
            run_up(230.0, 640.0, "Size"),
            run_up(260.0, 640.0, "Growth"),
        ])
        .rows(624.0, 14.0, &columns, &rows)
        .lines([level(636.0, 72.0, 264.0)]);
    made.has(&[&["Tree|Weight|Size|Growth", "=", rows[0], rows[1], rows[2]]]);
}
