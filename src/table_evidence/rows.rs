// SPDX-License-Identifier: Apache-2.0

//! A page's text as rows, each split into the runs a reader sees apart.

use pdf_inspector::TextItem;

use super::budget::{Budget, TooCrowded};
use super::rules::{Rule, crosses};
use super::{Bounds, count, median};

/// The space between two runs, in font sizes, that splits a row.
pub(super) const GAP: f32 = 1.0;

/// How many spaces in a row inside one run split it.
const SPLITTING_SPACES: usize = 3;

/// How many leader marks in a row (`....`) split a run.
const SPLITTING_LEADERS: usize = 4;

/// A stretch of text with no split in it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) x0: f32,
    pub(super) x1: f32,
    pub(super) chars: usize,
    pub(super) digits: usize,
    pub(super) letters: usize,
    /// Characters a list marker is punctuated with.
    pub(super) marks: usize,
    /// A dot leader runs up to it.
    pub(super) after_leader: bool,
    /// A printed vertical rule parts it from the run before it.
    pub(super) after_rule: bool,
    /// How far right the row has come with it. Not always its own right edge:
    /// what a leader leads to can stand on top of the run before.
    reach: f32,
}

impl Run {
    /// Mostly digits: a number, a percentage, a date.
    pub(super) const fn is_number(&self) -> bool {
        self.digits > 0 && self.digits * 2 >= self.letters
    }

    /// Written like the marker of a list item or the number of a clause or
    /// an equation: `•`, `a)`, `iii.`, `7.9.2.`, `(12)`. A bare `21` is not,
    /// because that is how a table of options or codes starts its rows.
    pub(super) const fn is_marker(&self) -> bool {
        let named = self.digits + self.letters;
        if named == 0 {
            return self.chars <= 2;
        }
        self.marks > 0
            && self.chars <= 10
            && self.letters <= 4
            && (self.letters == 0 || self.digits == 0)
            && named + self.marks == self.chars
    }

    pub(super) fn is_prose(&self, page_width: f32) -> bool {
        self.x1 - self.x0 > 0.24 * page_width && self.chars >= 18
    }

    pub(super) fn centre(&self) -> f32 {
        f32::midpoint(self.x0, self.x1)
    }
}

/// The runs on one baseline, in order of their left edges.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub(super) y: f32,
    pub(super) size: f32,
    pub(super) runs: Vec<Run>,
}

impl Row {
    /// The largest type size a row is taken to be set in, however large its
    /// text says it is.
    pub(super) const LARGEST: f32 = 40.0;

    /// A row of `runs`, which stand in order of their left edges.
    fn of(y: f32, size: f32, mut runs: Vec<Run>) -> Option<Self> {
        let mut reach = f32::MIN;
        for run in &mut runs {
            reach = reach.max(run.x1);
            run.reach = reach;
        }
        (!runs.is_empty()).then_some(Self { y, size, runs })
    }

    /// Whether any of its runs is between `left` and `right`.
    pub(super) fn covers(&self, left: f32, right: f32) -> bool {
        let before = self.runs.partition_point(|run| run.x0 < right);
        self.runs[..before]
            .last()
            .is_some_and(|run| run.reach > left)
    }
}

const fn is_leader(c: char) -> bool {
    matches!(
        c,
        '.' | '\u{2026}' | '_' | '\u{b7}' | '-' | '\u{2024}' | '\u{2025}'
    )
}

const fn is_mark(c: char) -> bool {
    matches!(c, '.' | ')' | '(' | ':' | '[' | ']')
}

/// Cut a run of text where it holds a wide space or a dot leader, and
/// collect the pieces.
fn pieces(item: &TextItem, out: &mut Vec<Run>) {
    let chars: Vec<char> = item.text.chars().collect();
    let step = item.width.max(0.1) / count(chars.len().max(1));
    let mut start = 0;
    let mut at = 0;
    let mut after_leader = false;
    let push = |from: usize, to: usize, after_leader: bool, out: &mut Vec<Run>| {
        let text = &chars[from..to];
        let Some(first) = text.iter().position(|c| !c.is_whitespace()) else {
            return;
        };
        let last = text
            .iter()
            .rposition(|c| !c.is_whitespace())
            .unwrap_or(first);
        let text = &text[first..=last];
        let tally = |wanted: fn(&char) -> bool| text.iter().filter(|c| wanted(c)).count();
        out.push(Run {
            x0: item.x + step * count(from + first),
            x1: item.x + step * count(from + last + 1),
            chars: tally(|c| !c.is_whitespace()),
            digits: tally(|c| c.is_numeric()),
            letters: tally(|c| c.is_alphabetic()),
            marks: tally(|c| is_mark(*c)),
            after_leader,
            after_rule: false,
            reach: 0.0,
        });
    };
    while at < chars.len() {
        let from = at;
        if chars[at].is_whitespace() {
            while at < chars.len() && chars[at].is_whitespace() {
                at += 1;
            }
            if at - from >= SPLITTING_SPACES {
                push(start, from, after_leader, out);
                after_leader = false;
                start = at;
            }
        } else if is_leader(chars[at]) {
            let mut marks = 0;
            while at < chars.len() && (is_leader(chars[at]) || chars[at].is_whitespace()) {
                marks += usize::from(is_leader(chars[at]));
                at += 1;
            }
            if marks >= SPLITTING_LEADERS {
                push(start, from, after_leader, out);
                after_leader = true;
                start = at;
            }
        } else {
            at += 1;
        }
    }
    push(start, chars.len(), after_leader, out);
    if after_leader && start >= chars.len() {
        // The leader ends its run, and what it leads to is the next one.
        let end = item.x + item.width;
        out.push(Run {
            x0: end,
            x1: end,
            chars: 0,
            digits: 0,
            letters: 0,
            marks: 0,
            after_leader: true,
            after_rule: false,
            reach: 0.0,
        });
    }
}

