// SPDX-License-Identifier: Apache-2.0

//! Tables without lines: the lines of text around a region that looks like a
//! table are cut into blocks, and a block with enough lines of several texts
//! is read as one ([`super::by_text`]).
//!
//! Prose ends a block, and so do a wide space and names that follow values.

use std::collections::{BTreeSet, VecDeque};

use super::above::has_names;
use super::by_text::{Hints, table_in};
use super::grid::{Cell, Grid};
use super::join::repeats_names;
use super::judge;
use super::looks::{Looks, READING};
use super::runs::{by, lines_of, median};
use super::segments::{Segment, segments};
use super::values::{is_number, is_year};
use super::{Area, Page, Region};

/// What a line of text looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A label with values beside it.
    Values,
    /// One value alone.
    Value,
    /// Prose.
    Prose,
    /// One text.
    Text,
    /// Several texts, most of them no values.
    Names,
}

/// A line of text.
struct Line {
    level: f64,
    size: f64,
    texts: Vec<Segment>,
    kind: Kind,
}

impl Line {
    fn left(&self) -> f64 {
        self.texts[0].left
    }

    fn right(&self) -> f64 {
        self.texts[self.texts.len() - 1].right
    }

    /// What it is within a zone this wide.
    fn kind_within(texts: &[Segment], size: f64, width: f64) -> Kind {
        let rest = if texts.len() > 1 { &texts[1..] } else { texts };
        let numbers = rest.iter().filter(|text| text.is_number).count();
        if texts.len() >= 2 && 2 * numbers >= rest.len() {
            Kind::Values
        } else if texts.len() == 1 && numbers == 1 {
            Kind::Value
        } else if is_running_text(texts, size, width) {
            Kind::Prose
        } else if texts.len() == 1 {
            Kind::Text
        } else {
            Kind::Names
        }
    }
}

/// Whether a line holds a row of words with no wider spaces than justified
/// text has.
fn is_running_text(texts: &[Segment], size: f64, width: f64) -> bool {
    texts
        .chunk_by(|a, b| b.left - a.right < 1.7 * size)
        .any(|part| {
            let words: usize = part.iter().map(Segment::count_words).sum();
            words >= 6 && part[part.len() - 1].right - part[0].left > 0.45 * width
        })
}

/// The lines of a page from the top down.
fn lines_on(page: &Page) -> Vec<Line> {
    lines_of(&page.runs)
        .iter()
        .filter_map(|line| {
            let size = median(line.runs.iter().map(|run| run.size))?;
            let texts = segments(&line.runs, size);
            (!texts.is_empty()).then_some(Line {
                level: line.level,
                size,
                texts,
                kind: Kind::Text,
            })
        })
        .collect()
}

/// A part of the page's breadth.
#[derive(Clone, Copy)]
struct Zone {
    left: f64,
    right: f64,
}

impl Zone {
    fn width(self) -> f64 {
        self.right - self.left
    }

    /// The lines within it.
    fn lines(self, lines: &[Line]) -> Vec<Line> {
        lines
            .iter()
            .filter_map(|line| {
                let is_within =
                    |text: &&Segment| (self.left - 2.0..=self.right + 2.0).contains(&text.middle());
                let texts: Vec<Segment> = line.texts.iter().filter(is_within).cloned().collect();
                let kind = Line::kind_within(&texts, line.size, self.width());
                (!texts.is_empty()).then_some(Line {
                    texts,
                    kind,
                    ..*line
                })
            })
            .collect()
    }
}

/// Whether two lines hold the same texts, as names do that come again.
fn are_same(a: &Line, b: &Line) -> bool {
    let is_known = |text: &&Segment| a.texts.iter().any(|other| other.text == text.text);
    let same = b.texts.iter().filter(is_known).count();
    a.texts.len() >= 2 && 5 * same >= 4 * a.texts.len().max(b.texts.len())
}

