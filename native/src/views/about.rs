//! Build identity and notices stay available offline. No lookup on startup,
//! no diagnostics collection, and no links derived from build or user data.
use super::*;
use gpui::ClipboardItem;

const REPOSITORY: &str = "https://github.com/sizwinz/FolderPainter";
const RELEASES_PAGE: &str = "https://github.com/sizwinz/FolderPainter/releases";
const ISSUE_FORM: &str = "https://github.com/sizwinz/FolderPainter/issues/new";
const APP_LICENSE: &str = include_str!("../../../LICENSE");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANNEL: &str = if cfg!(feature = "installed-shell") {
    "Native"
} else {
    "Native preview"
};

// Only an explicitly injected checkout SHA can identify a build. Do not
// accidentally print an environment string or claim the version is a commit.
fn revision(value: Option<&str>) -> Option<&str> {
    value.filter(|s| {
        s.len() == 40
            && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            && s.bytes().any(|b| b != b'0')
    })
}

fn version_line(sha: Option<&str>, compact: bool) -> String {
    let mut line = format!("v{VERSION} · {CHANNEL}");
    if let Some(sha) = revision(sha) {
        line.push_str(" · ");
        line.push_str(if compact { &sha[..8] } else { sha });
    }
    line
}

fn notices() -> String {
    let mut body = format!("FolderPainter\n{APP_LICENSE}");
    for (name, license) in catalog::license_notices() {
        body.push_str(&format!("\n\n{name}\n{license}"));
    }
    body
}

use folderpainter_core::updater::{
    AvailableUpdate, BundleKind, DEFAULT_UPDATE_ENDPOINT, InstallChannel, MsiLanguage,
    VerifiedUpdate, detect_install_channel, download_verified_update, evaluate_manifest_update,
    fetch_update_manifest,
};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

