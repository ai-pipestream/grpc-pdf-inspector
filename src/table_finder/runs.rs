// SPDX-License-Identifier: Apache-2.0

//! The texts of a page where they stand, and the lines and words they make.

use std::cmp::Ordering;
use std::ops::Range;
use std::rc::Rc;

use super::are_places;
use super::looks::Looks;
use super::turned::{Turned, made_upright};
use super::values::{is_dot, is_value, leader_within, leaders_within};

/// A text the page shows in one go: a word, a cell, or a whole line.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Its left end.
    pub x: f64,
    /// Its baseline.
    pub y: f64,
    /// How wide it is.
    pub width: f64,
    /// Its font size.
    pub size: f64,
    /// What it says.
    pub text: String,
    /// Whether it is set in bold letters.
    pub bold: bool,
    /// Whether it is set in italic letters.
    pub italic: bool,
    /// Where each of its words ([`words_of`]) begins and ends, when the page
    /// says so. Any other number of places than of words says nothing.
    pub places: Vec<[f64; 2]>,
    /// Which way it goes when it is written up or down the page. Then its
    /// place and its width say nothing.
    pub turned: Option<Turned>,
    /// Which words of which texts of the page it is made of. The page fills
    /// this in for the runs it is given.
    pub parts: Vec<Part>,
}

/// Some words ([`words_of`]) of one of the texts that a page is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Which one of the texts.
    pub text: usize,
    /// The first of the words, counted within that text.
    pub first: usize,
    /// How many words it is.
    pub count: usize,
    /// The first of the words, counted within the run that has them. A sign
    /// and the number it was joined to share one.
    at: usize,
}

impl Part {
    /// What of it is among some of the run's words.
    fn within(&self, words: &Range<usize>) -> Option<Self> {
        let start = self.at.max(words.start);
        let end = (self.at + self.count).min(words.end);
        (start < end).then(|| Self {
            first: self.first + start - self.at,
            count: end - start,
            at: start - words.start,
            ..*self
        })
    }
}

impl Run {
    /// Which words of which texts it is made of, one by one.
    pub(super) fn words(&self) -> impl Iterator<Item = (usize, usize)> {
        self.parts
            .iter()
            .flat_map(|part| (part.first..part.first + part.count).map(|word| (part.text, word)))
    }

    pub(super) fn right(&self) -> f64 {
        self.x + self.width
    }

    pub(super) fn middle(&self) -> f64 {
        self.x + self.width / 2.0
    }

    /// The height the middle of its small letters is at.
    pub(super) fn level(&self) -> f64 {
        self.y + 0.35 * self.size
    }

    pub(super) fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// The order of two numbers of a page. One without a value is at an end.
pub(super) fn by(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.total_cmp(&b))
}

/// The value in the middle of some, the higher one of two.
pub(super) fn median(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<f64> = values.into_iter().collect();
    values.sort_by(|a, b| by(*a, *b));
    values.get(values.len() / 2).copied()
}

/// The words of a text: what stands between white space, and a leader that
/// begins or ends within such a word is a word of its own.
pub fn words_of(text: &str) -> Vec<&str> {
    words(text).collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut between_spaces = text.split_whitespace();
    let mut rest = "";
    std::iter::from_fn(move || {
        if rest.is_empty() {
            rest = between_spaces.next()?;
        }
        let end = match leader_within(rest) {
            Some((0, end)) => end,
            Some((start, _)) => start,
            None => rest.len(),
        };
        let (word, behind) = rest.split_at(end);
        rest = behind;
        Some(word)
    })
}

/// How wide a letter is, a digit being one wide.
fn breadth(c: char) -> f64 {
    if ".,;:'|!ijltf()[]/\\-·".contains(c) {
        0.5
    } else if "MWmw%@".contains(c) {
        1.45
    } else if c.is_uppercase() {
        1.2
    } else {
        1.0
    }
}