/// The page's rows from the top down, each split into runs.
pub(super) fn rows_of(
    texts: &[&TextItem],
    upright: &[Rule],
    budget: &mut Budget,
) -> Result<Vec<Row>, TooCrowded> {
    let mut texts = texts.to_vec();
    texts.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    let mut rows = Vec::new();
    let mut start = 0;
    for at in 1..=texts.len() {
        let same_line = texts.get(at).is_some_and(|item| {
            let first = texts[start];
            let size = first.font_size.max(item.font_size).max(4.0);
            (first.y - item.y).abs() <= 0.35 * size
        });
        if !same_line {
            rows.extend(row_of(&texts[start..at], upright, budget)?);
            start = at;
        }
    }
    Ok(rows)
}

/// One row out of the runs on its baseline.
fn row_of(
    items: &[&TextItem],
    upright: &[Rule],
    budget: &mut Budget,
) -> Result<Option<Row>, TooCrowded> {
    let Some(y) = items.first().map(|item| item.y) else {
        return Ok(None);
    };
    let size = median(
        items
            .iter()
            .map(|item| {
                if item.font_size > 0.5 {
                    item.font_size
                } else {
                    item.height
                }
            })
            .collect(),
        10.0,
    )
    .clamp(3.0, Row::LARGEST);
    let mut parts = Vec::new();
    for item in items {
        pieces(item, &mut parts);
    }
    parts.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let mut runs: Vec<Run> = Vec::with_capacity(parts.len());
    for mut part in parts {
        if let Some(last) = runs.last_mut() {
            part.after_rule = part.x0 > last.x1 - 1.0
                && crosses(
                    upright,
                    (last.x1 - 1.5, part.x0 + 1.5),
                    (y + 0.1 * size, y + 0.3 * size),
                    budget,
                )?;
            if !part.after_rule && !part.after_leader && part.x0 - last.x1 < GAP * size {
                if last.chars == 0 {
                    // The end of a leader, waiting for what it leads to.
                    last.x0 = part.x0;
                    last.x1 = part.x1;
                }
                last.x1 = last.x1.max(part.x1);
                last.chars += part.chars;
                last.digits += part.digits;
                last.letters += part.letters;
                last.marks += part.marks;
                continue;
            }
        }
        runs.push(part);
    }
    runs.retain(|run| run.chars > 0);
    Ok(Row::of(y, size, runs))
}

