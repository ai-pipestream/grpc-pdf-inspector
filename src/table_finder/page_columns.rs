// SPDX-License-Identifier: Apache-2.0

//! The columns of text a page is set in. What stands in one of them is a
//! page of its own for the tables, so that no table takes the lines of the
//! next column for more of its own.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::drawn::level_lines;
use super::looks::Looks;
use super::runs::{Run, by, lines_of, median};
use super::values::{is_entry, is_number, is_year, without_leader};
use super::{Area, Page, Rule};

/// The least lines of prose that fill a column.
const LINES_OF_PROSE: usize = 6;

/// Texts of one line with no more than the space of justified words between
/// them, and what they are together. Every space between two columns asks
/// for that, so it is found once.
struct Phrase {
    level: f64,
    size: f64,
    left: f64,
    right: f64,
    /// Whether it has a letter or a digit.
    says: bool,
    has_letters: bool,
    is_number: bool,
    is_year: bool,
    is_prose: bool,
}

impl Phrase {
    /// A text of a line, from one place to another on a page this wide.
    fn new(line: (f64, f64), (left, right): (f64, f64), text: &str, page_width: f64) -> Self {
        Self {
            level: line.0,
            size: line.1,
            left,
            right,
            says: text.contains(char::is_alphanumeric),
            has_letters: text.contains(char::is_alphabetic),
            is_number: is_number(text),
            is_year: is_year(text),
            is_prose: right - left >= 0.18 * page_width && is_prose(text),
        }
    }
}

/// Whether a text is a line of prose, or of a list of contents.
fn is_prose(text: &str) -> bool {
    if is_entry(text) {
        return true;
    }
    let (mut letters, mut all) = (0, 0);
    for c in text.chars() {
        letters += usize::from(c.is_alphabetic());
        all += usize::from(c != ' ');
    }
    10 * letters >= 6 * all && text.split_whitespace().nth(4).is_some()
}

/// The widest space within a phrase, and the widest beside a leader, in font
/// sizes.
const SPACE_IN_PHRASE: f64 = 0.9;
const SPACE_AT_LEADER: f64 = 3.0;

/// The lines of a page as phrases, from the top down.
fn phrases_of(page: &Page) -> Vec<Vec<Phrase>> {
    let runs: Vec<_> = page
        .runs
        .iter()
        .filter(|run| run.width > 0.0)
        .cloned()
        .collect();
    let mut out = Vec::new();
    for line in lines_of(&runs) {
        let size = median(line.runs.iter().map(|run| run.size))
            .filter(|&size| size > 0.0)
            .unwrap_or(10.0);
        let mut phrases: Vec<((f64, f64), String)> = Vec::new();
        let mut before: Option<&Run> = None;
        for run in &line.runs {
            let at_leader = before.is_some_and(|before| {
                without_leader(&before.text).len() < before.text.len()
                    || without_leader(&run.text).is_empty()
            });
            let most = if at_leader {
                SPACE_AT_LEADER
            } else {
                SPACE_IN_PHRASE
            };
            match phrases.last_mut() {
                Some(((_, right), text)) if run.x - *right < most * size => {
                    *right = right.max(run.right());
                    text.push(' ');
                    text.push_str(run.text.trim());
                }
                _ => phrases.push(((run.x, run.right()), run.text.trim().to_owned())),
            }
            before = Some(run);
        }
        let phrase = |(ends, text): &((f64, f64), String)| {
            Phrase::new((line.level, size), *ends, text, page.area.width())
        };
        out.push(phrases.iter().map(phrase).collect());
    }
    out
}

/// Where lines of prose begin and end, and the size they are set in.
#[derive(Clone, Copy, Debug)]
struct Column {
    left: f64,
    right: f64,
    size: f64,
}

impl Column {
    fn width(self) -> f64 {
        self.right - self.left
    }
}

