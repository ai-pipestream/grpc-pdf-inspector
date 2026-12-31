// SPDX-License-Identifier: Apache-2.0

//! The lines of a page as texts that stand apart, and the space between them
//! that parts the columns of a table.

use std::rc::Rc;

use super::looks::Looks;
use super::runs::{Run, by, placed_words, push_line, run_of, text_of};
use super::values::{is_leader, is_number, is_value, without_leader};

/// What stands together in a line: one cell of it, as a rule.
#[derive(Clone, Debug)]
pub(super) struct Segment {
    pub(super) left: f64,
    pub(super) right: f64,
    /// Its runs from the left.
    pub(super) runs: Vec<Rc<Run>>,
    /// What it says, without the leader it ends with.
    pub(super) text: String,
    /// Whether that is a number, and no year.
    pub(super) is_number: bool,
    /// Whether a leader leads to it.
    pub(super) is_led: bool,
}

impl Segment {
    fn new(run: &Rc<Run>, is_led: bool) -> Self {
        Self {
            left: run.x,
            right: run.right(),
            runs: vec![Rc::clone(run)],
            text: String::new(),
            is_number: false,
            is_led,
        }
    }

    /// What some runs say together that stand beside each other.
    pub(super) fn of(runs: Vec<Rc<Run>>) -> Option<Self> {
        let left = runs.iter().map(|run| run.x).reduce(f64::min)?;
        let right = runs.iter().map(|run| run.right()).reduce(f64::max)?;
        let mut own = Self {
            left,
            right,
            ..Self::new(runs.first()?, false)
        };
        own.runs = runs;
        own.read();
        Some(own)
    }

    /// Reads what it says off its runs, which may be of several lines.
    fn read(&mut self) {
        self.says(&text_of(&self.runs));
    }

    fn says(&mut self, text: &str) {
        without_leader(text).clone_into(&mut self.text);
        self.is_number = is_number(&self.text);
    }

    pub(super) fn middle(&self) -> f64 {
        (self.left + self.right) / 2.0
    }

    /// Whether most of its letters are bold, and whether most are italic.
    fn style(&self) -> (bool, bool) {
        let count = |has: &dyn Fn(&Run) -> bool| {
            let runs = self.runs.iter().filter(|run| has(run));
            runs.map(|run| run.text.chars().filter(|c| c.is_alphabetic()).count())
                .sum::<usize>()
        };
        let all = count(&|_| true);
        (
            2 * count(&|run| run.bold) > all,
            2 * count(&|run| run.italic) > all,
        )
    }

    /// Whether another text is set in the same letters.
    pub(super) fn has_style_of(&self, other: &Self) -> bool {
        self.style() == other.style()
    }

    pub(super) fn width(&self) -> f64 {
        self.right - self.left
    }

    /// How much of its width another range has in common with it.
    pub(super) fn shared(&self, left: f64, right: f64) -> f64 {
        self.right.min(right) - self.left.max(left)
    }

    /// This segment with the one of the next line that goes on with it.
    pub(super) fn with(&self, next: &Self) -> Self {
        let mut both = Self {
            left: self.left.min(next.left),
            right: self.right.max(next.right),
            runs: self.runs.iter().chain(&next.runs).cloned().collect(),
            ..self.clone()
        };
        both.read();
        both
    }

    pub(super) fn count_words(&self) -> usize {
        self.text.split_whitespace().count()
    }
}

/// The widest space, in font sizes, that is one between two words, and the
/// widest beside a number that is none between two columns.
const SPACE_OF_WORDS: f64 = 0.42;
const SPACE_OF_NUMBERS: f64 = 0.12;

/// The runs of a line, from the left, joined where only the space between
/// two words is between them. What follows a leader stands apart from what
/// is before it, however close it is.
pub(super) fn segments(runs: &[Rc<Run>], size: f64) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let mut after_leader = false;
    for run in runs {
        if is_leader(&run.text) {
            after_leader = !out.is_empty();
            continue;
        }
        let is_led = std::mem::take(&mut after_leader);
        if let Some(last) = out.last_mut().filter(|_| !is_led) {
            let before = last.runs.last().map_or("", |run| run.text.trim_end());
            let beside_number = (is_value(&run.text) || is_value(before)) && !before.ends_with(',');
            let most = if beside_number {
                SPACE_OF_NUMBERS
            } else {
                SPACE_OF_WORDS
            };
            if run.x - last.right < most * size {
                last.right = last.right.max(run.right());
                last.runs.push(Rc::clone(run));
                continue;
            }
        }
        out.push(Segment::new(run, is_led));
    }
    let mut text = String::new();
    for segment in &mut out {
        text.clear();
        push_line(&mut text, &segment.runs);
        segment.says(&text);
    }
    out
}

