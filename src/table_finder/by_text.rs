// SPDX-License-Identifier: Apache-2.0

//! A table out of the places of its texts, in a region that may hold one.
//!
//! The lines that hold values say where the columns are: what no value goes
//! over is the space between two of them. The lines above are the names of
//! the columns ([`super::names`]), and lines that belong together are one
//! row.

use std::collections::{BTreeMap, BTreeSet};

use super::drawn::MOST_PLACES;
use super::drawn_names::drawn_names;
use super::grid::{Cell, Grid, Span, lines_between};
use super::labels::{self, Lines};
use super::looks::{Looks, READING};
use super::names::{TableColumns, names_above, part_names};
use super::runs::{by, lines_of, median};
use super::segments::{Segment, gutters_of, part_at_leaders, part_numbers, segments};
use super::{Area, Page};

/// A line of a region: its texts, and its baseline.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub(super) texts: Vec<Segment>,
    pub(super) base: f64,
}

impl Row {
    /// The texts of one line, if there are any.
    pub(super) fn of(texts: Vec<Segment>) -> Option<Self> {
        let base = median(texts.iter().flat_map(|text| &text.runs).map(|run| run.y))?;
        Some(Self { texts, base })
    }

    /// Whether at least half of what stands behind its first text are
    /// numbers.
    fn has_values(&self) -> bool {
        let rest = &self.texts[1..];
        !rest.is_empty() && 2 * rest.iter().filter(|text| text.is_number).count() >= rest.len()
    }

    fn is_bold(&self) -> bool {
        self.texts
            .iter()
            .flat_map(|text| &text.runs)
            .all(|run| run.bold)
    }

    /// Takes out what of it is in a place, if anything is. A text that stands
    /// on the upper edge of a place is not in it.
    pub(super) fn take_within(&mut self, area: &Area) -> Option<Self> {
        let base = self.base;
        let own = self
            .texts
            .extract_if(.., |text| base < area.top && area.has(text.middle(), base));
        let texts: Vec<Segment> = own.collect();
        (!texts.is_empty()).then_some(Self { texts, base })
    }
}

/// What a table is looked for with.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hints<'a> {
    /// The grid that the page draws there: its lines part the columns,
    /// whatever the texts do.
    pub(super) grid: Option<&'a Grid>,
    /// Whether a table may hold words alone.
    pub(super) with_words: bool,
}

/// How far a text may stand outside of a region and still be of it.
const SLACK: f64 = 2.0;

