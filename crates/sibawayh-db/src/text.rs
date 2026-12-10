//! The search forms, the same as the lexicon build's (scripts/lexicon/build.py `strip`, `fold`), and the cleaning of
//! what a reader types or pastes into the search ([`query`]).

use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

/// the tatweel (kashida), which only draws a letter longer
const TATWEEL: char = '\u{0640}';

/// the build's MARKS: U+0610-061A, U+064B-065F, U+0670, U+06D6-06ED, U+08D3-08FF, and the tatweel U+0640
pub(crate) fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED | 0x08D3..=0x08FF) || c == TATWEEL
}

/// NFC, trimmed
pub fn nfc(s: &str) -> String {
    s.trim().nfc().collect()
}

/// The word a reader typed or pasted: the invisible format characters a web page, a PDF or
/// Shamela leave in it off, the presentation forms taken to their letters, the tatweel off (it only draws a letter
/// longer: كَـتَبَ is كَتَبَ), NFC, the punctuation and spaces around it trimmed, and the spaces within it one; a
/// mark's presentation form is the mark. Its marks stay: they choose the vowelled word.
pub fn query(s: &str) -> String {
    let mut letters = String::with_capacity(s.len());
    for c in s.chars().filter(|&c| !is_format(c)) {
        if is_presentation_mark(c) {
            // NFKC gives a space or a tatweel and the mark: the mark (the tatweel goes below)
            letters.extend(c.to_string().nfkc().filter(|&m| is_mark(m)));
        } else if is_presentation_form(c) {
            letters.extend(c.to_string().nfkc().map(letter));
        } else {
            letters.push(letter(c));
        }
    }
    let composed: String = letters.chars().filter(|&c| c != TATWEEL).nfc().collect();
    composed
        .trim_matches(|c: char| c.is_whitespace() || is_punctuation(c))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A query of single letters typed with spaces (`ك ت ب`), joined (`كتب`), which the search also looks up;
/// None for any other query.
pub fn joined_letters(s: &str) -> Option<String> {
    let letters: Vec<&str> = s.split_whitespace().collect();
    (letters.len() > 1 && letters.iter().all(|l| l.chars().count() == 1)).then(|| letters.concat())
}

/// The search form of a cleaned `query` ([`fold`]); single letters typed with spaces joined.
pub fn search_form(query: &str) -> String {
    let folded = fold(query);
    joined_letters(&folded).unwrap_or(folded)
}

/// `folded` as one FTS5 phrase, its quotes doubled: never read as FTS syntax.
pub(crate) fn fts_phrase(folded: &str) -> String {
    format!("\"{}\"", folded.replace('"', "\"\""))
}

/// A letter as the search reads it: a Persian keyboard's letters as the Arabic ones.
fn letter(c: char) -> char {
    match c {
        'ک' => 'ك',
        'ی' => 'ي',
        'ہ' | 'ۀ' => 'ه',
        c => c,
    }
}

/// the format characters: the zero-width ones and the bidi marks (U+200B-200F), the embeddings and isolates
/// (U+202A-202E, U+2066-2069), the word joiner (U+2060), the Arabic letter mark (U+061C), the BOM (U+FEFF), and the
/// combining grapheme joiner (U+034F) the app drew after a word-final mark up to 1.0.2 (U+200C since)
pub(crate) fn is_format(c: char) -> bool {
    matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060 | 0x2066..=0x2069 | 0x061C | 0xFEFF | 0x034F)
}

/// the Arabic presentation forms A and B (U+FB50-FDFF, U+FE70-FEFF), which NFKC takes to their letters
fn is_presentation_form(c: char) -> bool {
    matches!(c as u32, 0xFB50..=0xFDFF | 0xFE70..=0xFEFE)
}

/// the presentation forms of the marks, isolated and on a tatweel (U+FE70-FE7F)
fn is_presentation_mark(c: char) -> bool {
    matches!(c as u32, 0xFE70..=0xFE7F)
}

/// the punctuation a word is quoted or ended with: ASCII, the Arabic comma, semicolon, question mark and full stop,
/// the guillemets, the curly quotes, the dashes, the ellipsis, the Qur'an's ornate parentheses
fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(
            c,
            '،' | '؛' | '؟' | '۔' | '٪' | '٭' | '«' | '»' | '‹' | '›' | '“' | '”' | '‘' | '’' | '„' | '‐'
                ..='―' | '…' | '﴾' | '﴿'
        )
}

