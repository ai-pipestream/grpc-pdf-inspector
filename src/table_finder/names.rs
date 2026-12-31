// SPDX-License-Identifier: Apache-2.0

//! The names above the values of a table: which columns each of them is
//! over, and which lines of them are one row.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::by_text::Row;
use super::grid::{Cell, Span};
use super::runs::{Run, by, placed_words, run_of};
use super::segments::Segment;
use super::{Page, Rule};

/// The columns of a table: the lines between them, and where their texts
/// are.
pub(super) struct TableColumns<'a> {
    /// The lines between the columns and around them, from the left.
    pub(super) xs: Vec<f64>,
    /// From where to where the texts of each column go.
    pub(super) ink: Vec<(f64, f64)>,
    /// The page it is on.
    pub(super) page: &'a Page,
    /// The font size of the table.
    pub(super) size: f64,
    /// Which one says what each row is about: the first one, or the first
    /// behind those that are about groups of rows.
    pub(super) labels: usize,
    /// How far a text may reach over a line and still be on one side of it.
    slack: f64,
}

impl<'a> TableColumns<'a> {
    pub(super) fn new(xs: Vec<f64>, page: &'a Page, size: f64, slack: f64) -> Self {
        let ink = xs.windows(2).map(|sides| (sides[0], sides[1])).collect();
        Self {
            xs,
            ink,
            page,
            size,
            labels: 0,
            slack,
        }
    }

