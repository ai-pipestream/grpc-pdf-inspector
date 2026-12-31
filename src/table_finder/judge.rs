// SPDX-License-Identifier: Apache-2.0

//! Whether a grid is a table: not the frame of a page, not boxes behind
//! words, not a diagram, a list or a form.

use std::collections::BTreeSet;

use super::grid::{Cell, Grid};
use super::looks::Looks;
use super::runs::{by, lines_of};
use super::values::{is_number, is_value};
use super::{Page, Shade};

/// What is counted in a grid.
struct Signs {
    /// Pairs of texts beside each other in a row.
    pairs: usize,
    /// How many of these pairs stand no further apart than two words do.
    near: usize,
    /// Rows with several texts.
    several: usize,
    /// Rows with a text.
    used: usize,
}

fn signs_of(grid: &Grid, looks: &Looks) -> Signs {
    let size = grid.size();
    let mut signs = Signs {
        pairs: 0,
        near: 0,
        several: 0,
        used: 0,
    };
    let (rows, columns) = (grid.count_rows(), grid.count_columns());
    let is_even = rows >= 4 && columns >= 3 && grid.cells.len() == rows * columns;
    let mut by_row: Vec<Vec<&Cell>> = vec![Vec::new(); grid.count_rows()];
    for cell in grid.full() {
        for row in cell.rows.all() {
            by_row[row].push(cell);
        }
    }
    for (row, own) in by_row.iter_mut().enumerate() {
        own.sort_by_key(|cell| cell.columns.first);
        signs.used += usize::from(!own.is_empty());
        signs.several += usize::from(own.len() >= 2);
        for pair in own.windows(2) {
            // Each pair counts once, however many rows it goes over.
            if row != pair[0].rows.first.max(pair[1].rows.first) {
                continue;
            }
            signs.pairs += 1;
            if !looks.take(pair[0].runs.len() * pair[1].runs.len()) {
                continue;
            }
            // A text too long for its cell comes near the next one as well.
            let wall = if is_even {
                grid.xs[pair[0].columns.last + 1] + 1.0
            } else {
                f64::MAX
            };
            let spaces = pair[0]
                .runs
                .iter()
                .filter(|a| a.right() <= wall)
                .flat_map(|a| {
                    pair[1]
                        .runs
                        .iter()
                        .filter(|b| (a.y - b.y).abs() < 0.4 * size)
                        .map(|b| b.x - a.right())
                });
            signs.near += usize::from(
                spaces
                    .reduce(f64::min)
                    .is_some_and(|space| space < 0.5 * size),
            );
        }
    }
    signs
}

/// How long the lines of a drawing are that are neither level nor upright,
/// as a share of the way around half of it.
const SLANTED: f64 = 0.1;

/// Whether a grid has nothing but values, and most of them stand in a box of
/// their own: the parts of the bars of a chart.
fn is_of_bars(grid: &Grid, page: &Page) -> bool {
    if grid.full().any(|cell| !is_value(&cell.text())) || !page.looks.take(page.boxes.len()) {
        return false;
    }
    let texts: Vec<(f64, f64)> = grid
        .full()
        .filter_map(|cell| {
            Some((
                (cell.ink()?.0 + cell.ink()?.1) / 2.0,
                cell.runs.first()?.level(),
            ))
        })
        .collect();
    let boxes = page
        .boxes
        .iter()
        .map(Shade::area)
        .filter(|area| area.common(&grid.area).is_some());
    let mut in_bars = BTreeSet::new();
    for area in boxes {
        if !page.looks.take(texts.len()) {
            return true;
        }
        let mut own = (0..texts.len()).filter(|&k| area.has(texts[k].0, texts[k].1));
        if let (Some(text), None) = (own.next(), own.next()) {
            in_bars.insert(text);
        }
    }
    5 * in_bars.len() >= 4 * texts.len()
}