/// Where the words of a run begin and end, guessed from their letters where
/// the page does not say it: digits are half of the font's size wide or a
/// bit more, and what is left of the run's width are the spaces.
fn guessed_places(run: &Run, words: &[&str]) -> Vec<[f64; 2]> {
    let start = |word: &str| word.as_ptr() as usize - run.text.as_ptr() as usize;
    let ink: Vec<f64> = words
        .iter()
        .map(|word| word.chars().map(breadth).sum())
        .collect();
    let mut spaces: Vec<f64> = words
        .windows(2)
        .map(|pair| {
            run.text[start(pair[0]) + pair[0].len()..start(pair[1])]
                .chars()
                .count() as f64
        })
        .collect();
    spaces.push(0.0);
    let (all_ink, all_spaces): (f64, f64) = (ink.iter().sum(), spaces.iter().sum());
    let unit = (0.55 * run.size).min(run.width / (all_ink + 0.5 * all_spaces));
    let space = if all_spaces > 0.0 {
        (run.width - unit * all_ink).max(0.0) / all_spaces
    } else {
        0.0
    };
    let mut x = run.x;
    let mut places = Vec::with_capacity(words.len());
    for (ink, spaces) in ink.iter().zip(&spaces) {
        places.push([x, x + ink * unit]);
        x += ink * unit + spaces * space;
    }
    places
}

/// The words of a run and where each of them begins and ends.
pub(super) fn placed_words(run: &Run) -> Vec<(&str, [f64; 2])> {
    let words = words_of(&run.text);
    let places = if words.len() == 1 {
        vec![[run.x, run.right()]]
    } else if words.len() == run.places.len() {
        run.places.clone()
    } else {
        guessed_places(run, &words)
    };
    words.into_iter().zip(places).collect()
}

/// The run made of some of a run's words.
pub(super) fn run_of(run: &Run, words: &[(&str, [f64; 2])], own: Range<usize>) -> Run {
    let parts = run
        .parts
        .iter()
        .filter_map(|part| part.within(&own))
        .collect();
    let words = &words[own];
    let x = words.first().map_or(run.x, |word| word.1[0]);
    let right = words.last().map_or(x, |word| word.1[1]);
    Run {
        x,
        width: right - x,
        text: words
            .iter()
            .map(|word| word.0)
            .collect::<Vec<_>>()
            .join(" "),
        places: words.iter().map(|word| word.1).collect(),
        parts,
        ..*run
    }
}

/// How wide a space between two numbers is that stand in two columns, and
/// one between two words, in font sizes.
const BETWEEN_NUMBERS: f64 = 0.45;
const BETWEEN_WORDS: f64 = 0.95;

/// The same between numbers that are written alike.
const BETWEEN_ALIKE: f64 = 0.15;

/// A run as the runs it is made of: files write a whole row in one go, with
/// wide spaces between its columns or a leader from a name to its number.
fn parted(run: Run) -> Vec<Run> {
    let has_leader = leaders_within(&run.text).next().is_some();
    let is_one_word = !has_leader && !run.text.trim().contains(' ');
    if is_one_word || run.width <= 0.0 || run.size <= 0.0 {
        return vec![run];
    }
    let words = placed_words(&run);
    // Which words are part of a leader: words of dots in a row, however few
    // each of them has.
    let mut in_leader = vec![false; words.len()];
    if has_leader {
        let mut from = 0;
        for dots in words.chunk_by(|a, b| is_leader(a.0) == is_leader(b.0)) {
            let many = dots
                .iter()
                .map(|word| word.0.chars().count())
                .sum::<usize>();
            if is_leader(dots[0].0) && many >= super::values::DOTS_WITHIN {
                in_leader[from..from + dots.len()].fill(true);
            }
            from += dots.len();
        }
    }
    let has_digit = |word: &str| word.contains(|c: char| c.is_ascii_digit());
    let is_figure = |word: &str| is_value(word) && has_digit(word);
    let between_numbers = if are_alike(&words) {
        BETWEEN_ALIKE
    } else {
        BETWEEN_NUMBERS
    };
    let mut out = Vec::new();
    let mut from = 0;
    for k in 1..words.len() {
        let ((before, [_, end]), (word, [start, _])) = (words[k - 1], words[k]);
        let most = if is_figure(before) && is_figure(word) {
            between_numbers
        } else {
            BETWEEN_WORDS
        };
        let is_apart = !in_leader[k - 1] && start - end > most * run.size;
        if in_leader[k - 1] != in_leader[k] || is_apart {
            out.push(run_of(&run, &words, from..k));
            from = k;
        }
    }
    if from == 0 {
        return vec![run];
    }
    out.push(run_of(&run, &words, from..words.len()));
    out
}