    /// The level lines of the page, to look at each of them.
    pub(super) fn rules(&self) -> &'a [Rule] {
        self.each_of(&self.page.rules)
    }

    fn each_of(&self, rules: &'a [Rule]) -> &'a [Rule] {
        if self.page.looks.take(rules.len()) {
            rules
        } else {
            &[]
        }
    }

    /// How many there are.
    pub(super) fn count(&self) -> usize {
        self.xs.len() - 1
    }

    /// The column at a place, the nearest one outside of the table.
    pub(super) fn at(&self, x: f64) -> usize {
        self.xs
            .partition_point(|&line| line <= x)
            .saturating_sub(1)
            .min(self.count() - 1)
    }

    /// The columns that a text is in.
    pub(super) fn under(&self, text: &Segment) -> Span {
        let first = self.at(text.left + self.slack);
        Span::new(first, self.at(text.right - self.slack).max(first))
    }

    /// Takes note of where the texts of the columns are.
    pub(super) fn ink_of<'t>(&mut self, texts: impl Iterator<Item = &'t Segment>) {
        let mut ink = vec![None; self.count()];
        for text in texts {
            let span = self.under(text);
            if span.is_one() {
                let (left, right) = ink[span.first].unwrap_or((text.left, text.right));
                ink[span.first] = Some((text.left.min(left), text.right.max(right)));
            }
        }
        for (known, found) in self.ink.iter_mut().zip(ink) {
            *known = found.unwrap_or(*known);
        }
    }

    /// The columns whose texts are for the most part between two places.
    fn over(&self, from: f64, to: f64) -> Option<Span> {
        let is_over = |&(left, right): &(f64, f64)| {
            to.min(right) - from.max(left) > 0.5 * (right - left).min(to - from).max(1.0)
        };
        let first = self.ink.iter().position(is_over)?;
        Some(Span::new(first, self.ink.iter().rposition(is_over)?))
    }

    /// The columns that a rule under a name says it is over. A rule under
    /// several texts or under all of the table parts rows, and says nothing.
    /// But a piece of it says something: the lower edges of the cells of two
    /// names meet.
    fn ruled(&self, name: &Segment, row: &Row) -> Option<Span> {
        let over = |rule: &Rule| self.columns_of(rule);
        let is_under = |rule: &&Rule| {
            self.is_right_under(rule, row.base)
                && name.shared(rule.left, rule.right) > 0.6 * rule.width().min(name.width())
                && rule.width() >= 0.7 * name.width()
                && !self.is_under_all(rule)
                && self.page.looks.take(row.texts.len())
                && row
                    .texts
                    .iter()
                    .filter(|text| {
                        rule.left - 1.0 < text.middle() && text.middle() < rule.right + 1.0
                    })
                    .count()
                    == 1
        };
        // The edge of a cell is under all of its name and of its columns. If
        // it begins with the column that says what the rows are about, it is
        // of a name in its middle: a name in that column is of that one alone,
        // and one further right leaves it to a name of its own.
        let is_edge = |piece: &&Rule| {
            let has = |left, right| piece.left - 1.0 < left && right < piece.right + 1.0;
            is_under(piece)
                && has(name.left, name.right)
                && over(piece).is_some_and(|span| {
                    !span.is_one()
                        && has(self.ink[span.first].0, self.ink[span.last].1)
                        && (span.first > self.labels
                            || self.under(name).last > self.labels
                                && self.is_in_the_middle(name, piece, span))
                })
        };
        let distance = |rule: &&Rule| (row.base - rule.y).abs();
        let rule = self
            .rules()
            .iter()
            .filter(is_under)
            .min_by(|a, b| by(distance(a), distance(b)));
        let pieces = self.each_of(&self.page.pieces).iter();
        let edges: Vec<&Rule> = pieces.filter(is_edge).collect();
        let nearest = edges.iter().chain(&rule).map(distance).fold(1e9, f64::min);
        let edge = edges
            .into_iter()
            .filter(|edge| distance(edge) < nearest + 0.5)
            .max_by(|a, b| by(a.width(), b.width()).then(by(b.left, a.left)));
        // The whole line under one name is the name's, however many pieces it
        // is drawn in. But one that begins with the column that says what the
        // rows are about is of other cells too, if the name has an edge.
        let is_whole = |rule: &&Rule| {
            distance(rule) < nearest + 0.5 && over(rule).is_none_or(|span| span.first > self.labels)
        };
        let rule = rule
            .filter(|rule| edge.is_none() || is_whole(rule))
            .or(edge)?;
        let span = over(rule).unwrap_or_else(|| self.under(name));
        let is_further_right = span.first <= self.labels
            && self.labels < span.last
            && self.labels < self.under(name).first
            && !self.is_in_the_middle(name, rule, span);
        Some(if is_further_right {
            Span::new(self.labels + 1, span.last)
        } else {
            span
        })
    }

    /// The columns of a name that stands alone in its line right above `rule`,
    /// which goes over all of the table. A title does so too: in the middle of
    /// the table, at its right end, or over the column that says what the rows
    /// are about. A name that is in none of these places is over all values.
    fn over_values(&self, row: &Row, rule: &Rule, named: &BTreeSet<usize>) -> Option<Span> {
        let [name] = &row.texts[..] else {
            return None;
        };
        let (own, last) = (self.under(name), self.count() - 1);
        if own.first <= self.labels {
            return None;
        }
        let is_title = self.is_in_the_middle(name, rule, Span::new(0, last));
        let values = Span::new(self.labels + 1, last);
        let is_of_all = values.is_one()
            || own.first < last
                && self.page.looks.take(values.count())
                && values.all().all(|column| named.contains(&column));
        (!is_title && is_of_all).then_some(values)
    }

    /// Whether a name stands in the middle of the rule under it or in the
    /// middle of the texts of the columns that the rule goes over.
    fn is_in_the_middle(&self, name: &Segment, rule: &Rule, columns: Span) -> bool {
        let off = (name.middle() - (rule.left + rule.right) / 2.0).abs();
        off.min(self.off(name, columns)) <= MIDDLE * self.size
    }

    fn is_right_under(&self, rule: &Rule, base: f64) -> bool {
        (-0.6 * self.size..=self.size).contains(&(base - rule.y))
    }

    /// Whether a rule goes over nearly all of the table.
    fn is_long(&self, rule: &Rule) -> bool {
        rule.width() >= 0.9 * (self.xs[self.count()] - self.xs[0])
    }

    /// Whether a rule under names is one under all of the table. One that
    /// leaves out the column that says what the rows are about is not, however
    /// narrow that column is.
    fn is_under_all(&self, rule: &Rule) -> bool {
        let leaves_out = |span: Span| self.labels < span.first && !span.is_one();
        self.is_long(rule) && !self.columns_of(rule).is_some_and(leaves_out)
    }

    /// The columns that a rule goes over.
    fn columns_of(&self, rule: &Rule) -> Option<Span> {
        let is_looked_at = self.page.looks.take(self.count());
        is_looked_at
            .then(|| self.over(rule.left, rule.right))
            .flatten()
    }

    /// Whether one of those is between two lines of text.
    fn has_long_rule_between(&self, lower: f64, upper: f64) -> bool {
        self.rules().iter().any(|rule| {
            lower + 0.5 * self.size < rule.y
                && rule.y < upper + 0.2 * self.size
                && self.is_long(rule)
        })
    }

    /// The columns that a name without a rule is over: those around its
    /// middle, when it goes over several.
    fn centred(&self, name: &Segment, row: &Row) -> Span {
        let (span, looks) = (self.under(name), &self.page.looks);
        if span.is_one() || !looks.take(2 * span.count()) {
            return span;
        }
        let shared = |column: usize| {
            let (left, right) = self.ink[column];
            name.shared(left, right).max(0.0)
        };
        let is_over = |column: &usize| {
            let (left, right) = self.ink[*column];
            shared(*column) > 0.35 * (right - left).min(name.width())
        };
        // Whether no other name of the line is over some columns.
        let is_free = |span: Span| {
            let (left, right) = (self.ink[span.first].0, self.ink[span.last].1);
            looks.take(row.texts.len())
                && row
                    .texts
                    .iter()
                    .filter(|other| !std::ptr::eq(*other, name))
                    .all(|other| other.shared(left, right) <= 1.0)
        };
        // A short one right between two columns is over both of them, however
        // little it is over each.
        let near = 0.3 * self.size;
        let is_between = self.off(name, span) <= near
            && span
                .all()
                .all(|column| self.off(name, Span::one(column)) > near)
            && is_free(span);
        let over: Vec<usize> = span
            .all()
            .filter(|column| is_between || is_over(column))
            .collect();
        let [first, .., last] = over[..] else {
            // Only a little over the next column: of the one it is most in.
            let most = span.all().map(shared).fold(0.0, f64::max);
            return Span::one(
                span.all()
                    .find(|&column| shared(column) >= most)
                    .unwrap_or(span.first),
            );
        };
        let off = |span: Span| {
            ((self.ink[span.first].0 + self.ink[span.last].1) / 2.0 - name.middle()).abs()
        };
        let mut best = Span::new(first, last);
        // The columns up to the one that says what the rows are about have no
        // part in a name that is not over them.
        for start in first.min(self.labels + 1)..=first {
            if !looks.take(self.count() - last) {
                break;
            }
            for end in last..self.count() {
                let wider = Span::new(start, end);
                if off(wider) < off(best) - 2.0 && is_free(wider) {
                    best = wider;
                }
            }
        }
        best
    }

    /// The columns that the names of a line are over when each of them stands
    /// in the middle of a group, and one group follows the other. `named` are
    /// the columns that have names of their own in the lines below.
    fn grouped(&self, row: &Row, most: Span, named: &BTreeSet<usize>) -> Option<Vec<Span>> {
        let names: Vec<&Segment> = row
            .texts
            .iter()
            .filter(|name| self.under(name).first > self.labels)
            .collect();
        if names.len() < 2 || names.iter().any(|name| self.ruled(name, row).is_some()) {
            return None;
        }
        // The groups so far by the column that the next one begins with, and
        // how far their names are off.
        let mut found: BTreeMap<usize, (f64, Vec<Span>)> = (most.first.max(self.labels + 1)
            ..=most.last)
            .map(|start| (start, (0.0, Vec::new())))
            .collect();
        for &name in &names {
            let mut next: BTreeMap<usize, (f64, Vec<Span>)> = BTreeMap::new();
            for (start, (cost, spans)) in found {
                for last in start..=most.last {
                    let span = Span::new(start, last);
                    if !self.page.looks.take(span.count() + spans.len())
                        || !span.is_one() && !span.all().all(|column| named.contains(&column))
                    {
                        break;
                    }
                    let off = self.off(name, span);
                    if off > OFF * self.size {
                        continue;
                    }
                    let is_best = next
                        .get(&(last + 1))
                        .is_none_or(|(known, _)| cost + off < *known);
                    if is_best {
                        let spans = spans.iter().copied().chain([span]).collect();
                        next.insert(last + 1, (cost + off, spans));
                    }
                }
            }
            found = next;
        }
        let width = |spans: &[Span]| spans.iter().map(|span| span.count()).sum::<usize>();
        let (_, spans) = found.into_values().max_by(|(a_cost, a), (b_cost, b)| {
            width(a).cmp(&width(b)).then(by(*b_cost, *a_cost))
        })?;
        // The first lines of names of two lines stand over one column each. The
        // names of groups may do so as well, but then all groups are alike.
        let is_over_one =
            |name: &Segment| self.off(name, Span::one(self.at(name.middle()))) <= 0.3 * self.size;
        let are_alike = spans.iter().all(|span| span.count() == spans[0].count());
        let are_groups = are_alike || !names.into_iter().all(is_over_one);
        (are_groups && spans.iter().any(|span| !span.is_one())).then_some(spans)
    }

    /// Whether some words alone in their line stand in the middle of the
    /// table and are no text of the column there.
    pub(super) fn is_over_all(&self, text: &Segment) -> bool {
        // A raised sign has fewer letters.
        let are_words = !text.is_number && text.text.chars().count() > 3;
        if !are_words || self.count() < 3 {
            return false;
        }
        let near = 0.6 * self.size;
        let column = self.at(text.middle());
        let (left, right) = self.ink[column];
        let is_wider = text.left < left - self.size && text.right > right + self.size;
        self.off(text, Span::new(0, self.count() - 1)) <= near
            && (is_wider || self.off(text, Span::one(column)) > near)
    }

    /// How far a name is off the middle of some columns, or of one column off
    /// the side of its values that it is nearest to.
    fn off(&self, name: &Segment, span: Span) -> f64 {
        let (left, right) = (self.ink[span.first].0, self.ink[span.last].1);
        let middle = (name.middle() - (left + right) / 2.0).abs();
        if span.is_one() {
            middle
                .min((name.left - left).abs())
                .min((name.right - right).abs())
        } else {
            middle
        }
    }

    /// Whether a rule is right under all of a text.
    fn has_rule_under(&self, text: &Segment) -> bool {
        let base = text.runs.iter().map(|run| run.y).fold(f64::MAX, f64::min);
        self.rules().iter().any(|rule| {
            (0.0..=self.size).contains(&(base - rule.y))
                && text.shared(rule.left, rule.right) > 0.9 * text.width()
                && rule.width() < 1.5 * text.width()
        })
    }

    /// Whether one of its lines goes between two heights over some of a
    /// text.
    fn has_rule_between(&self, below: f64, above: f64, text: &Segment) -> bool {
        self.rules().iter().any(|rule| {
            below < rule.y && rule.y < above && text.shared(rule.left, rule.right) > 0.0
        })
    }
}