/// The table in a region of the page.
pub(super) fn table_in(page: &Page, area: &Area, hints: Hints<'_>) -> Option<Grid> {
    let looks = &*page.looks;
    if !looks.take(page.runs.len()) {
        return None;
    }
    let within = area.grown(SLACK);
    let runs: Vec<_> = page
        .runs
        .iter()
        .filter(|run| within.has(run.middle(), run.level()))
        .cloned()
        .collect();
    if runs.len() < 4 || !looks.take(READING * runs.len()) {
        return None;
    }
    let size = median(runs.iter().map(|run| run.size))?;
    let mut texts: Vec<Vec<Segment>> = lines_of(&runs)
        .iter()
        .map(|line| segments(&line.runs, size))
        .collect();
    part_numbers(&mut texts, looks);
    part_at_leaders(&mut texts, size, looks);
    let mut rows: Vec<Row> = texts.into_iter().filter_map(Row::of).collect();
    let body = Body::of(&rows, size, page, hints.with_words)?;
    let lines = hints
        .grid
        .map_or(&[][..], |grid| &grid.xs[1..grid.xs.len() - 1]);
    let all = || rows.iter().flat_map(|row| &row.texts);
    let left = all().map(|text| text.left).fold(f64::MAX, f64::min) - 1.0;
    let right = all().map(|text| text.right).fold(f64::MIN, f64::max) + 1.0;
    // A drawn line with no text beyond it parts nothing.
    let mut middles = body.cuts(&rows, size, lines, looks);
    middles.retain(|&x| left < x && x < right);
    if middles.is_empty() {
        return None;
    }
    let xs: Vec<f64> = [left].into_iter().chain(middles).chain([right]).collect();
    let mut columns = TableColumns::new(xs, page, size, 1.0);
    columns.ink_of(body.rows.iter().flat_map(|&row| &rows[row].texts));
    let (first, last) = (body.rows[0], body.rows[body.rows.len() - 1]);
    part_names(&mut rows[..first], &columns);
    let of_groups = labels::lines_between_labels(&rows, first, &columns);
    if !of_groups.is_empty() {
        let labels = of_groups.len();
        let mut xs = columns.xs;
        xs.splice(1..1, of_groups);
        columns = TableColumns::new(xs, page, size, 1.0);
        columns.labels = labels;
        columns.ink_of(rows[first..].iter().flat_map(|row| &row.texts));
    }
    let first = first - usize::from(begins_above(&rows[..=first], &columns));
    let last_base = rows[last].base;
    let mut values = Values::of(&rows[first..], last_base, &columns, body.by_words);
    if columns.labels == 0 && columns.count() >= 3 {
        columns.labels = 1;
        let others = Values::of(&rows[first..], last_base, &columns, body.by_words);
        if others.has_groups {
            values = others;
        } else {
            columns.labels = 0;
        }
    }
    let (mut cells, names) = names_over(&rows[..first], &columns, &rows[first], hints.grid);
    let count = names + values.rows;
    let all = count * columns.count();
    if all > MOST_PLACES || !looks.take_places(all) {
        return None;
    }
    let below = values.cells.into_iter();
    cells.extend(below.map(|cell| Cell {
        rows: cell.rows.behind(names),
        ..cell
    }));
    let cells = one_in_each_place(cells, count, columns.count());
    let ys = lines_between(&cells, count, (area.top, area.bottom));
    let mut grid = Grid::between(columns.xs, ys, cells);
    grid.area = *area;
    grid.names = Some(names);
    grid.by_text = true;
    Some(grid)
}

/// Whether the label of the last row begins in the line above it. What a line
/// of the page parts from that row is a name.
fn begins_above(rows: &[Row], columns: &TableColumns<'_>) -> bool {
    let [.., upper, lower] = rows else {
        return false;
    };
    let is_between =
        |y: f64| lower.base + 0.5 * columns.size < y && y < upper.base + 0.2 * columns.size;
    let is_ruled = columns.rules().iter().any(|rule| is_between(rule.y));
    let (upper, lower) = (Placed::new(upper, columns), Placed::new(lower, columns));
    // A short text may name the labels, and one with a capital under it may
    // be about more rows than the next.
    let is_long = upper
        .labels()
        .any(|label| label.text.chars().count() >= FILLING_LABEL);
    let goes_on = lower
        .labels()
        .next()
        .is_some_and(|text| text.text.starts_with(char::is_lowercase));
    let is_label = upper.texts.len() == 1 && is_long && goes_on && !is_ruled;
    is_label && is_wrapped(&upper, &lower, f64::MAX, columns.size)
}

/// The rows below the names, and the texts about groups of them.
struct Values {
    /// How many rows there are.
    rows: usize,
    cells: Vec<Cell>,
    /// Whether each text about a group stands beside the middle of its own.
    has_groups: bool,
}

impl Values {
    /// The rows of some lines. What goes on with the row that has the line at
    /// `last` is a part of it, and what else is below is none of the table.
    fn of(lines: &[Row], last: f64, columns: &TableColumns<'_>, by_words: bool) -> Self {
        let (rest, mut labels) = labels::split(lines, columns);
        let lines: Vec<Placed<'_>> = rest.iter().map(|row| Placed::new(row, columns)).collect();
        let mut cells = Vec::new();
        let mut places = Vec::new();
        for group in rows_together(&lines, columns, by_words) {
            if group[0].base < last {
                break;
            }
            put_row(&mut cells, places.len(), &group, &columns.page.looks);
            places.push(Lines {
                top: group[0].base,
                bottom: group[group.len() - 1].base,
            });
        }
        let end = places.last().map_or(last, |lines| lines.bottom);
        labels.retain(|label| label.base >= end - 0.15 * columns.size);
        let (of_groups, has_groups) = labels::cells_of(&labels, &places, columns);
        cells.extend(of_groups);
        Self {
            rows: places.len(),
            cells,
            has_groups,
        }
    }
}

