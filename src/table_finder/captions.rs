// SPDX-License-Identifier: Apache-2.0

//! What the captions of a page say of what stands beside them: the table
//! that one is said of goes from the first of the rules beside it to the
//! last, and what stands over the caption of a figure is none.

use std::rc::Rc;

use super::looks::Looks;
use super::runs::{Run, by, lines_of, median};
use super::segments::{Segment, segments};
use super::{Area, Page, Rule};

/// What a caption is said of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
    Table,
    Figure,
    Listing,
}

/// The words that the captions of tables, of figures and of programs begin
/// with.
const OF_TABLES: [&str; 9] = [
    "table",
    "tab",
    "tbl",
    "tabelle",
    "tableau",
    "tabla",
    "tabela",
    "tabella",
    "таблица",
];
const OF_FIGURES: [&str; 7] = [
    "figure",
    "fig",
    "abbildung",
    "abb",
    "figura",
    "рис",
    "рисунок",
];
const OF_LISTINGS: [&str; 5] = [
    "algorithm",
    "algorithmus",
    "algorithme",
    "algoritmo",
    "listing",
];

/// A caption: where its first line is, and how far it goes down.
struct Caption {
    subject: Subject,
    /// Whether what follows the number tells it from running text that begins
    /// with the same words: `Figure 3: ...`, and not `Figure 3 shows ...`.
    is_sure: bool,
    /// The baseline of its first line.
    base: f64,
    left: f64,
    right: f64,
    /// Its font size.
    size: f64,
    /// Its lines, when nothing but running text is in them.
    lines: Vec<Written>,
}

/// A line of running text: its baseline and its ends.
#[derive(Clone, Copy, Debug)]
struct Written {
    base: f64,
    left: f64,
    right: f64,
}

/// What a text is the caption of, and whether that is sure: `Table 2: ...`,
/// `Fig. 3 ...`, `TABLE IV`.
fn subject_of(text: &str) -> Option<(Subject, bool)> {
    let text = text.trim_start();
    let rest = text.trim_start_matches(char::is_alphabetic);
    let word = text[..text.len() - rest.len()].to_lowercase();
    let subject = if OF_TABLES.contains(&word.as_str()) {
        Subject::Table
    } else if OF_FIGURES.contains(&word.as_str()) {
        Subject::Figure
    } else if OF_LISTINGS.contains(&word.as_str()) {
        Subject::Listing
    } else {
        return None;
    };
    let rest = rest.strip_prefix('.').unwrap_or(rest).trim_start();
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '-'))
        .unwrap_or(rest.len());
    let number = rest[..end].trim_end_matches(['.', '-']);
    let is_roman = !number.is_empty() && number.chars().all(|c| matches!(c, 'I' | 'V' | 'X'));
    let has_digit = number.contains(|c: char| c.is_ascii_digit());
    let letters = number.chars().filter(|c| c.is_alphabetic()).count();
    let behind = &rest[number.len()..];
    let is_sure =
        behind.trim_start().is_empty() || behind.trim_start().starts_with([':', '.', '|']);
    (is_roman || has_digit && letters <= 2).then_some((subject, is_sure))
}

/// A line of text and its baseline.
struct TextLine {
    base: f64,
    size: f64,
    texts: Vec<Segment>,
}

impl TextLine {
    /// What stands together in it as running text does.
    fn written(&self) -> impl Iterator<Item = Written> {
        let is_near = |a: &Segment, b: &Segment| b.left - a.right < 1.7 * self.size;
        self.texts.chunk_by(is_near).map(|part| Written {
            base: self.base,
            left: part[0].left,
            right: part[part.len() - 1].right,
        })
    }

    /// Its texts between two places.
    fn within(&self, left: f64, right: f64) -> impl Iterator<Item = &Segment> {
        self.texts
            .iter()
            .filter(move |text| left - 2.0 <= text.middle() && text.middle() <= right + 2.0)
    }
}

