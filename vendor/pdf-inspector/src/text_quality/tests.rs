//! Pages that read well and have something odd on them, beside pages that do
//! not read at all.

use std::collections::BTreeSet;

use super::formula::is_formula;
use super::{
    analyze_text_quality, detect_encoding_issues, is_garbage_text, is_rare_symbol, SymbolSoupStats,
    SYMBOL_SOUP_SHARE,
};
use crate::types::{ItemType, TextItem};

/// The runs of one page, each on a line of its own.
fn page(texts: &[&str]) -> Vec<TextItem> {
    let run = |(at, text): (usize, &&str)| TextItem {
        text: (*text).to_string(),
        x: 72.0,
        y: 700.0 - 12.0 * at as f32,
        width: 5.0 * text.len() as f32,
        height: 10.0,
        font: "Helvetica".to_string(),
        font_tag: String::new(),
        font_size: 10.0,
        page: 1,
        is_bold: false,
        is_italic: false,
        is_underline: false,
        is_strikeout: false,
        item_type: ItemType::Text,
        mcid: None,
        hull: None,
    };
    texts.iter().enumerate().map(run).collect()
}

/// The runs of one line, each so far behind the end of the last.
fn line(texts: &[String], gap: f32) -> Vec<TextItem> {
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut runs = page(&texts);
    let mut x = 72.0;
    for run in &mut runs {
        (run.x, run.y) = (x, 700.0);
        x += run.width + gap;
    }
    runs
}

/// A text in pieces of one length.
fn pieces(text: &str, length: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(length)
        .map(|piece| piece.iter().collect())
        .collect()
}

fn needs_ocr(texts: &[&str]) -> bool {
    analyze_text_quality(&page(texts)).has_encoding_issues
}

const PROSE: &str = "Goodwill is tested for impairment once a year and when events show that its \
    carrying amount may not be recovered. No impairment was recorded in the years presented. \
    The estimates of future cash flows are based on assumptions that management believes to be \
    reasonable, and actual results may differ from them. Property and equipment are stated at \
    cost less accumulated depreciation, which is computed by the straight-line method over the \
    estimated useful lives of the assets.";

/// The letters of a sound text, each moved on by three places.
fn garbled(text: &str) -> String {
    let moved = |ch: char, first: u8| char::from((ch as u8 - first + 3) % 26 + first);
    let letter = |ch: char| match ch {
        'a'..='z' => moved(ch, b'a'),
        'A'..='Z' => moved(ch, b'A'),
        _ => ch,
    };
    text.chars().map(letter).collect()
}

/// What a field holds and what stands for a picture is no text of the page.
#[test]
fn only_the_text_of_a_page_is_judged() {
    let line = "✑✺❃✦✢✵ ✞✺✍✼✜✷✠ ✓❅✛✣✜✼";
    for (kind, is_judged) in [
        (ItemType::Text, true),
        (ItemType::Image, false),
        (ItemType::FormField, false),
    ] {
        let mut runs = page(&[line; 3]);
        for run in &mut runs {
            run.item_type = kind.clone();
        }
        let judged = analyze_text_quality(&runs).has_encoding_issues;
        assert_eq!(judged, is_judged, "{kind:?}");
    }
}

#[test]
fn leaders_are_no_garbage_however_their_signs_are_set() {
    for sign in [
        ". ", " .", "\u{A0}. ", ".", "…", "… ", "· ", "• ", "_ ", "=", "= ", ": ", "~ ", "–", "— ",
    ] {
        let line = format!("Accrued interest {}8,557 2,205", sign.repeat(70));
        assert!(!is_garbage_text(&line), "{line}");
        assert!(!needs_ocr(&[PROSE, &line, &line, &line]), "{line}");
    }
    // Two of a sign lead nowhere, and exclamation marks do not either.
    for signs in ["..,,;;''", "!!!!", "\u{FFFD}\u{FFFD}\u{FFFD}"] {
        let line = signs.repeat(70);
        assert!(is_garbage_text(&line), "{line}");
    }
}

#[test]
fn a_line_of_signs_condemns_no_page_that_reads_well() {
    let program =
        r#"SELECT JSON_OVERLAPS('{"a":1,"b":10,"d":10}', '{"a":5,"e":10,"f":1,"d":20}');"#;
    assert!(is_garbage_text(program));
    assert!(!needs_ocr(&[PROSE, program]));
    // A page of nothing but such lines does not read well.
    assert!(needs_ocr(&["As shown here:", program, program, program]));
}