/// The cells of the names above the values, and how many rows they take: as
/// the page draws them, and what is not drawn by its places.
fn names_over(
    rows: &[Row],
    columns: &TableColumns<'_>,
    body: &Row,
    grid: Option<&Grid>,
) -> (Vec<Cell>, usize) {
    let below = body.base + 0.5 * columns.size;
    let Some((mut cells, count, above)) =
        grid.and_then(|grid| drawn_names(grid, rows, columns, below))
    else {
        return names_above(rows, columns, body.base, &[]);
    };
    let (rest, more) = names_above(&rows[above..], columns, body.base, &cells);
    cells.extend(rest.into_iter().map(|cell| Cell {
        rows: cell.rows.behind(count),
        ..cell
    }));
    (cells, count + more)
}

/// The rows of a region that say where the columns are.
struct Body {
    /// Which rows, from the top down.
    rows: Vec<usize>,
    /// Whether they hold words more than numbers.
    by_words: bool,
    /// Whether it is a single row of values under its names.
    is_single: bool,
}

impl Body {
    fn of(rows: &[Row], size: f64, page: &Page, with_words: bool) -> Option<Self> {
        let several = rows.iter().filter(|row| row.texts.len() >= 2).count();
        let mut body: Vec<usize> = (0..rows.len()).filter(|&k| rows[k].has_values()).collect();
        let by_words = body.len() < 2 || 5 * body.len() < several;
        if with_words && let Some(row) = single_row(rows, size).filter(|row| row + 2 >= rows.len())
        {
            return Some(Self {
                rows: vec![row],
                by_words,
                is_single: true,
            });
        }
        if by_words && with_words {
            body = regular_rows(rows, size, page);
        }
        if body.len() >= 2 {
            return Some(Self {
                rows: body,
                by_words,
                is_single: false,
            });
        }
        let row = single_row(rows, size).filter(|_| with_words)?;
        Some(Self {
            rows: vec![row],
            by_words,
            is_single: true,
        })
    }

    /// The places between the columns, from the left: the middles of the
    /// spaces between their texts, and the `lines` that are drawn.
    fn cuts(&self, rows: &[Row], size: f64, lines: &[f64], looks: &Looks) -> Vec<f64> {
        let mut cuts = if self.is_single {
            spaces_under_names(&rows[self.rows[0] - 1], &rows[self.rows[0]])
        } else {
            let own: Vec<&[Segment]> = self
                .rows
                .iter()
                .map(|&row| rows[row].texts.as_slice())
                .collect();
            let mut cuts = gutters_of(&own, size, 0.0, looks);
            cuts.extend(crossed_gutters(&own, size, &cuts, looks));
            cuts
        };
        if !looks.take(cuts.len() * lines.len()) {
            return Vec::new();
        }
        cuts.retain(|(end, begin)| !lines.iter().any(|x| (end - 2.0..=begin + 2.0).contains(x)));
        let mut middles: Vec<f64> = cuts
            .into_iter()
            .map(|(end, begin)| (end + begin) / 2.0)
            .collect();
        middles.extend(lines);
        middles.sort_by(|a, b| by(*a, *b));
        middles
    }
}

/// How many of the rows of a table may have a long text that goes over a
/// space between two of its columns.
const CROSSED: f64 = 0.07;

/// Spaces between columns that nearly all rows keep to, and that half of
/// them begin or end at, but for a long text or two.
fn crossed_gutters(
    rows: &[&[Segment]],
    size: f64,
    known: &[(f64, f64)],
    looks: &Looks,
) -> Vec<(f64, f64)> {
    if CROSSED * (rows.len() as f64) < 1.0 {
        return Vec::new();
    }
    let texts: usize = rows.iter().map(|row| row.len()).sum();
    let many = |is_there: &dyn Fn(&Segment) -> bool| {
        rows.iter().filter(|row| row.iter().any(is_there)).count()
    };
    gutters_of(rows, size, CROSSED, looks)
        .into_iter()
        .filter(|_| looks.take(known.len() + 2 * texts))
        .filter(|&(end, begin)| {
            !known
                .iter()
                .any(|&(other_end, other_begin)| other_end < begin && other_begin > end)
        })
        .filter(|&(end, begin)| {
            let begins = many(&|text| (begin - 1.5..=begin + 2.5).contains(&text.left));
            let ends = many(&|text| (end - 2.5..=end + 1.5).contains(&text.right));
            2 * begins.max(ends) >= rows.len()
        })
        .collect()
}