/// the letters without marks or tatweel (`derivatives.bare`); NFC, not trimmed, as the build's
pub fn strip(s: &str) -> String {
    s.nfc().filter(|&c| !is_mark(c)).collect()
}

/// the search form: marks and tatweel off, أإآٱ to ا, ى to ي, ة to ه (`derivatives.folded`, `items.search`)
pub fn fold(s: &str) -> String {
    strip(s)
        .chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            c => c,
        })
        .collect()
}

/// Where `folded` (a query's search form, [`fold`]) is in `text`: the byte ranges in `text` whose search form is it,
/// in order, not overlapping (stage two's hits). `text` is folded a letter at a time, each letter with
/// the marks that follow it, so each range starts on a letter and ends after its marks.
pub fn find_folded(text: &str, folded: &str) -> Vec<(usize, usize)> {
    if folded.is_empty() {
        return Vec::new();
    }
    // the search form of `text`, and for each of its bytes the range of `text` it comes from
    let mut search = String::with_capacity(text.len());
    let mut from: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    let mut starts: Vec<usize> = text
        .char_indices()
        .filter(|&(_, c)| canonical_combining_class(c) == 0 && !is_mark(c))
        .map(|(i, _)| i)
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(text.len());
    for w in starts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let f = fold(text.get(a..b).unwrap_or_default());
        search.push_str(&f);
        from.extend(std::iter::repeat_n((a, b), f.len()));
    }
    search.match_indices(folded).filter_map(|(i, m)| Some((from.get(i)?.0, from.get(i + m.len() - 1)?.1))).collect()
}

/// whether `s` has harakat: marks other than the tatweel, which draws a letter longer and is no haraka (كـتب
/// is كتب typed bare)
pub fn has_harakat(s: &str) -> bool {
    s.chars().any(|c| is_mark(c) && c != TATWEEL)
}

/// Whether an item's name is spelled exactly as the cleaned `query`: the same letters, harakat aside
/// ([`strip`]), single letters typed with spaces also joined; no letter folded (أبو is not ابو).
pub fn spelled_as(name: &str, query: &str) -> bool {
    let (name, typed) = (strip(name), strip(query));
    name == typed || joined_letters(&typed).is_some_and(|joined| joined == name)
}

/// The cleaned `query` without its leading attached particles: the forms the search tries, in order, when the
/// lexicon has no item for the word as typed: و or ف, then ب ل or ك, each letter
/// taken off with its marks, the fewest first (وبالكتاب: بالكتاب, then الكتاب); a ل taken off before another ل
/// leaves the article, its alif written back (للمكتب: المكتب). None for several words, a word starting with a mark,
/// or a word that is all particles.
pub fn without_particles(query: &str) -> Vec<String> {
    // each letter's place, its marks after it
    let letters: Vec<(usize, char)> = query.char_indices().filter(|&(_, c)| !is_mark(c)).collect();
    let letter = |n: usize| letters.get(n).map(|&(_, c)| c);
    if query.contains(char::is_whitespace) || letters.first().is_none_or(|&(at, _)| at != 0) {
        return Vec::new();
    }
    // the word after its first `n` letters
    let after = |n: usize| -> Option<String> {
        let &(at, next) = letters.get(n)?;
        let rest = query.get(at..)?;
        Some(if letter(n - 1) == Some('ل') && next == 'ل' { format!("ا{rest}") } else { rest.to_owned() })
    };
    let mut forms = Vec::new();
    if matches!(letter(0), Some('و' | 'ف' | 'ب' | 'ل' | 'ك')) {
        forms.extend(after(1));
        if matches!(letter(0), Some('و' | 'ف')) && matches!(letter(1), Some('ب' | 'ل' | 'ك')) {
            forms.extend(after(2));
        }
    }
    forms
}

#[cfg(test)]
mod tests {
    use super::*;

