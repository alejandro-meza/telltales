//! Texts of the menu in English and Spanish, and the language setting.
//!
//! Only the menu is translated. Section names, option values and everything the
//! subcommands print stay in English: people type them and scripts read them.
use crate::storage::{atomic, follow};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Es,
}

impl Lang {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::En => Self::Es,
            Self::Es => Self::En,
        }
    }

    /// `text` in this language. `{0}`, `{1}` stand for `values`.
    pub fn t(self, text: &str, values: &[&str]) -> String {
        let translated = SPANISH.get(text);
        debug_assert!(translated.is_some(), "missing translation: {text}");
        let mut out = match (self, translated) {
            (Self::Es, Some(es)) => es.clone(),
            _ => text.to_owned(),
        };
        for (index, value) in values.iter().enumerate() {
            out = out.replace(&format!("{{{index}}}"), value);
        }
        out
    }
}

/// `TELLTALES_LANG`, when it names a known language.
pub fn override_lang() -> Option<Lang> {
    Lang::from_code(&env::var("TELLTALES_LANG").ok()?)
}

pub fn current() -> Lang {
    override_lang()
        .or_else(|| load(&settings_path()?))
        .unwrap_or_default()
}

pub fn save(lang: Lang) -> Result<(), String> {
    let path = settings_path().ok_or("home directory unavailable")?;
    store(&path, lang)
}

fn settings_path() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))?;
    Some(base.join("telltales").join("config.json"))
}

fn load(path: &Path) -> Option<Lang> {
    let settings: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Lang::from_code(settings["language"].as_str()?)
}

/// Keep every other key, and refuse to replace a file we cannot read.
fn store(path: &Path, lang: Lang) -> Result<(), String> {
    let path = &follow(path, None)?;
    let mut settings = match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => json!({}),
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let entries = settings
        .as_object_mut()
        .ok_or_else(|| format!("{} is not a JSON object", path.display()))?;
    entries.insert("language".into(), lang.code().into());
    atomic(path, format!("{settings:#}\n").as_bytes())
}

/// English text to Spanish, shared with the Python menu.
static SPANISH: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let table = include_str!("../../../../telltales_cli/locales/es.json");
    serde_json::from_str(table).expect("es.json maps text to text")
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_keep_their_placeholders() {
        for (en, es) in SPANISH.iter() {
            for slot in ["{0}", "{1}", "{2}"] {
                assert_eq!(en.contains(slot), es.contains(slot), "{en}");
            }
        }
        assert_eq!(Lang::Es.t("{0} of {1} on", &["3", "16"]), "3 de 16 activas");
    }

    #[test]
    fn the_choice_is_kept_beside_other_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("telltales/config.json");
        assert_eq!(load(&path), None);
        store(&path, Lang::Es).unwrap();
        assert_eq!(load(&path), Some(Lang::Es));
        fs::write(&path, r#"{"other": 1, "language": "es"}"#).unwrap();
        store(&path, Lang::En).unwrap();
        let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved, json!({"other": 1, "language": "en"}));
        fs::write(&path, "{").unwrap();
        assert!(store(&path, Lang::Es).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    }
}