/// Whether a grid is a chart, a map or another drawing: slanted lines go
/// through it, or its values stand in bars.
pub(super) fn is_drawing(grid: &Grid, page: &Page) -> bool {
    if !page.looks.take(page.lines.len()) || is_of_bars(grid, page) {
        return true;
    }
    let area = grid.area.grown(2.0);
    let slanted: Vec<f64> = page
        .lines
        .iter()
        .filter(|line| area.has((line.x1 + line.x2) / 2.0, (line.y1 + line.y2) / 2.0))
        .map(|line| (line.x1 - line.x2, line.y1 - line.y2))
        .filter(|(across, up)| across.abs() > 1.0 && up.abs() > 1.0)
        .map(|(across, up)| across.hypot(up))
        .collect();
    slanted.len() >= 2 && slanted.iter().sum::<f64>() >= SLANTED * (area.width() + area.height())
}

/// Whether a text of a grid has a word in it.
fn has_words(grid: &Grid) -> bool {
    grid.full().any(|cell| {
        let text = cell.text();
        !is_number(&text) && text.chars().filter(|c| c.is_alphabetic()).count() >= 3
    })
}

/// The texts of a page's frame are many and short when it is a table over
/// all of the page: at least so many, or so many of at most so many letters.
const MANY_TEXTS: usize = 100;
const SOME_TEXTS: usize = 24;
const SHORT_TEXT: usize = 40;

/// Whether a grid of drawn lines is a table.
pub(super) fn is_table(grid: &Grid, page: &Page) -> bool {
    if is_drawing(grid, page) || !has_words(grid) {
        return false;
    }
    let signs = signs_of(grid, &page.looks);
    let share = grid.area.width() / page.area.width();
    if signs.pairs < 3 && (signs.several < 2 || share < 0.55 && !says_what_it_holds(grid)) {
        // Hardly anything stands beside anything.
        return false;
    }
    if 2 * signs.near > signs.pairs {
        // Words with boxes behind them.
        return false;
    }
    let (rows, columns) = (grid.count_rows(), grid.count_columns());
    if 2 * signs.several < signs.used {
        // A frame around lines of text, or a table with most of its places
        // empty.
        let is_divided = 10 * grid.cells.len() >= 9 * rows * columns;
        if rows < 4 || columns < 3 || signs.several < 2 || !is_divided {
            return false;
        }
    }
    if grid.area.height() > 0.873 * page.area.height() {
        let texts: Vec<usize> = grid
            .full()
            .map(|cell| cell.text().chars().count())
            .collect();
        let letters: usize = texts.iter().sum();
        if texts.len() < SOME_TEXTS
            || texts.len() < MANY_TEXTS && letters > SHORT_TEXT * texts.len()
        {
            return false;
        }
    }
    share >= 0.615 || !is_uneven(grid)
}

/// Whether nearly every place of a grid has a text, which a drawing seldom
/// has: a table, whatever its caption calls it.
pub(super) fn is_full(grid: &Grid) -> bool {
    let texts = grid.full().count();
    let filled: usize = grid
        .full()
        .map(|cell| cell.rows.count() * cell.columns.count())
        .sum();
    texts >= 9 && 5 * filled >= 4 * grid.count_rows() * grid.count_columns()
}

/// Whether two rows of two texts say what they hold: names in bold over or
/// beside what they name, or labels with their values on the same side.
fn says_what_it_holds(grid: &Grid) -> bool {
    let full: Vec<&Cell> = grid.full().collect();
    if full.len() != 4 || grid.count_rows() != 2 || grid.count_columns() != 2 {
        return false;
    }
    let places: Vec<((usize, usize), &Cell)> = full
        .into_iter()
        .map(|cell| ((cell.rows.first, cell.columns.first), cell))
        .collect();
    let those = |is: &dyn Fn(&Cell) -> bool| -> Vec<(usize, usize)> {
        places
            .iter()
            .filter(|(_, cell)| is(cell))
            .map(|(place, _)| *place)
            .collect()
    };
    let bold = those(&|cell| cell.runs.iter().all(|run| run.bold));
    if bold == [(0, 0), (0, 1)] || bold == [(0, 0), (1, 0)] {
        return true;
    }
    let values = those(&|cell| is_value(&cell.text()));
    let words = places
        .iter()
        .filter(|(place, _)| !values.contains(place))
        .all(|(_, cell)| cell.text().chars().filter(|c| c.is_alphabetic()).count() >= 3);
    words && (values == [(0, 1), (1, 1)] || values == [(1, 1)] || values == [(1, 0), (1, 1)])
}