/// The lines of a page from the top down.
fn text_lines(page: &Page) -> Vec<TextLine> {
    lines_of(&page.runs)
        .iter()
        .filter_map(|line| {
            let size = median(line.runs.iter().map(|run| run.size))?;
            Some(TextLine {
                base: line.base,
                size,
                texts: segments(&line.runs, size),
            })
        })
        .collect()
}

fn captions_of(lines: &[TextLine], rules: &[Rule], looks: &Looks) -> Vec<Caption> {
    let mut out = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        for (k, text) in line.texts.iter().enumerate() {
            // The number may stand apart from the word.
            let next = line
                .texts
                .get(k + 1)
                .filter(|next| next.left - text.right < 1.5 * line.size);
            let both = next.map(|next| format!("{} {}", text.text, next.text));
            let Some((subject, is_sure)) = subject_of(both.as_deref().unwrap_or(&text.text)) else {
                continue;
            };
            if !looks.take(line.texts.len()) {
                return Vec::new();
            }
            let right = next.map_or(text.right, |next| next.right);
            let (base, left, size) = (line.base, text.left, line.size);
            let own = line
                .written()
                .find(|part| part.left == left)
                .filter(|_| is_sure);
            let lines = own.map(|own| lines_from(own, size, &lines[number + 1..], rules, looks));
            let lines = lines.unwrap_or_default();
            out.push(Caption {
                subject,
                is_sure,
                base,
                left,
                right,
                size,
                lines,
            });
        }
    }
    out
}

/// The lines of a text that begins with one: those `below` it that are close
/// to each other, with no rule between them, and each but the last as long as
/// the first.
fn lines_from(
    first: Written,
    size: f64,
    below: &[TextLine],
    rules: &[Rule],
    looks: &Looks,
) -> Vec<Written> {
    let mut own = vec![first];
    let mut last = first;
    for line in below {
        if last.base - line.base > 1.45 * size || !looks.take(line.texts.len() + rules.len()) {
            break;
        }
        let is_within =
            |part: &Written| first.left - size <= part.left && part.right <= first.right + size;
        let Some(part) = line.written().find(is_within) else {
            continue;
        };
        let is_ruled = rules.iter().any(|rule| {
            part.base < rule.y && rule.y < last.base && rule.shared(part.left, part.right) > 0.0
        });
        let goes_on = last.right > first.left + 0.8 * (first.right - first.left);
        if is_ruled || !goes_on || (line.size - size).abs() > 0.1 * size {
            break;
        }
        own.push(part);
        last = part;
    }
    own
}

/// The level rules of a page from the top down, those that are drawn in
/// pieces beside each other as one.
fn whole_rules(rules: &[Rule]) -> Vec<Rule> {
    let mut rules = rules.to_vec();
    rules.sort_by(|a, b| by(b.y, a.y));
    let mut out: Vec<Rule> = Vec::new();
    for level in rules.chunk_by_mut(|a, b| a.y - b.y < 1.0) {
        level.sort_by(|a, b| by(a.left, b.left));
        let first = out.len();
        for rule in level.iter() {
            match out[first..].last_mut() {
                Some(last) if rule.left <= last.right + 4.0 => {
                    last.right = last.right.max(rule.right)
                }
                _ => out.push(*rule),
            }
        }
    }
    out
}

/// How far the ends of two rules may be from each other that bound one
/// table.
const SAME_END: f64 = 3.0;

/// How many lines a caption has at most before the table begins.
const LINES_OF_CAPTION: f64 = 8.0;

/// How far below its baseline a line has the rule under its words, in units
/// of its size.
const UNDERLINE: f64 = 0.25;

/// The least space between the last rule of a table and the first one of the
/// next. The two of a double rule are closer.
const LEAST_GAP: f64 = 3.5;

/// The captions of a page, and its lines.
pub(super) struct Captions {
    all: Vec<Caption>,
    lines: Vec<TextLine>,
    /// How many texts the lines have.
    texts: usize,
    looks: Rc<Looks>,
}

