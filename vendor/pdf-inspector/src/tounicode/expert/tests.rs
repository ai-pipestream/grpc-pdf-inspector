use super::{expert_letter, ToUnicodeCMap, ORDINARY};
use crate::extractor::fonts::parse_encoding_dictionary;
use crate::glyph_names::{build_glyph_to_unicode_map, glyph_to_char};
use crate::text_quality::is_private_use_char;
use crate::text_utils::expand_ligatures;
use lopdf::{dictionary, Document, Object};

#[test]
fn the_names_of_styled_letters_are_those_letters() {
    for (name, letter) in [
        ("zerooldstyle", '0'),
        ("nineoldstyle", '9'),
        ("onefitted", '1'),
        ("dollaroldstyle", '$'),
        ("centsuperior", '¢'),
        ("commainferior", ','),
        ("threequartersemdash", '—'),
        ("asuperior", 'a'),
        ("tsuperior", 't'),
        ("Asmall", 'a'),
        ("Zsmall", 'z'),
        ("Asmall.alt", 'a'),
        ("questionsmall", '?'),
        ("exclamdownsmall", '¡'),
        ("Eacutesmall", 'é'),
        ("Ydieresissmall", 'ÿ'),
        ("Brevesmall", '˘'),
        ("Lslashsmall", 'ł'),
        ("OEsmall", 'œ'),
        ("Scaronsmall", 'š'),
        ("Zcaronsmall", 'ž'),
        ("dotlessj", 'ȷ'),
        // Those that never were in the private use area.
        ("A", 'A'),
        ("onesuperior", '¹'),
        ("onehalf", '½'),
    ] {
        assert_eq!(glyph_to_char(name), Some(letter), "{name}");
    }
}

#[test]
fn only_names_without_a_character_stay_private() {
    let names = build_glyph_to_unicode_map();
    let mut left: Vec<&str> = names
        .keys()
        .copied()
        .filter(|name| glyph_to_char(name).is_some_and(is_private_use_char))
        .collect();
    left.retain(|name| !name.ends_with("thai") && !name.starts_with("afii"));
    left.sort_unstable();
    let accents = [
        "Acute",
        "Caron",
        "Dieresis",
        "DieresisAcute",
        "DieresisGrave",
        "Grave",
        "Hungarumlaut",
        "LL",
        "Macron",
        "apple",
        "commaaccent",
        "cyrBreve",
        "cyrFlex",
        "cyrbreve",
        "cyrflex",
        "dblGrave",
        "dblgrave",
        "dieresisacute",
        "dieresisgrave",
        "ll",
        "radicalex",
        "rupiah",
    ];
    assert_eq!(left, accents);
}

#[test]
fn pieces_of_brackets_and_marks_are_those_of_unicode() {
    for (names, signs) in [
        ("parenlefttp parenleftex parenleftbt", "⎛⎜⎝"),
        ("bracketlefttp bracketleftex bracketleftbt", "⎡⎢⎣"),
        ("bracelefttp braceleftmid braceleftbt braceex", "⎧⎨⎩⎪"),
        ("parenrighttp parenrightex parenrightbt", "⎞⎟⎠"),
        ("bracketrighttp bracketrightex bracketrightbt", "⎤⎥⎦"),
        ("bracerighttp bracerightmid bracerightbt", "⎫⎬⎭"),
        ("integralex arrowvertex arrowhorizex", "⎮⏐⎯"),
        ("copyrightserif registerserif trademarkserif", "©®™"),
        ("copyrightsans registersans trademarksans", "©®™"),
    ] {
        let text: String = names.split(' ').filter_map(glyph_to_char).collect();
        assert_eq!(text, signs, "{names}");
    }
    // Only a font can say whose a character is. Its text is read as it stands.
    let left = "a\u{F8E5}b\u{F8EE}c\u{F6D9}d\u{F731}";
    assert_eq!(expand_ligatures(left), left);
}

/// What a map says of the codes 1 to 9.
fn read(entries: &str) -> Vec<String> {
    let map = format!(
        "1 begincodespacerange <00> <FF> endcodespacerange {entries} \
         endcmap CMapName currentdict /CMap defineresource pop end end"
    );
    let map = ToUnicodeCMap::parse(map.as_bytes()).expect("a map with entries");
    (1..10).filter_map(|code| map.lookup(code)).collect()
}

#[test]
fn a_map_of_styled_letters_gives_those_letters() {
    assert_eq!(
        read("2 beginbfchar <01> <F732> <02> <F730> endbfchar"),
        ["2", "0"]
    );
    assert_eq!(
        read("1 beginbfrange <01> <03> <F737> endbfrange"),
        ["7", "8", "9"]
    );
    // From one row of Adobe's to the next, and beside letters and signs that are no private ones.
    let mixed = "1 beginbfrange <01> <03> <F6F9> endbfrange 1 beginbfrange <04> <05> <0041> \
        endbfrange 2 beginbfchar <06> <F76100E9> <07> <0025> endbfchar";
    assert_eq!(read(mixed), ["ł", "œ", "˛", "A", "B", "aé", "%"]);
    // A single character has priority over a range, as in any map.
    let both = "1 beginbfchar <02> <F724> endbfchar 1 beginbfrange <01> <03> <F731> endbfrange";
    assert_eq!(read(both), ["1", "$", "3"]);
}

