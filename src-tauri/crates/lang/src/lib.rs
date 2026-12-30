//! The app's two languages, and the one its interface speaks right now.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Vi,
}

impl Lang {
    /// The machine's language: Vietnamese if that is what it speaks, else English.
    pub fn system() -> Self {
        static SYSTEM: OnceLock<Lang> = OnceLock::new();
        *SYSTEM.get_or_init(|| Self::from_locale(&sys_locale::get_locale().unwrap_or_default()))
    }

    /// The one of the two to use for a locale or language code: English unless it is Vietnamese.
    pub fn from_locale(locale: &str) -> Self {
        match locale.split(['-', '_', '.']).next() {
            Some(language) if language.eq_ignore_ascii_case("vi") => Self::Vi,
            _ => Self::En,
        }
    }
}

/// English until `set` is called, so tests read the same on every machine.
static VIETNAMESE: AtomicBool = AtomicBool::new(false);

/// Changes the language of the interface, at once and for the whole process.
pub fn set(lang: Lang) {
    VIETNAMESE.store(lang == Lang::Vi, Ordering::Relaxed);
}

/// The language of the interface.
pub fn get() -> Lang {
    if VIETNAMESE.load(Ordering::Relaxed) { Lang::Vi } else { Lang::En }
}

/// `tr!("Record", "Ghi")`: the text in the interface's language.
#[macro_export]
macro_rules! tr {
    ($en:literal, $vi:literal $(,)?) => {
        match $crate::get() {
            $crate::Lang::En => $en,
            $crate::Lang::Vi => $vi,
        }
    };
}

/// `trf!("Took {n} s", "Mất {n} giây")`: `tr!` with `format!` arguments.
#[macro_export]
macro_rules! trf {
    ($en:literal, $vi:literal $(, $($arg:tt)*)?) => {
        match $crate::get() {
            $crate::Lang::En => ::std::format!($en $(, $($arg)*)?),
            $crate::Lang::Vi => ::std::format!($vi $(, $($arg)*)?),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_vietnamese_machine_gets_vietnamese() {
        for locale in ["vi", "vi-VN", "vi_VN.UTF-8", "VI-vn"] {
            assert_eq!(Lang::from_locale(locale), Lang::Vi, "{locale}");
        }
        for locale in ["en-US", "fr-FR", "vie", "C", ""] {
            assert_eq!(Lang::from_locale(locale), Lang::En, "{locale}");
        }
    }

    /// The only test in this crate that touches the global.
    #[test]
    fn texts_follow_the_language_in_force() {
        let n = 3;
        assert_eq!(get(), Lang::En);
        assert_eq!(tr!("Record", "Ghi"), "Record");
        assert_eq!(trf!("{n} of {}", "{n} trên {}", 5), "3 of 5");
        set(Lang::Vi);
        assert_eq!(tr!("Record", "Ghi"), "Ghi");
        assert_eq!(trf!("{n} of {}", "{n} trên {}", 5), "3 trên 5");
        assert_eq!(trf!("{n} left", "còn {n}"), "còn 3");
        set(Lang::En);
    }
}