/// Corrects what a line looks like by the lines around it.
fn look_around(lines: &mut [Line], size: f64, zone: Zone) {
    // Long texts that begin where the columns of other lines begin are cells.
    let mut starts: Vec<f64> = Vec::new();
    let mut several = 0;
    for line in lines
        .iter()
        .filter(|line| matches!(line.kind, Kind::Values | Kind::Names))
    {
        starts.extend(line.texts.iter().map(|text| text.left));
        several += 1;
    }
    starts.sort_by(|a, b| by(*a, *b));
    let is_common = |x: f64| {
        let near = starts.partition_point(|&start| start <= x + 2.5)
            - starts.partition_point(|&start| start < x - 2.5);
        near as f64 >= (0.25 * f64::from(several)).max(3.0)
    };
    let is_set_in = |line: &Line| line.left() > zone.left + 0.1 * zone.width();
    for line in lines.iter_mut().filter(|line| line.kind == Kind::Prose) {
        if line.texts.len() >= 2 && line.texts.iter().all(|text| is_common(text.left)) {
            line.kind = Kind::Names;
        } else if line.texts.len() == 1 && is_set_in(line) && is_common(line.left()) {
            line.kind = Kind::Text;
        }
    }
    // Several texts close to each other are prose only beside more of it.
    for k in 0..lines.len() {
        if lines[k].kind != Kind::Prose || lines[k].texts.len() < 3 {
            continue;
        }
        let above = k.checked_sub(1).map(|above| lines[above].kind);
        let below = lines.get(k + 1).map(|line| line.kind);
        let is =
            |kind: Option<Kind>, one_of: &[Kind]| kind.is_some_and(|kind| one_of.contains(&kind));
        let of_table = [Kind::Values, Kind::Names];
        if !is(above, &[Kind::Prose])
            && !is(below, &[Kind::Prose])
            && (is(above, &of_table) || is(below, &of_table))
        {
            lines[k].kind = Kind::Names;
        }
    }
    // The last lines of a paragraph are prose too, however short.
    for k in 1..lines.len() {
        let (above, line) = (&lines[k - 1], &lines[k]);
        if above.kind == Kind::Prose
            && line.kind == Kind::Text
            && above.level - line.level <= 1.6 * size
            && (above.left() - line.left()).abs() < 0.6 * size
        {
            lines[k].kind = Kind::Prose;
        }
    }
    // A long line between rows of values is a label.
    for k in 0..lines.len() {
        let line = &lines[k];
        if line.kind != Kind::Prose || line.texts.len() > 1 || is_set_in(line) {
            continue;
        }
        let (above, below) = (
            &lines[k.saturating_sub(3)..k],
            &lines[k + 1..lines.len().min(k + 4)],
        );
        let has = |lines: &[Line], kind: Kind| lines.iter().any(|line| line.kind == kind);
        if has(above, Kind::Values)
            && has(below, Kind::Values)
            && !has(above, Kind::Prose)
            && !has(below, Kind::Prose)
        {
            lines[k].kind = Kind::Text;
        }
    }
}

/// Ranges of lines without prose, wide spaces, or names behind values.
fn blocks_of(lines: &[Line], size: f64, zone: Zone, looks: &Looks) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (k, line) in lines.iter().enumerate() {
        // Those of the block are looked at again for each more of it.
        if !looks.take(1 + k - start.unwrap_or(k)) {
            return Vec::new();
        }
        if line.kind == Kind::Prose || is_letter_of_index(lines, k) {
            out.extend(start.take().map(|start| start..k));
            continue;
        }
        if let Some(first) = start
            && is_far(&lines[first..=k], size)
        {
            out.push(first..k);
            start = None;
        }
        if let Some(first) = start
            && let Some(names) = names_again(lines, first, k, zone, looks)
        {
            out.push(first..names);
            start = Some(names);
        }
        start.get_or_insert(k);
    }
    out.extend(start.map(|start| start..lines.len()));
    out
}

/// Whether a line is the letter over the names of an index that begin with
/// it.
fn is_letter_of_index(lines: &[Line], k: usize) -> bool {
    let near = &lines[k.saturating_sub(3)..lines.len().min(k + 4)];
    let mut letters = lines[k].texts[0].text.chars();
    lines[k].texts.len() == 1
        && matches!((letters.next(), letters.next()), (Some(c), None) if c.is_alphabetic())
        && near
            .iter()
            .flat_map(|line| &line.texts)
            .any(|text| text.is_led)
}