/// How far a name may be off the middle, the left side or the right side of
/// the values below it, in font sizes: one of three or more names written in
/// one go, and one of two.
const OFF: f64 = 0.6;
const OFF_IN_TWO: f64 = 0.35;

/// How far off the middle of a rule or of some columns a name still stands in
/// it, in font sizes.
const MIDDLE: f64 = 1.0;

/// Files write the names of several columns in one go, with no more than the
/// space between two words between them. They are names of their own when
/// each column they go over has one that stands over its values, and not each
/// has one already in a line below that was written apart.
pub(super) fn part_names(rows: &mut [Row], columns: &TableColumns<'_>) {
    let mut has_name = vec![false; columns.ink.len()];
    for row in rows.iter_mut().rev() {
        let mut texts = Vec::new();
        for text in std::mem::take(&mut row.texts) {
            let span = columns.under(&text);
            if !columns.page.looks.take(span.count()) {
                return;
            }
            let is_title = span.all().all(|column| has_name[column]);
            has_name[span.first] |= span.is_one();
            match names_within(&text, span, columns).filter(|_| !is_title) {
                Some(names) => texts.extend(names),
                None => texts.push(text),
            }
        }
        row.texts = texts;
    }
}

fn names_within(text: &Segment, span: Span, columns: &TableColumns<'_>) -> Option<Vec<Segment>> {
    if span.is_one() || columns.has_rule_under(text) {
        return None;
    }
    let mut names: Vec<(usize, Vec<Rc<Run>>)> = Vec::new();
    for run in &text.runs {
        let words = placed_words(run);
        let column = |k: usize| columns.at((words[k].1[0] + words[k].1[1]) / 2.0);
        let mut from = 0;
        for k in 1..=words.len() {
            if k < words.len() && column(k) == column(from) {
                continue;
            }
            let own = Rc::new(run_of(run, &words, from..k));
            match names.last_mut() {
                Some((last, runs)) if *last == column(from) => runs.push(own),
                _ => names.push((column(from), vec![own])),
            }
            from = k;
        }
    }
    let most = if names.len() > 2 { OFF } else { OFF_IN_TWO } * columns.size;
    let is_complete = names.len() >= 2 && names.iter().map(|(column, _)| *column).eq(span.all());
    let names: Vec<Segment> = names
        .into_iter()
        .filter_map(|(_, runs)| Segment::of(runs))
        .collect();
    let stands_over = |(name, column): (&Segment, usize)| {
        let (left, right) = columns.ink[column];
        let off = [
            name.left - left,
            name.right - right,
            name.middle() - (left + right) / 2.0,
        ];
        off.iter().any(|off| off.abs() <= most)
    };
    (is_complete && names.iter().zip(span.all()).all(stands_over)).then_some(names)
}