    // the hits of a search form in a text, as byte ranges of the text with its marks: each letter with the
    // marks after it, a hamza written as a mark on its seat, a tatweel, and an end-of-text hit
    #[test]
    fn d2_find_folded_maps_the_search_form_back_to_the_text() {
        let text = "قال: تَحْتاجُ إليه، وتحتاج.";
        let hits = find_folded(text, "تحتاج");
        let got: Vec<&str> = hits.iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(got, ["تَحْتاجُ", "تحتاج"]);
        // و + U+0654 (hamza above) is ؤ when composed: folded as the text's own letters are
        let text = "سو\u{654}ال وسـؤال آخر";
        let got: Vec<&str> = find_folded(text, "سؤال").iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(got, ["سو\u{654}ال", "سـؤال"]);
        let got: Vec<&str> = find_folded(text, "اخر").iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(got, ["آخر"]);
        // a text starting with a mark, an empty query, no hit
        assert_eq!(find_folded("\u{64e}ب", "ب"), [(2, 4)]);
        assert!(find_folded(text, "").is_empty());
        assert!(find_folded(text, "زز").is_empty());
        // non-overlapping, in order
        assert_eq!(find_folded("ااا", "اا"), [(0, 4)]);
    }

    // each class of what a paste brings, on both sides: the word itself unchanged
    #[test]
    fn b3_query_cleans_what_a_paste_brings() {
        for mark in
            ['\u{200B}', '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{202B}', '\u{2067}', '\u{061C}', '\u{FEFF}']
        {
            assert_eq!(query(&format!("{mark}كت{mark}ب{mark}")), "كتب", "{:X}", mark as u32);
        }
        assert_eq!(query("ﻛﺘﺐ"), "كتب", "presentation forms B");
        assert_eq!(query("ﻻ"), "لا", "the lam-alif ligature");
        assert_eq!(query("ﮐ"), "ك", "a Persian presentation form: its letter, as the Arabic");
        for q in ["كتب.", "كتب؟", "«كتب»", "(كتب)", "\"كتب\"", "،كتب!", "﴿كتب﴾", "…كتب…", " كتب\n"]
        {
            assert_eq!(query(q), "كتب", "{q}");
        }
        assert_eq!(query("كُتُبٌ؟"), "كُتُبٌ", "the marks stay");
        assert_eq!(query("ج  ف\tق"), "ج ف ق", "the spaces within are one");
        assert_eq!(query("كت.ب"), "كت.ب", "within the word, kept");
        assert_eq!(query("کتب ریح"), "كتب ريح", "Persian letters as the Arabic");
        assert_eq!(query("ہ ۀ"), "ه ه", "the Persian and Urdu heh");
        assert_eq!(query("«»"), "");
        // the tatweel, wherever it is drawn, with harakat or none (2026-11-30)
        for (q, clean) in [("كَـتَبَ", "كَتَبَ"), ("النُّـور", "النُّور"), ("ـكتبـ", "كتب"), ("ـ كتب ـ", "كتب"), ("ـ", "")]
        {
            assert_eq!(query(q), clean, "{q}");
        }
        assert_eq!(query("ك\u{FCF2}تب"), "ك\u{064E}\u{0651}تب", "a ligature of tatweel, shadda and fatha: the marks");
    }

    // single letters with spaces are also looked up joined; anything else is not
    #[test]
    fn b1_spaced_letters_are_joined() {
        assert_eq!(joined_letters("ك ت ب").as_deref(), Some("كتب"));
        assert_eq!(joined_letters("ج ف ق").as_deref(), Some("جفق"));
        assert_eq!(joined_letters("ا ب"), Some("اب".to_string()));
        for no in ["كتب", "ك", "كت ب", "كتب الله", ""] {
            assert_eq!(joined_letters(no), None, "{no}");
        }
    }

    // an item's name is spelled as typed when its letters are, harakat aside; no letter is folded
    #[test]
    fn b3_an_items_name_spelled_as_typed() {
        for (name, typed) in
            [("ريح", "ريح"), ("ريح", "رِيحٌ"), ("نَيْسَابُورُ", "نيسابور"), ("كتب", "ك ت ب"), ("ج ف ق", "ج ف ق")]
        {
            assert!(spelled_as(name, typed), "{name} as {typed}");
        }
        for (name, typed) in [("روح", "ريح"), ("أبو", "ابو"), ("ريح", "ريحة"), ("ج ف ق", "جفق"), ("كتب", "كت ب")]
        {
            assert!(!spelled_as(name, typed), "{name} as {typed}");
        }
    }

    // stage two searches spaced single letters joined, folded; any other query folded as it is
    #[test]
    fn d2_the_search_form_joins_spaced_letters() {
        assert_eq!(search_form("ت ح ت ا ج"), "تحتاج");
        assert_eq!(search_form("أ ة ى"), "اهي");
        assert_eq!(search_form("تَحْتاجُ"), "تحتاج");
        assert_eq!(search_form("كتب الله"), "كتب الله");
    }