/// Whether words are three or more numbers with the same count of digits
/// before and behind their points: a row of values, and not one number with
/// spaces in it, or numbers in a sentence.
fn are_alike(words: &[(&str, [f64; 2])]) -> bool {
    let shape = |word: &str| -> String {
        word.chars()
            .map(|c| match c {
                '0'..='9' => '0',
                '↓' => '↑',
                _ => c,
            })
            .collect()
    };
    let first = shape(words[0].0);
    words.len() >= 3 && first.contains("0.0") && words.iter().all(|word| shape(word.0) == first)
}

/// Whether a word is a leader or a part of one: nothing but dots.
#[must_use]
pub fn is_leader(word: &str) -> bool {
    word.chars().all(is_dot)
}

/// Runs that share a baseline.
#[derive(Clone, Debug)]
pub(super) struct TextLine {
    /// The highest baseline of its runs.
    pub(super) base: f64,
    /// The level ([`Run::level`]) of the run on that baseline.
    pub(super) level: f64,
    /// Its runs from the left.
    pub(super) runs: Vec<Rc<Run>>,
}

/// Runs by baseline, from the top down.
pub(super) fn lines_of(runs: &[Rc<Run>]) -> Vec<TextLine> {
    let mut runs = runs.to_vec();
    runs.sort_by(|a, b| by(b.y, a.y).then_with(|| by(a.x, b.x)));
    let mut lines: Vec<TextLine> = Vec::new();
    // Small letters do not part a line that has a raised sign: what is on the
    // baseline of the run before is in its line.
    let is_level =
        |line: &TextLine, run: &Run| line.runs.last().is_some_and(|last| last.y - run.y < 0.1);
    for run in runs {
        match lines.last_mut() {
            Some(line)
                if line.base - run.y <= (0.4 * run.size).max(2.0) || is_level(line, &run) =>
            {
                line.runs.push(run);
            }
            _ => lines.push(TextLine {
                base: run.y,
                level: run.level(),
                runs: vec![run],
            }),
        }
    }
    for line in &mut lines {
        line.runs.sort_by(|a, b| by(a.x, b.x));
    }
    lines
}

/// What some runs say together, line by line.
pub(super) fn text_of(runs: &[Rc<Run>]) -> String {
    let mut out = String::new();
    for line in lines_of(runs) {
        push_line(&mut out, &line.runs);
    }
    out
}

/// Adds the words of the runs of one line, which are given from the left.
pub(super) fn push_line(out: &mut String, line: &[Rc<Run>]) {
    let mut end = None;
    // A word may go on in the next run.
    let mut is_apart = true;
    for run in line {
        is_apart |= end.is_some_and(|end| run.x - end > 0.15 * run.size.max(1.0));
        for piece in run.text.split_inclusive(char::is_whitespace) {
            let word = piece.trim_end();
            if !word.is_empty() {
                if is_apart && !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(word);
                is_apart = false;
            }
            is_apart |= word.len() < piece.len();
        }
        end = Some(run.right());
    }
}

/// The signs that belong to the number behind them.
pub(super) const SIGNS_BEFORE: [&str; 9] = ["$", "€", "£", "¥", "US$", "C$", "(", "$(", "($"];

/// The signs that belong to the number before them.
pub(super) const SIGNS_BEHIND: [&str; 5] = ["%", ")", ")%", "%)", ") %"];

/// The parts of two texts that are written behind each other. The last word
/// of the one and the first word of the other may be one.
fn parts_of(first: &Run, last: &Run, is_one_word: bool) -> Vec<Part> {
    let before = words_of(&first.text).len() - usize::from(is_one_word);
    let moved = last.parts.iter().map(|part| Part {
        at: part.at + before,
        ..*part
    });
    first.parts.iter().copied().chain(moved).collect()
}