impl Captions {
    pub(super) fn of(page: &Page) -> Self {
        let lines = text_lines(page);
        Self {
            all: captions_of(&lines, &page.rules, &page.looks),
            texts: lines.iter().map(|line| line.texts.len()).sum(),
            lines,
            looks: Rc::clone(&page.looks),
        }
    }

    /// The page without its captions.
    pub(super) fn left_out_of(&self, page: &Page) -> Page {
        let lines: usize = self.all.iter().map(|caption| caption.lines.len()).sum();
        let is_left =
            |run: &&Rc<Run>| self.looks.take(lines) && !self.has(run.y, run.x, run.right());
        Page {
            runs: page.runs.iter().filter(is_left).cloned().collect(),
            ..page.clone()
        }
    }

    /// Whether something on a baseline, between two places, is in a caption.
    fn has(&self, base: f64, left: f64, right: f64) -> bool {
        self.all
            .iter()
            .flat_map(|caption| &caption.lines)
            .any(|line| {
                (line.base - base).abs() < 1.0
                    && line.left - 1.0 <= left
                    && right <= line.right + 1.0
            })
    }

    /// Whether what is in an area is a figure: the caption of one is right
    /// below it, and none of a table right above it.
    pub(super) fn is_figure(&self, area: &Area) -> bool {
        if !self
            .looks
            .take(self.texts + 2 * LINES_BEFORE_CAPTION * self.all.len())
        {
            return false;
        }
        let is_beside = |line: &&TextLine| {
            line.texts
                .iter()
                .any(|text| text.shared(area.left, area.right) > 0.0)
        };
        let has = |line: &TextLine, subject: Subject| {
            self.all.iter().any(|caption| {
                let is_of =
                    caption.subject == subject && (caption.is_sure || subject == Subject::Table);
                is_of
                    && caption.base == line.base
                    && caption.left < area.right
                    && caption.right > area.left
            })
        };
        let below = self
            .lines
            .iter()
            .filter(|line| line.base < area.bottom)
            .filter(is_beside);
        let above = self
            .lines
            .iter()
            .rev()
            .filter(|line| line.base > area.top)
            .filter(is_beside);
        let near = |line: &&TextLine| area.bottom - line.base < 6.0 * line.size;
        below
            .take(LINES_BEFORE_CAPTION)
            .filter(near)
            .any(|line| has(line, Subject::Figure))
            && !above
                .take(LINES_BEFORE_CAPTION)
                .any(|line| has(line, Subject::Table))
    }
}

/// Where the programs are that have a caption over a rule, down to the next
/// rule with the same ends.
pub(super) fn listings(page: &Page, captions: &Captions) -> Vec<Area> {
    let rules = whole_rules(&page.rules);
    let of_programs = captions
        .all
        .iter()
        .filter(|caption| caption.subject == Subject::Listing);
    of_programs
        .filter(|_| page.looks.take(2 * rules.len()))
        .filter_map(|caption| {
            let is_under = |rule: &&Rule| {
                (0.0..1.5 * caption.size).contains(&(caption.base - rule.y))
                    && rule.shared(caption.left, caption.right) > 0.0
            };
            let first = rules.iter().find(is_under)?;
            let last = rules
                .iter()
                .find(|rule| rule.y < first.y && have_same_ends(rule, first))?;
            Some(Area {
                left: first.left,
                bottom: last.y,
                right: first.right,
                top: caption.base,
            })
        })
        .collect()
}

/// How many lines may stand between a figure and its caption, that is said to
/// be right below it: the names of an axis, or of the parts of the figure.
const LINES_BEFORE_CAPTION: usize = 3;