fn cached_install_channel(portable: bool) -> InstallChannel {
    if portable {
        return InstallChannel::Portable;
    }
    static CHANNEL: std::sync::OnceLock<InstallChannel> = std::sync::OnceLock::new();
    *CHANNEL.get_or_init(|| detect_install_channel(false))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum UpdateRoute {
    DownloadNsis,
    OpenUrl { url: String, notice: String },
}

fn update_route(channel: InstallChannel, update: &AvailableUpdate) -> UpdateRoute {
    match channel {
        InstallChannel::Nsis
            if matches!(
                update.target.as_str(),
                "windows-x86_64" | "windows-x86_64-nsis"
            ) =>
        {
            UpdateRoute::DownloadNsis
        }
        InstallChannel::Msi {
            language: MsiLanguage::EnUs,
        } => {
            let url = if update.target == "windows-x86_64-msi" && update.url.ends_with("_en-US.msi")
            {
                update.url.clone()
            } else {
                RELEASES_PAGE.to_owned()
            };
            UpdateRoute::OpenUrl {
                url,
                notice:
                    "Opening matching en-US MSI download. In-app MSI upgrading is not enabled yet."
                        .into(),
            }
        }
        InstallChannel::Msi {
            language: MsiLanguage::ZhCn,
        } => UpdateRoute::OpenUrl {
            url: RELEASES_PAGE.to_owned(),
            notice: format!(
                "Open Releases to download FolderPainter_{}_x64_zh-CN.msi. In-app MSI upgrading is not enabled yet.",
                update.version
            ),
        },
        InstallChannel::Portable => UpdateRoute::OpenUrl {
            url: RELEASES_PAGE.to_owned(),
            notice: format!(
                "Open Releases to download FolderPainter_{}_x64-portable.zip.",
                update.version
            ),
        },
        _ => UpdateRoute::OpenUrl {
            url: RELEASES_PAGE.to_owned(),
            notice: "Could not confirm install type. Open Releases to pick the matching installer."
                .into(),
        },
    }
}

pub(super) fn should_auto_check_updates(settings: &LibrarySettings, already_checked: bool) -> bool {
    !already_checked && settings.auto_check_updates && !settings.disable_all_online_providers
}

fn check_latest_update(
    offline_locked: bool,
    channel: InstallChannel,
) -> Result<Option<AvailableUpdate>, String> {
    let manifest_json = fetch_update_manifest(DEFAULT_UPDATE_ENDPOINT, offline_locked)?;
    let preferred = match channel {
        InstallChannel::Portable => Some(BundleKind::Portable),
        InstallChannel::Nsis => Some(BundleKind::Nsis),
        InstallChannel::Msi { .. } => Some(BundleKind::Msi),
        InstallChannel::Unknown => None,
    };
    match evaluate_manifest_update(&manifest_json, VERSION, "windows", "x86_64", preferred) {
        Ok(update) => Ok(update),
        // Still notify Portable/MSI users about a newer release without
        // resolving to an NSIS installer URL for download.
        Err(_)
            if matches!(
                channel,
                InstallChannel::Portable | InstallChannel::Msi { .. }
            ) =>
        {
            evaluate_manifest_update(&manifest_json, VERSION, "windows", "x86_64", None)
        }
        Err(err) => Err(err),
    }
}

fn stage_verified_installer(verified: &VerifiedUpdate) -> Result<PathBuf, String> {
    let name = verified.signed_filename();
    if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
        return Err("Invalid signed installer filename.".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "folderpainter-update-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir(&dir).map_err(|e| format!("Failed to prepare update folder: {e}"))?;
    let path = dir.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("Failed to create installer file: {e}"))?;
    if let Err(e) = file
        .write_all(verified.as_bytes())
        .and_then(|()| file.sync_all())
    {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
        return Err(format!("Failed to write verified installer: {e}"));
    }
    Ok(path)
}

/// Read-only update check helper: checks the latest feed without downloading
/// or executing an installer.
#[cfg(test)]
fn check_latest_manifest_outcome(offline_locked: bool) -> Result<Option<String>, String> {
    check_latest_update(offline_locked, InstallChannel::Nsis)
        .map(|u| u.map(|u| u.version.to_string()))
}

fn format_update_notice(
    lang: i18n::AppLanguage,
    outcome: Result<Option<String>, String>,
) -> Notice {
    match outcome {
        Ok(Some(version)) => Notice::Good(format!("FolderPainter v{version}")),
        Ok(None) => Notice::Good(i18n::translate(lang, "You are up to date.").into()),
        Err(err) => Notice::Warn(err),
    }
}

#[derive(Clone, Copy)]
enum AboutAction {
    Copy,
    Licenses,
    CheckUpdates,
    InstallUpdate,
    Releases,
    Repository,
    Issue,
}

impl AboutAction {
    fn activate(self, studio: &mut Studio, window: &mut Window, cx: &mut Context<Studio>) {
        if studio.page != Page::Settings
            || studio.modal.is_some()
            || studio.busy.is_some()
            || studio.canvas_drag.is_some()
        {
            return;
        }
        match self {
            Self::Copy => {
                let details = version_line(option_env!("FOLDERPAINTER_BUILD_SHA"), false);
                cx.write_to_clipboard(ClipboardItem::new_string(format!(
                    "FolderPainter {details} · Rust / GPUI"
                )));
                // Don't replace an operation result, recovery warning or error.
                if matches!(studio.notice, Notice::Quiet) {
                    studio.notice = Notice::Good(studio.tr("Build info copied.").into());
                    cx.notify();
                }
            }
            Self::Licenses => studio.open_modal(Modal::Notice(notices()), window, cx),
            Self::CheckUpdates => {
                let lang = studio.language();
                if studio.settings.disable_all_online_providers {
                    studio.notice = Notice::Warn(
                        i18n::translate(
                            lang,
                            "Offline lock is enabled; refusing to check for updates.",
                        )
                        .into(),
                    );
                    cx.notify();
                    return;
                }
                let portable = studio.is_portable_app();
                studio.busy = Some(i18n::translate(lang, "Checking…"));
                cx.notify();
                let job = cx.background_spawn(async move {
                    check_latest_update(false, cached_install_channel(portable))
                });
                cx.spawn(async move |this, cx| {
                    let result = job.await;
                    let _ = this.update(cx, |this, cx| {
                        this.busy = None;
                        match result {
                            Ok(Some(update)) => {
                                let ver = update.version.to_string();
                                this.available_update = Some(update);
                                this.notice =
                                    Notice::Good(format!("FolderPainter v{ver} is available."));
                            }
                            Ok(None) => {
                                this.available_update = None;
                                this.notice = format_update_notice(this.language(), Ok(None));
                            }
                            Err(err) => {
                                this.notice = format_update_notice(this.language(), Err(err));
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Self::InstallUpdate => {
                let Some(update) = studio.available_update.clone() else {
                    return;
                };
                let channel = cached_install_channel(studio.is_portable_app());
                match update_route(channel, &update) {
                    UpdateRoute::OpenUrl { url, notice } => {
                        studio.notice = Notice::Hint(notice);
                        cx.open_url(&url);
                        cx.notify();
                        return;
                    }
                    UpdateRoute::DownloadNsis => {}
                }
                let lang = studio.language();
                if studio.settings.disable_all_online_providers {
                    studio.notice = Notice::Warn(
                        i18n::translate(
                            lang,
                            "Offline lock is enabled; refusing to download an update.",
                        )
                        .into(),
                    );
                    cx.notify();
                    return;
                }
                let ver = update.version.to_string();
                studio.busy = Some("Downloading update…");
                cx.notify();
                let job = cx.background_spawn(async move {
                    let verified = download_verified_update(&update, BundleKind::Nsis, false)?;
                    let path = stage_verified_installer(&verified)?;
                    Command::new(&path)
                        .spawn()
                        .map_err(|e| format!("Failed to launch installer: {e}"))?;
                    Ok::<_, String>(())
                });
                cx.spawn(async move |this, cx| {
                    let result = job.await;
                    let _ = this.update(cx, |this, cx| {
                        this.busy = None;
                        this.notice = match result {
                            Ok(()) => Notice::Good(format!(
                                "Launching FolderPainter v{ver} installer. Close FolderPainter if prompted."
                            )),
                            Err(err) => Notice::Warn(err),
                        };
                        cx.notify();
                    });
                })
                .detach();
            }
            Self::Releases => cx.open_url(RELEASES_PAGE),
            Self::Repository => cx.open_url(REPOSITORY),
            Self::Issue => cx.open_url(ISSUE_FORM),
        }
    }
}

impl Studio {
    pub(crate) fn auto_check_updates(&mut self, cx: &mut Context<Self>) {
        if !should_auto_check_updates(&self.settings, self.update_checked_startup) {
            return;
        }
        self.update_checked_startup = true;
        let portable = self.is_portable_app();
        let job = cx.background_spawn(async move {
            check_latest_update(false, cached_install_channel(portable))
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Some(update)) = job.await {
                let _ = this.update(cx, |this, cx| {
                    let ver = update.version.to_string();
                    this.available_update = Some(update);
                    if matches!(this.notice, Notice::Quiet) {
                        this.notice = Notice::Good(format!(
                            "Update available: FolderPainter v{ver} (Settings -> About)."
                        ));
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn about_section(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let build = version_line(option_env!("FOLDERPAINTER_BUILD_SHA"), true);
        let update_label = self
            .available_update
            .as_ref()
            .map(|u| format!("Update to v{}", u.version));
        let control = |action: AboutAction| {
            let (id, name, accessible, external, primary) = match action {
                AboutAction::Copy => (
                    "about-copy",
                    self.tr("Copy build info").to_owned(),
                    self.tr("Copy build info").to_owned(),
                    false,
                    false,
                ),
                AboutAction::Licenses => (
                    "about-licenses",
                    self.tr("Licenses & credits").to_owned(),
                    self.tr("Licenses & credits").to_owned(),
                    false,
                    false,
                ),
                AboutAction::CheckUpdates => (
                    "about-check-updates",
                    self.tr("Check for updates").to_owned(),
                    self.tr("Check for updates").to_owned(),
                    false,
                    false,
                ),
                AboutAction::InstallUpdate => {
                    let text = update_label
                        .clone()
                        .unwrap_or_else(|| "Update now".to_owned());
                    let channel = cached_install_channel(self.is_portable_app());
                    let external = !matches!(channel, InstallChannel::Nsis);
                    let accessible = match channel {
                        InstallChannel::Nsis => {
                            format!(
                                "{text} (downloads, verifies signature, and runs NSIS installer)"
                            )
                        }
                        InstallChannel::Msi { .. } => {
                            format!("{text} (opens matching MSI download)")
                        }
                        InstallChannel::Portable | InstallChannel::Unknown => {
                            format!("{text} (opens Releases page)")
                        }
                    };
                    ("about-install-update", text, accessible, external, true)
                }
                AboutAction::Releases => (
                    "about-releases",
                    self.tr("Open Releases").to_owned(),
                    self.tr("Open Releases").to_owned(),
                    true,
                    false,
                ),
                AboutAction::Repository => (
                    "about-github",
                    "GitHub ↗".to_owned(),
                    "FolderPainter on GitHub".to_owned(),
                    true,
                    false,
                ),
                AboutAction::Issue => (
                    "about-issue",
                    "Report an issue ↗".to_owned(),
                    "Report an issue on GitHub".to_owned(),
                    true,
                    false,
                ),
            };
            div()
                .id(id)
                .accessibility_id(id)
                .role(if external { Role::Link } else { Role::Button })
                .aria_label(accessible)
                .when(external, |el| el.aria_description("Opens in your browser"))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(34.))
                .px(px(11.))
                .border_1()
                .border_color(rgb(if primary { t.primary } else { t.edge }))
                .rounded(px(9.))
                .text_size(px(13.))
                .font_weight(if primary {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .whitespace_nowrap()
                .bg(rgb(if primary { t.primary } else { t.surface }))
                .text_color(rgb(if primary {
                    t.primary_text
                } else if external {
                    t.accent
                } else {
                    t.ink
                }))
                .when(self.busy.is_none(), |el| {
                    el.focusable()
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(if primary { t.accent } else { t.soft })))
                        .active(move |s| s.bg(rgb(t.tint)))
                        .focus_visible(move |s| s.shadow(vec![review::modal_focus_ring(t)]))
                        // GPUI dispatches a click for focused Enter/Space and
                        // assistive activation as well as pointer clicks.
                        .on_click(
                            cx.listener(move |studio, _, w, cx| action.activate(studio, w, cx)),
                        )
                })
                .when(self.busy.is_some(), |el| el.opacity(0.53))
                .child(name)
        };

        column()
            .flex_none()
            .child(
                label(self.tr("About"))
                    .id("about-heading")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(self.tr("About"))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        row()
                            .gap(px(12.))
                            .child(img(self.logo.clone()).size(px(44.)).flex_none())
                            .child(
                                column()
                                    .gap(px(2.))
                                    .child(label("FolderPainter").font_weight(FontWeight::SEMIBOLD))
                                    .child(
                                        self.hint(build.clone())
                                            .id("about-version")
                                            .role(Role::Label)
                                            .aria_label(format!("FolderPainter {build}")),
                                    ),
                            ),
                    )
                    .child(control(AboutAction::Copy)),
            )
            .child(self.hint("Created by Sahaj Italiya · MIT License"))
            .when(self.settings.disable_all_online_providers, |el| {
                el.child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap(px(8.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .bg(rgb(t.surface))
                        .border_1()
                        .border_color(rgb(t.edge))
                        .child(
                            self.hint(self.tr("Offline mode is on. Update checks are paused."))
                                .text_size(px(12.5))
                                .flex_1()
                                .min_w_0(),
                        )
                        .child(
                            self.button(
                                cx,
                                "about-disable-offline",
                                self.tr("Turn off Offline mode"),
                                Cmd::ToggleOfflineLock,
                                Style::Normal,
                                self.busy.is_none(),
                            )
                            .h(px(30.)),
                        ),
                )
            })
            .child(
                row()
                    .flex_wrap()
                    .when(self.available_update.is_some(), |el| {
                        el.child(control(AboutAction::InstallUpdate))
                    })
                    .child(control(AboutAction::CheckUpdates))
                    .child(control(AboutAction::Releases))
                    .child(control(AboutAction::Licenses))
                    .child(control(AboutAction::Repository))
                    .child(control(AboutAction::Issue)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_realistic_full_checkout_id_is_displayed_or_copied() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        assert!(version_line(Some(sha), true).ends_with(" · 01234567"));
        assert!(version_line(Some(sha), false).ends_with(sha));
        for invalid in [
            "",
            "01234567",
            "0000000000000000000000000000000000000000",
            "0123456789ABCDEF0123456789ABCDEF01234567",
            "0123456789abcdef0123456789abcdef0123456g",
            "0123456789abcdef0123456789abcdef01234567\n",
            "ÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉ",
        ] {
            for compact in [false, true] {
                assert_eq!(
                    version_line(Some(invalid), compact),
                    version_line(None, compact)
                );
            }
        }
        assert_eq!(version_line(None, true), format!("v{VERSION} · {CHANNEL}"));
    }

    #[test]
    fn notices_preserve_the_full_bundled_text_and_identity() {
        let body = notices();
        assert!(body.contains("MIT License"));
        assert!(body.contains("Sahaj Italiya"));
        assert!(body.contains(APP_LICENSE));
        for (name, license) in catalog::license_notices() {
            assert!(body.contains(name));
            assert!(body.contains(license));
        }
    }

    #[test]
    fn update_check_refuses_offline_lock_and_formats_outcomes() {
        let err = check_latest_manifest_outcome(true).unwrap_err();
        assert!(err.to_lowercase().contains("offline"));
        assert!(matches!(
            format_update_notice(i18n::AppLanguage::En, Ok(None)),
            Notice::Good(msg) if msg == "You are up to date."
        ));
        assert!(matches!(
            format_update_notice(i18n::AppLanguage::En, Ok(Some("0.5.0".into()))),
            Notice::Good(msg) if msg.contains("0.5.0")
        ));
        assert!(matches!(
            format_update_notice(i18n::AppLanguage::Ja, Ok(None)),
            Notice::Good(msg) if msg == "最新バージョンです。"
        ));
        assert!(matches!(
            format_update_notice(i18n::AppLanguage::En, Err("network error".into())),
            Notice::Warn(msg) if msg == "network error"
        ));
    }

    #[test]
    fn auto_check_gate_respects_preference_offline_lock_and_once_per_session() {
        let mut settings = LibrarySettings::default();
        assert!(!should_auto_check_updates(&settings, false));
        settings.disable_all_online_providers = false;
        assert!(should_auto_check_updates(&settings, false));
        assert!(!should_auto_check_updates(&settings, true));
        settings.auto_check_updates = false;
        assert!(!should_auto_check_updates(&settings, false));
    }

    #[test]
    fn install_update_routes_msi_portable_and_unknown_away_from_nsis() {
        let msi_update = AvailableUpdate {
            version: folderpainter_core::updater::Version::new(0, 6, 1),
            target: "windows-x86_64-msi".into(),
            url: "https://github.com/sizwinz/FolderPainter/releases/download/v0.6.1/FolderPainter_0.6.1_x64_en-US.msi".into(),
            signature: "sig".into(),
            notes: None,
            pub_date: None,
        };
        let nsis_update = AvailableUpdate {
            target: "windows-x86_64".into(),
            url: "https://github.com/sizwinz/FolderPainter/releases/download/v0.6.1/FolderPainter_0.6.1_x64-setup.exe".into(),
            ..msi_update.clone()
        };

        assert_eq!(
            update_route(InstallChannel::Nsis, &nsis_update),
            UpdateRoute::DownloadNsis
        );
        assert!(matches!(
            update_route(InstallChannel::Nsis, &msi_update),
            UpdateRoute::OpenUrl { url, .. } if url == RELEASES_PAGE
        ));
        assert!(matches!(
            update_route(
                InstallChannel::Msi {
                    language: MsiLanguage::EnUs
                },
                &msi_update
            ),
            UpdateRoute::OpenUrl { url, .. } if url.ends_with("_en-US.msi")
        ));
        assert!(matches!(
            update_route(
                InstallChannel::Msi {
                    language: MsiLanguage::ZhCn
                },
                &msi_update
            ),
            UpdateRoute::OpenUrl { url, .. } if url == RELEASES_PAGE
        ));
        assert!(matches!(
            update_route(InstallChannel::Portable, &nsis_update),
            UpdateRoute::OpenUrl { url, .. } if url == RELEASES_PAGE
        ));
        assert!(matches!(
            update_route(InstallChannel::Unknown, &nsis_update),
            UpdateRoute::OpenUrl { url, .. } if url == RELEASES_PAGE
        ));
    }
}
