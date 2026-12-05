//! Locales from `shared/contracts/rpc.ts`.

use serde::{Deserialize, Serialize};
use std::fmt;

/// UI locale. Wire values are the BCP-47-ish codes used by the message catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Locale {
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "zh-Hans")]
    ZhHans,
    #[serde(rename = "zh-Hant-HK")]
    ZhHantHk,
    #[serde(rename = "zh-Hant-TW")]
    ZhHantTw,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "ko")]
    Ko,
    #[serde(rename = "ar")]
    Ar,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "ru")]
    Ru,
}

/// Locales the shell can switch to, in catalog order.
pub const SUPPORTED_LOCALES: [Locale; 10] = [
    Locale::EnUs,
    Locale::ZhHans,
    Locale::ZhHantHk,
    Locale::ZhHantTw,
    Locale::Ja,
    Locale::Ko,
    Locale::Ar,
    Locale::Es,
    Locale::Fr,
    Locale::Ru,
];

/// Endonym shown in the language menu. Order matches [`SUPPORTED_LOCALES`].
pub const LOCALE_DISPLAY_NAMES: [(Locale, &str); 10] = [
    (Locale::EnUs, "English (US)"),
    (Locale::ZhHans, "简体中文"),
    (Locale::ZhHantHk, "繁體中文（香港）"),
    (Locale::ZhHantTw, "繁體中文（台灣）"),
    (Locale::Ja, "日本語"),
    (Locale::Ko, "한국어"),
    (Locale::Ar, "العربية"),
    (Locale::Es, "Español"),
    (Locale::Fr, "Français"),
    (Locale::Ru, "Русский"),
];

impl Locale {
    pub const fn code(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::ZhHans => "zh-Hans",
            Self::ZhHantHk => "zh-Hant-HK",
            Self::ZhHantTw => "zh-Hant-TW",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Ar => "ar",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::Ru => "ru",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::EnUs => "English (US)",
            Self::ZhHans => "简体中文",
            Self::ZhHantHk => "繁體中文（香港）",
            Self::ZhHantTw => "繁體中文（台灣）",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Ar => "العربية",
            Self::Es => "Español",
            Self::Fr => "Français",
            Self::Ru => "Русский",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        SUPPORTED_LOCALES
            .into_iter()
            .find(|locale| locale.code() == code)
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Arabic is the only right-to-left locale in the catalog.
pub const fn is_rtl_locale(locale: Locale) -> bool {
    matches!(locale, Locale::Ar)
}