/// The one row of values of a table that has no more, when each of its values
/// has its name right above it.
fn single_row(rows: &[Row], size: f64) -> Option<usize> {
    let mut with_values = (0..rows.len()).filter(|&row| rows[row].has_values());
    let (Some(row), None) = (with_values.next(), with_values.next()) else {
        return None;
    };
    let names = rows.get(row.checked_sub(1)?)?;
    let values: Vec<&Segment> = rows[row]
        .texts
        .iter()
        .filter(|text| text.is_number)
        .collect();
    let is_named = |value: &&Segment| {
        names.texts.iter().any(|name| {
            name.shared(value.left, value.right) > 0.4 * name.width().min(value.width())
        })
    };
    let is_table = values.len() >= 2
        && names.texts.len() >= 2
        && names.base - rows[row].base <= 3.2 * size
        && !names.texts.iter().any(|name| name.is_number)
        && values.iter().all(is_named);
    is_table.then_some(row)
}

/// The spaces between the values of one row, and between the names over them.
fn spaces_under_names(names: &Row, row: &Row) -> Vec<(f64, f64)> {
    let mut wide: Vec<(f64, f64)> = row
        .texts
        .iter()
        .map(|text| (text.left, text.right))
        .collect();
    for name in &names.texts {
        let mut under =
            (0..wide.len()).filter(|&k| name.shared(row.texts[k].left, row.texts[k].right) > 0.0);
        if let (Some(k), None) = (under.next(), under.next()) {
            wide[k] = (wide[k].0.min(name.left), wide[k].1.max(name.right));
        }
    }
    wide.windows(2).map(|pair| (pair[0].1, pair[1].0)).collect()
}

/// The rows below the names in a table that holds no numbers: those with most
/// of the usual number of texts.
fn regular_rows(rows: &[Row], size: f64, page: &Page) -> Vec<usize> {
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.texts.len() >= 2) {
        *counts.entry(row.texts.len()).or_default() += 1;
    }
    let Some((&usual, _)) = counts
        .iter()
        .max_by_key(|&(texts, rows)| (texts * rows, *texts))
    else {
        return Vec::new();
    };
    let is_regular = |row: &Row| row.texts.len() >= 2 && 5 * row.texts.len() >= 3 * usual;
    let good: Vec<usize> = (0..rows.len())
        .filter(|&row| is_regular(&rows[row]))
        .collect();
    if good.len() < 3 || !page.looks.take(page.rules.len()) {
        return Vec::new();
    }
    // A rule under the names, or else the first of these rows, says where the
    // names end.
    let texts = || good.iter().flat_map(|&row| &rows[row].texts);
    let left = texts().map(|text| text.left).fold(f64::MAX, f64::min);
    let right = texts().map(|text| text.right).fold(f64::MIN, f64::max);
    let long = page
        .rules
        .iter()
        .filter(|rule| rule.shared(left, right) > 0.6 * (right - left));
    let under: Vec<f64> = long.map(|rule| rule.y).collect();
    for (k, pair) in good.windows(2).enumerate().take(4) {
        let (upper, lower) = (rows[pair[0]].base, rows[pair[1]].base);
        if under
            .iter()
            .any(|&y| lower + 0.5 * size < y && y < upper + 0.2 * size)
        {
            return good[k + 1..].to_vec();
        }
    }
    let bold: Vec<bool> = good.iter().map(|&row| rows[row].is_bold()).collect();
    let names = bold.iter().take_while(|&&is_bold| is_bold).count();
    let others = bold[names..].iter().filter(|&&is_bold| is_bold).count();
    let is_named = (1..=4).contains(&names)
        && names + 2 <= good.len()
        && 10 * others <= 3 * (good.len() - names);
    good[if is_named { names } else { 1 }..].to_vec()
}