/// Where the lines that begin at one place end: the places several end at,
/// or else the last ones before a wide space.
fn ends_of(phrases: &[&Phrase], size: f64) -> Vec<f64> {
    let mut ends: Vec<f64> = phrases.iter().map(|phrase| phrase.right).collect();
    ends.sort_by(|a, b| by(*a, *b));
    let mut out = Vec::new();
    let mut k = 0;
    while k < ends.len() {
        let next = ends.partition_point(|&end| end <= ends[k] + 2.5).max(k + 1);
        if next - k >= 3 {
            out.push(ends[next - 1]);
            k = next;
        } else {
            k += 1;
        }
    }
    if out.is_empty() {
        let next = ends[1..].iter().copied().chain([f64::MAX]);
        out = ends
            .iter()
            .zip(next)
            .filter(|(end, next)| next - *end > 8.0 * size)
            .map(|e| *e.0)
            .collect();
    }
    out
}

/// Where several lines of prose begin and none goes on.
fn text_columns(prose: &[&Phrase], looks: &Looks) -> Vec<Column> {
    let mut out = Vec::new();
    let mut left: Vec<&Phrase> = prose.to_vec();
    if left.len() < 4 {
        return out;
    }
    while !left.is_empty() && looks.take(left.len()) {
        // The place most of what is left begins at.
        let mut starts: Vec<f64> = left.iter().map(|phrase| phrase.left).collect();
        starts.sort_by(|a, b| by(*a, *b));
        let near = |x: f64| {
            starts.partition_point(|&start| start <= x + 2.0)
                - starts.partition_point(|&start| start < x - 2.0)
        };
        let most = left
            .iter()
            .map(|phrase| near(phrase.left))
            .max()
            .unwrap_or(0);
        let Some(best) = left
            .iter()
            .map(|phrase| phrase.left)
            .find(|&x| near(x) == most)
        else {
            break;
        };
        let (own, rest): (Vec<&Phrase>, Vec<&Phrase>) = left
            .iter()
            .partition(|phrase| (phrase.left - best).abs() <= 2.0);
        if own.len() < 3 {
            break;
        }
        let start = own
            .iter()
            .map(|phrase| phrase.left)
            .fold(f64::MAX, f64::min);
        let size = median(own.iter().map(|phrase| phrase.size)).unwrap_or_default();
        for end in ends_of(&own, size) {
            // Lines set in a little, and short ones, are of the column too.
            let is_of_it = |phrase: &&&Phrase| {
                (start - 1.0..=start + 3.5 * size).contains(&phrase.left)
                    && phrase.right <= end + 0.6 * size
            };
            if looks.take(left.len()) && left.iter().filter(is_of_it).count() >= 3 {
                out.push(Column {
                    left: start,
                    right: end,
                    size,
                });
            }
        }
        left = rest;
    }
    out.sort_by(|a, b| by(a.left, b.left).then(by(a.right, b.right)));
    out
}

/// Two columns beside each other.
#[derive(Clone, Copy, Debug)]
struct Pair {
    left: Column,
    right: Column,
}

impl Pair {
    /// The middle of the space between them.
    fn middle(&self) -> f64 {
        (self.left.right + self.right.left) / 2.0
    }

    /// How wide that space is.
    fn space(&self) -> f64 {
        self.right.left - self.left.right
    }
}