/// How many texts of a column stand under each other, by one side or by the
/// middle: the mean share over the columns with three texts and more.
fn evenness(grid: &Grid) -> f64 {
    let mut shares = Vec::new();
    for column in grid.by_column() {
        let own = column.into_iter().filter_map(Cell::ink);
        let own: Vec<[f64; 3]> = own
            .map(|(left, right)| [left, right, (left + right) / 2.0])
            .collect();
        if own.len() < 3 {
            continue;
        }
        let most =
            (0..3).map(|side| most_at_one_place(own.iter().map(|places| places[side]).collect()));
        shares.push(most.max().unwrap_or(0) as f64 / own.len() as f64);
    }
    if shares.is_empty() {
        0.0
    } else {
        shares.iter().sum::<f64>() / shares.len() as f64
    }
}

/// The most of some places that are close to one of them.
fn most_at_one_place(mut places: Vec<f64>) -> usize {
    const CLOSE: f64 = 1.5;
    places.sort_by(|a, b| by(*a, *b));
    let near = |place: &f64| {
        let first = places.partition_point(|other| *other < place - CLOSE);
        places.partition_point(|other| *other <= place + CLOSE) - first
    };
    places.iter().map(near).max().unwrap_or(0)
}

/// Whether a grid is the boxes of a drawing: many of them reach over several
/// places, and their texts do not stand in columns.
fn is_uneven(grid: &Grid) -> bool {
    let places = grid.count_rows() * grid.count_columns();
    if grid.cells.len() as f64 > 0.892 * places as f64 {
        return false;
    }
    let mut head = grid
        .cells
        .iter()
        .filter(|cell| cell.rows.first == 0)
        .flat_map(|cell| &cell.runs)
        .peekable();
    if head.peek().is_some() && head.all(|run| run.bold) {
        return false;
    }
    5 * grid.full().count() < 4 * grid.cells.len() || evenness(grid) <= 0.72
}

/// Whether a text is what stands before the lines of a list: a bullet, or a
/// letter or a number with a dot or a bracket.
fn is_mark(text: &str) -> bool {
    let letters = text.chars().count();
    let has_name = |text: &str| text.contains(char::is_alphanumeric);
    letters <= 3 && !text.chars().all(char::is_alphanumeric)
        || letters <= 5 && text.ends_with(['.', ')']) && has_name(text)
}

/// Whether a text has an e-mail address in it.
fn has_address(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        word.split_once('@')
            .is_some_and(|(_, host)| host.contains('.'))
    })
}

/// Whether e-mail addresses stand beside each other: the names of the authors
/// of a text over what is said of each.
fn has_authors(grid: &Grid) -> bool {
    let mut with_address = vec![0_usize; grid.count_rows()];
    for cell in grid.full().filter(|cell| has_address(&cell.text())) {
        with_address[cell.rows.first] += 1;
    }
    with_address.into_iter().any(|count| count >= 2)
}

/// Whether a grid is a list with a number before each of its lines, each one
/// more than the one before. Years with their amounts are none.
fn is_counted(grid: &Grid) -> bool {
    if grid.count_columns() != 2 {
        return false;
    }
    let (firsts, others): (Vec<&Cell>, Vec<&Cell>) =
        grid.full().partition(|cell| cell.columns.first == 0);
    let number = |cell: &&Cell| {
        let text = cell.text();
        let text = text.trim_end_matches(['.', ':', ')']);
        text.parse::<u32>().ok().filter(|number| *number < 1000)
    };
    let numbers: Vec<Option<u32>> = firsts.iter().map(number).collect();
    let goes_on = |pair: &&[Option<u32>]| matches!(pair, [Some(a), Some(b)] if a + 1 == *b);
    let steps = numbers.windows(2).filter(goes_on).count();
    let values = others.iter().filter(|cell| is_value(&cell.text())).count();
    numbers.len() >= 3
        && numbers[0].is_some()
        && 10 * steps >= 6 * (numbers.len() - 1)
        && 3 * values <= others.len()
}

