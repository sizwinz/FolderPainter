//! Localization backed by the canonical legacy dictionaries in `src/lib/`.
//! Keeps `en`, `zh-CN`, `zh-TW`, `ja`, `ko`, `es`, `fr`, `de`, `pt-BR`, and `ru`
//! aligned with `src/lib/i18n.tsx` until cutover.

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AppLanguage {
    En,
    ZhCn,
    ZhTw,
    Ja,
    Ko,
    Es,
    Fr,
    De,
    PtBr,
    Ru,
}

pub(crate) struct LanguageOption {
    pub(crate) lang: AppLanguage,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) code: &'static str,
    pub(crate) native_name: &'static str,
    #[allow(dead_code)]
    pub(crate) label: &'static str,
}

pub(crate) const SUPPORTED_LANGUAGES: &[LanguageOption] = &[
    LanguageOption {
        lang: AppLanguage::En,
        code: "en",
        native_name: "English",
        label: "English",
    },
    LanguageOption {
        lang: AppLanguage::ZhCn,
        code: "zh-CN",
        native_name: "简体中文",
        label: "Simplified Chinese",
    },
    LanguageOption {
        lang: AppLanguage::ZhTw,
        code: "zh-TW",
        native_name: "繁體中文",
        label: "Traditional Chinese",
    },
    LanguageOption {
        lang: AppLanguage::Ja,
        code: "ja",
        native_name: "日本語",
        label: "Japanese",
    },
    LanguageOption {
        lang: AppLanguage::Ko,
        code: "ko",
        native_name: "한국어",
        label: "Korean",
    },
    LanguageOption {
        lang: AppLanguage::Es,
        code: "es",
        native_name: "Español",
        label: "Spanish",
    },
    LanguageOption {
        lang: AppLanguage::Fr,
        code: "fr",
        native_name: "Français",
        label: "French",
    },
    LanguageOption {
        lang: AppLanguage::De,
        code: "de",
        native_name: "Deutsch",
        label: "German",
    },
    LanguageOption {
        lang: AppLanguage::PtBr,
        code: "pt-BR",
        native_name: "Português (Brasil)",
        label: "Portuguese (Brazil)",
    },
    LanguageOption {
        lang: AppLanguage::Ru,
        code: "ru",
        native_name: "Русский",
        label: "Russian",
    },
];

impl AppLanguage {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::De => "de",
            Self::PtBr => "pt-BR",
            Self::Ru => "ru",
        }
    }

    fn table(self) -> Option<&'static [(&'static str, &'static str)]> {
        match self {
            Self::En => None,
            Self::ZhCn => Some(ZH_CN),
            Self::ZhTw => Some(ZH_TW),
            Self::Ja => Some(JA),
            Self::Ko => Some(KO),
            Self::Es => Some(ES),
            Self::Fr => Some(FR),
            Self::De => Some(DE),
            Self::PtBr => Some(PT_BR),
            Self::Ru => Some(RU),
        }
    }
}

pub(crate) fn normalize_language(raw: Option<&str>) -> AppLanguage {
    let Some(raw) = raw else {
        return AppLanguage::En;
    };
    // Settings normally contains a canonical code. The render path performs
    // many label lookups and should not allocate to normalize it each time.
    if let Some(option) = SUPPORTED_LANGUAGES.iter().find(|option| option.code == raw) {
        return option.lang;
    }
    let clean = raw.trim().to_lowercase().replace('_', "-");
    if clean == "zh-tw" || clean == "zh-hk" || clean == "zh-mo" || clean.starts_with("zh-hant") {
        return AppLanguage::ZhTw;
    }
    if clean == "zh" || clean == "zh-cn" || clean == "zh-sg" || clean.starts_with("zh-hans") {
        return AppLanguage::ZhCn;
    }
    if clean == "ja" || clean.starts_with("ja-") {
        return AppLanguage::Ja;
    }
    if clean == "ko" || clean.starts_with("ko-") {
        return AppLanguage::Ko;
    }
    if clean == "es" || clean.starts_with("es-") {
        return AppLanguage::Es;
    }
    if clean == "fr" || clean.starts_with("fr-") {
        return AppLanguage::Fr;
    }
    if clean == "de" || clean.starts_with("de-") {
        return AppLanguage::De;
    }
    if clean == "pt" || clean.starts_with("pt-") {
        return AppLanguage::PtBr;
    }
    if clean == "ru" || clean.starts_with("ru-") {
        return AppLanguage::Ru;
    }
    AppLanguage::En
}

pub(crate) fn translate(lang: AppLanguage, message: &str) -> &str {
    let Some(table) = lang.table() else {
        return message;
    };
    table
        .binary_search_by_key(&message, |(key, _)| *key)
        .map(|idx| table[idx].1)
        .unwrap_or(message)
}