/// Whether the last of some lines is further from the one above it than
/// lines of one block are.
fn is_far(lines: &[Line], size: f64) -> bool {
    let [block @ .., last] = lines else {
        return false;
    };
    let gaps = block
        .windows(2)
        .map(|pair| pair[0].level - pair[1].level)
        .filter(|&gap| gap > 1.0);
    let pitch = median(gaps).unwrap_or(1.3 * size).min(2.5 * size);
    let has_values = block.iter().any(|line| line.kind == Kind::Values);
    let far = if has_values { 2.7 } else { 3.2 };
    block
        .last()
        .is_some_and(|above| above.level - last.level > (2.3 * pitch).max(far * size))
}

/// Where the names begin that line `k` is the last line of, when it holds
/// names behind the values of the block that begins at `first`: those of the
/// block again, or texts or years over the columns of more values.
fn names_again(lines: &[Line], first: usize, k: usize, zone: Zone, looks: &Looks) -> Option<usize> {
    let line = &lines[k];
    if line.kind != Kind::Names {
        return None;
    }
    let is_values = |line: &Line| line.kind == Kind::Values;
    let block = &lines[first..k];
    let first_values = block.iter().position(is_values)?;
    let last_values = first + block.iter().rposition(is_values)?;
    let is_behind_label = |line: &Line| line.left() > zone.left + 0.12 * zone.width();
    let is_again = block[..first_values.min(3)].iter().any(|names| {
        names.kind == Kind::Names
            && looks.take(names.texts.len() * line.texts.len())
            && are_same(names, line)
    });
    let is_name = |text: &&Segment| text.text.chars().filter(|c| c.is_alphabetic()).count() >= 3;
    let are_names = line.texts.iter().filter(is_name).count() >= 2
        || line.texts.len() >= 2 && line.texts.iter().all(|text| is_year(&text.text));
    let is_over_values = is_behind_label(line)
        && are_names
        && lines[k + 1..lines.len().min(k + 6)].iter().any(is_values);
    if !is_again && !is_over_values {
        return None;
    }
    let is_of_it = |line: &Line| {
        line.kind == Kind::Names || line.kind == Kind::Text && (is_again || is_behind_label(line))
    };
    let above = lines[last_values + 1..k]
        .iter()
        .rev()
        .take_while(|line| is_of_it(line))
        .count();
    Some(k - above)
}

/// The region with what stands beside most of its lines, so that no column
/// of a table is left out.
fn with_sides(lines: &[Line], area: &Area, page_width: f64) -> Zone {
    let mut zone = Zone {
        left: area.left,
        right: area.right,
    };
    let lines: Vec<&Line> = lines
        .iter()
        .filter(|line| area.bottom <= line.level && line.level <= area.top)
        .collect();
    for _ in 0..8 {
        // The texts of each line, and which of them are within.
        let inside: Vec<(&[Segment], &[Segment], &[Segment])> = lines
            .iter()
            .filter_map(|line| {
                let is_within =
                    |text: &Segment| text.right > zone.left - 2.0 && text.left < zone.right + 2.0;
                let first = line.texts.iter().position(is_within)?;
                let end = line.texts.iter().rposition(is_within)? + 1;
                Some((
                    &line.texts[..first],
                    &line.texts[first..end],
                    &line.texts[end..],
                ))
            })
            .collect();
        if inside.len() < 2 {
            break;
        }
        let is_long =
            |text: &Segment| text.width() > 0.24 * page_width && text.text.chars().count() >= 18;
        let is_enough = |near: usize| near >= 2 && 2 * near >= inside.len();
        let mut wider = zone;
        let left: Vec<(&Segment, &[Segment])> = inside
            .iter()
            .filter_map(|(left, own, _)| Some((left.last()?, *own)))
            .collect();
        // A long text on the left is prose only when no numbers follow it.
        let prose = left
            .iter()
            .filter(|(text, own)| is_long(text) && !own.iter().any(|text| text.is_number))
            .count();
        if is_enough(left.len()) && 2 * prose <= left.len() {
            let edge = left
                .iter()
                .map(|(text, _)| text.left)
                .fold(f64::MAX, f64::min);
            if edge < zone.left - 1.0 {
                wider.left = edge;
            }
        }
        let right: Vec<&Segment> = inside
            .iter()
            .filter_map(|(_, _, right)| right.first())
            .collect();
        let prose = right.iter().filter(|text| is_long(text)).count();
        if is_enough(right.len()) && 2 * prose <= right.len() {
            let edge = right.iter().map(|text| text.right).fold(f64::MIN, f64::max);
            if edge > zone.right + 1.0 {
                wider.right = edge;
            }
        }
        if wider.left == zone.left && wider.right == zone.right {
            break;
        }
        zone = wider;
    }
    zone
}

