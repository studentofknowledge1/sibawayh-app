//! The interface's settings in user.db: its language, its Arabic font,
//! the font size, the theme, the view and the preferred translation language. Each is
//! kept under its own key, as JSON; a key unset, or holding what this version cannot read, is the default.

use std::ops::RangeInclusive;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::translations::language;
use super::UserDb;
use crate::error::{Error, Result};

/// The interface's language: Arabic by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Arabic, right-to-left
    #[default]
    Ar,
    /// English, left-to-right
    En,
}

/// The Arabic font, one of the bundled naskh fonts, Amiri by default; one stored that this version
/// no longer bundles (Noto Naskh Arabic, dropped) is read as the default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum Font {
    /// Amiri
    #[default]
    Amiri,
    /// Scheherazade New
    #[serde(rename = "Scheherazade New")]
    ScheherazadeNew,
    /// Lateef (SIL)
    Lateef,
    /// Harmattan (SIL)
    Harmattan,
    /// KacstNaskh (KACST, from Arabeyes)
    KacstNaskh,
}

/// The theme: light by default, the themes in the order the top bar's button cycles them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// dark text on a light ground
    #[default]
    Light,
    /// dark brown ink on cream paper, for long reading
    Reading,
    /// light text on a dark ground
    Dark,
}

/// The view: advanced by default, the first builds showing everything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum View {
    /// the simple view
    Simple,
    /// the advanced view
    #[default]
    Advanced,
}

/// The font sizes the settings take, in CSS pixels.
pub const FONT_SIZES: RangeInclusive<u8> = 12..=32;
/// The font size when the user has set none.
pub const DEFAULT_FONT_SIZE: u8 = 18;

/// The interface's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Interface {
    /// the interface's language
    pub language: Language,
    /// the Arabic font
    pub font: Font,
    /// the font size in CSS pixels, 12 to 32
    #[schema(minimum = 12, maximum = 32)]
    pub font_size: u8,
    /// the theme
    pub theme: Theme,
    /// the view
    pub view: View,
    /// the preferred translation language, a language code in lower case: the tree marks the nodes
    /// translated in it (`POST /v1/translations/translated`); empty, none, by default
    pub translation_language: String,
}

impl Default for Interface {
    fn default() -> Self {
        Interface {
            language: Language::default(),
            font: Font::default(),
            font_size: DEFAULT_FONT_SIZE,
            theme: Theme::default(),
            view: View::default(),
            translation_language: String::new(),
        }
    }
}

/// A change of the interface's settings, or the settings of an export file: what is left out stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InterfaceChange {
    /// the interface's language
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// the Arabic font
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<Font>,
    /// the font size in CSS pixels, 12 to 32
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(minimum = 12, maximum = 32)]
    pub font_size: Option<u8>,
    /// the theme
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// the view
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    /// the preferred translation language, a language code; empty for none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation_language: Option<String>,
}

impl From<Interface> for InterfaceChange {
    fn from(i: Interface) -> Self {
        InterfaceChange {
            language: Some(i.language),
            font: Some(i.font),
            font_size: Some(i.font_size),
            theme: Some(i.theme),
            view: Some(i.view),
            translation_language: Some(i.translation_language),
        }
    }
}

impl InterfaceChange {
    /// The change, if every value in it is one the settings take (a font size in [`FONT_SIZES`], a language code or
    /// empty), the language code in lower case.
    pub fn checked(self) -> Result<Self> {
        if let Some(s) = self.font_size.filter(|s| !FONT_SIZES.contains(s)) {
            return Err(Error::Invalid(format!(
                "the font size is {} to {}: {s}",
                FONT_SIZES.start(),
                FONT_SIZES.end()
            )));
        }
        let translation_language = self.translation_language.as_deref().map(preferred).transpose()?;
        Ok(InterfaceChange { translation_language, ..self })
    }

    /// How many settings it sets.
    pub fn len(&self) -> u64 {
        let set = [
            self.language.is_some(),
            self.font.is_some(),
            self.font_size.is_some(),
            self.theme.is_some(),
            self.view.is_some(),
            self.translation_language.is_some(),
        ];
        set.into_iter().map(u64::from).sum()
    }

    /// It sets nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

const LANGUAGE: &str = "interface.language";
const FONT: &str = "interface.font";
const FONT_SIZE: &str = "interface.font_size";
const THEME: &str = "interface.theme";
const VIEW: &str = "interface.view";
const TRANSLATION_LANGUAGE: &str = "interface.translation_language";

/// The preferred translation language as kept: a language code in lower case, or empty for none.
fn preferred(lang: &str) -> Result<String> {
    if lang.trim().is_empty() {
        Ok(String::new())
    } else {
        language(lang)
    }
}

impl UserDb {
    fn json_setting<T: DeserializeOwned>(&self, key: &str) -> rusqlite::Result<Option<T>> {
        Ok(self.setting(key)?.and_then(|v| serde_json::from_str(&v).ok()))
    }

    fn set_json_setting<T: Serialize>(&self, key: &str, value: Option<T>) -> Result<()> {
        if let Some(v) = value {
            let json = serde_json::to_string(&v).map_err(|e| Error::Invalid(e.to_string()))?;
            self.set_setting(key, &json)?;
        }
        Ok(())
    }

