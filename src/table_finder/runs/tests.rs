// SPDX-License-Identifier: Apache-2.0

use super::super::Area;
use super::super::made::{run, shared, sized};
use super::*;

fn all(runs: Vec<Run>) -> Vec<Rc<Run>> {
    prepared(runs, &Looks::default())
}

fn texts(runs: &[Rc<Run>]) -> Vec<&str> {
    runs.iter().map(|run| run.text.as_str()).collect()
}

/// A text whose words begin and end at the places given.
fn placed(text: &str, places: &[[f64; 2]]) -> Run {
    let (first, last) = (places[0], places[places.len() - 1]);
    Run {
        width: last[1] - first[0],
        places: places.to_vec(),
        ..run(first[0], 700.0, text)
    }
}

#[test]
fn a_leader_within_a_word_is_a_word_of_its_own() {
    assert_eq!(words_of("Scope of  work"), ["Scope", "of", "work"]);
    assert_eq!(words_of("Scope.....4 5"), ["Scope", ".....", "4", "5"]);
    assert_eq!(words_of("Scope....."), ["Scope", "....."]);
    assert_eq!(words_of("etc... and"), ["etc...", "and"]);
    assert!(words_of("  ").is_empty());
}

#[test]
fn words_are_where_the_page_says_or_where_their_letters_let_them_be() {
    let known = placed("ab cd", &[[100.0, 110.0], [140.0, 150.0]]);
    assert_eq!(
        placed_words(&known),
        [("ab", [100.0, 110.0]), ("cd", [140.0, 150.0])]
    );
    // One place for two words says nothing.
    let unknown = Run {
        places: vec![[100.0, 150.0]],
        width: 25.0,
        ..known
    };
    assert_eq!(
        placed_words(&unknown),
        [("ab", [100.0, 111.0]), ("cd", [114.0, 125.0])]
    );
    let one = Run {
        places: Vec::new(),
        ..run(100.0, 700.0, "Total")
    };
    assert_eq!(placed_words(&one), [("Total", [100.0, 125.0])]);
}

#[test]
fn a_row_written_in_one_go_is_parted_at_its_wide_spaces() {
    let row = placed(
        "Net sales 1.5 2.5",
        &[[72.0, 87.0], [90.0, 115.0], [200.0, 215.0], [300.0, 315.0]],
    );
    let runs = all(vec![run(72.0, 712.0, "Title"), row]);
    assert_eq!(texts(&runs), ["Title", "Net sales", "1.5", "2.5"]);
    assert_eq!((runs[2].x, runs[2].width), (200.0, 15.0));
    let words: Vec<Vec<(usize, usize)>> = runs.iter().map(|run| run.words().collect()).collect();
    assert_eq!(
        words,
        [
            vec![(0, 0)],
            vec![(1, 0), (1, 1)],
            vec![(1, 2)],
            vec![(1, 3)]
        ]
    );
}

#[test]
fn numbers_are_parted_at_narrower_spaces_than_words() {
    // Half a letter's size is no space between two words, but it is one
    // between two numbers.
    let places = [[72.0, 82.0], [87.0, 97.0]];
    assert_eq!(texts(&all(vec![placed("12 34", &places)])), ["12", "34"]);
    assert_eq!(texts(&all(vec![placed("ab cd", &places)])), ["ab cd"]);
    // And less than that when three numbers are written alike.
    let near = [[72.0, 92.0], [94.0, 114.0], [116.0, 136.0]];
    assert_eq!(
        texts(&all(vec![placed("1.25 2.50 3.75", &near)])),
        ["1.25", "2.50", "3.75"]
    );
    assert_eq!(
        texts(&all(vec![placed("1.25 2.5 3.75", &near)])),
        ["1.25 2.5 3.75"]
    );
    assert_eq!(
        texts(&all(vec![placed("1.25 2.50", &near[..2])])),
        ["1.25 2.50"]
    );
    assert_eq!(
        texts(&all(vec![placed("125 250 375", &near)])),
        ["125 250 375"]
    );
}

#[test]
fn a_leader_parts_a_name_from_its_number() {
    for text in [
        "Scope of work ........ 4",
        "Scope of work........4",
        "Scope of work . . . . . 4",
    ] {
        let runs = all(vec![run(72.0, 700.0, text)]);
        assert_eq!(runs.len(), 3, "{text}: {:?}", texts(&runs));
        assert_eq!((texts(&runs)[0], texts(&runs)[2]), ("Scope of work", "4"));
        assert!(is_leader(&runs[1].text.replace(' ', "")));
    }
}

#[test]
fn a_sign_goes_to_the_number_it_belongs_to() {
    let near = all(vec![run(100.0, 700.0, "$"), run(108.0, 700.0, "1,200")]);
    assert_eq!(texts(&near), ["$1,200"]);
    assert_eq!((near[0].x, near[0].width), (100.0, 33.0));
    assert_eq!(near[0].words().collect::<Vec<_>>(), [(0, 0), (1, 0)]);
    // One at the other side of the column says nothing about where the
    // number is.
    let far = all(vec![run(100.0, 700.0, "$"), run(160.0, 700.0, "1,200")]);
    assert_eq!(texts(&far), ["$1,200"]);
    assert_eq!((far[0].x, far[0].width), (160.0, 25.0));
    let behind = all(vec![run(100.0, 700.0, "12"), run(112.0, 700.0, "%")]);
    assert_eq!(texts(&behind), ["12%"]);
    assert_eq!((behind[0].x, behind[0].width), (100.0, 17.0));
    // Signs before and behind, in brackets.
    let both = [
        run(100.0, 700.0, "$("),
        run(112.0, 700.0, "35"),
        run(123.0, 700.0, ")"),
    ];
    assert_eq!(texts(&all(both.to_vec())), ["$(35)"]);
    // A sign with no number beside it stays what it is.
    let name = all(vec![
        run(100.0, 700.0, "$"),
        run(108.0, 700.0, "in millions"),
    ]);
    assert_eq!(texts(&name), ["$", "in millions"]);
    let first = all(vec![run(100.0, 700.0, "%"), run(140.0, 700.0, "of sales")]);
    assert_eq!(texts(&first), ["%", "of sales"]);
    let below = all(vec![run(100.0, 700.0, "12"), run(112.0, 680.0, "%")]);
    assert_eq!(texts(&below), ["12", "%"]);
}