/// The table within a frame that is said to hold one.
pub(super) fn framed_table(page: &Page, frame: &Area) -> Option<Grid> {
    let table = table_in(
        page,
        frame,
        Hints {
            grid: None,
            with_words: true,
        },
    )?;
    let size = table.size();
    let table = table.around_its_texts(size);
    table.is_good().then_some(table)
}

/// Takes the tables that the places of the texts show, in the regions that
/// may hold one and that none of the `known` tables is in. Of the grids
/// already `drawn` those that are a piece of such a table go.
pub(super) fn tables_by_text(
    page: &Page,
    regions: &[Region],
    known: &[Grid],
    drawn: &mut Vec<Grid>,
) -> Vec<Grid> {
    let looks = &*page.looks;
    let lines = lines_on(page);
    let texts: usize = lines.iter().map(|line| line.texts.len()).sum();
    let size = median(page.runs.iter().map(|run| run.size)).unwrap_or(10.0);
    let mut out: Vec<Grid> = known.to_vec();
    // Values with rules under them lack the labels beside them.
    let bare: Vec<(Area, Zone)> = drawn
        .iter()
        .filter_map(|grid| {
            let left = left_of_labels(grid, &lines, looks)?;
            Some((
                grid.area,
                Zone {
                    left,
                    right: grid.area.right,
                },
            ))
        })
        .collect();
    for (area, zone) in bare {
        if looks.take(READING * texts + drawn.len()) && drawn.iter().any(|grid| grid.area == area) {
            search(page, &lines, (&area, zone, size), drawn, &mut out);
        }
    }
    let mut regions: Vec<&Region> = regions.iter().collect();
    regions.sort_by(|a, b| by(b.places(), a.places()));
    for region in regions {
        // The texts are looked at for each table found before, to see which of
        // them are free, and up to eight times for what stands beside them.
        if !looks.take(drawn.len() + texts * (out.len() + READING)) {
            break;
        }
        let area = &region.area;
        let is_known = |grid: &Grid| area.shared(&grid.area) > 0.6 * area.size();
        let is_whole = |grid: &Grid| {
            is_known(grid) && looks.take(texts) && lines_beyond(&lines, area, &grid.area) < 2
        };
        if drawn.iter().any(is_whole) || out.iter().any(is_known) {
            continue;
        }
        // What stands in a table already found is not in another one.
        let free = free_of(&lines, &out);
        let Some(area) = rest_of(area, &lines, &free, size) else {
            continue;
        };
        let zone = with_sides(&free, &area, page.area.width());
        search(page, &free, (&area, zone, size), drawn, &mut out);
    }
    out.split_off(known.len())
}

/// How many lines of a region are over or under a grid in it.
fn lines_beyond(lines: &[Line], region: &Area, grid: &Area) -> usize {
    let is_beyond = |line: &&Line| {
        let has = |text: &Segment| region.has(text.middle(), line.level);
        (line.level < grid.bottom || line.level > grid.top) && line.texts.iter().any(has)
    };
    lines.iter().filter(is_beyond).count()
}

/// The lines without the texts that stand in some tables.
fn free_of(lines: &[Line], tables: &[Grid]) -> Vec<Line> {
    lines
        .iter()
        .filter_map(|line| {
            let is_free = |text: &&Segment| {
                !tables
                    .iter()
                    .any(|table| table.area.has(text.middle(), line.level))
            };
            let texts: Vec<Segment> = line.texts.iter().filter(is_free).cloned().collect();
            (!texts.is_empty()).then_some(Line { texts, ..*line })
        })
        .collect()
}

/// The part of an area that holds what is free of its lines.
fn rest_of(area: &Area, lines: &[Line], free: &[Line], size: f64) -> Option<Area> {
    let within = |lines: &[Line]| -> Vec<Area> {
        let is_in = |line: &&Line| area.bottom <= line.level && line.level <= area.top;
        let texts = lines.iter().filter(is_in).flat_map(|line| {
            line.texts
                .iter()
                .filter(|text| area.left <= text.middle() && text.middle() <= area.right)
                .map(|text| Area {
                    left: text.left,
                    bottom: line.level - 0.5 * size,
                    right: text.right,
                    top: line.level + 0.5 * size,
                })
        });
        texts.collect()
    };
    let rest = within(free);
    if rest.len() == within(lines).len() {
        return Some(*area);
    }
    rest.into_iter().reduce(|a, b| a.with(&b))
}