/// A font of pictures gives a sign for every letter.
#[test]
fn a_page_of_signs_is_garbled_however_short_its_runs() {
    let line = "✑✺❃✦✢✵ ✞✺✍✼✜✷✠ ✓❅✛✣✜✼";
    assert!(!is_garbage_text(line));
    assert!(needs_ocr(&[line; 3]));
    assert!(!needs_ocr(&[line; 2]));
    // Half of it may be signs.
    let half = "ab;?".repeat(4);
    assert!(!needs_ocr(&[half.as_str(); 20]));
    assert!(needs_ocr(&[half.as_str(), ";?"].repeat(20)));
}

#[test]
fn a_list_of_contents_is_no_page_of_signs() {
    let entry =
        |name: &'static str, sign: &'static str| [&[name][..], &[sign; 60], &["12"]].concat();
    for sign in [".", ". ", "..", ". . ."] {
        let page = [
            entry("Opinion", sign),
            entry("Income", sign),
            entry("Notes", sign),
        ]
        .concat();
        assert!(!needs_ocr(&page), "{sign}");
    }
}

/// One in five of a page's characters is where it is condemned.
#[test]
fn a_page_with_enough_lines_of_signs_is_garbled() {
    let signs = ";,?'".repeat(25);
    let words = |count: usize| "sound words ".repeat(count);
    assert!(needs_ocr(&[&words(39), &signs]));
    assert!(!needs_ocr(&[&words(41), &signs]));
}

#[test]
fn undecoded_characters_count_among_other_signs() {
    // Mostly signs as a whole, and too short for a page of this length.
    let run = format!("{}{}", "\u{FFFD}".repeat(30), "(;,?')".repeat(5));
    let all = [PROSE, &run];
    let chars = |text: &str| text.chars().filter(|ch| !ch.is_whitespace()).count();
    assert!(is_garbage_text(&run) && chars(&run) * 5 < all.iter().map(|text| chars(text)).sum());
    assert!(needs_ocr(&all));
}

#[test]
fn codes_are_no_garbled_words() {
    // Codes of one letter, spread like the letters of a language, but not in
    // their places. That is what a garbled text looks like, letter by letter.
    let letters = garbled(PROSE);
    let letters = letters.chars().filter(char::is_ascii_alphabetic);
    let codes: Vec<String> = letters
        .map(|letter| format!("2 {letter} {letter}1"))
        .collect();
    let codes = codes.join(" ");
    for names in ["", "Group", PROSE] {
        assert!(!needs_ocr(&[names, &codes]), "{names}");
        assert!(
            !detect_encoding_issues(&format!("{names}\n{codes}")),
            "{names}"
        );
    }
    // The same letters in words are garbled, whatever the codes beside them.
    let report = analyze_text_quality(&page(&[&garbled(PROSE)]));
    assert_eq!(report.pages_needing_ocr, [1]);
    assert!(report.letter_frequency[&1].looks_garbled);
    assert!(needs_ocr(&[&garbled(PROSE), &codes]));
    assert!(detect_encoding_issues(&garbled(PROSE)));
}

#[test]
fn a_page_says_the_same_however_it_is_cut() {
    let shifted = garbled(PROSE);
    let soup = format!("{PROSE} {}", "!\"!9\"5&% ".repeat(50));
    for length in [1, 2, 3, 4, 10, 1000] {
        for (text, bad) in [(&shifted, true), (&soup, true), (&PROSE.to_string(), false)] {
            let report = analyze_text_quality(&line(&pieces(text, length), 0.0));
            assert_eq!(report.has_encoding_issues, bad, "{length}: {text}");
        }
    }
}

/// The columns of a table do not make words of their letters.
#[test]
fn runs_that_do_not_touch_are_no_word() {
    let letters = garbled(PROSE).replace(|ch: char| !ch.is_ascii_alphabetic(), "");
    let letters = pieces(&letters, 1);
    let garbled = |runs: &[TextItem]| analyze_text_quality(runs).has_encoding_issues;
    // The letters are 10 points high, so 2 points part two words.
    assert!(garbled(&line(&letters, 1.2)));
    assert!(!garbled(&line(&letters, 1.4)));
    let moved = |change: &dyn Fn(usize, &mut TextItem)| {
        let mut runs = line(&letters, 0.0);
        runs.iter_mut()
            .enumerate()
            .for_each(|(at, run)| change(at, run));
        runs
    };
    let every_other = |at: usize| (at % 2) as f32;
    assert!(garbled(&moved(&|at, run| run.y += 5.0 * every_other(at))));
    assert!(!garbled(&moved(&|at, run| run.y += 5.1 * every_other(at))));
    // Two runs in one place are one, and a line can be drawn from its end.
    assert!(garbled(&moved(&|_, run| run.x = 72.0)));
    assert!(!garbled(&moved(&|at, run| run.x = 5000.0 - at as f32)));
    // The bigger letters of two runs say what is near.
    let mut runs = line(&letters, 2.2);
    assert!(!garbled(&runs));
    runs.iter_mut()
        .step_by(2)
        .for_each(|run| run.font_size = 18.0);
    assert!(garbled(&runs));
}

