// SPDX-License-Identifier: Apache-2.0

//! Texts that are written up or down the page, as if they were upright: a
//! label of a group of rows, or the names of narrow columns.

use super::Area;
use super::looks::Looks;
use super::runs::{Run, by, joined};

/// Which way a text goes that is written up or down the page, and its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turned {
    /// Whether it goes up. If not it goes down.
    pub is_up: bool,
    /// The box around it.
    pub area: Area,
}

impl Turned {
    /// How far down its line a place is, for a text that goes down, and how
    /// far up for one that goes up.
    fn along(&self, y: f64) -> f64 {
        if self.is_up { y } else { -y }
    }

    /// Where it begins along its line.
    fn begin(&self) -> f64 {
        self.along(if self.is_up {
            self.area.bottom
        } else {
            self.area.top
        })
    }

    /// Where it ends along its line.
    fn end(&self) -> f64 {
        self.along(if self.is_up {
            self.area.top
        } else {
            self.area.bottom
        })
    }

    /// The side of its box that its letters stand on.
    fn base(&self) -> f64 {
        if self.is_up {
            self.area.right
        } else {
            self.area.left
        }
    }
}

/// How far apart the baselines of two pieces of one line may be, how far
/// apart the pieces, and from where on a space is between them, in font sizes.
const SAME_LINE: f64 = 0.3;
const WITHIN_LINE: f64 = 0.5;
const SPACE: f64 = 0.15;

/// How far apart two names of columns are at least, in font sizes: the lines
/// of one label are closer.
const BETWEEN_NAMES: f64 = 1.5;

/// The runs of a page with those that are written up or down it line by line
/// as upright ones, each as wide as its line is high. The file may have them
/// in pieces.
pub(super) fn made_upright(runs: Vec<Run>, looks: &Looks) -> Vec<Run> {
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    for run in runs {
        match run.turned {
            Some(turned) => lines.push((turned, run)),
            None => out.push(run),
        }
    }
    let lines = whole_lines(lines, looks);
    let all: Vec<Turned> = lines.iter().map(|line| line.0).collect();
    let mut labels: Vec<(Turned, Run)> = Vec::new();
    for (turned, run) in lines {
        // Each is looked for among all lines, and among the labels so far.
        if !looks.take(all.len() + labels.len()) {
            break;
        }
        // The names of a row of columns stand on one line, however long each
        // of them is.
        if let Some(y) = common_line(&turned, &all, run.size) {
            out.push(upright(run, &turned.area, y));
            continue;
        }
        match labels
            .iter_mut()
            .find(|(before, _)| goes_on(before, &turned, run.size))
        {
            Some((before, text)) => {
                looks.take(text.text.len());
                *text = joined(text, &run, true);
                before.area = before.area.with(&turned.area);
            }
            None => labels.push((turned, run)),
        }
    }
    // A label stands beside the middle of its group.
    out.extend(labels.into_iter().map(|(Turned { area, .. }, run)| {
        let y = (area.bottom + area.top) / 2.0 - 0.35 * run.size;
        upright(run, &area, y)
    }));
    out
}

/// A run at the place of its box.
fn upright(run: Run, area: &Area, y: f64) -> Run {
    let places = run.places.iter().map(|_| [area.left, area.right]).collect();
    Run {
        x: area.left,
        y,
        width: area.width(),
        places,
        turned: None,
        ..run
    }
}

/// Whether a line is the next one of the label that the line before it is of.
fn goes_on(before: &Turned, line: &Turned, size: f64) -> bool {
    let (a, b) = (&before.area, &line.area);
    let gap = if line.is_up {
        b.left - a.right
    } else {
        a.left - b.right
    };
    let shared = a.top.min(b.top) - a.bottom.max(b.bottom);
    before.is_up == line.is_up
        && (-0.5 * size..=0.6 * size).contains(&gap)
        && shared >= 0.5 * a.height().min(b.height())
}

/// The pieces of each line as one run.
fn whole_lines(mut pieces: Vec<(Turned, Run)>, looks: &Looks) -> Vec<(Turned, Run)> {
    // Lines that go up follow each other from the left, those that go down
    // from the right.
    let place = |turned: &Turned| {
        if turned.is_up {
            turned.base()
        } else {
            -turned.base()
        }
    };
    pieces.sort_by(|(a, _), (b, _)| {
        a.is_up
            .cmp(&b.is_up)
            .then(by(place(a), place(b)))
            .then(by(a.begin(), b.begin()))
    });
    let mut out: Vec<(Turned, Run)> = Vec::new();
    for (turned, run) in pieces {
        // The pieces of a line may be a little beside each other, and so
        // those of the lines beside it in between.
        let goes_on = |(before, text): &(Turned, Run)| {
            let size = text.size.max(run.size);
            let gap = turned.begin() - before.end();
            before.is_up == turned.is_up
                && (before.base() - turned.base()).abs() <= SAME_LINE * size
                && (-SAME_LINE * size..=WITHIN_LINE * size).contains(&gap)
        };
        match out.iter_mut().rev().take(8).find(|line| goes_on(line)) {
            Some((_, text)) if !looks.take(text.text.len()) => break,
            Some((before, text)) => {
                let has_space = turned.begin() - before.end() > SPACE * text.size.max(run.size);
                *text = joined(text, &run, has_space);
                before.area = before.area.with(&turned.area);
            }
            None => out.push((turned, run)),
        }
    }
    out
}