/// Looks for tables in one zone of the page, at the height of an area.
fn search(
    page: &Page,
    lines: &[Line],
    (area, zone, size): (&Area, Zone, f64),
    drawn: &mut Vec<Grid>,
    out: &mut Vec<Grid>,
) {
    let mut own = zone.lines(lines);
    look_around(&mut own, size, zone);
    let mut blocks = VecDeque::from(blocks_of(&own, size, zone, &page.looks));
    while let Some(mut block) = blocks.pop_front() {
        let within = |line: &&Line| area.bottom - 1.0 <= line.level && line.level <= area.top + 1.0;
        let mut found = table_of(page, &own[block.clone()], size, drawn, out);
        // Rows without names of their own go on with the table above.
        while let Some((table, _)) = &found
            && let Some(next) = blocks.front()
            && goes_on(&own, &block, next, size)
            && let Some(more) = table_of(page, &own[block.start..next.end], size, drawn, out)
            && more.0.count_columns() == table.count_columns()
        {
            block.end = next.end;
            found = Some(more);
            blocks.pop_front();
        }
        let Some((table, mut pieces)) = found else {
            for rest in without_drawn(&own, block, drawn, &page.looks)
                .into_iter()
                .rev()
            {
                blocks.push_front(rest);
            }
            continue;
        };
        if own[block].iter().filter(within).count() >= 2 {
            pieces.sort_unstable();
            for k in pieces.into_iter().rev() {
                drawn.remove(k);
            }
            out.push(table);
        }
    }
}

/// The lines of a block above and below the grids that are drawn in it, if
/// any are.
fn without_drawn(
    lines: &[Line],
    block: std::ops::Range<usize>,
    drawn: &[Grid],
    looks: &Looks,
) -> Vec<std::ops::Range<usize>> {
    let texts: usize = lines[block.clone()]
        .iter()
        .map(|line| line.texts.len())
        .sum();
    if !looks.take(drawn.len() * (1 + texts)) {
        return Vec::new();
    }
    let is_drawn = |line: &Line| {
        drawn.iter().any(|grid| {
            let area = &grid.area;
            area.bottom <= line.level
                && line.level <= area.top
                && line
                    .texts
                    .iter()
                    .any(|text| text.shared(area.left, area.right) > 0.0)
        })
    };
    let mut start = block.start;
    let mut out = Vec::new();
    for part in lines[block.clone()].chunk_by(|a, b| is_drawn(a) == is_drawn(b)) {
        let end = start + part.len();
        if !is_drawn(&part[0]) {
            out.push(start..end);
        }
        start = end;
    }
    let has_values = |part: &std::ops::Range<usize>| {
        lines[part.clone()]
            .iter()
            .filter(|line| line.kind == Kind::Values)
            .count()
            >= 2
    };
    out.retain(|part| *part != block && has_values(part));
    out
}

/// How far below a table more of its rows may stand, in font sizes.
const FAR_ON: f64 = 6.0;

/// Whether a block that stands further below another one than its rows do has
/// no names of its own, so that those above are said of it as well.
fn goes_on(
    lines: &[Line],
    block: &std::ops::Range<usize>,
    next: &std::ops::Range<usize>,
    size: f64,
) -> bool {
    let names = lines[next.clone()]
        .iter()
        .take_while(|line| line.kind != Kind::Values);
    next.start == block.end
        && lines[block.end - 1].level - lines[next.start].level <= FAR_ON * size
        && names.clone().count() < next.len()
        && names.clone().all(|line| line.kind != Kind::Names)
}