/// A line of the body with the columns its texts are in.
pub(super) struct Placed<'a> {
    base: f64,
    /// Which column says what the row is about.
    label: usize,
    texts: Vec<(Span, Vec<&'a Segment>)>,
}

impl<'a> Placed<'a> {
    pub(super) fn new(row: &'a Row, columns: &TableColumns<'_>) -> Self {
        let mut texts: Vec<(Span, Vec<&'a Segment>)> = Vec::new();
        for text in &row.texts {
            if !columns.page.looks.take(texts.len()) {
                break;
            }
            let span = columns.under(text);
            match texts.iter_mut().find(|(other, _)| *other == span) {
                Some((_, own)) => own.push(text),
                None => texts.push((span, vec![text])),
            }
        }
        // What begins at the labels and goes on over the values is one text
        // about the rows below it.
        let label = columns.labels;
        if texts.len() > 1 && texts.iter().all(|(span, _)| span.first <= label) {
            let first = texts
                .iter()
                .map(|(span, _)| span.first)
                .min()
                .unwrap_or(label);
            let last = texts
                .iter()
                .map(|(span, _)| span.last)
                .max()
                .unwrap_or(label);
            if last > label {
                let own = texts.drain(..).flat_map(|(_, own)| own).collect();
                texts.push((Span::new(first, last), own));
            }
        }
        if let ([(span, own)], [text]) = (&mut texts[..], &row.texts[..])
            && span.first > label
            && columns.is_over_all(text)
        {
            *span = Span::new(0, columns.count() - 1);
            *own = vec![text];
        }
        Self {
            base: row.base,
            label,
            texts,
        }
    }

    /// Whether what it says of rows is so long that it goes on over the values.
    fn goes_over_values(&self) -> bool {
        self.texts
            .iter()
            .any(|(span, _)| span.first <= self.label && span.last > self.label)
    }

    /// What the row is about.
    fn labels(&self) -> impl Iterator<Item = &'a Segment> {
        let own = self
            .texts
            .iter()
            .filter(|(span, _)| span.first <= self.label);
        own.flat_map(|(_, texts)| texts.iter().copied())
    }

    /// The columns behind that that it holds numbers in.
    fn numbers(&self) -> BTreeSet<usize> {
        self.texts
            .iter()
            .filter(|(span, texts)| {
                span.first > self.label && texts.iter().any(|text| text.is_number)
            })
            .map(|(span, _)| span.first)
            .collect()
    }

    fn columns(&self) -> impl Iterator<Item = usize> {
        self.texts.iter().map(|(span, _)| span.first)
    }
}