/// Codes of two letters are no words, whether spaces part them or gaps do. The
/// letters are 10 points high, and a space is as wide as in one style.
#[test]
fn a_gap_parts_words_like_a_space() {
    let small = garbled(PROSE).to_lowercase();
    let small = small.replace(|ch: char| !ch.is_ascii_lowercase(), "");
    for (letters, widest) in [(small.to_uppercase(), 0.8), (small, 1.3)] {
        let codes = pieces(&letters, 2);
        assert!(!needs_ocr(&[&codes.join(" ")]));
        let garbled = |gap: f32| {
            let mut runs = line(&codes, gap);
            runs.iter_mut()
                .step_by(2)
                .for_each(|run| run.is_bold = true);
            analyze_text_quality(&runs).has_encoding_issues
        };
        assert!(garbled(0.0), "they touch, so nobody sees two codes");
        assert!(garbled(widest - 0.1), "{widest}");
        assert!(!garbled(widest + 0.1), "{widest}");
    }
}

#[test]
fn a_page_does_not_go_on_with_the_last_one() {
    let mut runs = line(&[garbled(PROSE), PROSE.to_string()], 0.0);
    runs[1].page = 2;
    assert_eq!(analyze_text_quality(&runs).pages_needing_ocr, [1]);
}

#[test]
fn signs_that_stand_for_words_are_soup_beside_any_text() {
    let runs = |word: &'static str| [&[PROSE, PROSE], [word; 80].as_slice()].concat();
    for soup in [
        "!\"!9\"5&%",
        "%&%%&!",
        "!\"5&",
        "!9\"5&",
        "![@]#",
        "+$#1*2^3",
        "+$$#1*2^3",
    ] {
        assert!(needs_ocr(&runs(soup)), "{soup}");
    }
    // Two kinds of sign draw a table, and a program has them among its letters.
    for sound in ["!!9!5&&7&", "<!&\"x\">", "=> => =>"] {
        assert!(!needs_ocr(&runs(sound)), "{sound}");
        let page = runs(sound).join(" ");
        assert!(soup_share(&page) >= SYMBOL_SOUP_SHARE, "{sound}");
    }
    // One word in ten is enough.
    let words = PROSE.split_whitespace().filter(|word| word.len() > 1);
    let least = words.count().div_ceil(9);
    let with =
        |of_signs: usize| format!("{PROSE}{}{}", " ^ ~".repeat(40), " !\"%".repeat(of_signs));
    assert!(needs_ocr(&[&with(least)]));
    assert!(!needs_ocr(&[&with(least - 1)]));
    assert!(soup_share(&with(least - 1)) >= SYMBOL_SOUP_SHARE);
}