/// The table that a block of lines is, and which of the grids already
/// `drawn` are pieces of it.
fn table_of(
    page: &Page,
    block: &[Line],
    size: f64,
    drawn: &[Grid],
    known: &[Grid],
) -> Option<(Grid, Vec<usize>)> {
    let looks = &*page.looks;
    if !looks.take(block.len() + drawn.len() + known.len()) {
        return None;
    }
    // Labels below the last values are not of it.
    let last = block
        .iter()
        .rposition(|line| line.texts.len() >= 2 || line.kind == Kind::Value)?;
    let block = &block[..=last];
    let area = Area {
        left: block.iter().map(Line::left).fold(f64::MAX, f64::min) - 1.0,
        bottom: block[last].level - 0.6 * size,
        right: block.iter().map(Line::right).fold(f64::MIN, f64::max) + 1.0,
        top: block[0].level + 0.7 * size,
    };
    let is_over = |grid: &Grid| area.shared(&grid.area) > 0.2 * area.size().min(grid.area.size());
    if known.iter().any(is_over) {
        return None;
    }
    // A small drawn grid within a bigger table is a piece of it, and so are
    // several that the names of the first are said of.
    let mut pieces: Vec<usize> = (0..drawn.len()).filter(|&k| is_over(&drawn[k])).collect();
    pieces.sort_by(|&a, &b| by(drawn[b].area.top, drawn[a].area.top));
    let reading: usize = pieces.iter().map(|&k| drawn[k].reading()).sum();
    if !looks.take(reading + pieces.len() * block.len()) {
        return None;
    }
    let are_sections = pieces.len() >= 2
        && pieces
            .windows(2)
            .all(|pair| !repeats_names(&drawn[pair[0]], &drawn[pair[1]]));
    let is_held = |line: &&Line| {
        pieces
            .iter()
            .map(|&k| &drawn[k].area)
            .any(|piece| piece.bottom - 1.0 <= line.level && line.level <= piece.top + 1.0)
    };
    let is_small = |lines: &mut dyn Iterator<Item = &Line>| {
        let (held, others): (Vec<&Line>, Vec<&Line>) = lines.partition(is_held);
        3 * held.len() <= 2 * others.len()
    };
    let is_within = |&k: &usize| {
        let own = drawn[k].area_of_texts(size);
        area.shared(&own) >= 0.75 * own.size()
    };
    // Lines with one text may be titles and notes around a grid.
    let is_small = is_small(&mut block.iter())
        && (pieces.len() > 1 || is_small(&mut block.iter().filter(|line| line.texts.len() >= 2)));
    let are_values = !pieces.is_empty()
        && pieces
            .iter()
            .all(|&k| left_of_labels(&drawn[k], block, looks).is_some());
    // Lines are drawn for some rows of a table only, or some are shaded.
    let is_begun = !is_small && !are_values && pieces.len() == 1;
    if !is_small && !are_sections && !are_values && !is_begun || !pieces.iter().all(is_within) {
        return None;
    }
    // One below other values that has names is a table of its own.
    let is_named = |&k: &usize| {
        let mut above = block
            .iter()
            .take_while(|line| line.level > drawn[k].area.top);
        above.any(|line| line.kind == Kind::Values) && has_names(&drawn[k])
    };
    if (is_small || is_begun) && pieces.iter().any(is_named) {
        return None;
    }
    let table = table_in(
        page,
        &area,
        Hints {
            grid: None,
            with_words: true,
        },
    )?;
    let table = table.around_its_texts(size);
    let has = |piece: &Grid| {
        looks.take(piece.xs.len() * (table.xs.len() + table.cells.len()))
            && (has_lines_of(&table, piece) || has_columns_of(&table, piece))
            && (!is_begun || goes_on_beyond(&table, piece, block))
    };
    if !pieces.iter().all(|&k| has(&drawn[k])) || !table.is_good() {
        return None;
    }
    let is_table = looks.take(table.reading())
        && !judge::is_form(&table)
        && judge::is_text_table(&table)
        && !judge::is_drawing(&table, page);
    is_table.then_some((table, pieces))
}