/// A line of names: those over several columns, and those of one column.
#[derive(Clone, Default)]
struct Line {
    base: f64,
    spans: Vec<(Span, Segment)>,
    own: BTreeMap<usize, Vec<Segment>>,
    /// Whether a rule under the whole table is right under it.
    has_rule: bool,
    /// Whether one is above it.
    is_inside: bool,
    /// Whether one is between it and the line above it.
    is_parted: bool,
}

impl Line {
    /// The names of a line, which go over no other columns than some. `named`
    /// are the columns with names of their own in the lines below.
    fn new(row: &Row, most: Span, named: &BTreeSet<usize>, columns: &TableColumns<'_>) -> Self {
        let mut rules = columns.rules().iter();
        let under_all =
            rules.find(|rule| columns.is_right_under(rule, row.base) && columns.is_under_all(rule));
        let over_values = under_all.and_then(|rule| columns.over_values(row, rule, named));
        let above = row.base + 0.6 * columns.size..row.base + NEAR * columns.size;
        let mut rules = columns.rules().iter();
        let mut line = Self {
            base: row.base,
            has_rule: under_all.is_some() && over_values.is_none(),
            is_inside: rules.any(|rule| above.contains(&rule.y) && columns.is_long(rule)),
            ..Self::default()
        };
        let mut groups = columns.grouped(row, most, named).into_iter().flatten();
        for name in &row.texts {
            let group = if columns.under(name).first > columns.labels {
                groups.next()
            } else {
                None
            };
            let span = over_values
                .or(group)
                .or_else(|| columns.ruled(name, row))
                .unwrap_or_else(|| columns.centred(name, row));
            let within = |column: usize| column.clamp(most.first, most.last);
            let span = Span::new(within(span.first), within(span.last));
            if span.is_one() {
                line.own.entry(span.first).or_default().push(name.clone());
            } else {
                line.spans.push((span, name.clone()));
            }
        }
        line
    }