/// Everything that Adobe keeps there is a sign of its fonts, whether Unicode
/// has a character for it or not.
#[test]
fn signs_and_accents_of_adobes_stand_beside_its_letters() {
    for (code, sign) in [
        ("F8EE", "⎡"),
        ("F8FE", "⎭"),
        ("F6D9", "©"),
        ("F6DB", "™"),
        ("F8E5", "\u{F8E5}"),
        ("F6BF", "\u{F6BF}"),
        ("F6C9", "\u{F6C9}"),
        ("F6D8", "\u{F6D8}"),
        ("F6DD", "\u{F6DD}"),
    ] {
        let of_a_text = format!("2 beginbfchar <01> <F731> <02> <{code}> endbfchar");
        assert_eq!(read(&of_a_text), ["1", sign], "{code}");
        let of_a_range = format!("2 beginbfrange <01> <02> <F731> <03> <03> <{code}> endbfrange");
        assert_eq!(read(&of_a_range), ["1", "2", sign], "{code}");
    }
    let bracket = "1 beginbfrange <01> <03> <F8EE> endbfrange";
    assert_eq!(read(bracket), ["⎡", "⎢", "⎣"]);
}

#[test]
fn the_icons_of_a_font_are_no_letters() {
    // The second is none of Adobe's, so the first is not either.
    for (map, icons) in [
        (
            "2 beginbfchar <01> <F773> <02> <F0E0> endbfchar",
            ["\u{F773}", "\u{F0E0}"],
        ),
        (
            "2 beginbfchar <01> <F773> <02> <F72E> endbfchar",
            ["\u{F773}", "\u{F72E}"],
        ),
        (
            "1 beginbfrange <01> <02> <F739> endbfrange",
            ["\u{F739}", "\u{F73A}"],
        ),
    ] {
        assert_eq!(read(map), icons, "{map}");
    }
    // The first and the last of the whole area, beside two that are Adobe's.
    let two = "2 beginbfchar <02> <F731> <03> <F732> endbfchar";
    for (one, icon) in [
        ("1 beginbfchar <01> <E000> endbfchar", "\u{E000}"),
        ("1 beginbfchar <01> <F8FF> endbfchar", "\u{F8FF}"),
        ("1 beginbfrange <01> <01> <E000> endbfrange", "\u{E000}"),
        ("1 beginbfrange <01> <01> <F8FF> endbfrange", "\u{F8FF}"),
    ] {
        let map = format!("{one} {two}");
        assert_eq!(read(&map), [icon, "\u{F731}", "\u{F732}"], "{map}");
    }
    // The piece of a bracket is an icon too where the others are.
    let walkie_talkie = "2 beginbfchar <01> <F8EF> <02> <E000> endbfchar";
    assert_eq!(read(walkie_talkie), ["\u{F8EF}", "\u{E000}"]);
    // One by itself can be anything.
    assert_eq!(read("1 beginbfchar <01> <F773> endbfchar"), ["\u{F773}"]);
    let with_a_space = "2 beginbfchar <01> <F773> <02> <0020> endbfchar";
    assert_eq!(read(with_a_space), ["\u{F773}", " "]);
}

/// Unicode has two more areas for private use, far from the first.
#[test]
fn icons_of_the_other_private_areas_are_no_letters_either() {
    let two = "2 beginbfchar <02> <F731> <03> <F732> endbfchar";
    for (code, icon) in [
        ("DB80DC00", "\u{F0000}"),
        ("DBBFDFFD", "\u{FFFFD}"),
        ("DBC0DC00", "\u{100000}"),
        ("DBFFDFFD", "\u{10FFFD}"),
    ] {
        let of_a_text = format!("1 beginbfchar <01> <{code}> endbfchar {two}");
        assert_eq!(read(&of_a_text), [icon, "\u{F731}", "\u{F732}"], "{code}");
        let of_a_range = format!("1 beginbfrange <01> <01> <{code}> endbfrange {two}");
        assert_eq!(read(&of_a_range), [icon, "\u{F731}", "\u{F732}"], "{code}");
    }
}

#[test]
fn letters_and_digits_stand_where_unicode_has_them() {
    let is_in_a_row = |ch: char| {
        let code = u32::from(ch);
        ORDINARY
            .iter()
            .any(|(first, last)| (first..=last).contains(&&code))
    };
    for ch in ('\0'..='\u{3FFF}').chain('\u{1F000}'..='\u{1FFFF}') {
        assert_eq!(is_in_a_row(ch), ch.is_alphanumeric(), "{ch:?}");
    }
    let apart = ORDINARY.windows(2).all(|two| two[0].1 + 1 < two[1].0);
    assert!(apart && ORDINARY.iter().all(|(first, last)| first <= last));
}