#[test]
fn a_formula_has_its_signs_where_they_mean_something() {
    for word in [
        "5!*3+2%4=2",
        "1+~!2",
        "!~!1&2",
        "5%!3|~2",
        "=-$5+3!!",
        "(5!)!*{[3^4]}",
        "|2²-5|*3^2",
        "|12|+|34|*|56|",
        "||1.2||+||3||*||0.8||",
        "+|1-2|*|34|^|5-6|",
        "5*(3-2)4^2&1",
        "5+[]*3^2",
        "!|5|&1!=3²!*2",
        "5~10",
        "3+.5*2^2",
        "5.*3^2",
        "5!|3",
        "5!%3",
        "√1'000_000*2+1",
        "√1'000_000",
        "2*∞+#",
        "٥*٣+٢^٢",
        "1.5*10^3+/-0.2*10^3",
        "1.5*10^3+/−0.2*10^3",
        "1.5*10^3+/–0.2*10^3",
        // Money, weights and numbers of things.
        "$.50+$-3*2",
        "$½*#3",
        "5$*3#+2",
        // With a blank to fill in, and broken at the end of a line.
        "3*?+_*2^2",
        "5*?",
        "5*_",
        "_*5",
        "{}*5",
        "…*5",
        "+_5*3^2",
        "5=!$3+1",
        "5+...*3^2=",
        "1*2+3^",
        // Set in Markdown and TeX.
        "**1*2+3^4**",
        "`1*2+3^4`,",
        "(\"1*2+3^4\").",
        "[\"1*2+3^4\"]",
        "$1*2+3^4$.",
        r"\[1*2+3^4\]",
        r"&=1\*2+3\^4\\",
        r"$1$&$-2^3$\\",
        r"$5\%$",
        r"5\*\*3+2\^4",
        "$≤5*3+2^4$",
        "“1*2+3^4”",
        "„1*2+3^4“",
        "«1*2+3^4»",
        "*1*2+3^4",
        "×1*2+3^4",
        "÷1*2+3^4",
        "·1*2+3^4",
        "•1*2+3^4",
        "1’000*3+2^4",
        "10⁻³*2+5^4",
        "5+□*3^2=8",
        "5+☐*3^2=8",
        "5+…*3^2=8",
        // Values with marks of footnotes.
        "0.45*#&",
        "0.45@*#",
        "(1,234^†$)",
        "12.5%*#$,",
        "(5.2)*#&",
        "<=-$5*#&",
        "$-5*#&",
        "$(5.2)*#&",
        "1*2+3@#&",
        "5,*#&",
        "65+*#&",
        "5-*#&",
        "|5*#|",
        "'5!*#'",
        "**5!*#**",
        "*0.45*#&*",
    ] {
        assert!(is_formula(word), "{word}");
    }
    for word in [
        "!9\"5&",
        "\"5*3^2+1",
        "5*3^2+1\"",
        "+$#1*2^3",
        "+$$#1*2^3",
        "+!#3*2",
        "$-#5*2^4",
        "$+#5*2^4",
        "#~$5*2^4",
        "$!#5*2^4",
        "$-*5+3^2",
        "$*5+3^2",
        "$?5*2^4",
        "5!3*2^4",
        "5!$3*2^4",
        "5!'3*2^4",
        "5#3*2^4",
        "5$3*2^4",
        "5@3*2^4",
        r"5\3*2^4",
        "0.45*#&$",
        "0.45*#&$@",
        // No operator is between two values.
        "!+0#",
        "!!0#&",
        "!5#&",
        "!~5#",
        "&1!!#",
        "~!(12$)",
        "+5-*#&",
        "+$-5*#&",
        "1*2+3@#&*",
        "5!,3#",
        // No number is there, and one dot is no blank to fill in.
        "*.&.!",
        "*.&.5!",
        "_*_+_^_",
        // Signs beyond ASCII have their places as well, or none.
        "+$☃#1*2^3",
        "+$💥#1*2^3",
        "+$½#1*2^3",
        "+$≤#1*2^3",
        "+$→#1*2^3",
        "5☃3*2^4",
        "5*×3+2^4",
        "5*°3+2^4",
        "5*)3+2^4",
        "5+_$3*2^4",
        "{5}$3*2^4",
        "5*%3",
        "0.45*#\"",
        "5*2+!",
        "5*!/+3",
        "5-/+3",
        "5=$=3",
        "+=",
        "![@]#",
        "*&",
        "*",
    ] {
        assert!(!is_formula(word), "{word}");
    }
    // Each sign in the place of `_`, where it can stand and where it cannot, in
    // front of an operator with a value behind it.
    for (signs, right, wrong) in [
        (
            "*/^&×÷·",
            "5_3 5__3 5!_3 5%_3 5²_3 5_!3 5_=",
            "{_5} 5+_3 $_5",
        ),
        ("+-−–±∓√¬", "5_3 _5 5!_3 5*_3 5=_3 5_~3 $_5 5_=", "5_*3"),
        ("%°′″‰†‡", "5_3 5_ 5!_3 5²_3 5_!3 5_*3", "_5 5+_3 $_5"),
        (",;:", "5_3 5_ _5 5!_3 5²_3 5_!3 5_*3", "5+_3 $_5"),
        ("<=>?≤≈→⁻₋⟂⤳⨯", "5_3 5_ _5 5!_3 5*_3 5_*3 5_!3", "$_5"),
        ("|‖", "5_3 5_ _5 5!_3 5*_3 5_*3 5_!3 $_5", "5*_*3"),
        ("!", "5_ _5 5_*3 5*_3 $_5 5²_ |5|_", "5_3"),
        ("#€£¥", "5_ _5 5_*3 5*_3 5²_", "5_3 $_5"),
        ("$", "5_ _5 5_*3 5*_3 5²_ $_5", "5_3 #_5"),
        ("²½٣", "5_3 5_ _5 5!_ 5*_3 5_*3 5_! $_5", ""),
    ] {
        for sign in signs.chars().map(String::from) {
            for (words, is_right) in [(right, true), (wrong, false)] {
                for word in words.split_whitespace() {
                    let word = word.replace('_', &sign) + "-1";
                    assert_eq!(is_formula(&word), is_right, "{word}");
                }
            }
        }
    }
    for mark in "*#&$@^+~†‡§¶".chars() {
        assert!(is_formula(&format!("5#@{mark}")), "{mark}");
    }
}