/// The baseline of a row of names: at least one more stands well beside this
/// one and begins or ends at the same height.
fn common_line(own: &Turned, all: &[Turned], size: f64) -> Option<f64> {
    let is_beside = |other: &&Turned| {
        let gap = (other.area.left - own.area.right).max(own.area.left - other.area.right);
        let (low, high) = (
            other.area.bottom - own.area.bottom,
            other.area.top - own.area.top,
        );
        other.is_up == own.is_up && gap >= BETWEEN_NAMES * size && low.abs().min(high.abs()) <= 1.5
    };
    let row: Vec<&Turned> = all.iter().filter(is_beside).collect();
    let lowest = row
        .iter()
        .map(|other| other.area.bottom)
        .fold(f64::MAX, f64::min);
    (!row.is_empty()).then(|| lowest.min(own.area.bottom))
}

#[cfg(test)]
mod tests {
    use super::super::made::run;
    use super::*;

    /// A piece of a text that goes up or down the page, on the side of its
    /// box that its letters stand on.
    fn piece(is_up: bool, base: f64, from: f64, to: f64, text: &str) -> Run {
        let (left, right) = if is_up {
            (base - 8.0, base)
        } else {
            (base, base + 8.0)
        };
        let area = Area {
            left,
            bottom: from.min(to),
            right,
            top: from.max(to),
        };
        Run {
            turned: Some(Turned { is_up, area }),
            ..run(0.0, 0.0, text)
        }
    }

    fn all(runs: Vec<Run>) -> Vec<(String, f64, f64, f64)> {
        let runs = made_upright(runs, &Looks::default());
        assert!(runs.iter().all(|run| run.turned.is_none()));
        runs.into_iter()
            .map(|run| (run.text, run.x, run.y, run.width))
            .collect()
    }

    fn label(text: &str, left: f64, middle: f64, width: f64) -> (String, f64, f64, f64) {
        (text.to_owned(), left, middle - 3.5, width)
    }

    #[test]
    fn the_pieces_of_a_line_are_one_text_beside_the_middle_of_its_group() {
        let up = vec![
            piece(true, 80.0, 130.0, 160.0, "sales"),
            piece(true, 80.0, 110.0, 127.0, "Net"),
        ];
        assert_eq!(all(up), [label("Net sales", 72.0, 135.0, 8.0)]);
        let down = vec![
            piece(false, 72.0, 140.0, 110.0, "ales"),
            piece(false, 72.5, 145.0, 140.0, "S"),
        ];
        assert_eq!(all(down), [label("Sales", 72.0, 127.5, 8.5)]);
    }

    #[test]
    fn the_lines_of_a_label_are_one_text() {
        let up = vec![
            piece(true, 90.0, 110.0, 150.0, "goods"),
            piece(true, 80.0, 100.0, 160.0, "Sales of"),
        ];
        assert_eq!(all(up), [label("Sales of goods", 72.0, 130.0, 18.0)]);
        let down = vec![
            piece(false, 72.0, 150.0, 110.0, "goods"),
            piece(false, 82.0, 160.0, 100.0, "Sales of"),
        ];
        assert_eq!(all(down), [label("Sales of goods", 72.0, 130.0, 18.0)]);
    }

    #[test]
    fn labels_of_two_groups_stay_two() {
        // Six points, less than a letter is high, are between them.
        let groups = vec![
            piece(true, 80.0, 100.0, 140.0, "First"),
            piece(true, 80.0, 146.0, 200.0, "Second"),
        ];
        assert_eq!(
            all(groups),
            [
                label("First", 72.0, 120.0, 8.0),
                label("Second", 72.0, 173.0, 8.0)
            ]
        );
        // One that goes up and one that goes down have nothing in common.
        let ways = vec![
            piece(true, 80.0, 100.0, 140.0, "Up"),
            piece(false, 80.0, 180.0, 140.0, "Down"),
        ];
        assert_eq!(all(ways).len(), 2);
    }

    #[test]
    fn names_of_columns_stand_on_one_line() {
        let names = vec![
            piece(true, 110.0, 600.0, 640.0, "Weight"),
            piece(true, 140.0, 600.0, 625.0, "Size"),
            piece(true, 170.0, 599.0, 650.0, "Colour"),
            run(72.0, 600.0, "Name"),
        ];
        let read = all(names);
        assert_eq!(read[0], ("Name".to_owned(), 72.0, 600.0, 20.0));
        let of_names: Vec<(&str, f64, f64)> = read[1..]
            .iter()
            .map(|(text, x, y, _)| (text.as_str(), *x, *y))
            .collect();
        assert_eq!(
            of_names,
            [
                ("Weight", 102.0, 599.0),
                ("Size", 132.0, 599.0),
                ("Colour", 162.0, 599.0)
            ]
        );
    }

    #[test]
    fn a_page_without_looks_left_goes_without_these_texts() {
        let looks = Looks::default();
        assert!(!looks.take(usize::MAX));
        let runs = vec![
            run(72.0, 600.0, "Name"),
            piece(true, 80.0, 100.0, 140.0, "First"),
        ];
        assert_eq!(made_upright(runs, &looks).len(), 1);
    }
}