    /// Whether it says what the rows below it are about: a text of the first
    /// column and nothing else, or one text under a rule that goes over all
    /// of the table.
    fn is_section(&self) -> bool {
        let is_of_labels = self.own.keys().all(|&column| column == 0)
            && self.spans.iter().all(|(span, _)| span.first == 0);
        is_of_labels || self.is_parted && self.count() == 1
    }

    /// How many texts it has.
    fn count(&self) -> usize {
        self.spans.len() + self.own.values().map(Vec::len).sum::<usize>()
    }

    fn names_columns(&self) -> bool {
        !self.spans.is_empty() || self.own.keys().any(|&column| column > 0)
    }

    /// Whether it is one text over the whole table, or over a rule that goes
    /// over all of it.
    fn is_title(&self, columns: usize) -> bool {
        self.count() == 1
            && (self.has_rule || self.spans.iter().any(|(span, _)| span.count() == columns))
    }

    /// Its texts as one over all columns.
    fn go_over(&mut self, columns: usize) {
        let texts = std::mem::take(&mut self.own).into_values().flatten();
        let texts = texts.chain(
            std::mem::take(&mut self.spans)
                .into_iter()
                .map(|(_, text)| text),
        );
        let text = texts.reduce(|text, more| text.with(&more));
        self.spans = text
            .map(|text| (Span::new(0, columns - 1), text))
            .into_iter()
            .collect();
    }