#[test]
fn a_number_is_a_value_with_all_that_can_be_beside_it() {
    let fronts = " < >= ≈ =- + ± − $ -$ $- <=-$ # € ₹ ▲ √ ≤-$ ≥$ ~$ ≈€ ≠-₹ −$ –€ ±$ $– €−";
    let numbers = "5 12 0.45 .5 5. 1,234.5 1'000 1’000 1_000 12:30 ½ 3² ∞ ٥";
    for front in fronts.split(' ') {
        for number in numbers.split(' ') {
            for behind in ["", "!", "!!", "%", "%!", "$", "€", "°", "″", "℃", "?"] {
                for marks in ["", "*#", "#&*"] {
                    let word = format!("{front}{number}{behind}{marks}");
                    assert!(is_formula(&word), "{word}");
                }
            }
        }
    }
    let brackets = "() [] {} || ‖‖ '' ’’ ‘’ ‚‘ `` “” „“ «» __";
    for (open, close) in brackets
        .split(' ')
        .map(|pair| pair.split_at(pair.len() / 2))
    {
        for front in ["", "-", "$", "<$"] {
            for behind in ["", "!", "%"] {
                for word in [
                    format!("{open}{front}5.2{behind}{close}*#&"),
                    format!("{front}{open}5.2{close}{behind}*#&"),
                    format!("{open}{front}5.2{behind}*#&{close}."),
                    format!("{open}{front}5.2{behind}*#&"),
                    format!("{front}5.2{behind}{close}*#&"),
                ] {
                    assert!(is_formula(&word), "{word}");
                }
            }
        }
    }
    for stop in [',', '.', ';', ':', '…'] {
        for word in [
            format!("5.2{stop}*#&"),
            format!("{{5.2{stop}}}*#&"),
            format!("{{5.2*#&{stop}}}"),
            format!("{{5.2*#&}}{stop}"),
        ] {
            assert!(is_formula(&word), "{word}");
        }
    }
    // A sign is behind it only where none is in front.
    for sign in ['+', '-', '−', '–', '±'] {
        assert!(is_formula(&format!("$5{sign}*#&")), "{sign}");
        assert!(!is_formula(&format!("-$5{sign}*#&")), "{sign}");
    }
    // One separator is between two digits, and none is in front of them.
    for front in ["+", "$", "<$"] {
        for number in ["", ",0", ",,0", "1,,0", "1..0", "1.,0", "1,'0", "1__0"] {
            for behind in ["", "!", "%"] {
                let word = format!("{front}{number}{behind}*#&");
                assert!(!is_formula(&word), "{word}");
            }
        }
    }
    // What stands for no sign that is known is no unit.
    for unknown in ['\u{FFFD}', '\u{F06D}', '\\', '"', ')'] {
        for word in [format!("+{unknown}5*#&"), format!("5{unknown}3*#&")] {
            assert!(!is_formula(&word), "{word}");
        }
    }
}

/// Numbers that follow from each other, so that each run of a test has the
/// same.
struct Any(u64);