    // the query is one FTS5 phrase whatever it holds
    #[test]
    fn d2_the_fts_phrase_doubles_quotes() {
        assert_eq!(fts_phrase("كتب"), "\"كتب\"");
        assert_eq!(fts_phrase("a\"b OR c"), "\"a\"\"b OR c\"");
    }

    // a mark in its presentation form (U+FE70-FE7F, a PDF's or an old page's) is the mark, not a space and
    // the mark; the forms of the letters around them still fold
    #[test]
    fn b3_a_pasted_mark_is_the_mark() {
        assert_eq!(query("كتب\u{FE70}"), "كتب\u{064B}", "tanwin fatha, isolated");
        assert_eq!(query("ك\u{FE77}تب"), "ك\u{064E}تب", "fatha, medial");
        assert_eq!(query("كت\u{FE7C}ب"), "كت\u{0651}ب", "shadda, isolated");
        assert_eq!(query("\u{FEDB}\u{FE98}\u{FE90}\u{FE70}"), "كتب\u{064B}");
    }

    // the derived columns are the build's strip and fold exactly; its own pairs: كُتُبٌ → كتب, والكبة → والكبه,
    // إِجذاعه → اجذاعه
    #[test]
    fn a2_strip_and_fold_match_the_build() {
        assert_eq!(fold("كُتُبٌ"), "كتب");
        assert_eq!(strip("والكبة"), "والكبة");
        assert_eq!(fold("والكبة"), "والكبه");
        assert_eq!(fold("إِجذاعه"), "اجذاعه");
        assert_eq!(fold("مُصْطَفَى"), "مصطفي");
        assert!(has_harakat("قَوْل") && !has_harakat("قول"));
        // a tatweel is no haraka, wherever it is drawn; with a haraka beside it, the word is vowelled
        assert!(!has_harakat("كـتب") && !has_harakat("ـكتب") && !has_harakat("كتبـ") && has_harakat("كَـتب"));
        // NFC, and no trim (a page's text keeps its spaces)
        assert_eq!(fold(" كِتابٌ \n"), " كتاب \n");
        assert_eq!(strip("\u{0627}\u{0653}"), "آ"); // ا + madda above composes to آ (NFC), then stays a letter
        assert_eq!(fold("\u{0627}\u{0653}"), "ا");
        // the alif wasla and the rarer marks of vocalized texts, which the keyboard types: ٱ as ا, the dagger alif off,
        // a hamza mark composed with its letter (NFC) then folded
        assert_eq!(fold("وَٱلْكِتَابُ"), "والكتاب");
        assert_eq!(fold("هٰذا"), "هذا");
        assert_eq!(fold("\u{0627}\u{0654}\u{0627}\u{0655}\u{0648}\u{0654}\u{064A}\u{0654}"), "ااؤئ");
        assert_eq!(nfc("  كتب "), "كتب");
    }

    // the word without its leading attached particles, the fewest letters first, each taken
    // off with its marks; لل as ال; nothing for several words, a word starting with a mark or all particles
    #[test]
    fn b9_a_word_without_its_attached_particles() {
        for (q, forms) in [
            ("والمكتب", &["المكتب"][..]),
            ("للمكتب", &["المكتب"]),
            ("وبالكتاب", &["بالكتاب", "الكتاب"]),
            ("وللمكتب", &["للمكتب", "المكتب"]),
            ("فكتب", &["كتب", "تب"]),
            ("كالكتاب", &["الكتاب"]),
            ("بكتاب", &["كتاب"]),
            ("وَالْكِتَابُ", &["الْكِتَابُ"]),
            ("لِلْمَكْتَبِ", &["الْمَكْتَبِ"]),
            ("فَبِالْكِتَابِ", &["بِالْكِتَابِ", "الْكِتَابِ"]),
            ("ولد", &["لد", "د"]),
            ("وب", &["ب"]),
        ] {
            assert_eq!(without_particles(q), forms, "{q}");
        }
        // ب ل ك follow و or ف only, and no other letter is a particle
        for none in ["كتب الله", "و", "\u{64e}وكتب", "مكتب", "تحتاج", "بو ب", ""] {
            assert!(without_particles(none).is_empty(), "{none}");
        }
        assert_eq!(without_particles("بوكتب"), ["وكتب"]);
    }
}