/// Where the tables are that have a caption, as far as level rules of one
/// width bound them.
pub(super) fn frames(page: &Page, captions: &Captions) -> Vec<Area> {
    let Captions {
        all,
        lines,
        texts,
        looks,
    } = captions;
    let rules = whole_rules(&page.rules);
    let uprights = uprights_of(page);
    let mut out: Vec<Area> = Vec::new();
    // Those with rules on one side only come first: a table has one caption,
    // and what one of them is said of is not there for another.
    let of_tables = || {
        all.iter()
            .filter(|caption| caption.subject == Subject::Table)
    };
    let (sure, others): (Vec<&Caption>, Vec<&Caption>) = of_tables().partition(|caption| {
        nearest_rules(caption, &rules, &[], looks)
            .iter()
            .flatten()
            .count()
            == 1
    });
    for caption in sure.into_iter().chain(others) {
        if !looks.take(texts + all.len() + rules.len()) {
            break;
        }
        let Some((rules, side)) = rules_of(caption, all, &rules, lines, &out, looks) else {
            continue;
        };
        let spaces: Vec<Space> = rules
            .windows(2)
            .filter(|_| looks.take(lines.len() + uprights.len()))
            .map(|pair| Space::between(&pair[0], &pair[1], lines, &uprights))
            .collect();
        for frame in frames_in(&spaces, side, looks) {
            if looks.take(*texts) && !goes_on_outside(&frame, lines) {
                out.push(frame);
            }
        }
    }
    out
}

/// Where the table of a caption is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Above,
    Below,
}

/// The nearest rule below a caption and the nearest one above it that can be
/// the first or the last of its table, unless it is in one of the areas that
/// are `taken`.
fn nearest_rules<'r>(
    caption: &Caption,
    rules: &'r [Rule],
    taken: &[Area],
    looks: &Looks,
) -> [Option<&'r Rule>; 2] {
    if !looks.take(2 * (rules.len() + taken.len())) {
        return [None, None];
    }
    let size = caption.size;
    let is_beside = |rule: &&Rule| rule.shared(caption.left, caption.right) > 0.0;
    let has_other = |rule: &&Rule, is_there: &dyn Fn(f64) -> bool| {
        looks.take(rules.len())
            && rules
                .iter()
                .any(|other| is_there(other.y) && have_same_ends(rule, other))
    };
    let is_below = |rule: &&Rule| {
        (UNDERLINE * size..LINES_OF_CAPTION * 1.3 * size).contains(&(caption.base - rule.y))
            && has_other(rule, &|y| y < rule.y)
    };
    let is_above = |rule: &&Rule| {
        (0.0..3.0 * size).contains(&(rule.y - caption.base)) && has_other(rule, &|y| y > rule.y)
    };
    let is_free = |rule: &&Rule| {
        !taken.iter().any(|area| {
            (area.bottom - 1.0..=area.top + 1.0).contains(&rule.y)
                && rule.shared(area.left, area.right) > 0.0
        })
    };
    let below = rules
        .iter()
        .filter(is_beside)
        .find(is_below)
        .filter(is_free);
    let above = rules
        .iter()
        .filter(is_beside)
        .rfind(is_above)
        .filter(is_free);
    [below, above]
}

/// The rules that a caption has beside it, from the top down: those with the
/// ends of the nearest one, up to the next caption.
fn rules_of(
    caption: &Caption,
    captions: &[Caption],
    rules: &[Rule],
    lines: &[TextLine],
    taken: &[Area],
    looks: &Looks,
) -> Option<(Vec<Rule>, Side)> {
    let [below, above] = nearest_rules(caption, rules, taken, looks);
    // The nearer one is a rule of the table: the other one is of what comes
    // next, or before.
    let space_below = below.map(|rule| {
        let is_over = |line: &&TextLine| {
            line.base > rule.y && line.within(rule.left, rule.right).next().is_some()
        };
        let last = lines
            .iter()
            .rfind(is_over)
            .map_or(caption.base, |line| line.base);
        last.min(caption.base) - rule.y
    });
    let space_above = above.map(|rule| rule.y - caption.base - 0.7 * caption.size);
    let side = match (space_below, space_above) {
        (Some(below), Some(above)) if above < below => Side::Above,
        (Some(_), _) => Side::Below,
        (None, _) => Side::Above,
    };
    let first = if side == Side::Below { below } else { above }?;
    // The next caption on that side is of another table.
    let others = || {
        let is_beside = |other: &&Caption| first.shared(other.left, other.right) > 0.0;
        captions.iter().filter(is_beside).map(|other| other.base)
    };
    let (floor, ceiling) = if side == Side::Below {
        (
            others()
                .filter(|&base| base < first.y)
                .fold(f64::MIN, f64::max),
            first.y,
        )
    } else {
        (
            first.y,
            others()
                .filter(|&base| base > first.y)
                .fold(f64::MAX, f64::min),
        )
    };
    let own = |rule: &&Rule| have_same_ends(rule, first) && floor <= rule.y && rule.y <= ceiling;
    Some((rules.iter().filter(own).copied().collect(), side))
}