/// The columns of text that stand beside each other. A column with prose has
/// a neighbour as wide as itself, which may hold no prose.
fn pairs_of(lines: &[Vec<Phrase>], page_width: f64, looks: &Looks) -> Vec<Pair> {
    let phrases = || lines.iter().flatten();
    let prose: Vec<&Phrase> = phrases().filter(|phrase| phrase.is_prose).collect();
    let columns = text_columns(&prose, looks);
    let count = phrases().count();
    let first = phrases().map(|phrase| phrase.left).fold(f64::MAX, f64::min);
    let last = phrases()
        .map(|phrase| phrase.right)
        .fold(f64::MIN, f64::max);
    let is_wide_page = last - first >= 0.6 * page_width;
    let is_text = |phrase: &Phrase| phrase.has_letters && !phrase.is_number;
    let mut out = Vec::new();
    for &column in &columns {
        if !looks.take(columns.len() + 2 * count) {
            return Vec::new();
        }
        let (width, size) = (column.width(), column.size);
        if !(0.18 * page_width..=0.62 * page_width).contains(&width) {
            continue;
        }
        let is_space = |space: f64| (0.7 * size..=0.12 * page_width).contains(&space);
        let is_at_the_edge = |space: f64| space <= 0.6 * size + 0.02 * page_width;
        for &other in &columns {
            let is_as_wide = (other.width() - width).abs() <= 0.12 * width.max(other.width());
            if is_space(other.left - column.right) && is_as_wide {
                out.push(Pair {
                    left: column,
                    right: other,
                });
            }
        }
        let start = last - width;
        if is_wide_page && is_space(start - column.right) && is_at_the_edge(column.left - first) {
            let begins_there = |phrase: &&Phrase| {
                phrase.left > column.right && (phrase.left - start).abs() <= 3.0 && is_text(phrase)
            };
            if phrases().filter(begins_there).count() >= 3 {
                out.push(Pair {
                    left: column,
                    right: Column {
                        left: start,
                        right: last,
                        size,
                    },
                });
            }
        }
        let end = first + width;
        if is_wide_page && is_space(column.left - end) && is_at_the_edge(last - column.right) {
            let begins_there = |phrase: &&Phrase| {
                phrase.right < column.left && (phrase.left - first).abs() <= 3.0 && is_text(phrase)
            };
            if phrases().filter(begins_there).count() >= 3 {
                out.push(Pair {
                    left: Column {
                        left: first,
                        right: end,
                        size,
                    },
                    right: column,
                });
            }
        }
    }
    // Of two that end before the same column the one that comes nearer.
    let all = out.clone();
    out.retain(|pair| {
        looks.take(all.len())
            && !all.iter().any(|other| {
                (other.right.left - pair.right.left).abs() <= 3.0
                    && other.left.right > pair.left.right + 0.01
            })
    });
    out
}

/// What goes over the space between two columns.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    top: f64,
    bottom: f64,
    /// Where a line begins and ends that does.
    rule: Option<(f64, f64)>,
}

impl Crossing {
    const fn at(level: f64) -> Self {
        Self {
            top: level,
            bottom: level,
            rule: None,
        }
    }

    /// Whether both are lines from one place to another.
    fn has_ends_of(&self, other: &Self) -> bool {
        self.rule
            .zip(other.rule)
            .is_some_and(|(a, b)| (a.0 - b.0).abs() <= 3.0 && (a.1 - b.1).abs() <= 3.0)
    }
}

/// The space between two columns of text, from `top` down to `bottom`.
#[derive(Clone, Copy, Debug)]
struct Gutter {
    at: f64,
    top: f64,
    bottom: f64,
}

/// The spaces between the columns of a page, as far down as nothing goes
/// over them. `drawn` are the grids found on the page before.
fn gutters_of(page: &Page, drawn: &[Area]) -> Vec<Gutter> {
    let lines = phrases_of(page);
    if lines.len() < 5 {
        return Vec::new();
    }
    let looks = &*page.looks;
    let pairs = pairs_of(&lines, page.area.width(), looks);
    if pairs.is_empty() {
        return Vec::new();
    }
    let rules = level_lines(page);
    let count = lines.iter().flatten().count();
    let mut out: Vec<Gutter> = Vec::new();
    for pair in pairs {
        if !looks.take(2 * count + rules.len() + drawn.len()) {
            return Vec::new();
        }
        let (at, space) = (pair.middle(), pair.space());
        let slack = 0.2 * space;
        // Texts, rules and the sides of boxes, the rows of a table as wide as
        // both columns, and a grid.
        let mut over: Vec<Crossing> = lines
            .iter()
            .filter(|line| {
                line.iter()
                    .any(|p| p.left < at - slack && p.right > at + slack)
            })
            .map(|line| Crossing::at(line[0].level))
            .collect();
        over.extend(
            rules
                .iter()
                .filter(|(_, from, to)| *from < at - 1.5 * space && *to > at + 1.5 * space)
                .map(|&(level, from, to)| Crossing {
                    rule: Some((from, to)),
                    ..Crossing::at(level)
                }),
        );
        over.extend(wide_rows(&lines, &pair));
        over.extend(
            drawn
                .iter()
                .filter(|grid| grid.left < at - 12.0 && grid.right > at + 12.0)
                .map(|grid| Crossing {
                    top: grid.top,
                    bottom: grid.bottom,
                    rule: None,
                }),
        );
        over.sort_by(|a, b| by(b.top, a.top));
        let mut above = Crossing::at(f64::MAX);
        for crossing in over.iter().copied().chain([Crossing::at(f64::MIN)]) {
            let (top, bottom) = (above.bottom, crossing.top);
            if bottom < top
                && looks.take(count + over.len() + out.len())
                && lines_of_prose(&lines, &pair, top, bottom) >= LINES_OF_PROSE
            {
                // Between two rules of one length, of several, is a row.
                let is_row = above.has_ends_of(&crossing)
                    && top - bottom < 0.2 * page.area.height()
                    && over
                        .iter()
                        .filter(|other| other.has_ends_of(&crossing))
                        .count()
                        >= 3;
                let is_known = |other: &Gutter| {
                    (other.at - at).abs() < 0.5 * space && (other.top - top).abs() < 1.0
                };
                if !is_row && !out.iter().any(is_known) {
                    out.push(Gutter { at, top, bottom });
                }
            }
            if crossing.bottom < above.bottom {
                above = crossing;
            }
        }
    }
    out
}

