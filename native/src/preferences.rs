//! Resolve settings stored by the Tauri shell without rewriting them or reading
//! its WebView profile. These helpers use the same existing backend.
use crate::{Filter, Page};
use folderpainter_core::native_bridge::{LibraryQuery, LibrarySettings};

/// Match v0.4.1's useTheme.ts for an absent or invalid backend preference, as
/// distinct from an explicit request to follow the operating system.
pub(super) fn theme_choice(raw: &str) -> &'static str {
    match raw {
        "dark" => "dark",
        "system" => "system",
        "light" => "light",
        // ECMAScript trim additionally accepts a BOM, but not U+0085.
        other => match other
            .trim_matches(|c: char| c == '\u{feff}' || (c != '\u{0085}' && c.is_whitespace()))
            .to_lowercase()
            .as_str()
        {
            "dark" => "dark",
            "system" => "system",
            _ => "light",
        },
    }
}

pub(super) fn dark_mode(raw: &str, os_is_dark: bool) -> bool {
    match theme_choice(raw) {
        "dark" => true,
        "system" => os_is_dark,
        _ => false,
    }
}

pub(super) fn initial_page(
    settings: &LibrarySettings,
    restore_workspace: bool,
    interrupted: bool,
) -> Option<Page> {
    if interrupted {
        return Some(Page::History);
    }
    if !restore_workspace {
        return None;
    }
    Some(match settings.default_workspace.as_str() {
        "designer" => Page::Create,
        "my_library" => Page::Library,
        // The old Icons & Packs workspace opened its Gallery section first.
        // The native Gallery is local-only. It must not enable providers.
        "catalog" => Page::Gallery,
        _ => Page::Colors, // Includes "presets" and any unsupported value.
    })
}