fn have_same_ends(a: &Rule, b: &Rule) -> bool {
    (a.left - b.left).abs() <= SAME_END && (a.right - b.right).abs() <= SAME_END
}

/// An upright line of the page, or a side of a box.
struct Upright {
    x: f64,
    bottom: f64,
    top: f64,
}

fn uprights_of(page: &Page) -> Vec<Upright> {
    let lines = page
        .lines
        .iter()
        .filter(|line| (line.x1 - line.x2).abs() < 1.0)
        .map(|line| Upright {
            x: (line.x1 + line.x2) / 2.0,
            bottom: line.y1.min(line.y2),
            top: line.y1.max(line.y2),
        });
    let sides = page.boxes.iter().flat_map(|shade| {
        let area = shade.area();
        [area.left, area.right].map(|x| Upright {
            x,
            bottom: area.bottom,
            top: area.top,
        })
    });
    lines
        .chain(sides)
        .filter(|upright| upright.top - upright.bottom > 2.0)
        .collect()
}

/// What is between two rules of one width that follow each other.
struct Space {
    area: Area,
    /// Its lines from the top down, each with its texts.
    lines: Vec<Vec<Segment>>,
    /// Whether an upright line goes through it.
    is_crossed: bool,
    /// Whether one does at its left or its right end.
    has_side: bool,
}

impl Space {
    fn between(upper: &Rule, lower: &Rule, lines: &[TextLine], uprights: &[Upright]) -> Self {
        let area = Area {
            left: upper.left,
            bottom: lower.y,
            right: upper.right,
            top: upper.y,
        };
        let lines = lines
            .iter()
            .filter(|line| area.bottom < line.base && line.base < area.top)
            .map(|line| {
                line.within(area.left, area.right)
                    .cloned()
                    .collect::<Vec<Segment>>()
            })
            .filter(|texts| !texts.is_empty())
            .collect();
        let through = |upright: &&Upright| {
            upright.top.min(area.top) - upright.bottom.max(area.bottom) > 0.6 * area.height()
        };
        let is_side =
            |x: f64| (x - area.left).abs() <= SAME_END || (x - area.right).abs() <= SAME_END;
        let is_within = |x: f64| area.left - SAME_END <= x && x <= area.right + SAME_END;
        Self {
            is_crossed: uprights
                .iter()
                .filter(through)
                .any(|upright| is_within(upright.x)),
            has_side: uprights
                .iter()
                .filter(through)
                .any(|upright| is_side(upright.x)),
            area,
            lines,
        }
    }

    /// Whether running text is in it, and not rows.
    fn has_running_text(&self) -> bool {
        // A line of it goes over the page, or over each of its two columns.
        let is_running = |texts: &&Vec<Segment>| {
            let has_words = match &texts[..] {
                [text] => text.count_words() >= 6,
                [left, right] => left.count_words().min(right.count_words()) >= 4,
                _ => false,
            };
            has_words && texts[texts.len() - 1].right - texts[0].left > 0.6 * self.area.width()
        };
        let running = self.lines.iter().filter(is_running).count();
        running >= 2 && 2 * running > self.lines.len()
    }