/// How many lines of prose keep to one side of the space between two columns,
/// between two heights.
fn lines_of_prose(lines: &[Vec<Phrase>], pair: &Pair, top: f64, bottom: f64) -> usize {
    let (at, slack) = (pair.middle(), 0.2 * pair.space());
    let is_beside = |phrase: &&Phrase| phrase.right <= at + slack || phrase.left >= at - slack;
    lines
        .iter()
        .filter(|line| bottom < line[0].level && line[0].level < top)
        .flatten()
        .filter(|phrase| phrase.is_prose && is_beside(phrase))
        .count()
}

/// What a line holds on the two sides of the space between two columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sides {
    /// A text on one side, or none.
    One,
    /// A value on the right, and nothing on the left.
    ValueAlone,
    /// The lines of two columns.
    Two,
    /// A label on the left and something else on the right, or several years,
    /// which name the values below them.
    Label,
    /// A label on the left and so many values on the right.
    Row(usize),
}

impl Sides {
    fn of(line: &[Phrase], pair: &Pair) -> Self {
        let middle = pair.middle();
        let on = |is_left: bool| {
            let is_there = move |phrase: &&Phrase| {
                phrase.says && ((phrase.left + phrase.right) / 2.0 < middle) == is_left
            };
            line.iter().filter(is_there)
        };
        let (mut left, right) = (on(true), on(false));
        let count = right.clone().count();
        let begins_with_number = right.clone().next().is_some_and(|phrase| phrase.is_number);
        let (Some(label), Some(value)) = (left.next(), right.clone().next()) else {
            return if begins_with_number {
                Self::ValueAlone
            } else {
                Self::One
            };
        };
        let is_full = left.next().is_none() && label.is_prose;
        let begins = value.left - pair.right.left <= 3.5 * value.size && !begins_with_number;
        let are_years = count >= 2 && right.clone().all(|phrase| phrase.is_year);
        if are_years {
            Self::Label
        } else if is_full || begins {
            Self::Two
        } else if begins_with_number {
            Self::Row(count)
        } else {
            Self::Label
        }
    }
}