    /// The interface's settings; the default where the user set nothing, or set what this version cannot read.
    pub fn interface(&self) -> Result<Interface> {
        let d = Interface::default();
        Ok(Interface {
            language: self.json_setting(LANGUAGE)?.unwrap_or(d.language),
            font: self.json_setting(FONT)?.unwrap_or(d.font),
            font_size: self.json_setting(FONT_SIZE)?.filter(|s| FONT_SIZES.contains(s)).unwrap_or(d.font_size),
            theme: self.json_setting(THEME)?.unwrap_or(d.theme),
            view: self.json_setting(VIEW)?.unwrap_or(d.view),
            translation_language: self
                .json_setting::<String>(TRANSLATION_LANGUAGE)?
                .and_then(|l| preferred(&l).ok())
                .unwrap_or(d.translation_language),
        })
    }

    /// Saves what `change` sets, checked ([`InterfaceChange::checked`]), in one transaction; leaves the rest.
    /// Returns the settings as changed.
    pub fn set_interface(&self, change: InterfaceChange) -> Result<Interface> {
        let tx = self.conn.unchecked_transaction()?;
        self.write_interface(change)?;
        tx.commit()?;
        self.interface()
    }

    /// Writes what `change` sets, checked, within the caller's transaction.
    pub(super) fn write_interface(&self, change: InterfaceChange) -> Result<()> {
        let c = change.checked()?;
        self.set_json_setting(LANGUAGE, c.language)?;
        self.set_json_setting(FONT, c.font)?;
        self.set_json_setting(FONT_SIZE, c.font_size)?;
        self.set_json_setting(THEME, c.theme)?;
        self.set_json_setting(VIEW, c.view)?;
        self.set_json_setting(TRANSLATION_LANGUAGE, c.translation_language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // the interface's settings are the defaults on a new user.db, kept as set, each left out unchanged; the
    // reading theme among them, kept as "reading"
    #[test]
    fn k2_interface_settings_default_and_kept() {
        let db = UserDb::open_in_memory().unwrap();
        assert_eq!(db.interface().unwrap(), Interface::default());
        let set = db
            .set_interface(InterfaceChange { theme: Some(Theme::Dark), font_size: Some(24), ..Default::default() })
            .unwrap();
        assert_eq!(set, Interface { theme: Theme::Dark, font_size: 24, ..Interface::default() });
        let set = db.set_interface(InterfaceChange { font: Some(Font::Harmattan), ..Default::default() }).unwrap();
        assert_eq!(set, Interface { theme: Theme::Dark, font_size: 24, font: Font::Harmattan, ..Default::default() });
        assert_eq!(db.interface().unwrap(), set);
        let reading = db.set_interface(InterfaceChange { theme: Some(Theme::Reading), ..Default::default() }).unwrap();
        assert_eq!(reading, Interface { theme: Theme::Reading, ..set }, "the rest left");
        assert_eq!(db.interface().unwrap(), reading);
        assert_eq!(db.setting(THEME).unwrap().as_deref(), Some("\"reading\""), "in user.db");
    }

    // a font size out of range is refused and nothing of the change is saved; a stored value this version cannot
    // read, each one, is the default: not JSON, or JSON naming no choice (a theme this version lacks)
    #[test]
    fn k2_font_size_out_of_range_refused_and_unreadable_values_default() {
        let db = UserDb::open_in_memory().unwrap();
        for size in [0, 11, 33, 255] {
            let change = InterfaceChange { font_size: Some(size), theme: Some(Theme::Dark), ..Default::default() };
            assert!(matches!(db.set_interface(change), Err(Error::Invalid(_))), "{size}");
        }
        assert_eq!(db.interface().unwrap(), Interface::default());
        for edge in [12, 32] {
            assert_eq!(
                db.set_interface(InterfaceChange { font_size: Some(edge), ..Default::default() }).unwrap().font_size,
                edge
            );
        }
        // read after each one, on a new user.db: a key stored twice before one read would hide its first value
        let db = UserDb::open_in_memory().unwrap();
        for (key, value) in [
            (LANGUAGE, "\"fr\""),
            (FONT, "\"Arial\""),
            (FONT, "\"Noto Naskh Arabic\""),
            (FONT_SIZE, "99"),
            (THEME, "x"),
            (THEME, "\"sepia\""),
            (VIEW, "1"),
            (TRANSLATION_LANGUAGE, "\"e n\""),
        ] {
            db.set_setting(key, value).unwrap();
            assert_eq!(db.interface().unwrap(), Interface::default(), "{key}: {value}");
        }
    }

    // no preferred translation language by default; set, it is kept as a code in lower case; empty clears
    // it; what is not a language code is refused, nothing of the change saved
    #[test]
    fn f4_preferred_translation_language_none_by_default_set_and_cleared() {
        let db = UserDb::open_in_memory().unwrap();
        assert_eq!(db.interface().unwrap().translation_language, "");
        let set = |l: &str| InterfaceChange { translation_language: Some(l.into()), ..Default::default() };
        assert_eq!(db.set_interface(set(" PT-BR ")).unwrap().translation_language, "pt-br");
        assert_eq!(db.set_interface(InterfaceChange::default()).unwrap().translation_language, "pt-br", "left out");
        for bad in ["e n", "1en", "en;"] {
            let change = InterfaceChange { theme: Some(Theme::Dark), ..set(bad) };
            assert!(matches!(db.set_interface(change), Err(Error::Invalid(_))), "{bad}");
        }
        assert_eq!(db.interface().unwrap(), Interface { translation_language: "pt-br".into(), ..Default::default() });
        assert_eq!(db.set_interface(set(" ")).unwrap().translation_language, "", "cleared");
    }

    #[test]
    fn interface_change_counts_what_it_sets() {
        assert!(InterfaceChange::default().is_empty());
        assert_eq!(InterfaceChange::from(Interface::default()).len(), 6);
    }
}