/// Names with leaders behind them end where they like, and what the leaders
/// lead to begins where it likes. Where most rows are such, as in a list of
/// contents, the place that the fewest of them reach over parts the two, and
/// both are cut there.
pub(super) fn part_at_leaders(rows: &mut [Vec<Segment>], size: f64, looks: &Looks) {
    let is_led = |row: &[Segment]| row.len() >= 2 && row[row.len() - 1].is_led;
    let led: Vec<(f64, f64)> = rows
        .iter()
        .filter(|row| is_led(row))
        .map(|row| (row[row.len() - 2].right, row[row.len() - 1].left))
        .collect();
    let several = rows.iter().filter(|row| row.len() >= 2).count();
    if led.len() < 3 || 2 * led.len() < several {
        return;
    }
    let last_end = led.iter().map(|ends| ends.0).fold(f64::MIN, f64::max);
    let first_start = led.iter().map(|ends| ends.1).fold(f64::MAX, f64::min);
    if last_end + 0.5 * size < first_start || !looks.take(4 * led.len() * led.len()) {
        return;
    }
    let reach = |x: f64| -> f64 {
        led.iter()
            .map(|(end, start)| (end - x).max(0.0) + (x - start).max(0.0))
            .sum()
    };
    let places = led.iter().flat_map(|ends| [ends.0, ends.1]);
    let Some(at) = places.min_by(|a, b| by(reach(*a), reach(*b))) else {
        return;
    };
    for row in rows.iter_mut().filter(|row| is_led(row)) {
        let last = row.len() - 1;
        let name = &mut row[last - 1];
        name.right = name.right.min((at - 0.3 * size).max(name.left + 1.0));
        let number = &mut row[last];
        number.left = number.left.max((at + 0.3 * size).min(number.right - 1.0));
    }
}

/// A label that fills its column is written in one go with the number behind
/// it. That is a text of its own when it begins or ends where the numbers of
/// other rows do.
pub(super) fn part_numbers(rows: &mut [Vec<Segment>], looks: &Looks) {
    let several = rows.iter().filter(|row| row.len() >= 2).count();
    let numbers: Vec<(f64, f64)> = rows
        .iter()
        .flat_map(|row| row.iter().skip(1))
        .filter(|text| text.is_number)
        .map(|text| (text.left, text.right))
        .collect();
    let is_usual = |left: f64, right: f64| {
        let own = |&&(x, y): &&(f64, f64)| (x - left).abs() <= 1.0 || (y - right).abs() <= 1.0;
        looks.take(numbers.len())
            && numbers.iter().filter(own).count() as f64 >= (0.3 * several as f64).max(3.0)
    };
    for row in rows {
        let Some((label, others)) = row.split_first() else {
            continue;
        };
        let has_values = others.iter().any(|text| text.is_number);
        let parts = with_number_apart(label).filter(|_| has_values);
        if let Some(parts) = parts.filter(|[_, number]| is_usual(number.left, number.right)) {
            row.splice(..1, parts);
        }
    }
}

/// The words of a label, and the number that it ends with.
fn with_number_apart(text: &Segment) -> Option<[Segment; 2]> {
    let (last, before) = text.runs.split_last()?;
    let words = placed_words(last);
    let at = words.len().checked_sub(1).filter(|&at| at > 0)?;
    if text.is_number || !is_number(words[at].0) {
        return None;
    }
    let part = |own| Rc::new(run_of(last, &words, own));
    let label = before.iter().cloned().chain([part(0..at)]).collect();
    let is_led = text.is_led;
    Some([
        Segment {
            is_led,
            ..Segment::of(label)?
        },
        Segment::of(vec![part(at..words.len())])?,
    ])
}

/// The narrowest space between two columns, in font sizes.
pub(super) const GUTTER: f64 = 0.15;

/// The spaces, `least` wide or wider, that no more than `most` texts go over.
pub(super) fn spaces_between<'a>(
    texts: impl Iterator<Item = &'a Segment>,
    least: f64,
    most: f64,
) -> Vec<(f64, f64)> {
    let mut marks: Vec<(f64, i32)> = texts
        .flat_map(|text| [(text.left, 1), (text.right, -1)])
        .collect();
    marks.sort_by(|a, b| by(a.0, b.0).then(b.1.cmp(&a.1)));
    let mut free = Vec::new();
    let (mut depth, mut start) = (0, None);
    for (at, step) in marks {
        let before = f64::from(depth);
        depth += step;
        let after = f64::from(depth);
        if before > most && after <= most {
            start = Some(at);
        } else if before <= most
            && after > most
            && let Some(start) = start.take()
            && at - start >= least
        {
            free.push((start, at));
        }
    }
    free
}