/// The rows of tables that are as wide as both columns: beside a label and
/// its values stand more values, and nothing begins where the other column
/// does.
fn wide_rows(lines: &[Vec<Phrase>], pair: &Pair) -> Vec<Crossing> {
    let sides: Vec<Sides> = lines.iter().map(|line| Sides::of(line, pair)).collect();
    let level = |k: usize| lines[k][0].level;
    let is_row = |side: Sides| matches!(side, Sides::Row(_));
    let mut out = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        if !is_row(sides[k]) {
            k += 1;
            continue;
        }
        let first = k;
        while k + 1 < lines.len()
            && sides[k + 1] != Sides::Two
            && level(k) - level(k + 1) <= 3.5 * lines[k][0].size
        {
            k += 1;
        }
        let last = (first..=k)
            .rev()
            .find(|&row| is_row(sides[row]))
            .unwrap_or(first);
        let rows: Vec<Sides> = sides[first..=last]
            .iter()
            .copied()
            .filter(|&side| is_row(side))
            .collect();
        let alone = sides[first..=last]
            .iter()
            .filter(|&&side| side == Sides::ValueAlone)
            .count();
        k = k.max(last) + 1;
        // Where values stand as often without a label beside them, the two
        // columns only happen to be at one height.
        let are_long = rows
            .iter()
            .all(|&side| matches!(side, Sides::Row(values) if values >= 2));
        if 2 * alone >= rows.len() || rows.len() < 2 || rows.len() == 2 && !are_long {
            continue;
        }
        // Its rows without values, as far as they stand as close.
        let pitch = median((first..last).map(|row| level(row) - level(row + 1))).unwrap_or(0.0);
        let close = 1.4 * pitch.max(1.3 * lines[first][0].size);
        let is_near = |row: usize| matches!(sides[row], Sides::Label | Sides::One);
        let (mut top, mut bottom) = (first, last);
        while top > 0 && is_near(top - 1) && level(top - 1) - level(top) <= close {
            top -= 1;
        }
        while bottom + 1 < lines.len()
            && is_near(bottom + 1)
            && level(bottom) - level(bottom + 1) <= close
        {
            bottom += 1;
        }
        out.push(Crossing {
            top: level(top),
            bottom: level(bottom),
            rule: None,
        });
        k = k.max(bottom + 1);
    }
    out
}

/// On which side of each gutter a place is, where one is at its height.
type Sided = Vec<Option<bool>>;

/// A page as the pages its columns are.
pub(super) struct PageColumns {
    gutters: Vec<Gutter>,
    parts: Vec<Page>,
    /// Which of them is where.
    places: BTreeMap<Sided, usize>,
    /// What stands where nothing does.
    nothing: Page,
}

impl PageColumns {
    /// Parts a page. `drawn` are the grids found on it before, which are not
    /// cut in two.
    pub(super) fn of(page: &Page, drawn: &[Area]) -> Self {
        let nothing = Page {
            area: page.area,
            looks: Rc::clone(&page.looks),
            ..Page::default()
        };
        let mut gutters = gutters_of(page, drawn);
        let things = page.runs.len() + page.lines.len() + page.boxes.len();
        if !page.looks.take(things * gutters.len()) {
            gutters.clear();
        }
        let mut out = Self {
            gutters,
            parts: Vec::new(),
            places: BTreeMap::new(),
            nothing,
        };
        for line in lines_of(&page.runs) {
            for run in line.runs {
                out.part(run.middle(), line.level).runs.push(run);
            }
        }
        for line in &page.lines {
            out.part((line.x1 + line.x2) / 2.0, (line.y1 + line.y2) / 2.0)
                .lines
                .push(*line);
        }
        for shade in &page.boxes {
            let area = shade.area();
            out.part(
                (area.left + area.right) / 2.0,
                (area.bottom + area.top) / 2.0,
            )
            .boxes
            .push(*shade);
        }
        for part in &mut out.parts {
            part.rules = Rule::all_of(&part.lines, &part.boxes);
        }
        out
    }

    fn sided(&self, x: f64, y: f64) -> Sided {
        self.gutters
            .iter()
            .map(|gutter| (gutter.bottom < y && y < gutter.top).then_some(x > gutter.at))
            .collect()
    }

    fn part(&mut self, x: f64, y: f64) -> &mut Page {
        let place = *self
            .places
            .entry(self.sided(x, y))
            .or_insert(self.parts.len());
        if place == self.parts.len() {
            self.parts.push(self.nothing.clone());
        }
        &mut self.parts[place]
    }

    /// The part that a place of the page is in.
    pub(super) fn at(&self, x: f64, y: f64) -> &Page {
        self.places
            .get(&self.sided(x, y))
            .map_or(&self.nothing, |&place| &self.parts[place])
    }

    /// All parts, from the top down.
    pub(super) fn all(&self) -> impl Iterator<Item = &Page> {
        self.parts.iter()
    }

    /// Whether the page is set in one column.
    pub(super) fn is_one(&self) -> bool {
        self.gutters.is_empty()
    }
}

#[cfg(test)]
mod tests;
