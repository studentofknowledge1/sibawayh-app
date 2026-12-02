//! Translations: on any item or word, by its UUID, several per language, none twice
//! ([`normalize`]).

use std::collections::BTreeSet;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use utoipa::ToSchema;
use uuid::Uuid;

use super::UserDb;
use crate::error::{Error, Result};
use crate::nodes::NodeKind;
use crate::text::is_format;

/// A translation of an item or a word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Translation {
    /// the item's or the word's UUID
    pub target: Uuid,
    /// an item or a word
    pub kind: NodeKind,
    /// the item or the word as the lexicon showed it when the translation was added: it names the node in the list
    /// even after a new lexicon.db no longer has the UUID
    pub label: String,
    /// the language, a code such as `en` or `pt-br` (lower case)
    pub lang: String,
    /// the translation, its spaces trimmed and single
    pub text: String,
}

/// The form two translations are compared in: without the Arabic marks it names and the
/// invisible format characters the search drops too, lower case, NFC, spaces trimmed and single. Every other
/// mark counts.
pub fn normalize(text: &str) -> String {
    let bare: String =
        text.chars().filter(|&c| !is_ignored_mark(c) && !is_format(c)).flat_map(char::to_lowercase).nfc().collect();
    single_spaces(&bare)
}

/// The marks a comparison of translations ignores: tanwin, the harakat, shadda, sukun (U+064B to U+0652), the dagger alif and tatweel.
fn is_ignored_mark(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}' | '\u{0640}')
}