/// Where the words begin that stand on the left of a grid which holds nothing
/// but values, and say of what these are: short rules are often drawn under
/// the values alone.
fn left_of_labels(grid: &Grid, lines: &[Line], looks: &Looks) -> Option<f64> {
    if !looks.take(grid.reading() + lines.len()) {
        return None;
    }
    let names = grid.names.unwrap_or(0);
    let firsts: Vec<String> = grid
        .full()
        .filter(|cell| cell.rows.first >= names && cell.columns.first == 0)
        .map(Cell::text)
        .collect();
    if 5 * firsts.iter().filter(|text| has_word(text)).count() > firsts.len() {
        return None;
    }
    let area = &grid.area;
    let mut rows = 0;
    let mut labels: Vec<&Segment> = Vec::new();
    for line in lines
        .iter()
        .filter(|line| area.bottom <= line.level && line.level <= area.top)
    {
        looks.take(line.texts.len());
        if line
            .texts
            .iter()
            .any(|text| text.shared(area.left, area.right) > 0.0)
        {
            rows += 1;
            let before = line
                .texts
                .iter()
                .take_while(|text| text.middle() < area.left)
                .last();
            labels.extend(before.filter(|text| has_word(&text.text)));
        }
    }
    if 2 * labels.len() < rows.max(2) {
        return None;
    }
    // The lines of a column of text beside the table are all as long.
    let widest = labels.iter().map(|text| text.width()).fold(0.0, f64::max);
    let usual = median(labels.iter().map(|text| text.width()))?;
    let words: usize = labels.iter().map(|text| text.count_words()).sum();
    if labels.len() > 1 && usual > 0.8 * widest && words >= 5 * labels.len() {
        return None;
    }
    labels.iter().map(|text| text.left).reduce(f64::min)
}

/// Whether a text has a word in it.
fn has_word(text: &str) -> bool {
    !is_number(text) && text.chars().filter(|c| c.is_alphabetic()).count() >= 3
}

/// Whether a table has the rows and columns of a drawn grid as they are, and
/// two rows more which have no names of their own.
fn goes_on_beyond(table: &Grid, piece: &Grid, block: &[Line]) -> bool {
    let is_in = |level: f64| piece.area.bottom <= level && level <= piece.area.top;
    let more = block
        .iter()
        .filter(|line| line.texts.len() >= 2 && !is_in(line.level))
        .count();
    let has_values = block
        .iter()
        .any(|line| line.kind == Kind::Values && is_in(line.level));
    let has_names = block
        .iter()
        .any(|line| line.kind == Kind::Names && line.level < piece.area.bottom);
    // Its names may go on above the grid, so only the rows below them count.
    let names = table.ys[table.names.unwrap_or(0)];
    let count = |grid: &Grid| {
        let is_row = |cell: &&Cell| {
            cell.runs
                .iter()
                .all(|run| run.level() < names && is_in(run.level()))
        };
        let rows = grid.full().filter(is_row).map(|cell| cell.rows.first);
        rows.collect::<BTreeSet<usize>>().len()
    };
    more >= 2
        && !(has_values && has_names)
        && table.count_columns() >= piece.count_columns()
        && count(table) == count(piece)
}

/// Whether each text of a grid stands in the same column of a bigger table
/// with as many of them.
fn has_columns_of(table: &Grid, piece: &Grid) -> bool {
    let is_there = |cell: &Cell| {
        cell.ink().is_some_and(|(left, right)| {
            let middle = (left + right) / 2.0;
            table.xs[cell.columns.first] <= middle && middle <= table.xs[cell.columns.last + 1]
        })
    };
    table.count_columns() == piece.count_columns() && piece.full().all(is_there)
}

/// Whether the lines a grid has between its columns stand between columns of
/// a bigger table.
fn has_lines_of(table: &Grid, piece: &Grid) -> bool {
    let names = table.names.unwrap_or(0);
    piece.xs[1..piece.xs.len() - 1].iter().all(|&x| {
        let mut nearest = 0;
        for k in 1..table.xs.len() {
            if (table.xs[k] - x).abs() < (table.xs[nearest] - x).abs() {
                nearest = k;
            }
        }
        let values = || table.cells.iter().filter(|cell| cell.rows.first >= names);
        let ends: Vec<f64> = values()
            .filter(|cell| cell.columns.last < nearest)
            .flat_map(|cell| cell.runs.iter().map(|run| run.right()))
            .collect();
        let starts: Vec<f64> = values()
            .filter(|cell| cell.columns.first >= nearest)
            .flat_map(|cell| cell.runs.iter().map(|run| run.x))
            .collect();
        let over = ends.iter().filter(|&&end| end > x + 3.0).count();
        let before = starts.iter().filter(|&&start| start < x - 3.0).count();
        !ends.is_empty()
            && !starts.is_empty()
            && 20 * over <= ends.len()
            && 20 * before <= starts.len()
    })
}

#[cfg(test)]
mod tests;