impl Any {
    fn of<'a>(&mut self, all: &'a str) -> &'a str {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        let words: Vec<&str> = all.split(' ').collect();
        words[(self.0 >> 33) as usize % words.len()]
    }

    /// A value with the signs that can be in front of it and behind it.
    fn value(&mut self, depth: usize) -> String {
        let before = self.of("    - + ~ ! √ ± −- ~!");
        let number = self.of("5 12 0.8 .5 1,234 1'000 1_000 ½");
        match self.of("5 5 5 $ # ( [ | ²") {
            "5" => format!("{before}{number}{}", self.of("   ! !! % ² °")),
            "$" => format!("{}{number}", self.of("$ $- -$ ~$ #")),
            "#" => format!("{before}12{}", self.of("$ #")),
            _ if depth == 0 => number.to_string(),
            "(" => format!("{before}({}){}", self.formula(depth - 1), self.of("  ! ²")),
            "[" => format!("[{}]", self.formula(depth - 1)),
            "|" => format!("{before}|{}|{}", self.formula(depth - 1), self.of("  ! ²")),
            _ => format!("{{{}}}", self.formula(depth - 1)),
        }
    }

    fn formula(&mut self, depth: usize) -> String {
        const BETWEEN: &str = "+ - * / ^ % & | < > = == != <= >= && || ** // << >> , ; : ~ +/- \
            += *= ^= × ÷ · ≤ ≥ ≠ ≈ → − ±";
        let mut formula = self.value(depth);
        for _ in 0..self.of("0 1 2 3 4").parse().unwrap() {
            formula += self.of(BETWEEN);
            formula += &self.value(depth);
        }
        formula
    }
}

#[test]
fn what_the_rules_of_arithmetic_make_is_a_formula() {
    let mut any = Any(1);
    for _ in 0..5_000 {
        let operator = any.of("= = = + - * / ^ & | < > == != <= && ** × ÷ · ≤ ≈ → − ±");
        let formula = format!("{}{operator}{}", any.formula(2), any.value(2));
        assert!(is_formula(&formula), "{formula}");
    }
}

/// The codes of a font without a map come in no order. Of the words of four
/// signs and digits with three kinds of signs few are formulas by chance, and
/// most of those are a digit with marks.
#[test]
fn few_words_of_any_signs_are_formulas() {
    let signs: Vec<char> = "!#$%&'*+,.0123456789".chars().collect();
    let count = signs.len();
    let words = (0..count.pow(4)).map(|number| {
        let digits = (0..4).map(|place| number / count.pow(place) % count);
        digits.map(|digit| signs[digit]).collect::<Vec<char>>()
    });
    let (mut all, mut formulas) = (0, 0);
    for word in words {
        let kinds: BTreeSet<char> = (0..word.len())
            .filter(|&at| is_rare_symbol(&word, at))
            .map(|at| word[at])
            .collect();
        if kinds.len() > 2 {
            all += 1;
            formulas += usize::from(is_formula(&word.iter().collect::<String>()));
        }
    }
    assert!(all > 10_000);
    assert!(formulas * 100 < all * 11, "{formulas} of {all}");
}

#[test]
fn formulas_and_programs_are_no_words_of_signs() {
    for sound in [
        "1*2+3^4",
        "[1+2]*3^2=27",
        "=-1*2+3^2",
        "5!*3+2%4=2",
        "2**3+4&&5||6",
        "**1*2+3^4**",
        "+|+|+",
        "1+~!2",
        "1+2*3^4<=5",
        "1≤2+3*4^5",
        "|12|+|34|*|56|",
        "½+2²*3^4",
        r"$1$&$-2^3$\\",
        "0.45*#&",
        "5!*#",
        "|5|*#",
        "{5}*#&",
        "1_000*#&",
        "2*∞+#",
        "<=>",
        "[]{}",
        "<%=",
    ] {
        let page = [&[PROSE, PROSE], [sound; 80].as_slice()].concat();
        assert!(!needs_ocr(&page), "{sound}");
        assert!(soup_share(&page.join(" ")) >= SYMBOL_SOUP_SHARE, "{sound}");
    }
}

#[test]
fn signs_around_one_number_and_signs_in_no_order_are_soup() {
    for soup in [
        "!+0#",
        "!!0#&",
        "!5#&",
        "!~5#",
        "&1!!#",
        "+$#1*2^3",
        "+$☃#1*2^3",
        "+$½#1*2^3",
        "+,,0$#",
        "*.&.!",
    ] {
        let page = [&[PROSE, PROSE], [soup; 80].as_slice()].concat();
        assert!(needs_ocr(&page), "{soup}");
    }
}

/// A dotted line leads from a word to a number, or to where one is to write.
#[test]
fn leaders_that_lead_from_nothing_are_signs() {
    for sign in ["=", ": ", "~", ".", "_"] {
        let signs = sign.repeat(200);
        assert!(needs_ocr(&[&signs]), "{sign}");
        assert!(needs_ocr(&[sign; 200]), "{sign}");
        assert!(!needs_ocr(&[&signs, "Notes"]), "{sign}");
        assert!(!is_garbage_text(&signs), "{sign}");
    }
    assert!(needs_ocr(&[&"=".repeat(50)]));
    assert!(!needs_ocr(&[&"=".repeat(49)]));
    assert!(needs_ocr(&[&"=".repeat(48), "()"]));
    assert!(!needs_ocr(&[&"=".repeat(47), "()"]));
}