/// The hyphen of `FORM 10-K` is one that stands as high as the capitals.
#[test]
fn one_among_ordinary_letters_is_no_icon() {
    let hyphen = "2 beginbfchar <01> <F6BA> <02> <004B> endbfchar";
    assert_eq!(read(hyphen), ["-", "K"]);
    let among_digits = "1 beginbfchar <01> <F6BA> endbfchar \
        1 beginbfrange <02> <03> <0030> endbfrange";
    assert_eq!(read(among_digits), ["-", "0", "1"]);
    let of_a_range = "2 beginbfrange <01> <01> <F6BA> <02> <03> <0030> endbfrange";
    assert_eq!(read(of_a_range), ["-", "0", "1"]);
    // The letters may come later in the range, and a range may have none.
    let beside = |range: &str| {
        let map = format!("1 beginbfchar <01> <F6BA> endbfchar 1 beginbfrange {range} endbfrange");
        read(&map).remove(0)
    };
    assert_eq!(beside("<21> <7E> <0021>"), "-");
    assert_eq!(beside("<20> <50> <0000>"), "-");
    assert_eq!(beside("<20> <4F> <0000>"), "\u{F6BA}");
    assert_eq!(beside("<21> <2F> <0021>"), "\u{F6BA}");
    // Greek letters stand behind the accents, and `①` behind 224 signs.
    assert_eq!(beside("<02> <93> <0300>"), "-");
    assert_eq!(beside("<02> <E2> <2380>"), "-");
    assert_eq!(beside("<02> <E1> <2380>"), "\u{F6BA}");
    // `z` is the last letter of its row.
    assert_eq!(beside("<02> <03> <007A>"), "-");
    // One of the last letters that Unicode has.
    assert_eq!(beside("<02> <02> <D888DF79>"), "-");
    let logo = "2 beginbfchar <01> <F700> <02> <004B> endbfchar";
    assert_eq!(read(logo), ["\u{F700}", "K"]);
}

#[test]
fn every_row_stands_where_adobe_has_it() {
    let read = |codes: &str| {
        let letters = codes.chars().map(expert_letter);
        letters
            .map(|letter| letter.unwrap_or('?'))
            .collect::<String>()
    };
    // The digits as wide as they look have their 1 elsewhere.
    let fitted = "\u{F639}\u{F6DC}\u{F63A}\u{F63B}\u{F63C}\u{F63D}\u{F63E}\u{F63F}\u{F640}\u{F641}";
    assert_eq!(read(fitted), "0123456789");
    // The first and the last of each kind.
    let digits = "\u{F638}\u{F641}\u{F642}\u{F643}\u{F64C}\u{F655}\u{F65E}\u{F661}\u{F66A}";
    assert_eq!(read(digits), "09%090909");
    let signs = "\u{F64D}\u{F654}\u{F65F}\u{F660}\u{F66B}\u{F66C}\u{F6AE}\u{F6BA}\u{F6BD}";
    assert_eq!(read(signs), "₡¢,.,.(-·");
    let small = "\u{F66D}\u{F670}\u{F684}\u{F69C}\u{F6AC}\u{F6AD}\u{F6BE}\u{F6FA}\u{F6FF}";
    assert_eq!(read(small), "ăǽĳŧżiȷœž");
    let none = "\u{F637}\u{F700}\u{F720}\u{F73A}\u{F77B}\u{F7F7}\u{F800}\u{F8E4}\u{F8FF}A";
    assert_eq!(read(none), "??????????");
}

/// Some fonts name their glyphs by the codes. An icon may have such a name, too.
#[test]
fn names_that_are_codes_are_read_as_the_codes_of_a_map() {
    let read = |names: &[&str]| -> String {
        let names = names.iter().map(|name| Object::from(*name));
        let mut differences = vec![Object::from(1)];
        differences.extend(names);
        let encoding = dictionary! { "Differences" => differences };
        let read = parse_encoding_dictionary(&Document::new(), &encoding, None);
        let map = read.expect("an encoding with names").map;
        (1..=255).filter_map(|code| map.get(&code)).collect()
    };
    assert_eq!(read(&["uniF731", "uniF739", "uF6DC"]), "191");
    assert_eq!(read(&["uniF731", "zerooldstyle"]), "10");
    assert_eq!(read(&["uniF8EE", "uniF8F0"]), "⎡⎣");
    assert_eq!(read(&["uniF731", "uniE000"]), "\u{F731}\u{E000}");
    assert_eq!(read(&["uniF731", "uF0000"]), "\u{F731}\u{F0000}");
    assert_eq!(read(&["uniF731", "space"]), "\u{F731} ");
}

/// More private characters than there are, again and again.
#[test]
fn wide_ranges_are_read_soon() {
    let entries = "<0000> <FFFF> <0000> <0000> <FFFF> <F721> ".repeat(20_000);
    let started = std::time::Instant::now();
    assert_eq!(
        read(&format!("40000 beginbfrange {entries} endbfrange")).len(),
        9
    );
    assert!(started.elapsed().as_secs() < 5);
}