fn single_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A language code: letters, digits and `-`, starting with a letter, at most 35 (BCP 47's longest), in lower case.
pub(crate) fn language(lang: &str) -> Result<String> {
    let l = lang.trim().to_ascii_lowercase();
    let ok = l.len() <= 35
        && l.starts_with(|c: char| c.is_ascii_alphabetic())
        && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok {
        Ok(l)
    } else {
        Err(Error::Invalid(format!("not a language code: «{lang}»")))
    }
}

impl Translation {
    /// The translation as kept: its language a code in lower case, its text NFC with single spaces and no format
    /// character around it (one inside, a Persian ZWNJ, is the text's), not empty.
    pub(crate) fn checked(self) -> Result<Self> {
        let lang = language(&self.lang)?;
        let trimmed = self.text.trim_matches(|c: char| c.is_whitespace() || is_format(c));
        let text = single_spaces(&trimmed.nfc().collect::<String>());
        if normalize(&text).is_empty() {
            return Err(Error::Invalid("a translation cannot be empty".into()));
        }
        Ok(Translation { lang, text, ..self })
    }

    /// Adds it, unless the node has it already in that language: true if added.
    pub(crate) fn insert(&self, db: &rusqlite::Connection) -> Result<bool> {
        let n = db
            .prepare_cached(
                "INSERT INTO translation(target, kind, label, lang, text, norm) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(target, lang, norm) DO NOTHING",
            )?
            .execute(params![
                self.target.to_string(),
                self.kind.as_str(),
                self.label,
                self.lang,
                self.text,
                normalize(&self.text)
            ])?;
        Ok(n == 1)
    }
}

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<Translation> {
    let target: String = r.get(0)?;
    let kind: String = r.get(1)?;
    let bad = |what: &str| rusqlite::Error::InvalidColumnType(0, what.to_string(), rusqlite::types::Type::Text);
    Ok(Translation {
        target: Uuid::parse_str(&target).map_err(|_| bad("target"))?,
        kind: NodeKind::parse(&kind).ok_or_else(|| bad("kind"))?,
        label: r.get(2)?,
        lang: r.get(3)?,
        text: r.get(4)?,
    })
}

const FIELDS: &str = "target, kind, label, lang, text";

impl UserDb {
    /// Adds a translation; the same one again (as translations are compared) is
    /// [`Error::Duplicate`]. Returns it as kept.
    pub fn add_translation(&self, t: Translation) -> Result<Translation> {
        let t = t.checked()?;
        if t.insert(&self.conn)? {
            Ok(t)
        } else {
            Err(Error::Duplicate(format!("{} has «{}» in {} already", t.target, t.text, t.lang)))
        }
    }

    /// Deletes the translation of `target` in `lang` that is `text` (as translations are compared); the
    /// one deleted, None when there was none.
    pub fn delete_translation(&self, target: Uuid, lang: &str, text: &str) -> Result<Option<Translation>> {
        let lang = language(lang)?;
        let mut st = self.conn.prepare_cached(&format!(
            "DELETE FROM translation WHERE target = ?1 AND lang = ?2 AND norm = ?3 RETURNING {FIELDS}"
        ))?;
        let mut rows = st.query_map(params![target.to_string(), lang, normalize(text)], read)?;
        Ok(rows.next().transpose()?)
    }

    /// The translations, of one node or all, in one language or all: by node, then language, in the order added.
    pub fn translations(&self, target: Option<Uuid>, lang: Option<&str>) -> Result<Vec<Translation>> {
        let lang = lang.map(language).transpose()?;
        // a query per branch, each on its index (`translation(target, …)`, `translation_lang`)
        let (filter, args): (&str, Vec<String>) = match (target, lang) {
            (Some(t), Some(l)) => ("WHERE target = ?1 AND lang = ?2", vec![t.to_string(), l]),
            (Some(t), None) => ("WHERE target = ?1", vec![t.to_string()]),
            (None, Some(l)) => ("WHERE lang = ?1", vec![l]),
            (None, None) => ("", vec![]),
        };
        let mut st = self
            .conn
            .prepare_cached(&format!("SELECT {FIELDS} FROM translation {filter} ORDER BY target, lang, id"))?;
        let rows = st.query_map(rusqlite::params_from_iter(args), read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Which of `targets` have a translation in the preferred translation language, and that
    /// language; none when it is not set. One query, on the index `translation(target, lang, …)`.
    pub fn translated(&self, targets: &BTreeSet<Uuid>) -> Result<(String, BTreeSet<Uuid>)> {
        let lang = self.interface()?.translation_language;
        if lang.is_empty() || targets.is_empty() {
            return Ok((lang, BTreeSet::new()));
        }
        let list = serde_json::to_string(&targets.iter().map(Uuid::to_string).collect::<Vec<_>>())?;
        let mut st = self.conn.prepare_cached(
            "SELECT DISTINCT target FROM translation
              WHERE target IN (SELECT value FROM json_each(?1)) AND lang = ?2 ORDER BY target",
        )?;
        let rows = st.query_map(params![list, lang], |r| r.get::<_, String>(0))?;
        let mut found = BTreeSet::new();
        for t in rows {
            found.extend(Uuid::parse_str(&t?).ok());
        }
        Ok((lang, found))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // two translations are one ignoring case, the Arabic marks and extra spaces; other accents and
    // different words stay different
    #[test]
    fn f2_translations_compare_ignoring_case_arabic_marks_and_spaces() {
        assert_eq!(normalize(" Book "), "book");
        assert_eq!(normalize("BOOK"), normalize("book"));
        assert_eq!(normalize("a  written\tbook"), "a written book");
        assert_ne!(normalize("pêche"), normalize("péché"), "other accents count");
        assert_ne!(normalize("écrit"), normalize("ecrit"));
        assert_eq!(normalize("pe\u{0302}che"), normalize("pêche"), "the same text decomposed");
        assert_eq!(normalize("PÊCHE"), normalize("pêche"));
        assert_eq!(normalize("كُتُبٌ"), normalize("كتب"), "damma and tanwin");
        assert_eq!(normalize("كَتَّبْ"), normalize("كتب"), "shadda and sukun");
        assert_eq!(normalize("هٰذا"), normalize("هذا"), "dagger alif");
        assert_ne!(normalize("أ"), normalize("ا"), "a hamza is not a haraka");
        assert_eq!(normalize("كِتَاب"), normalize("كتاب"));
        assert_eq!(normalize("كتـاب"), normalize("كتاب"), "tatweel");
        assert_ne!(normalize("book"), normalize("books"));
        assert_ne!(normalize("writing"), normalize("book"));
        assert_eq!(normalize(" \u{064E} "), "", "marks alone are nothing");
        // the invisible format characters a web page or a PDF leave are not part of the text
        for pasted in ["book\u{200F}", "\u{200F}book", "bo\u{200D}ok", "\u{FEFF}book\u{2069}"] {
            assert_eq!(normalize(pasted), "book", "{pasted:?}");
        }
        assert_eq!(normalize("\u{200F}"), "");
    }

    // a translation is kept without the format characters around it; one inside it (a Persian ZWNJ) stays
    #[test]
    fn f2_a_translation_is_kept_without_format_characters_around_it() {
        let t = |text: &str| Translation {
            target: Uuid::nil(),
            kind: NodeKind::Word,
            label: "x".into(),
            lang: "fa".into(),
            text: text.into(),
        };
        assert_eq!(t("\u{200F} book \u{200E}").checked().unwrap().text, "book");
        assert_eq!(t("می\u{200C}نویسد\u{200F}").checked().unwrap().text, "می\u{200C}نویسد");
        assert!(matches!(t("\u{200F}\u{200E}").checked(), Err(Error::Invalid(_))));
    }

    // of the nodes asked, those with a translation in the preferred language, each once; none
    // while no language is set
    #[test]
    fn f4_translated_lists_the_nodes_translated_in_the_preferred_language() {
        let db = UserDb::open_in_memory().unwrap();
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let add = |target, lang: &str, text: &str| {
            let t =
                Translation { target, kind: NodeKind::Word, label: "x".into(), lang: lang.into(), text: text.into() };
            db.add_translation(t).unwrap();
        };
        add(a, "en", "book");
        add(a, "en", "writing");
        add(b, "fr", "livre");
        let all = BTreeSet::from([a, b, c]);
        assert_eq!(db.translated(&all).unwrap(), (String::new(), BTreeSet::new()), "no language set");
        db.set_interface(super::super::InterfaceChange {
            translation_language: Some("EN".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(db.translated(&all).unwrap(), ("en".into(), BTreeSet::from([a])));
        assert_eq!(db.translated(&BTreeSet::from([b, c])).unwrap().1, BTreeSet::new());
        assert_eq!(db.translated(&BTreeSet::new()).unwrap().1, BTreeSet::new());
        db.set_interface(super::super::InterfaceChange {
            translation_language: Some("fr".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(db.translated(&all).unwrap(), ("fr".into(), BTreeSet::from([b])));
    }

    // a language is a code, in lower case; anything else is refused
    #[test]
    fn f1_a_language_is_a_code() {
        assert_eq!(language(" EN ").unwrap(), "en");
        assert_eq!(language("pt-BR").unwrap(), "pt-br");
        for bad in ["", "-en", "e n", "en;", "1en", &"a".repeat(36)] {
            assert!(matches!(language(bad), Err(Error::Invalid(_))), "{bad}");
        }
    }
}