    /// Whether one of its names is over a column.
    fn names(&self, column: usize) -> bool {
        self.own.contains_key(&column) || self.has_span_over(column)
    }

    fn has_span_over(&self, column: usize) -> bool {
        self.spans.iter().any(|(span, _)| span.has(column))
    }
}

fn runs_of<'a>(texts: impl IntoIterator<Item = &'a Segment>) -> Vec<Rc<Run>> {
    texts
        .into_iter()
        .flat_map(|text| &text.runs)
        .cloned()
        .collect()
}

/// How far the next line of names is above the one below it at most, in font
/// sizes; one with a name for most columns may be further off.
const NEAR: f64 = 2.6;
pub(super) const NEAR_FOR_ALL: f64 = 3.6;

/// The cells of the names above the values, and how many rows they take.
/// `body` is the baseline of the first row of values, and `over` are the names
/// that are known to stand above the rows.
pub(super) fn names_above(
    rows: &[Row],
    columns: &TableColumns<'_>,
    body: f64,
    over: &[Cell],
) -> (Vec<Cell>, usize) {
    let count = columns.count();
    // Only what stands near enough to the values, with no empty line between,
    // from below.
    let mut below = body;
    let mut lines: Vec<Line> = Vec::new();
    let mut named_below = BTreeSet::new();
    for row in rows.iter().rev() {
        let named: BTreeSet<usize> = row
            .texts
            .iter()
            .map(|name| columns.under(name).first)
            .collect();
        let names_most = named.len() as f64 >= (0.6 * count as f64).max(3.0);
        let most = if names_most { NEAR_FOR_ALL } else { NEAR };
        if row.base - below > most * columns.size {
            break;
        }
        let line = Line::new(row, Span::new(0, count - 1), &named_below, columns);
        named_below.extend(line.own.keys());
        if let Some(lower) = lines.last_mut() {
            lower.is_parted = columns.has_long_rule_between(lower.base, line.base);
        }
        lines.push(line);
        below = row.base;
    }
    lines.reverse();
    // What is said right above the values of those below it is a row of the
    // body.
    let mut sections: Vec<Line> = Vec::new();
    while lines.len() > 1
        && lines[lines.len() - 1].is_section()
        && lines[..lines.len() - 1].iter().any(Line::names_columns)
    {
        sections.extend(lines.pop().map(|mut line| {
            if !line.spans.is_empty() || !line.own.contains_key(&0) {
                line.go_over(count);
            }
            line
        }));
    }
    // Lines over all of the table before the names of columns are its title,
    // which is a row of it where a rule over all of the table is above it.
    let titles = lines.iter().take_while(|line| line.is_title(count)).count();
    let outside = lines[..titles]
        .iter()
        .rposition(|line| !line.is_inside)
        .map_or(0, |line| line + 1);
    lines[outside..titles]
        .iter_mut()
        .for_each(|line| line.go_over(count));
    lines.drain(..outside);
    if let Some(unit) = unit_of_all(&lines, over, count) {
        lines.pop();
        sections.push(unit);
    }
    sections.reverse();
    let mut cells = if lines.is_empty() {
        Vec::new()
    } else {
        cells_of(join_spans(lines, columns), columns)
    };
    let mut row = cells
        .iter()
        .map(|cell: &Cell| cell.rows.last + 1)
        .max()
        .unwrap_or(0);
    for line in sections {
        for (span, text) in &line.spans {
            cells.push(Cell::new(Span::one(row), *span, text.runs.clone()));
        }
        if line.spans.is_empty() {
            cells.push(Cell::new(
                Span::one(row),
                Span::one(0),
                runs_of(line.own.values().flatten()),
            ));
        }
        row += 1;
    }
    (cells, row)
}