    /// Whether it lies between two tables: nothing is in it, neither a text
    /// nor a line.
    fn is_gap(&self) -> bool {
        self.lines.is_empty() && !self.is_crossed && self.area.height() >= LEAST_GAP
    }

    /// Whether one text is all that it holds.
    fn is_title(&self) -> bool {
        matches!(&self.lines[..], [texts] if texts.len() == 1)
    }
}

/// The names of the columns, when a table begins with these spaces.
fn names_of(spaces: &[Space]) -> Vec<&str> {
    let names = spaces
        .iter()
        .flat_map(|space| &space.lines)
        .find(|texts| texts.len() >= 2);
    names
        .into_iter()
        .flatten()
        .map(|text| text.text.as_str())
        .collect()
}

/// The frames of a caption's table, out of all the spaces beside it: the part
/// that is next to the caption, and what has the same names again.
fn frames_in(spaces: &[Space], side: Side, looks: &Looks) -> Vec<Area> {
    let has_side = |space: Option<&Space>| space.is_some_and(|space| space.has_side);
    let is_between = |k: usize| {
        let space = &spaces[k];
        // A text between two boxes is in none of them.
        let is_outside = !space.is_crossed
            && has_side(spaces.get(k + 1))
            && k > 0
            && has_side(spaces.get(k - 1));
        space.has_running_text() || space.is_gap() || is_outside
    };
    let mut parts: Vec<&[Space]> = Vec::new();
    let mut first = 0;
    for k in 0..=spaces.len() {
        // A title of the lower part has the names again below it.
        let has_names_again = |k: usize| {
            spaces[k].is_title() && looks.take(spaces.len()) && {
                let names = names_of(&spaces[first..k]);
                names.len() >= 2 && names_of(&spaces[k + 1..]) == names
            }
        };
        if k == spaces.len() || is_between(k) || has_names_again(k) {
            if first < k {
                parts.push(&spaces[first..k]);
            }
            first = k + 1;
        }
    }
    let nearest = if side == Side::Below {
        parts.first()
    } else {
        parts.last()
    };
    let names = nearest.map(|part| names_of(part)).unwrap_or_default();
    let is_nearest = |part: &[Space]| nearest.is_some_and(|nearest| std::ptr::eq(*nearest, part));
    let is_table = |part: &&[Space]| {
        let rows = part
            .iter()
            .flat_map(|space| &space.lines)
            .filter(|texts| texts.len() >= 2);
        rows.count() >= 2 && (is_nearest(part) || names.len() >= 2 && names_of(part) == names)
    };
    parts
        .iter()
        .copied()
        .filter(is_table)
        .map(|part| Area {
            bottom: part[part.len() - 1].area.bottom,
            ..part[0].area
        })
        .collect()
}

/// Whether a table has more rows than those in a frame: names over it, or
/// values under it.
fn goes_on_outside(frame: &Area, lines: &[TextLine]) -> bool {
    let texts = |line: &TextLine| {
        line.within(frame.left, frame.right)
            .cloned()
            .collect::<Vec<_>>()
    };
    let count_numbers = |texts: &[Segment]| texts.iter().filter(|text| text.is_number).count();
    let over = lines.iter().rfind(|line| line.base > frame.top);
    let first = lines.iter().find(|line| line.base < frame.top);
    let is_named_above = over.zip(first).is_some_and(|(over, first)| {
        let (names, row) = (texts(over), texts(first));
        over.base - frame.top < 1.5 * over.size
            && names.len() >= 2
            && count_numbers(&names) == 0
            && 2 * count_numbers(&row) > row.len()
    });
    let under = lines.iter().find(|line| line.base < frame.bottom);
    let has_values_below = under.is_some_and(|line| {
        let row = texts(line);
        frame.bottom - line.base < 1.5 * line.size && row.len() >= 2 && count_numbers(&row) > 0
    });
    is_named_above || has_values_below
}

#[cfg(test)]
mod tests;