/// The fewest words of a sentence.
const SENTENCE: usize = 5;

/// Whether the texts of a grid are sentences, from the first row on: lines of
/// text beside each other, with a number before each of them perhaps.
fn has_sentences(grid: &Grid) -> bool {
    let is_sentence =
        |text: &str| text.ends_with('.') && text.split_whitespace().count() >= SENTENCE;
    let words: Vec<(usize, bool)> = grid
        .full()
        .map(|cell| (cell.rows.first, cell.text()))
        .filter(|(_, text)| !is_value(text))
        .map(|(row, text)| (row, is_sentence(&text)))
        .collect();
    let sentences = words.iter().filter(|(_, is_sentence)| *is_sentence).count();
    let names = words
        .iter()
        .filter(|(row, is_sentence)| *row == 0 && !is_sentence)
        .count();
    names == 0 && sentences >= 6 && 10 * sentences >= 9 * words.len()
}

/// Whether texts that stand in rows and columns are a table: not a list with
/// its marks or its numbers, not the authors of a text, not sentences beside
/// each other, and not words here and there.
pub(super) fn is_text_table(grid: &Grid) -> bool {
    if has_authors(grid) || is_counted(grid) || has_sentences(grid) {
        return false;
    }
    let rows = grid.count_rows() as f64;
    let texts: Vec<(usize, String)> = grid
        .full()
        .map(|cell| (cell.columns.first, cell.text()))
        .collect();
    let full = texts.len() as f64;
    let firsts: Vec<&str> = texts
        .iter()
        .filter(|(column, _)| *column == 0)
        .map(|(_, text)| text.as_str())
        .collect();
    let marks = firsts.iter().filter(|text| is_mark(text)).count();
    if full < 2.3 * rows && marks as f64 > 0.07 * firsts.len() as f64 {
        return false;
    }
    let values = texts.iter().filter(|(_, text)| is_value(text)).count();
    if 3 * values > texts.len() || full >= 1.9 * rows {
        return true;
    }
    let lines: usize = grid.full().map(|cell| lines_of(&cell.runs).len()).sum();
    evenness(grid) > 0.84 && lines as f64 <= 1.05 * full
}

/// The most rows of a form.
const FORM_ROWS: usize = 8;