/// The lines of the body, those of one row together.
fn rows_together<'a, 'b>(
    lines: &'b [Placed<'a>],
    columns: &TableColumns<'_>,
    by_words: bool,
) -> Vec<Vec<&'b Placed<'a>>> {
    let (size, looks) = (columns.size, &columns.page.looks);
    let gaps: Vec<f64> = lines
        .windows(2)
        .map(|pair| pair[0].base - pair[1].base)
        .collect();
    // Lines of one row stand closer than rows do, where both are to be seen.
    let mut real: Vec<f64> = gaps
        .iter()
        .copied()
        .filter(|&gap| gap >= 0.9 * size)
        .collect();
    real.sort_by(|a, b| by(*a, *b));
    let tight = 1.18 * real.get(real.len() / 10).copied().unwrap_or(size);
    let far = real.iter().filter(|&&gap| gap > tight).count();
    let mut are_parted = real.len() >= 4
        && far as f64 >= (0.2 * real.len() as f64).max(2.0)
        && real.len() - far >= 2;
    // The spaces between two rows of numbers.
    let with_numbers: Vec<f64> = lines
        .windows(2)
        .zip(&gaps)
        .filter(|(pair, _)| !pair[0].numbers().is_disjoint(&pair[1].numbers()))
        .map(|(_, &gap)| gap)
        .collect();
    let usual = median(with_numbers.iter().copied()).unwrap_or(f64::MAX);
    // What stands as far from the next line as rows do, and further from the
    // one above it, is about the rows of a group.
    let begins_group = |k: usize| k > 0 && gaps[k] > 0.95 * usual && gaps[k - 1] > 1.15 * gaps[k];
    if !by_words {
        // Rows of numbers have to stand apart themselves before a label close
        // to one is taken for its second line.
        let close = with_numbers.iter().filter(|&&gap| gap <= tight).count();
        are_parted &= with_numbers.len() >= 2 && 20 * close <= with_numbers.len();
    }
    let (left, right) = (columns.xs[0], columns.xs[columns.count()]);
    let long = columns
        .rules()
        .iter()
        .filter(|rule| rule.shared(left, right) > 0.7 * (right - left));
    let ruled: Vec<f64> = long.map(|rule| rule.y).collect();
    let is_ruled = |upper: &Placed<'_>, lower: &Placed<'_>| {
        looks.take(ruled.len())
            && ruled
                .iter()
                .any(|&y| lower.base + 0.5 * size < y && y < upper.base + 0.2 * size)
    };
    // Where rules part the rows, what is between two of them is one, unless
    // it holds two numbers of one column.
    let blocks: Vec<&[Placed<'_>]> = lines
        .chunk_by(|upper, lower| !is_ruled(upper, lower))
        .collect();
    let by_rules = blocks.len() >= 4 && 10 * (blocks.len() - 1) >= 3 * (lines.len() - 1);
    let is_row = |block: &[Placed<'_>]| {
        let mut held = BTreeSet::new();
        by_rules
            && block
                .iter()
                .flat_map(Placed::numbers)
                .all(|column| held.insert(column))
    };
    let are_ruled_off: Vec<bool> = blocks
        .iter()
        .flat_map(|block| vec![is_row(block); block.len()])
        .collect();
    let end_of_labels = lines
        .iter()
        .filter(|line| !line.goes_over_values())
        .flat_map(Placed::labels)
        .map(|text| text.right)
        .reduce(f64::max)
        .unwrap_or(columns.xs[columns.labels + 1]);

    let mut out: Vec<Vec<&'b Placed<'a>>> =
        lines.first().map(|line| vec![line]).into_iter().collect();
    // The columns that the last row has a number in.
    let mut numbers = lines.first().map(Placed::numbers).unwrap_or_default();
    for (k, pair) in lines.windows(2).enumerate() {
        let (upper, lower, gap) = (&pair[0], &pair[1], gaps[k]);
        let Some(row) = out.last_mut().filter(|row| looks.take(row.len())) else {
            break;
        };
        let is_one = gap < 0.75 * size
            || gap < 1.6 * size && !is_ruled(upper, lower) && are_ruled_off[k]
            || are_parted && gap <= tight && goes_on(row, lower, columns.count(), by_words)
            || !begins_group(k) && is_wrapped(upper, lower, end_of_labels, size);
        // Two numbers of one column are two rows.
        let own = lower.numbers();
        if is_one && numbers.is_disjoint(&own) {
            row.push(lower);
            numbers.extend(own);
        } else {
            out.push(vec![lower]);
            numbers = own;
        }
    }
    out
}

/// Whether a line close below a row is one more of its lines, and does not
/// begin a row again: with a text in every column, or with a number or a code
/// under another one.
fn goes_on(row: &[&Placed<'_>], lower: &Placed<'_>, columns: usize, by_words: bool) -> bool {
    if by_words {
        // Words in every column go on as well.
        return !is_coded(row, lower, columns);
    }
    let own: BTreeSet<usize> = lower.columns().collect();
    let begins_again = lower.texts.len() > 1
        && row
            .iter()
            .flat_map(|line| line.columns())
            .all(|column| own.contains(&column));
    let is_part = lower.texts.len() == 1 || row.last().is_some_and(|line| line.texts.len() == 1);
    !begins_again && is_part && !is_coded(row, lower, columns)
}

/// The most letters of a code.
const LONGEST_CODE: usize = 8;

/// Whether both have a text in the first column, and the row's is a number or
/// a code.
fn is_coded(row: &[&Placed<'_>], lower: &Placed<'_>, columns: usize) -> bool {
    let Some(key) = row.iter().flat_map(|line| line.labels()).next() else {
        return false;
    };
    let is_code = columns > 2
        && key.text.contains(|c: char| c.is_ascii_digit())
        && key.text.chars().count() <= LONGEST_CODE;
    lower.labels().next().is_some() && (key.is_number || is_code)
}

/// The fewest letters of a label that can fill its column.
const FILLING_LABEL: usize = 12;

/// Whether the label of one line goes on in the next.
fn is_wrapped(upper: &Placed<'_>, lower: &Placed<'_>, end: f64, size: f64) -> bool {
    let (Some(label), Some(next)) = (upper.labels().last(), lower.labels().next()) else {
        return false;
    };
    let both_have_values = upper.texts.len() > 1 && lower.texts.len() > 1;
    let left = upper
        .labels()
        .map(|text| text.left)
        .fold(f64::MAX, f64::min);
    if both_have_values
        || upper.base - lower.base > 1.45 * size
        || label.text.ends_with(':')
        || upper.goes_over_values()
        || next.left < left - 0.5 * size
        || !label.has_style_of(next)
    {
        return false;
    }
    if next.text.starts_with(char::is_lowercase) {
        return true;
    }
    let is_short = label.text.chars().count() < FILLING_LABEL;
    if is_short || upper.texts.len() == 1 && lower.texts.len() == 1 {
        return false;
    }
    // Its first word had no place behind the label.
    let word = next
        .text
        .split(' ')
        .next()
        .unwrap_or_default()
        .chars()
        .count();
    let letter = next.width() / next.text.chars().count().max(1) as f64;
    label.right + letter * (word + 1) as f64 > end
}

/// Puts the texts of a row into cells.
pub(super) fn put_row(cells: &mut Vec<Cell>, row: usize, lines: &[&Placed<'_>], looks: &Looks) {
    let mut texts: Vec<(Span, Vec<&Segment>)> = Vec::new();
    for (span, own) in lines.iter().flat_map(|line| &line.texts) {
        if !looks.take(texts.len()) {
            return;
        }
        match texts.iter_mut().find(|(other, _)| other == span) {
            Some((_, texts)) => texts.extend(own),
            None => texts.push((*span, own.clone())),
        }
    }
    texts.sort_by_key(|(span, _)| span.count());
    let first = cells.len();
    for (span, texts) in texts {
        if !looks.take(span.count() * (cells.len() - first)) {
            return;
        }
        let runs = texts.iter().flat_map(|text| &text.runs).cloned();
        let is_taken = |column: usize| cells[first..].iter().any(|cell| cell.columns.has(column));
        let free: Vec<usize> = span.all().filter(|&column| !is_taken(column)).collect();
        let Some(&start) = free.first() else {
            if let Some(cell) = cells[first..]
                .iter_mut()
                .find(|cell| cell.columns.has(span.first))
            {
                cell.runs.extend(runs);
            }
            continue;
        };
        let next = free
            .iter()
            .enumerate()
            .take_while(|&(k, &column)| column == start + k)
            .count();
        cells.push(Cell::new(
            Span::one(row),
            Span::new(start, start + next - 1),
            runs.collect(),
        ));
    }
}

/// The cells of a table with `rows` and `columns`, one in each place: an empty
/// one where there is none, and what stands in a place that another cell has
/// goes into that one.
pub(super) fn one_in_each_place(cells: Vec<Cell>, rows: usize, columns: usize) -> Vec<Cell> {
    let mut held_by = vec![None; rows * columns];
    let mut out: Vec<Cell> = Vec::with_capacity(cells.len());
    for cell in cells {
        let places = || {
            let across = cell.columns;
            cell.rows
                .all()
                .flat_map(move |row| across.all().map(move |column| row * columns + column))
        };
        if let Some(other) = places().find_map(|place| held_by[place]) {
            let other: &mut Cell = &mut out[other];
            other.runs.extend(cell.runs);
            continue;
        }
        for place in places() {
            held_by[place] = Some(out.len());
        }
        out.push(cell);
    }
    let free = held_by
        .iter()
        .enumerate()
        .filter(|(_, holder)| holder.is_none());
    out.extend(free.map(|(place, _)| {
        Cell::new(
            Span::one(place / columns),
            Span::one(place % columns),
            Vec::new(),
        )
    }));
    out
}

#[cfg(test)]
mod tests;