pub(crate) fn format_translation(
    lang: AppLanguage,
    message: &str,
    values: &[(&str, &str)],
) -> String {
    let mut out = translate(lang, message).to_owned();
    for (key, value) in values {
        let token = format!("{{{key}}}");
        out = out.replace(&token, value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_all_ten_legacy_locales_and_exact_normalization() {
        assert_eq!(SUPPORTED_LANGUAGES.len(), 10);
        let expected_codes = [
            "en", "zh-CN", "zh-TW", "ja", "ko", "es", "fr", "de", "pt-BR", "ru",
        ];
        let actual_codes: Vec<&str> = SUPPORTED_LANGUAGES.iter().map(|o| o.code).collect();
        assert_eq!(actual_codes, expected_codes);

        for (raw, expected) in [
            (None, AppLanguage::En),
            (Some(""), AppLanguage::En),
            (Some("en-US"), AppLanguage::En),
            (Some("zh"), AppLanguage::ZhCn),
            (Some("zh_CN"), AppLanguage::ZhCn),
            (Some("zh-SG"), AppLanguage::ZhCn),
            (Some("zh-Hans-CN"), AppLanguage::ZhCn),
            (Some("zh-TW"), AppLanguage::ZhTw),
            (Some("zh_hk"), AppLanguage::ZhTw),
            (Some("zh-MO"), AppLanguage::ZhTw),
            (Some("zh-Hant-TW"), AppLanguage::ZhTw),
            (Some("ja"), AppLanguage::Ja),
            (Some("ja-JP"), AppLanguage::Ja),
            (Some("ko-KR"), AppLanguage::Ko),
            (Some("es_MX"), AppLanguage::Es),
            (Some("fr-CA"), AppLanguage::Fr),
            (Some("de-AT"), AppLanguage::De),
            (Some("pt"), AppLanguage::PtBr),
            (Some("pt-PT"), AppLanguage::PtBr),
            (Some("ru-RU"), AppLanguage::Ru),
            (Some("unknown"), AppLanguage::En),
        ] {
            assert_eq!(normalize_language(raw), expected, "input={raw:?}");
        }
    }

    #[test]
    fn import_review_keys_are_present_even_when_translation_matches_english() {
        for option in SUPPORTED_LANGUAGES {
            let Some(table) = option.lang.table() else {
                continue;
            };
            for key in [
                "Import into My Icons?",
                "Review import",
                "Source",
                "Scope",
                "Destination",
                "My Icons",
                "This image only",
                "This folder only",
                "This folder and its subfolders",
                "Duplicates",
                "Skip",
                "Keep",
                "Cancel",
                "Continue",
                "Continue adds icons to your library. It does not paint any folders.",
                "About",
                "Check for updates",
                "Open Releases",
                "You are up to date.",
                "Offline lock is enabled; refusing to check for updates.",
                "Undo blocked",
                "Redo blocked",
                "Folder results",
                "Open an editable copy?",
                "Install reviewed pack",
                "Copy icon into folder (permanent)",
                "Installed Packs",
                "Keyboard shortcuts",
                "No folder selected",
                "General",
                "Explorer",
                "Shortcuts",
                "Privacy & Network",
                "Offline mode (block updates & remote icons)",
                "Offline mode is on. Update checks are paused.",
                "Offline mode is on. Cached icons still work; turn it off to load new previews.",
                "Turn off Offline mode",
                "Offline PNG Downloads",
                "Also add downloaded icons to My Icons",
                "Gradient",
                "Start over",
                "Export PNG…",
                "Choose folder…",
                "Reset default",
                "Refresh size",
                "Open folder",
                "High-contrast focus",
                "Decorative preview backdrop",
                "Check for updates on startup",
                "Skip duplicates",
                "Include subfolders when importing",
            ] {
                assert!(
                    table
                        .binary_search_by_key(&key, |(entry, _)| *entry)
                        .is_ok_and(|index| !table[index].1.trim().is_empty()),
                    "missing import review copy for {}: {key}",
                    option.code
                );
            }
        }
    }

    #[test]
    fn workspace_controls_use_native_language_and_preserve_values() {
        assert_eq!(translate(AppLanguage::Es, "Colors"), "Colores");
        assert_eq!(translate(AppLanguage::Ja, "Before"), "変更前");
        assert_eq!(
            format_translation(
                AppLanguage::De,
                "Folders to review: {count}",
                &[("count", "27")]
            ),
            "Zu prüfende Ordner: 27"
        );
        assert_eq!(
            format_translation(
                AppLanguage::ZhCn,
                "Enter exact {control} ({unit})",
                &[
                    ("control", translate(AppLanguage::ZhCn, "Rotation")),
                    ("unit", "°")
                ],
            ),
            "输入“旋转”的精确值（°）"
        );
    }

    #[test]
    fn translates_all_non_english_locales_with_placeholders_and_fallback() {
        let expected_len = ZH_CN.len();
        assert!(expected_len >= 800, "unexpected dict size {expected_len}");
        for option in SUPPORTED_LANGUAGES {
            if option.lang == AppLanguage::En {
                assert_eq!(translate(option.lang, "Settings"), "Settings");
                continue;
            }
            assert_eq!(
                option.lang.table().unwrap().len(),
                expected_len,
                "locale {} size mismatch",
                option.code
            );
            let localized = translate(option.lang, "Settings");
            assert_ne!(
                localized, "Settings",
                "locale {} should translate 'Settings'",
                option.code
            );
            assert!(!localized.is_empty());

            let formatted = format_translation(option.lang, "Undo ({count})", &[("count", "3")]);
            assert!(
                formatted.contains('3'),
                "locale {} placeholder missing: {formatted}",
                option.code
            );
            assert!(!formatted.contains("{count}"));

            assert_eq!(
                translate(option.lang, "__untranslated_sentinel_key__"),
                "__untranslated_sentinel_key__"
            );
        }
    }
}