/// Whether a grid holds labels with a colon and words behind them: a form,
/// not a table.
pub(super) fn is_form(grid: &Grid) -> bool {
    let rows = grid.by_row();
    let rows: Vec<Vec<String>> = rows
        .iter()
        .filter(|row| !row.is_empty())
        .map(|row| row.iter().map(|cell| cell.text()).collect())
        .collect();
    if rows.is_empty() || rows.len() > FORM_ROWS {
        return false;
    }
    let is_label = |text: &str| {
        text.ends_with(':')
            || text
                .split(' ')
                .next()
                .is_some_and(|word| word.ends_with(':'))
    };
    let firsts = rows.iter().filter(|row| is_label(&row[0])).count();
    let others: Vec<&str> = rows
        .iter()
        .flat_map(|row| &row[1..])
        .map(String::as_str)
        .collect();
    let all = firsts + others.iter().filter(|text| is_label(text)).count();
    let numbers = others.iter().filter(|text| is_number(text)).count();
    (10 * firsts >= 7 * rows.len() || 10 * all >= 4 * (rows.len() + others.len()))
        && 10 * numbers < 3 * others.len().max(1)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::made::{COLUMN, ROW, SHEET, bold, grid, level, page, run, shade};
    use super::super::{Line, Run};
    use super::*;

    fn is_drawn_table(grid: &Grid) -> bool {
        is_table(grid, &page(Vec::new(), Vec::new()))
    }

    /// The same grid as far to the right or up as the factors say.
    fn stretched(mut grid: Grid, wide: f64, high: f64) -> Grid {
        let (x0, y0) = (grid.xs[0], grid.ys[0]);
        grid.xs.iter_mut().for_each(|x| *x = x0 + (*x - x0) * wide);
        grid.ys.iter_mut().for_each(|y| *y = y0 + (*y - y0) * high);
        for cell in &mut grid.cells {
            for text in &mut cell.runs {
                let moved = Run {
                    x: x0 + (text.x - x0) * wide,
                    y: y0 + (text.y - y0) * high,
                    ..(**text).clone()
                };
                *text = Rc::new(moved);
            }
        }
        grid.area = super::super::grid::area_between(&grid.xs, &grid.ys);
        grid
    }

    #[test]
    fn a_grid_with_texts_beside_each_other_is_a_table() {
        assert!(is_drawn_table(&grid(&[
            "Item|2023|2024",
            "Net|1|2",
            "Costs|3|4"
        ])));
        assert!(
            !is_drawn_table(&grid(&["1|2|3", "4|5|6", "7|8|9"])),
            "no word says what it holds"
        );
        assert!(!is_drawn_table(&grid(&[
            "A text in a frame|",
            "And one more|",
            "x|y",
            "The last one|"
        ])));
        // Hardly anything beside anything, unless it is wide.
        assert!(!is_drawn_table(&grid(&["Item|", "Net|1", "Costs|"])));
        assert!(!is_drawn_table(&grid(&["Net|1", "Costs|2", "All of it|"])));
    }

    #[test]
    fn a_table_with_most_of_its_places_empty_has_its_lines_between_them() {
        let empty = [
            "Item|2023|2024",
            "Assets||",
            "Net|1|2",
            "Debts||",
            "Others||",
            "Rent||",
        ];
        assert!(is_drawn_table(&grid(&empty)));
        // Lines of text over all columns, with a few numbers among them.
        let text = empty.map(|row| row.replace("||", "|<|<"));
        assert!(!is_drawn_table(&grid(&text.each_ref().map(String::as_str))));
        // Two rows and two columns say too little.
        assert!(!is_drawn_table(&grid(&[
            "Net|1", "Costs|2", "Assets|", "Debts|", "Rent|"
        ])));
    }

    #[test]
    fn words_with_boxes_behind_them_are_no_table() {
        let mut words = grid(&["some|words|here", "with|boxes|behind"]);
        let mut x = 52.0;
        for cell in &mut words.cells {
            let own = run(x, 690.0, &cell.text());
            x = own.right() + 3.0;
            cell.runs = vec![Rc::new(own)];
        }
        assert!(!is_drawn_table(&words));
    }

    #[test]
    fn slanted_lines_through_a_grid_make_a_drawing() {
        let table = grid(&["Item|2023|2024", "Net|1|2", "Costs|3|4"]);
        let slanted = |x: f64| Line {
            x1: x,
            y1: 660.0,
            x2: x + 40.0,
            y2: 698.0,
        };
        let with = |lines: Vec<Line>| is_drawing(&table, &page(Vec::new(), lines));
        assert!(with(vec![slanted(60.0), slanted(160.0)]));
        assert!(!with(vec![slanted(60.0)]), "one may cross out a cell");
        assert!(!with(vec![slanted(400.0), slanted(460.0)]), "beside it");
        assert!(!with(vec![
            level(690.0, 50.0, 350.0),
            level(680.0, 50.0, 350.0)
        ]));
    }

    #[test]
    fn values_that_stand_in_a_box_each_are_the_bars_of_a_chart() {
        let shares = grid(&["25%|27%|24%", "28%|21%|22%", "26%|23%|29%"]);
        // The parts of three bars beside each other.
        let part = |column: usize, row: usize| {
            shade(
                52.0 + COLUMN * column as f64,
                686.0 - ROW * row as f64,
                40.0,
                ROW,
            )
        };
        let parts: Vec<Shade> = (0..9).map(|k| part(k % 3, k / 3)).collect();
        let on = |boxes: Vec<Shade>, grid: &Grid| {
            is_drawing(grid, &Page::new(Vec::new(), Vec::new(), boxes, SHEET))
        };
        assert!(on(parts.clone(), &shares));
        assert!(
            !on(Vec::new(), &shares),
            "without bars they may go on with a table"
        );
        // The shaded rows of a table hold several values each.
        let bands = [0.0, 2.0].map(|row| shade(50.0, 686.0 - ROW * row, 300.0, ROW));
        assert!(!on(bands.to_vec(), &shares));
        // Two of nine values with a colour of their own.
        assert!(!on(parts[..2].to_vec(), &shares));
        assert!(!on(
            parts,
            &grid(&["North|27%|24%", "South|21%|22%", "West|23%|29%"])
        ));
    }

    #[test]
    fn two_rows_of_two_texts_have_to_say_what_they_hold() {
        // As wide as a third of the page.
        let small = |rows: &[&str], strong: &[usize]| {
            let mut grid = grid(rows);
            for &k in strong {
                let text = (*grid.cells[k].runs[0]).clone();
                grid.cells[k].runs = vec![Rc::new(bold(text))];
            }
            is_drawn_table(&grid)
        };
        assert!(small(&["Net sales|12", "Costs|7"], &[]));
        assert!(small(&["Area|Rooms", "Paris|12"], &[]));
        assert!(small(&["Area|Rooms", "Paris|many"], &[0, 1]));
        assert!(small(&["Area|Rooms", "Paris|many"], &[0, 2]));
        assert!(!small(&["Area|Rooms", "Paris|many"], &[]));
        assert!(!small(&["12|Net sales", "7|Costs"], &[]));
        // One as wide as the page may say nothing.
        assert!(is_drawn_table(&stretched(
            grid(&["Area|Rooms", "Paris|many"]),
            2.5,
            1.0
        )));
    }

    #[test]
    fn the_frame_of_a_page_is_no_table_and_a_table_as_high_as_the_page_is() {
        let few = stretched(grid(&["Item|2023|2024", "Net|1|2", "Costs|3|4"]), 1.8, 17.0);
        assert!(few.area.height() > 0.873 * SHEET.height());
        assert!(!is_drawn_table(&few));
        let rows: Vec<String> = (0..12).map(|k| format!("Net sales {k}|1|2")).collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        assert!(is_drawn_table(&stretched(grid(&rows), 1.8, 4.3)));
        let long: Vec<String> = (0..12)
            .map(|k| format!("{k} {}|1|2", "word ".repeat(30)))
            .collect();
        let long: Vec<&str> = long.iter().map(String::as_str).collect();
        assert!(
            !is_drawn_table(&stretched(grid(&long), 1.8, 4.3)),
            "columns of text"
        );
    }

    #[test]
    fn boxes_of_a_drawing_reach_over_places_and_stand_in_no_columns() {
        let mut boxes = grid(&["Start|<|||", "|Read|<||", "||Write|<|", "|||Check|End"]);
        assert!(!is_drawn_table(&boxes));
        // Names in bold at the top are those of a table.
        for cell in boxes
            .cells
            .iter_mut()
            .filter(|cell| cell.rows.first == 0 && !cell.is_empty())
        {
            cell.runs = vec![Rc::new(bold((*cell.runs[0]).clone()))];
        }
        assert!(!is_uneven(&boxes));
    }

    #[test]
    fn a_full_grid_has_a_text_in_nearly_every_place() {
        assert!(is_full(&grid(&["a|b|c", "d|e|f", "g|h|i"])));
        assert!(is_full(&grid(&["a|b|c|d", "e|f|g|h", "k|<|<|"])));
        assert!(
            !is_full(&grid(&["a|b", "c|d", "e|f", "g|h"])),
            "eight texts are few"
        );
        assert!(!is_full(&grid(&["a|b|c|d", "e|f|g|", "h||i|", "|||k"])));
    }

    #[test]
    fn a_list_and_the_authors_of_a_text_are_no_table() {
        let marks = ["•|First point of all", "•|Second one", "•|Third one"];
        assert!(!is_text_table(&grid(&marks)));
        let letters = ["a)|First point of all", "b)|Second one", "c)|Third one"];
        assert!(!is_text_table(&grid(&letters)));
        let numbers = ["1.|First point of all", "2.|Second one", "3.|Third one"];
        assert!(!is_text_table(&grid(&numbers)));
        let roman = [
            "(i)|First point of all",
            "(ii)|Second one",
            "(iii)|Third one",
        ];
        assert!(!is_text_table(&grid(&roman)));
        let with_a_gap = [
            "1|First point of all",
            "2|Second one",
            "3|Third one",
            "5|Last one",
        ];
        assert!(!is_text_table(&grid(&with_a_gap)));
        // The numbers of some things do not go up one by one.
        assert!(is_text_table(&grid(&[
            "12|Boston",
            "13|Paris",
            "40|Rome",
            "7|Berlin"
        ])));
        // Years with their amounts count nothing, and neither do ranks.
        assert!(is_text_table(&grid(&["2021|1.5", "2022|1.7", "2023|2.1"])));
        assert!(is_text_table(&grid(&["1|1.5", "2|1.7", "3|2.1"])));
        let authors = [
            "Ann Smith|Bob Jones",
            "Paris|Rome",
            "ann@example.org|bob@example.org",
        ];
        assert!(!is_text_table(&grid(&authors)));
        assert!(is_text_table(&grid(&[
            "Name|Mail",
            "Ann|ann@example.org",
            "Bob|bob@example.org"
        ])));
    }

    #[test]
    fn sentences_beside_each_other_are_no_table() {
        let lines: Vec<String> = (1..=5)
            .map(|line| {
                format!(
                    "{line}|Note {line} says how it was done.|Note {line} says what came of it."
                )
            })
            .collect();
        let mut lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert!(!is_text_table(&grid(&lines)));
        // A line of names says what they are.
        lines.insert(0, "Step|What to do|What to look for");
        assert!(is_text_table(&grid(&lines)));
        // Few of them, or with words beside them that are none.
        assert!(is_text_table(&grid(&[
            "It was done as you said.|It came to nothing."
        ])));
        let parts: Vec<String> = (1..=5)
            .map(|part| format!("Part {part}|Note {part} says how it was done."))
            .collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        assert!(is_text_table(&grid(&parts)));
    }

    #[test]
    fn words_here_and_there_are_no_table_but_even_columns_are() {
        assert!(is_text_table(&grid(&[
            "Name|City",
            "Ann|Paris",
            "Bob|Rome"
        ])));
        // Two of three rows have one text.
        let sparse = ["Ann|Paris", "Bob|", "Carl|", "|Rome", "|Oslo", "Dan|"];
        assert!(is_text_table(&grid(&sparse)));
        let mut uneven = grid(&sparse);
        for (k, cell) in uneven
            .cells
            .iter_mut()
            .filter(|cell| !cell.is_empty())
            .enumerate()
        {
            let text = run(
                cell.runs[0].x + 7.0 * (k * k) as f64,
                cell.runs[0].y,
                &cell.text(),
            );
            cell.runs = vec![Rc::new(text)];
        }
        assert!(!is_text_table(&uneven));
    }

    #[test]
    fn labels_with_words_behind_them_are_a_form() {
        assert!(is_form(&grid(&[
            "Name:|Ann Smith",
            "City:|Paris",
            "Phone:|none"
        ])));
        assert!(is_form(&grid(&[
            "Name: Ann|City: Paris",
            "Phone: none|Mail: none"
        ])));
        assert!(
            !is_form(&grid(&["Total:|12", "Costs:|7", "Taxes:|3"])),
            "numbers"
        );
        assert!(!is_form(&grid(&[
            "Name|Ann Smith",
            "City|Paris",
            "Phone|none"
        ])));
        let long = ["a:|b"; 9];
        assert!(!is_form(&grid(&long)), "too long for one");
    }

    #[test]
    fn a_page_without_looks_left_has_no_table() {
        let page = page(Vec::new(), vec![level(100.0, 50.0, 60.0)]);
        assert!(!page.looks.take(usize::MAX));
        assert!(!is_table(
            &grid(&["Item|2023|2024", "Net|1|2", "Costs|3|4"]),
            &page
        ));
    }
}