/// The rows' runs that lie inside a box. Every row is a look, and so is
/// every run on one that is as high as the box.
pub(super) fn rows_inside(
    rows: &[Row],
    bounds: &Bounds,
    budget: &mut Budget,
) -> Result<Vec<Row>, TooCrowded> {
    budget.spend(rows.len())?;
    let mut out = Vec::new();
    for row in rows {
        if row.y <= bounds.bottom - 1.0 || row.y >= bounds.top {
            continue;
        }
        budget.spend(row.runs.len())?;
        let inside = row.runs.iter().copied().filter(|run| {
            let centre = run.centre();
            centre > bounds.left - 2.0 && centre < bounds.right + 2.0
        });
        out.extend(Row::of(row.y, row.size, inside.collect()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::budget::counted;
    use super::super::tests::item;
    use super::*;

    fn rows(items: &[TextItem], upright: &[Rule]) -> (Vec<Row>, usize) {
        let texts: Vec<&TextItem> = items.iter().collect();
        counted(|budget| rows_of(&texts, upright, budget))
    }

    fn runs(items: &[TextItem], upright: &[Rule]) -> Vec<usize> {
        let (rows, _) = rows(items, upright);
        rows.iter().map(|row| row.runs.len()).collect()
    }

    #[test]
    fn wide_spaces_and_leaders_part_a_row() {
        assert_eq!(runs(&[item("one run of words", 72.0, 700.0)], &[]), [1]);
        assert_eq!(runs(&[item("Total     12", 72.0, 700.0)], &[]), [2]);
        assert_eq!(runs(&[item("Total ........ 12", 72.0, 700.0)], &[]), [2]);
        let apart = [item("Total", 72.0, 700.0), item("12", 200.0, 700.0)];
        assert_eq!(runs(&apart, &[]), [2]);
        let touching = [item("Total", 72.0, 700.0), item("s", 98.0, 700.0)];
        assert_eq!(runs(&touching, &[]), [1]);
    }

    #[test]
    fn a_leader_marks_the_run_it_leads_to() {
        let leading = item("Terraces ........", 72.0, 700.0);
        let led_to = item("12", 160.0, 700.0);
        let (rows, _) = rows(&[leading, led_to], &[]);
        let led: Vec<bool> = rows[0].runs.iter().map(|run| run.after_leader).collect();
        assert_eq!(led, [false, true]);
        assert_eq!(rows[0].runs[1].digits, 2, "the leader's end holds nothing");
    }

    #[test]
    fn a_printed_rule_parts_words_that_nearly_touch() {
        let words = [item("left", 72.0, 700.0), item("right", 95.0, 700.0)];
        let rule = Rule {
            at: 93.5,
            from: 690.0,
            to: 720.0,
        };
        assert_eq!(runs(&words, &[]), [1]);
        assert_eq!(runs(&words, &[rule]), [2]);
        let elsewhere = Rule { at: 200.0, ..rule };
        assert_eq!(runs(&words, &[elsewhere]), [1]);
        // The rules between two words are tried until one parts them,
        // sixteen in one look.
        let looks = |short: usize, whole: usize| {
            let short = [Rule { to: 695.0, ..rule }].repeat(short);
            rows(&words, &[short, [rule].repeat(whole)].concat()).1
        };
        assert_eq!([looks(0, 0), looks(16, 0), looks(17, 0)], [0, 1, 2]);
        assert_eq!([looks(0, 40), looks(16, 40)], [1, 2]);
    }

    #[test]
    fn a_box_takes_the_runs_whose_middle_is_in_it() {
        let mut items = Vec::new();
        for row in 0_u8..5 {
            let y = 700.0 - 12.0 * f32::from(row);
            items.extend([72.0, 200.0, 300.0].map(|x| item("ab", x, y)));
        }
        let (rows, _) = rows(&items, &[]);
        let bounds = Bounds {
            left: 190.0,
            bottom: 670.0,
            right: 400.0,
            top: 695.0,
        };
        let (inside, looks) = counted(|budget| rows_inside(&rows, &bounds, budget));
        let taken: Vec<(f32, usize)> = inside.iter().map(|row| (row.y, row.runs.len())).collect();
        assert_eq!(taken, [(688.0, 2), (676.0, 2)]);
        // Five rows, and the three runs on each of the two that are in it.
        assert_eq!(looks, 5 + 6);
    }

    #[test]
    fn a_row_covers_what_any_of_its_runs_does() {
        // In order of their left edges, and some of them under others.
        let spans = [
            (0.0, 30.0),
            (5.0, 10.0),
            (12.0, 14.0),
            (40.0, 90.0),
            (45.0, 50.0),
            (60.0, 61.0),
            (120.0, 121.0),
        ];
        let mut found = Vec::new();
        pieces(&item("ab", 0.0, 0.0), &mut found);
        let runs = spans.map(|(x0, x1)| Run { x0, x1, ..found[0] });
        let row = Row::of(700.0, 10.0, runs.to_vec()).expect("a row of runs");
        for left in 0_u8..130 {
            for right in left..130 {
                let (left, right) = (f32::from(left), f32::from(right));
                let expected = spans.iter().any(|(x0, x1)| *x0 < right && *x1 > left);
                assert_eq!(row.covers(left, right), expected, "{left} to {right}");
            }
        }
    }

    #[test]
    fn list_markers_are_told_from_the_codes_a_table_starts_its_rows_with() {
        let is_marker = |text: &str| {
            let mut found = Vec::new();
            pieces(&item(text, 0.0, 0.0), &mut found);
            found[0].is_marker()
        };
        for marker in ["\u{2022}", "a)", "iii.", "7.9.2.", "(12)", "3."] {
            assert!(is_marker(marker), "{marker}");
        }
        for code in ["21", "Total:", "a1)", "X", "0x1f"] {
            assert!(!is_marker(code), "{code}");
        }
    }
}