#[test]
fn tables_drawn_with_signs_are_no_soup() {
    let table = ["+--+--+", "| a | b |", "||||", "|| ||", "<->", "{ }", "[ ]"];
    let mut texts = vec![PROSE];
    texts.extend(table.iter().cycle().take(20 * table.len()));
    assert!(!needs_ocr(&texts));
    // A caption that reads well saves no soup.
    let soup = [
        "::!&%0%/!",
        "!!\"!9\"5&%9",
        "!\" !! !\"%!",
        "&, -!% &!!%",
        "#F-2G ! \"&",
        "H! \" !!",
    ];
    let soup: Vec<&str> = soup.iter().copied().cycle().take(180).collect();
    assert!(needs_ocr(&soup));
    assert!(needs_ocr(&[&[PROSE], soup.as_slice()].concat()));
}

#[test]
fn a_dollar_between_letters_is_a_space_only_between_words() {
    let garbled = PROSE.replace(' ', "$");
    for text in [garbled.clone(), format!("{garbled}${garbled}")] {
        assert!(needs_ocr(&[&text]));
        assert!(detect_encoding_issues(&text));
    }
    let currency = "Revenue US$m 80 Costs US$m 60 Profit US$m 20 ".repeat(10);
    let program = "NDB$OLD NDB$EPOCH NDB$EPOCH_TRANS NDB$count NDB$server_id ".repeat(10);
    let currencies = "Sales A$m 10 US$m 20 NZ$m 30 HK$m 40 ".repeat(10);
    // Labels with their prices right behind them.
    let prices: String = PROSE
        .split_whitespace()
        .map(|word| format!("{word}$5 "))
        .collect();
    for text in [&currency, &program, &currencies, &prices] {
        assert!(!needs_ocr(&[PROSE, text]), "{text}");
        assert!(!detect_encoding_issues(text), "{text}");
    }
}

#[test]
fn three_of_a_sign_are_a_leader_and_two_are_not() {
    assert!(!is_garbage_text(&"a...___".repeat(40)));
    assert!(is_garbage_text(&"a..__".repeat(40)));
}

/// Letters without the spaces between them, cut into words of one length.
fn cut(letters: &str, length: usize) -> String {
    let letters: Vec<char> = letters.chars().filter(char::is_ascii_alphabetic).collect();
    let words: Vec<String> = letters
        .chunks_exact(length)
        .map(|word| word.iter().collect())
        .collect();
    words.join(" ")
}

#[test]
fn a_word_has_four_letters() {
    let letters = garbled(PROSE);
    assert!(!needs_ocr(&[&cut(&letters, 3)]));
    assert!(needs_ocr(&[&cut(&letters, 4)]));
}

#[test]
fn a_hundred_letters_in_words_are_enough_to_tell() {
    let letters = garbled(PROSE);
    let words = cut(&letters, 4);
    let codes = cut(&letters, 1);
    let with_words = |count: usize| format!("{codes} {}", &words[..5 * count]);
    assert!(!needs_ocr(&[&with_words(24)]));
    assert!(needs_ocr(&[&with_words(25)]));
}

/// A text on a page with so many signs, each two of them a run of their own.
fn among_signs<'a>(text: &'a str, signs: usize) -> Vec<&'a str> {
    let mut texts = vec![text];
    texts.resize(1 + signs / 2, "<>");
    texts
}

#[test]
fn signs_are_soup_where_the_letters_are_no_language() {
    for letters in ["ACGT ".repeat(80), cut(&garbled(PROSE), 1)] {
        assert!(!needs_ocr(&[&letters]), "{letters}");
        assert!(needs_ocr(&among_signs(&letters, 240)), "{letters}");
    }
    assert!(!needs_ocr(&among_signs(PROSE, 240)));
}

/// The words of a sound text, each of them changed.
fn with_words(change: impl Fn(&str) -> String) -> String {
    let words: Vec<String> = PROSE.split_whitespace().map(change).collect();
    words.join(" ")
}