/// The cells of names that stand in one place over some columns. `named` are
/// the columns with names of their own below.
pub(super) fn names_in(
    rows: &[Row],
    most: Span,
    named: &BTreeSet<usize>,
    columns: &TableColumns<'_>,
) -> Vec<Cell> {
    let mut named = named.clone();
    let mut lines = Vec::new();
    for row in rows.iter().rev() {
        let line = Line::new(row, most, &named, columns);
        named.extend(line.own.keys());
        lines.push(line);
    }
    lines.reverse();
    cells_of(join_spans(lines, columns), columns)
}

/// A line of one text under the names, "(in millions)", is said of all the
/// values and names none.
fn unit_of_all(lines: &[Line], over: &[Cell], columns: usize) -> Option<Line> {
    let (last, names) = lines.split_last()?;
    let drawn = over
        .iter()
        .filter(|cell| cell.columns.is_one())
        .map(|cell| cell.columns.first);
    let own = names.iter().flat_map(|line| line.own.keys().copied());
    let named: BTreeSet<usize> = own.chain(drawn).filter(|&column| column > 0).collect();
    let mut texts = last
        .own
        .values()
        .flatten()
        .chain(last.spans.iter().map(|(_, text)| text));
    let (Some(text), None) = (texts.next(), texts.next()) else {
        return None;
    };
    let is_unit = named.len() as f64 >= (0.6 * (columns - 1) as f64).max(2.0)
        && !last.own.contains_key(&0)
        && text.text.starts_with('(');
    is_unit.then(|| Line {
        base: last.base,
        spans: vec![(Span::new(1, columns - 1), text.clone())],
        ..Line::default()
    })
}

/// A name over several columns may take two lines.
fn join_spans(mut lines: Vec<Line>, columns: &TableColumns<'_>) -> Vec<Line> {
    for k in 1..lines.len() {
        let (upper, lower) = (&lines[k - 1], &lines[k]);
        let same = |line: &Line| line.spans.iter().map(|(span, _)| *span).collect::<Vec<_>>();
        let Some((_, first)) = upper.spans.first() else {
            continue;
        };
        if !upper.own.is_empty()
            || same(upper) != same(lower)
            || upper.base - lower.base > 1.45 * columns.size
            || columns.has_rule_between(
                lower.base + 0.6 * columns.size,
                upper.base + 0.1 * columns.size,
                first,
            )
        {
            continue;
        }
        let upper = std::mem::take(&mut lines[k - 1].spans);
        for ((_, lower), (_, upper)) in lines[k].spans.iter_mut().zip(upper) {
            *lower = upper.with(lower);
        }
    }
    lines
}