/// The places that no more than `most` of the rows have ink in, with ink of
/// enough rows on both sides: the spaces between columns.
pub(super) fn gutters_of(
    rows: &[&[Segment]],
    size: f64,
    most: f64,
    looks: &Looks,
) -> Vec<(f64, f64)> {
    let texts = || rows.iter().flat_map(|row| row.iter());
    let free = spaces_between(texts(), GUTTER * size, most * rows.len() as f64);
    let count = texts().count();
    let mut out = Vec::new();
    for (k, &(end, begin)) in free.iter().enumerate().filter(|_| looks.take(count)) {
        // A column has texts in enough of the rows that reach it.
        let next = free.get(k + 1).map_or(f64::MAX, |gap| gap.0 + 0.5);
        let is_right = |s: &Segment| s.left >= begin - 0.5 && s.right <= next;
        let right: Vec<_> = rows.iter().filter(|row| row.iter().any(is_right)).collect();
        let both = right
            .iter()
            .filter(|row| row.iter().any(|s| s.right <= end + 0.5))
            .count();
        let is_common = both as f64 >= (0.25 * rows.len() as f64).max(2.0);
        let is_whole = both >= 2 && 5 * both >= 4 * right.len() && rows.len() <= 40 * both;
        if is_common || is_whole {
            out.push((end, begin));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::made::{At::*, SIZE, bold, rows, run, segment_rows, shared, texts};
    use super::*;

    fn of(runs: Vec<Run>) -> Vec<Segment> {
        segments(&shared(runs), SIZE)
    }

    #[test]
    fn words_stand_together_and_numbers_apart() {
        // Three points are a space between two words, not one beside a number.
        let words = of(vec![run(72.0, 700.0, "Net"), run(90.0, 700.0, "sales")]);
        assert_eq!(texts(&words), ["Net sales"]);
        assert_eq!((words[0].left, words[0].right), (72.0, 115.0));
        assert_eq!(
            texts(&of(vec![
                run(72.0, 700.0, "Net"),
                run(91.5, 700.0, "sales")
            ])),
            ["Net", "sales"]
        );
        let numbers = of(vec![
            run(72.0, 700.0, "12"),
            run(85.0, 700.0, "14"),
            run(98.0, 700.0, "sales"),
        ]);
        assert_eq!(texts(&numbers), ["12", "14", "sales"]);
        assert_eq!(
            numbers
                .iter()
                .map(|text| text.is_number)
                .collect::<Vec<_>>(),
            [true, true, false]
        );
        // One behind a comma goes on with a sentence.
        let date = of(vec![run(72.0, 700.0, "May 1,"), run(105.0, 700.0, "2024")]);
        assert_eq!(texts(&date), ["May 1, 2024"]);
    }

    #[test]
    fn a_text_of_two_lines_is_read_as_a_whole() {
        let one = |x: f64, y: f64, text: &str| of(vec![run(x, y, text)]).remove(0);
        let both = one(72.0, 700.0, "Sales of").with(&one(60.0, 688.0, "2022"));
        assert_eq!(
            (both.text.as_str(), both.left, both.right),
            ("Sales of 2022", 60.0, 112.0)
        );
        assert!(
            !one(60.0, 688.0, "12")
                .with(&one(60.0, 676.0, "to come"))
                .is_number
        );
    }

    #[test]
    fn what_a_leader_leads_to_stands_apart() {
        let row = of(vec![
            run(72.0, 700.0, "Scope"),
            run(97.0, 700.0, "....."),
            run(122.0, 700.0, "4"),
        ]);
        assert_eq!(texts(&row), ["Scope", "4"]);
        assert_eq!(
            row.iter().map(|text| text.is_led).collect::<Vec<_>>(),
            [false, true]
        );
        let first = of(vec![run(72.0, 700.0, "....."), run(97.0, 700.0, "4")]);
        assert!(!first[0].is_led, "nothing is before the leader");
        assert_eq!(texts(&of(vec![run(72.0, 700.0, "Scope . . .")])), ["Scope"]);
    }

    #[test]
    fn a_text_is_of_the_letters_that_most_of_it_is_set_in() {
        let both = |first: Run, last: Run| Segment::of(shared(vec![first, last])).unwrap();
        let mostly = both(bold(run(72.0, 700.0, "Total")), run(100.0, 700.0, "of"));
        let hardly = both(run(72.0, 700.0, "Total"), bold(run(100.0, 700.0, "of")));
        assert!(mostly.has_style_of(&both(
            bold(run(72.0, 700.0, "A")),
            bold(run(80.0, 700.0, "B"))
        )));
        assert!(!mostly.has_style_of(&hardly));
        assert!(Segment::of(Vec::new()).is_none());
    }

    #[test]
    fn names_that_reach_over_the_numbers_of_other_rows_are_cut_where_most_end() {
        let list = |names: &[(&str, f64)]| {
            let mut runs = Vec::new();
            for (k, (name, number)) in names.iter().enumerate() {
                let y = 700.0 - 12.0 * k as f64;
                let end = 72.0 + 5.0 * name.len() as f64;
                runs.extend([
                    run(72.0, y, name),
                    run(end, y, "...."),
                    run(*number, y, "4"),
                ]);
            }
            segment_rows(runs)
        };
        // The last name ends behind the place where two numbers begin.
        let mut rows = list(&[
            ("One", 150.0),
            ("Two and three", 160.0),
            ("A name that is long", 190.0),
        ]);
        part_at_leaders(&mut rows, SIZE, &Looks::default());
        let ends: Vec<f64> = rows.iter().map(|row| row[0].right).collect();
        let starts: Vec<f64> = rows.iter().map(|row| row[1].left).collect();
        let last_end = ends.iter().copied().fold(f64::MIN, f64::max);
        let first_start = starts.iter().copied().fold(f64::MAX, f64::min);
        assert!(last_end < first_start, "{ends:?} {starts:?}");
        // Where nothing reaches over anything all stays as it is.
        let mut rows = list(&[("One", 200.0), ("Two and three", 200.0), ("Four", 200.0)]);
        part_at_leaders(&mut rows, SIZE, &Looks::default());
        assert_eq!(
            rows.iter().map(|row| row[0].right).collect::<Vec<_>>(),
            [87.0, 137.0, 92.0]
        );
    }

    #[test]
    fn a_number_written_in_one_go_with_its_label_is_parted_from_it() {
        let table = |label: &str| {
            let mut runs = rows(
                700.0,
                12.0,
                &[From(72.0), To(200.0), To(300.0)],
                &["Net sales|1,200|8", "Costs|900|7", "Taxes|300|6", "||5"],
            );
            runs.push(super::super::made::run_to(200.0, 664.0, label));
            let mut rows = segment_rows(runs);
            part_numbers(&mut rows, &Looks::default());
            rows
        };
        let parted = table("Income of the year 400");
        assert_eq!(texts(&parted[3]), ["Income of the year", "400", "5"]);
        assert_eq!(
            texts(&parted[0]),
            ["Net sales", "1,200", "8"],
            "others stay"
        );
        // A year is a part of its name.
        assert_eq!(
            texts(&table("Income of the year 2024")[3]),
            ["Income of the year 2024", "5"]
        );
        // And a number that ends where no other one does is as well.
        let mut runs = rows(
            700.0,
            12.0,
            &[From(72.0), To(300.0)],
            &["Net|1", "Costs|9", "Taxes|3"],
        );
        runs.extend([
            run(72.0, 664.0, "Rule 400"),
            super::super::made::run_to(300.0, 664.0, "5"),
        ]);
        let mut rows = segment_rows(runs);
        part_numbers(&mut rows, &Looks::default());
        assert_eq!(texts(&rows[3]), ["Rule 400", "5"]);
    }

    #[test]
    fn spaces_are_where_no_more_than_so_many_texts_are() {
        let rows = segment_rows(rows(
            700.0,
            12.0,
            &[From(100.0), From(200.0)],
            &[
                "aaaa|bbbb",
                "aaaaaa|bbbb",
                "a line that goes over the space|",
            ],
        ));
        let all = || rows.iter().flatten();
        assert_eq!(spaces_between(all(), 1.0, 1.0), [(130.0, 200.0)]);
        assert_eq!(spaces_between(all(), 71.0, 1.0), []);
        assert_eq!(spaces_between(all(), 1.0, 0.0), []);
    }

    #[test]
    fn a_gutter_has_columns_on_both_sides() {
        let gutters = |texts: &[&str]| {
            let rows = segment_rows(rows(
                700.0,
                12.0,
                &[From(100.0), From(200.0), From(300.0)],
                texts,
            ));
            let rows: Vec<&[Segment]> = rows.iter().map(Vec::as_slice).collect();
            gutters_of(&rows, SIZE, 0.2, &Looks::default())
        };
        assert_eq!(
            gutters(&["aa|bb|cc", "aa|bb|cc", "aa|bb|cc"]),
            [(110.0, 200.0), (210.0, 300.0)]
        );
        // One text on the right of a space makes no column.
        assert_eq!(gutters(&["aa|bb|", "aa|bb|", "aa|bb|cc"]), [(110.0, 200.0)]);
    }
}
