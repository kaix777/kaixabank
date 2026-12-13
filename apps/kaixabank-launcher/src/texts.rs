//! Localization tables for Kaixabank Launcher (English and Spanish, with Windows locale auto-detection).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiLang {
    En,
    Es,
}

impl UiLang {
    pub fn resolve(pref: &str) -> Self {
        match pref.trim().to_ascii_lowercase().as_str() {
            "es" => Self::Es,
            "en" => Self::En,
            _ => detect_windows_spanish(),
        }
    }
}

fn detect_windows_spanish() -> UiLang {
    // SAFETY: GetUserDefaultUILanguage has no preconditions.
    let lang_id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    // Primary language ID 0x0A is Spanish.
    if (lang_id & 0x3FF) == 0x0A {
        UiLang::Es
    } else {
        UiLang::En
    }
}

pub fn pick<'a>(lang: UiLang, en: &'a str, es: &'a str) -> &'a str {
    match lang {
        UiLang::En => en,
        UiLang::Es => es,
    }
}