/// Two pieces of one line as one run. Where they are is for the caller to
/// say.
pub(super) fn joined(first: &Run, last: &Run, has_space: bool) -> Run {
    let (before, behind) = (first.text.trim_end(), last.text.trim_start());
    let text = if has_space {
        format!("{before} {behind}")
    } else {
        format!("{before}{behind}")
    };
    let words = words_of(&text).len();
    let is_one_word = words < words_of(before).len() + words_of(behind).len();
    let parts = parts_of(first, last, is_one_word);
    Run {
        places: vec![[first.x, first.right()]; words],
        text,
        parts,
        ..first.clone()
    }
}

/// A number and the sign that belongs to it as one run, which is where the
/// number is when the sign is far from it.
fn with_sign(number: &Run, sign: &Run, is_before: bool) -> Option<Run> {
    let (first, last) = if is_before {
        (sign, number)
    } else {
        (number, sign)
    };
    let text = format!("{}{}", first.text.trim_end(), last.text.trim_start());
    // The last word of the one and the first word of the other are one.
    let before = words_of(&first.text).len();
    if words_of(&text).len() + 1 != before + words_of(&last.text).len() {
        return None;
    }
    let parts = parts_of(first, last, true);
    let mut both = Run {
        text,
        parts,
        ..number.clone()
    };
    if last.x - first.right() < 0.5 * sign.size {
        both.x = first.x;
        both.width = last.right() - first.x;
        if let [place, ..] = &mut both.places[..] {
            place[0] = first.x;
        }
        if let [.., place] = &mut both.places[..] {
            place[1] = last.right();
        }
    }
    Some(both)
}

/// How often each letter of a page is looked at while its texts are read.
const LOOKS_AT_LETTERS: usize = 50;

/// The runs of a page made ready for the finder: rows written in one go are
/// parted ([`parted`]), and a sign on its own is joined to the number it
/// belongs to. Runs without a text and those at no place are left out, and
/// cost no looks. There are none when the page has too many letters.
pub(super) fn prepared(runs: Vec<Run>, looks: &Looks) -> Vec<Rc<Run>> {
    let whole = |(text, mut run): (usize, Run)| {
        run.parts = vec![Part {
            text,
            first: 0,
            count: words(&run.text).count(),
            at: 0,
        }];
        if !run.places.iter().all(|&place| are_places(place)) {
            run.places.clear();
        }
        run
    };
    let is_seen = |run: &Run| {
        !run.is_blank()
            && are_places([run.x, run.y, run.width, run.size])
            && run.turned.is_none_or(|turned| turned.area.is_place())
    };
    let runs: Vec<(usize, Run)> = runs
        .into_iter()
        .enumerate()
        .filter(|(_, run)| is_seen(run))
        .collect();
    let letters: usize = runs.iter().map(|(_, run)| run.text.len()).sum();
    if !looks.take(LOOKS_AT_LETTERS * letters) {
        return Vec::new();
    }
    let runs = runs.into_iter().map(whole).collect();
    let runs: Vec<Rc<Run>> = made_upright(runs, looks)
        .into_iter()
        .flat_map(parted)
        .map(Rc::new)
        .collect();
    let mut out: Vec<Rc<Run>> = Vec::new();
    for line in lines_of(&runs) {
        let first = out.len();
        // A sign that waits for the number behind it.
        let mut sign: Option<Rc<Run>> = None;
        let mut line = line.runs.into_iter().peekable();
        while let Some(mut run) = line.next() {
            if let Some(sign) = sign.take() {
                match with_sign(&run, &sign, true) {
                    Some(both) => run = Rc::new(both),
                    None => out.push(sign),
                }
            }
            let text = run.text.trim();
            let begins_a_number = |next: &Rc<Run>| {
                next.text
                    .trim()
                    .starts_with(|c: char| c.is_ascii_digit() || "(—–-.".contains(c))
            };
            if SIGNS_BEFORE.contains(&text) && line.peek().is_some_and(begins_a_number) {
                sign = Some(run);
                continue;
            }
            if SIGNS_BEHIND.contains(&text)
                && let [.., before] = &mut out[first..]
                && before
                    .text
                    .trim()
                    .ends_with(|c: char| c.is_ascii_digit() || "—–-)".contains(c))
                && looks.take(before.text.len())
                && let Some(both) = with_sign(before, &run, false)
            {
                *before = Rc::new(both);
                continue;
            }
            out.push(run);
        }
    }
    out
}

#[cfg(test)]
mod tests;
