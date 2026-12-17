//! Build identity and notices stay available offline. No lookup on startup,
//! no diagnostics collection, and no links derived from build or user data.
use super::*;
use gpui::ClipboardItem;

const REPOSITORY: &str = "https://github.com/sizwinz/FolderPainter";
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

#[derive(Clone, Copy)]
enum AboutAction {
    Copy,
    Licenses,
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
                    studio.notice = Notice::Good("Build info copied.".into());
                    cx.notify();
                }
            }
            Self::Licenses => studio.open_modal(Modal::Notice(notices()), window, cx),
            Self::Repository => cx.open_url(REPOSITORY),
            Self::Issue => cx.open_url(ISSUE_FORM),
        }
    }
}

impl Studio {
    pub(super) fn about_section(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let build = version_line(option_env!("FOLDERPAINTER_BUILD_SHA"), true);
        let control = |action: AboutAction| {
            let (id, name, accessible, external) = match action {
                AboutAction::Copy => ("about-copy", "Copy build info", "Copy build info", false),
                AboutAction::Licenses => (
                    "about-licenses",
                    "Licenses & credits",
                    "Licenses and credits",
                    false,
                ),
                AboutAction::Repository => {
                    ("about-github", "GitHub ↗", "FolderPainter on GitHub", true)
                }
                AboutAction::Issue => (
                    "about-issue",
                    "Report an issue ↗",
                    "Report an issue on GitHub",
                    true,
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
                .border_color(rgb(t.edge))
                .rounded(px(9.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .bg(rgb(t.surface))
                .text_color(rgb(if external { t.accent } else { t.ink }))
                .when(self.busy.is_none(), |el| {
                    el.focusable()
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.soft)))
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
                label("About")
                    .id("about-heading")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label("About")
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
            .child(
                row()
                    .flex_wrap()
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
}