pub(super) fn library_query(filter: &Filter) -> LibraryQuery {
    let recent = *filter == Filter::Recent;
    LibraryQuery {
        collection_id: match filter {
            Filter::Collection(id) => Some(id.clone()),
            _ => None,
        },
        favorites_only: *filter == Filter::Favorites,
        recent_only: recent,
        // A Recent filter orders by last use, not when icons were created.
        sort_by: recent.then(|| "recent".into()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderpainter_core::native_bridge::{NativeBridge, PresetColor};
    use folderpainter_core::storage::{db::StorageStore, paths::AppPaths};
    use std::fs;

    /// Exact app_meta field names from v0.4.1, with synthetic values.
    const V041_SETTINGS: &str = r#"{
        "default_workspace":"my_library",
        "disable_all_online_providers":true,
        "hide_builtin_collections":true,
        "hide_online_collections":true,
        "community_catalog_url":null,
        "language":"ja",
        "theme":"dark",
        "auto_check_updates":false,
        "confirm_before_destructive":true,
        "default_import_recursive":true,
        "default_skip_duplicates":false,
        "reduced_motion":true,
        "high_contrast_focus":true,
        "hide_legacy_discovery_banner":true
    }"#;

    #[test]
    fn stable_theme_defaults_and_explicit_system_resolution() {
        for value in ["", "default", "broken", "light", "\u{0085}dark"] {
            assert_eq!(theme_choice(value), "light");
            assert!(!dark_mode(value, true));
        }
        assert_eq!(theme_choice("\u{feff}\tDarK  "), "dark");
        assert!(dark_mode("dark", false));
        assert!(dark_mode(" SysTem ", true));
        assert!(!dark_mode("system", false));
        assert_eq!(LibrarySettings::default().theme, "light");
    }

    #[test]
    fn workspace_ids_are_exact_and_never_preempt_recovery_or_launch_requests() {
        for (id, expected) in [
            ("presets", Page::Colors),
            ("designer", Page::Create),
            ("catalog", Page::Gallery),
            ("my_library", Page::Library),
            (" Designer ", Page::Colors),
            ("gallery", Page::Colors),
            ("", Page::Colors),
        ] {
            let s = LibrarySettings {
                default_workspace: id.into(),
                ..Default::default()
            };
            assert_eq!(initial_page(&s, true, false), Some(expected));
            assert_eq!(initial_page(&s, false, false), None);
            for restore in [true, false] {
                assert_eq!(initial_page(&s, restore, true), Some(Page::History));
            }
        }
    }

    #[test]
    fn installed_and_portable_fixtures_read_legacy_preferences_without_saving() {
        let tmp = tempfile::tempdir().unwrap();
        let ini = tmp.path().join("portable/portable.ini");
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        let ini_text = "\u{feff}[Settings]\r\ntheme=System\r\ndefault_workspace=designer\r\n";
        fs::write(&ini, ini_text).unwrap();
        let installed = AppPaths::with_roots(tmp.path().join("installed"), tmp.path().join("old"));
        let portable = AppPaths::portable(ini.parent().unwrap(), ini.clone());

        for (paths, expected_theme, page) in [
            (installed, "dark", Page::Library),
            (portable, "system", Page::Create),
        ] {
            let store = StorageStore::open(paths.clone()).unwrap();
            store.set_meta("library_settings", V041_SETTINGS).unwrap();
            // Scope only this disposable directory, never the launch profile.
            let bridge = NativeBridge::open_with_paths(paths).unwrap();
            let s = bridge.settings().unwrap();
            assert_eq!(theme_choice(&s.theme), expected_theme);
            assert_eq!(initial_page(&s, true, false), Some(page));
            assert_eq!(s.language, "ja"); // Stored, not translated by this patch.
            assert!(s.reduced_motion); // Preserved value, not GUI motion proof.
            assert!(s.high_contrast_focus);
            assert!(s.default_import_recursive);
            assert!(!s.default_skip_duplicates);
            assert!(!s.auto_check_updates);
            assert!(s.disable_all_online_providers);
            assert!(s.hide_builtin_collections);
            assert!(s.hide_online_collections);
            assert!(s.hide_legacy_discovery_banner);
            assert_eq!(
                store.get_meta("library_settings").unwrap().as_deref(),
                Some(V041_SETTINGS)
            );
            assert_eq!(fs::read_to_string(&ini).unwrap(), ini_text);
        }
        assert!(!tmp.path().join("installed/webview2").exists());
        assert!(!tmp.path().join("portable/data/webview2").exists());
    }

    #[test]
    fn custom_colors_remain_saved_and_recent_matches_last_usage_not_creation() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let bridge = NativeBridge::open_with_paths(paths.clone()).unwrap();
        // The v0.4.1 ColorWheel used generated_color library rows, not WebView.
        for (name, hue) in [
            ("Old teal", 180.),
            ("New orange", 25.),
            ("Unused lilac", 285.),
        ] {
            bridge
                .save_color(&PresetColor {
                    name: name.into(),
                    hex: String::new(),
                    hue,
                    saturation: 0.85,
                    lightness: 0.56,
                })
                .unwrap();
        }
        let colors = bridge
            .library(&LibraryQuery {
                source_type: Some("generated_color".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(colors.len(), 3);
        assert!(
            colors
                .iter()
                .all(|icon| icon.file_exists && icon.design_json.is_some())
        );
        let store = StorageStore::open(paths.clone()).unwrap();
        let conn = store.connect().unwrap();
        for (name, created, used) in [("Old teal", 10, 90), ("New orange", 50, 70)] {
            let icon = colors
                .iter()
                .find(|icon| icon.display_name == name)
                .unwrap();
            assert_eq!(
                store
                    .record_successful_icon_application(&icon.file_path, "Fixture folder", None)
                    .unwrap(),
                1
            );
            // Freeze times rather than relying on sleeps or seconds on CI.
            conn.execute(
                "UPDATE icons SET created_at = ?1, last_used_at = ?2 WHERE id = ?3",
                (&created, &used, &icon.id),
            )
            .unwrap();
        }
        drop(conn);
        drop(bridge);
        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let recent = bridge.library(&library_query(&Filter::Recent)).unwrap();
        assert_eq!(
            recent
                .iter()
                .map(|i| i.display_name.as_str())
                .collect::<Vec<_>>(),
            vec!["Old teal", "New orange"]
        );
        assert_eq!(
            recent.iter().map(|i| i.last_used_at).collect::<Vec<_>>(),
            vec![Some(90), Some(70)]
        );
        assert!(recent.iter().all(|icon| icon.use_count == 1));
        assert_eq!(
            bridge.library(&library_query(&Filter::All)).unwrap().len(),
            3
        );
        assert!(!library_query(&Filter::All).recent_only);
        assert!(library_query(&Filter::All).sort_by.is_none());
        assert!(library_query(&Filter::Favorites).favorites_only);
        assert_eq!(
            library_query(&Filter::Collection("fixture".into()))
                .collection_id
                .as_deref(),
            Some("fixture")
        );
    }
}