#[test]
fn what_is_at_no_place_or_says_nothing_is_left_out() {
    let odd = [f64::NAN, f64::INFINITY, -1e9];
    let mut runs = vec![run(100.0, 700.0, "  "), run(100.0, 700.0, "here")];
    runs.extend(odd.map(|x| run(x, 700.0, "x")));
    runs.extend(odd.map(|y| run(100.0, y, "y")));
    runs.extend(odd.map(|width| Run {
        width,
        ..run(100.0, 700.0, "width")
    }));
    runs.extend(odd.map(|size| Run {
        size,
        ..run(100.0, 700.0, "size")
    }));
    let nowhere = Turned {
        is_up: true,
        area: Area {
            top: f64::NAN,
            ..Area::default()
        },
    };
    runs.push(Run {
        turned: Some(nowhere),
        ..run(100.0, 700.0, "turned")
    });
    let runs = all(runs);
    assert_eq!(texts(&runs), ["here"]);
    assert_eq!(
        runs[0].words().collect::<Vec<_>>(),
        [(1, 0)],
        "the second text of the page"
    );
    // Words at no place are where their letters let them be.
    let row = Run {
        places: vec![[72.0, f64::NAN], [90.0, 100.0]],
        ..run(72.0, 700.0, "ab cd")
    };
    assert!(all(vec![row])[0].places.is_empty());
}

#[test]
fn a_raised_sign_is_on_the_line_it_is_raised_from() {
    let note = sized(run(120.0, 704.0, "1"), 6.0);
    let small = sized(run(130.0, 700.0, "small"), 6.0);
    let runs = shared(vec![
        small,
        run(72.0, 700.0, "Net sales"),
        note,
        run(72.0, 688.0, "Costs"),
    ]);
    let lines = lines_of(&runs);
    let read: Vec<Vec<&str>> = lines.iter().map(|line| texts(&line.runs)).collect();
    assert_eq!(read, [vec!["Net sales", "1", "small"], vec!["Costs"]]);
    assert_eq!(lines[0].base, 704.0);
}

#[test]
fn texts_are_read_line_by_line_with_the_spaces_between_them() {
    let runs = shared(vec![
        run(72.0, 688.0, "of  goods"),
        run(97.0, 700.0, "sales"),
        run(82.0, 700.0, "t"),
        run(72.0, 700.0, "Ne"),
    ]);
    assert_eq!(text_of(&runs), "Net sales of goods");
    assert_eq!(text_of(&[]), "");
}

#[test]
fn numbers_without_a_value_have_an_order_as_well() {
    let mut values = [2.0, f64::NAN, 1.0, f64::INFINITY];
    values.sort_by(|a, b| by(*a, *b));
    assert_eq!(values[..3], [1.0, 2.0, f64::INFINITY]);
    assert_eq!(by(-0.0, 0.0), Ordering::Equal);
    assert_eq!(median([3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median([4.0, 1.0, 2.0, 3.0]), Some(3.0));
    assert_eq!(median([]), None);
}

#[test]
fn letters_are_as_wide_as_they_look_where_no_places_are_known() {
    let check = |text: &str, width: f64, ends: &[[f64; 2]]| {
        let run = Run {
            places: Vec::new(),
            width,
            ..run(100.0, 700.0, text)
        };
        let places: Vec<[f64; 2]> = placed_words(&run).iter().map(|(_, place)| *place).collect();
        let is_near =
            |(a, b): (&[f64; 2], &[f64; 2])| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 0.001;
        assert!(
            places.len() == ends.len() && places.iter().zip(ends).all(is_near),
            "{places:?}"
        );
    };
    // Four points for a digit and two for each of the spaces.
    check(
        "MM AB ii 12",
        39.2,
        &[
            [100.0, 111.6],
            [113.6, 123.2],
            [125.2, 129.2],
            [131.2, 139.2],
        ],
    );
    check("Paid", 14.8, &[[100.0, 114.8]]);
}

#[test]
fn numbers_with_an_arrow_up_or_down_are_alike() {
    let near = [[72.0, 97.0], [99.0, 124.0], [126.0, 151.0]];
    let runs = all(vec![placed("0.51↓ 0.62↑ 0.73↓", &near)]);
    assert_eq!(texts(&runs), ["0.51↓", "0.62↑", "0.73↓"]);
}

#[test]
fn a_sign_does_not_go_to_the_dots_before_a_number() {
    let runs = all(vec![run(100.0, 700.0, "$"), run(108.0, 700.0, "......5")]);
    assert_eq!(texts(&runs), ["$", "......", "5"]);
}