/// The cells of the lines of names. A line with names over several columns is
/// a row, or one with the line above it when they are closer than two lines of
/// text and have no column in common. The names of one column below the last
/// name over it are one text, however many lines they take.
fn cells_of(lines: Vec<Line>, columns: &TableColumns<'_>) -> Vec<Cell> {
    let looks = &columns.page.looks;
    let mut spanned: Vec<Vec<usize>> = Vec::new();
    for (k, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.spans.is_empty())
    {
        let under: usize = line.spans.iter().map(|(span, _)| span.count()).sum();
        let is_beside = |&other: &usize| {
            let other = &lines[other];
            looks.take(under * (1 + other.spans.len()))
                && other.base - line.base < columns.size
                && !line
                    .spans
                    .iter()
                    .any(|(span, _)| span.all().any(|column| other.names(column)))
        };
        match spanned.last_mut().filter(|row| row.iter().all(is_beside)) {
            Some(row) => row.push(k),
            None => spanned.push(vec![k]),
        }
    }
    let has_span_over = |row: usize, column: usize, above: usize| {
        spanned[row].iter().any(|&line| {
            line < above && looks.take(lines[line].spans.len()) && lines[line].has_span_over(column)
        })
    };
    let mut names: BTreeMap<(usize, usize), Vec<&Segment>> = BTreeMap::new();
    for (k, line) in lines.iter().enumerate() {
        for (&column, texts) in &line.own {
            // The row below the last name that is over the column and above
            // this line.
            let start = (0..spanned.len())
                .rfind(|&row| has_span_over(row, column, k))
                .map_or(0, |row| row + 1);
            names.entry((start, column)).or_default().extend(texts);
        }
    }
    // Names below the last one over several columns are in a row of their own.
    let last_spanned = spanned.last().and_then(|row| row.last()).copied();
    let is_below = |line: &Line| !line.own.is_empty() && line.spans.is_empty();
    let rows = spanned.len() + usize::from(lines.iter().rposition(is_below) >= last_spanned);
    let mut cells: Vec<Cell> = Vec::new();
    for (row, own) in spanned.iter().enumerate() {
        let spans = own.iter().flat_map(|&line| &lines[line].spans);
        cells.extend(spans.map(|(span, name)| Cell::new(Span::one(row), *span, name.runs.clone())));
    }
    for ((start, column), texts) in names {
        // Up to the row above the next name that is over the column.
        let next = (start..spanned.len()).find(|&row| has_span_over(row, column, usize::MAX));
        let last = next.unwrap_or(rows).max(start + 1) - 1;
        cells.push(Cell::new(
            Span::new(start, last),
            Span::one(column),
            runs_of(texts),
        ));
    }
    cells.sort_by_key(|cell| (cell.rows.first, cell.columns.first));
    // No two cells in one place.
    let mut out: Vec<Cell> = Vec::new();
    let mut holders: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for mut cell in cells {
        if !looks.take(cell.rows.count() * cell.columns.count()) {
            break;
        }
        let places = |cell: &Cell| -> Vec<(usize, usize)> {
            let columns = cell.columns;
            cell.rows
                .all()
                .flat_map(|row| columns.all().map(move |column| (row, column)))
                .collect()
        };
        let own = places(&cell);
        if own.iter().any(|place| holders.contains_key(place)) {
            let Some(&(row, column)) = own.iter().find(|place| !holders.contains_key(place)) else {
                out[holders[&own[0]]].runs.append(&mut cell.runs);
                continue;
            };
            (cell.rows, cell.columns) = (Span::one(row), Span::one(column));
        }
        holders.extend(places(&cell).into_iter().map(|place| (place, out.len())));
        out.push(cell);
    }
    // A row in which no name begins is none.
    let begun: BTreeSet<usize> = out.iter().map(|cell| cell.rows.first).collect();
    let begun: Vec<usize> = begun.into_iter().collect();
    for cell in &mut out {
        let first = begun.partition_point(|&row| row < cell.rows.first);
        let end = begun.partition_point(|&row| row <= cell.rows.last);
        cell.rows = Span::new(first, end - 1);
    }
    out
}

#[cfg(test)]
mod tests;