/// The first letters of a word with a sign behind each.
fn broken(word: &str, signs: usize) -> String {
    let letters = word.chars().enumerate();
    letters
        .map(|(at, ch)| {
            if at < signs {
                format!("{ch}~")
            } else {
                ch.to_string()
            }
        })
        .collect()
}

#[test]
fn signs_for_letters_are_garbled_text() {
    // What recognition makes of a poor scan. The letters it could read are
    // where a language has them.
    let poor = with_words(|word| broken(word, word.len() / 3));
    assert!(needs_ocr(&[&poor]));
    // A sound page shows as many signs beside its words, and a listing has
    // them between its words.
    for sound in [
        with_words(|word| format!("{word} {}", "~ ^ ".repeat(word.len() / 4))),
        with_words(|word| format!("<{word}>{word}</{word}>")),
        with_words(|word| format!("{word}[\"{word}\"]={{{word}}}")),
    ] {
        assert!(!needs_ocr(&[&sound]), "{sound}");
        assert!(soup_share(&sound) >= SYMBOL_SOUP_SHARE, "{sound}");
    }
    assert!(soup_share(&poor) >= SYMBOL_SOUP_SHARE);
}

fn soup_share(text: &str) -> f64 {
    let mut stats = SymbolSoupStats::default();
    stats.add_text(text);
    stats.share().expect("long enough to measure")
}

#[test]
fn one_word_in_ten_with_a_sign_inside_is_enough_to_tell() {
    let words = PROSE
        .split_whitespace()
        .filter(|word| word.len() > 1)
        .count();
    let page = |signed: usize| {
        let mut left = signed;
        let mut text = String::new();
        for word in PROSE.split_whitespace() {
            let sign = if word.len() > 1 && left > 0 {
                left -= 1;
                "~"
            } else {
                ""
            };
            text += &format!("{}{sign}{} ^ ~ ", &word[..1], &word[1..]);
        }
        text
    };
    assert!(needs_ocr(&[&page(words.div_ceil(10))]));
    assert!(!needs_ocr(&[&page(words.div_ceil(10) - 1)]));
}

#[test]
fn eleven_dollars_between_words_are_enough_to_tell() {
    let words: Vec<&str> = PROSE.split_whitespace().take(12).collect();
    assert!(detect_encoding_issues(&words.join("$")));
    assert!(!detect_encoding_issues(&words[1..].join("$")));
    // As many again can be prices, but no more, unless there are over twenty.
    let priced = |words: &[&str], prices: usize| words.join("$") + &" $5".repeat(prices);
    assert!(detect_encoding_issues(&priced(&words, 10)));
    assert!(!detect_encoding_issues(&priced(&words, 11)));
    // The twentieth word ends in a full stop, so 23 make 21 such dollars.
    let words: Vec<&str> = PROSE.split_whitespace().take(23).collect();
    assert!(detect_encoding_issues(&priced(&words, 60)));
    assert!(!detect_encoding_issues(&priced(&words[1..], 60)));
}

#[test]
fn fifty_characters_are_enough_to_tell() {
    assert!(is_garbage_text(&";?".repeat(25)));
    assert!(!is_garbage_text(&";?".repeat(25)[1..]));
}

#[test]
fn three_runs_with_undecoded_characters_condemn_a_page() {
    let undecoded = |times: usize| format!("ab{}", "\u{FFFD}".repeat(times));
    let (four, six) = (undecoded(4), undecoded(6));
    assert!(needs_ocr(&[PROSE, &four, &four, &four]));
    assert!(!needs_ocr(&[PROSE, &six, &six]));
}

/// Codes of a font without its table come out as the letters of Latin-1.
#[test]
fn accented_letters_by_themselves_are_no_text() {
    assert!(needs_ocr(&[PROSE, "ÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕ"]));
    assert!(!needs_ocr(&[
        PROSE,
        "Á côté d'une école à Genève, près de la forêt"
    ]));
}

/// Hawaiian, from the Universal Declaration of Human Rights. Its letters are
/// nowhere near those of English, and four in ten are vowels.
#[test]
fn a_language_of_many_vowels_is_not_garbled() {
    let hawaiian = "Hanau kuokoa ia na kanaka apau loa, a ua kau like ka hanohano a me na pono \
        kiwila maluna o kakou pakahi. Ua hoopuiwaia ka mea hiki ke hoohalo i ka pololei a me ka \
        hewa, a o ka pono kekahi e kau aku ai maluna o kekahi, ma ka aoao pili kanaka. ";
    assert!(!needs_ocr(&[&hawaiian.repeat(2)]));
}
