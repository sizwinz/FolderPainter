//! The FolderPainter-owned review sheet. Window/file pickers remain OS-owned.
//!
//! The controller supplies a frozen operation and owns focus routing, dismissal,
//! and performing the pending change. Rendering can never touch a real folder.

use super::*;

struct ReviewCopy {
    destination: String,
    facts: Vec<(&'static str, String)>,
    caution: &'static str,
    glyph: Glyph,
}

impl ReviewCopy {
    fn from_change(change: &Change) -> Self {
        match change {
            Change::Paint {
                target,
                choice,
                portable,
            } => Self {
                destination: target.review_paths(),
                facts: vec![
                    ("Scope", target.scope()),
                    ("New icon", choice.label().into()),
                    (
                        "Icon storage",
                        if *portable {
                            "Copy the icon into each destination."
                        } else {
                            "Use the icon from FolderPainter’s local library."
                        }
                        .into(),
                    ),
                ],
                caution: "This changes real Windows folder icons.",
                glyph: Glyph::Paint,
            },
            Change::Restore(target) => Self {
                destination: target.review_paths(),
                facts: vec![
                    ("Scope", target.scope()),
                    ("New icon", "Windows default".into()),
                ],
                caution: "This removes the custom icon. Undo is a separate action.",
                glyph: Glyph::Undo,
            },
            Change::Undo { path, affected, .. } | Change::Redo { path, affected, .. } => Self {
                destination: path.clone(),
                facts: vec![("Scope", count(*affected as usize))],
                caution: "This affects the recorded folders, not the current selection.",
                glyph: if matches!(change, Change::Undo { .. }) {
                    Glyph::Undo
                } else {
                    Glyph::Redo
                },
            },
            Change::Recover {
                path,
                applied,
                total,
                ..
            } => Self {
                destination: path.clone(),
                facts: vec![("Recorded", format!("{applied} of {total} folder changes"))],
                caution: "Keeps recorded changes only when no folder changes are pending. If pending changes cannot be verified, History leaves the recovery record open.",
                glyph: Glyph::History,
            },
        }
    }

    fn from_import(lang: i18n::AppLanguage, request: &launch_ui::ImportReview) -> Self {
        let tr = |key: &'static str| i18n::translate(lang, key);
        let mut facts = vec![
            (tr("Scope"), tr(request.scope()).to_owned()),
            (tr("Destination"), tr("My Icons").to_owned()),
        ];
        if let launch_ui::ImportReview::Directory {
            skip_duplicates, ..
        } = request
        {
            facts.push((
                tr("Duplicates"),
                tr(if *skip_duplicates { "Skip" } else { "Keep" }).to_owned(),
            ));
        }

        Self {
            // A path is user data, not UI copy, even if it is a dictionary key.
            destination: request.path().display().to_string(),
            facts,
            caution: tr("Continue adds icons to your library. It does not paint any folders."),
            glyph: Glyph::Library,
        }
    }
}

pub(super) enum Review<'a> {
    Change(&'a Change),
    Import(&'a launch_ui::ImportReview),
}

pub(super) fn dialog(
    cx: &Context<Studio>,
    studio: &Studio,
    review: Review<'_>,
    compact: bool,
    toggle: &FocusHandle,
    cancel: &FocusHandle,
    confirm: &FocusHandle,
) -> impl IntoElement {
    let (paint_portable, single_non_recursive) = match review {
        Review::Change(Change::Paint {
            target, portable, ..
        }) => (Some(*portable), !target.multiple() && !target.recursive),
        _ => (None, false),
    };
    let preview_diff = match review {
        Review::Change(Change::Paint { choice, .. }) => Some((
            studio.before_image().clone(),
            studio.preview.clone(),
            choice.label().to_owned(),
        )),
        Review::Change(Change::Restore(_)) => Some((
            studio.before_image().clone(),
            Some(studio.default_icon.clone()),
            "Windows default".to_owned(),
        )),
        _ => None,
    };
    let (copy, title, eyebrow, verb, location_label) = match review {
        Review::Change(change) => {
            let verb = match change {
                Change::Paint { target, .. } if target.folders == 1 => "Paint folder".to_owned(),
                Change::Paint { target, .. } => format!("Paint {} folders", target.folders),
                other => other.verb().to_owned(),
            };
            (
                ReviewCopy::from_change(change),
                change.title(),
                "Review change",
                verb,
                "Destination",
            )
        }
        Review::Import(request) => (
            ReviewCopy::from_import(studio.language(), request),
            studio.tr("Import into My Icons?").to_owned(),
            studio.tr("Review import"),
            studio.tr("Continue").to_owned(),
            studio.tr("Source"),
        ),
    };
    let theme = studio.theme;
    let facts = column()
        .gap(px(0.))
        .children(
            copy.facts
                .into_iter()
                .enumerate()
                .map(|(index, (name, value))| {
                    let accessible = format!("{name}: {value}");
                    row()
                        .id(("review-fact", index))
                        .role(Role::Label)
                        .aria_label(accessible)
                        .items_start()
                        .min_h(px(32.))
                        .py(px(6.))
                        .border_t_1()
                        .border_color(rgb(theme.edge))
                        .child(studio.hint(name).w(px(100.)).flex_none())
                        .child(label(value).flex_1().min_w_0().whitespace_normal())
                }),
        );

    let body = column()
        .gap(px(12.))
        .when_some(preview_diff, |el, (before, after, after_label)| {
            el.child(
                row()
                    .justify_center()
                    .gap(px(16.))
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(rgb(theme.surface))
                    .border_1()
                    .border_color(rgb(theme.edge))
                    .child(
                        column()
                            .items_center()
                            .gap(px(3.))
                            .w(px(92.))
                            .child(studio.hint(studio.tr("Before")).text_size(px(11.5)))
                            .child(img(before).size(px(54.)))
                            .child(
                                studio
                                    .hint("Current")
                                    .text_size(px(11.))
                                    .truncate()
                                    .w_full()
                                    .text_center(),
                            ),
                    )
                    .child(glyph(Glyph::Arrow, theme.dim, 18.))
                    .child(
                        column()
                            .items_center()
                            .gap(px(3.))
                            .w(px(92.))
                            .child(studio.hint("After").text_size(px(11.5)))
                            .child(if let Some(pic) = after {
                                img(pic).size(px(54.)).into_any_element()
                            } else {
                                glyph(Glyph::Photo, theme.dim, 28.).into_any_element()
                            })
                            .child(
                                studio
                                    .hint(after_label)
                                    .text_size(px(11.))
                                    .truncate()
                                    .w_full()
                                    .text_center(),
                            ),
                    ),
            )
        })
        .child(
            column()
                .gap(px(6.))
                .p(px(12.))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(theme.edge))
                .bg(rgb(theme.surface))
                .child(studio.hint(location_label))
                .child(
                    label(copy.destination.clone())
                        .id("review-destination")
                        .role(Role::Label)
                        .aria_label(copy.destination)
                        .whitespace_normal()
                        .w_full()
                        .min_w_0(),
                ),
        )
        .child(facts)
        .when_some(paint_portable, |el, is_portable| {
            el.child(
                div()
                    .id("review-permanent-toggle")
                    .role(Role::Switch)
                    .aria_label("Copy icon into folder (permanent)")
                    .aria_toggled(is_portable.into())
                    .focusable()
                    .tab_index(0)
                    .track_focus(toggle)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(theme.edge))
                    .bg(rgb(theme.surface))
                    .focus(move |style| style.shadow(vec![modal_focus_ring(theme)]))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.command(Cmd::ToggleReviewPermanent, window, cx);
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if !event.is_held
                            && !event.keystroke.modifiers.modified()
                            && matches!(event.keystroke.key.as_str(), "enter" | "space")
                        {
                            this.command(Cmd::ToggleReviewPermanent, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(
                        column()
                            .gap(px(1.))
                            .flex_1()
                            .child(label("Copy icon into folder (permanent)").text_size(px(13.)))
                            .child(
                                studio
                                    .hint("Copies the .ico into each folder so it survives moves.")
                                    .text_size(px(12.)),
                            ),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(38.))
                            .h(px(22.))
                            .px(px(3.))
                            .rounded_full()
                            .when(is_portable, |e| e.justify_end())
                            .bg(rgb(if is_portable {
                                theme.primary
                            } else {
                                theme.hover
                            }))
                            .child(div().size(px(16.)).rounded_full().bg(rgb(if is_portable {
                                theme.primary_text
                            } else {
                                0xffffff
                            }))),
                    ),
            )
        })
        .when(single_non_recursive, |el| {
            let skip = !studio.settings.confirm_before_destructive;
            el.child(
                studio
                    .action(
                        cx,
                        "review-skip-single-confirm",
                        "Don't ask again for a single folder",
                        Cmd::ToggleSinglePaintConfirm,
                        studio.busy.is_none(),
                    )
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_0()
                    .px(px(4.))
                    .py(px(2.))
                    .role(Role::CheckBox)
                    .aria_toggled(skip.into())
                    .child(
                        div()
                            .size(px(16.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgb(if skip { theme.primary } else { theme.hover }))
                            .when(skip, |b| {
                                b.bg(rgb(theme.primary)).child(glyph(
                                    Glyph::Check,
                                    theme.primary_text,
                                    13.,
                                ))
                            }),
                    )
                    .child(
                        studio
                            .hint("Don't ask again for a single folder")
                            .text_size(px(12.)),
                    ),
            )
        })
        .child(
            row()
                .id("review-caution")
                .role(Role::Label)
                .aria_label(copy.caution)
                .items_start()
                .gap(px(8.))
                .child(div().pt(px(6.)).flex_none().child(dot(theme.warning)))
                .child(
                    studio
                        .hint(copy.caution)
                        .text_color(rgb(theme.warning))
                        .whitespace_normal()
                        .min_w_0(),
                ),
        );

    let buttons = row()
        .justify_end()
        .gap(px(8.))
        .child(
            studio
                .button(
                    cx,
                    "review-cancel",
                    studio.tr("Cancel"),
                    Cmd::CancelReview,
                    Style::Normal,
                    true,
                )
                .track_focus(cancel)
                .focus(move |style| style.shadow(vec![modal_focus_ring(theme)]))
                .h(px(38.))
                .min_w(px(86.)),
        )
        .child(
            studio
                .button(
                    cx,
                    "review-confirm",
                    verb,
                    Cmd::ConfirmReview,
                    Style::Primary,
                    true,
                )
                .track_focus(confirm)
                .focus(move |style| style.shadow(vec![modal_focus_ring(theme)]))
                .h(px(38.))
                .min_w(px(86.)),
        );

    sheet(studio, title, eyebrow, copy.glyph, body, buttons, compact)
}

pub(super) fn notice_dialog(
    cx: &Context<Studio>,
    studio: &Studio,
    text: &str,
    compact: bool,
    close: &FocusHandle,
    close_cmd: Cmd,
) -> impl IntoElement {
    let theme = studio.theme;
    let body = column().child(
        label(text)
            .id("notice-body-copy")
            .role(Role::Label)
            .aria_label(text.to_owned())
            .whitespace_normal()
            .w_full(),
    );
    let buttons = row().justify_end().child(
        studio
            .button(cx, "notice-close", "Close", close_cmd, Style::Normal, true)
            .track_focus(close)
            .focus(move |style| style.shadow(vec![modal_focus_ring(theme)]))
            .h(px(38.))
            .min_w(px(86.)),
    );
    sheet(
        studio,
        "Details".into(),
        "FolderPainter",
        Glyph::History,
        body,
        buttons,
        compact,
    )
}

pub(super) fn modal_focus_ring(t: Theme) -> gpui::BoxShadow {
    // The safe default is visible even when the modal was opened by mouse.
    gpui::BoxShadow {
        color: rgb(t.focus).into(),
        offset: gpui::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }
}

pub(super) fn sheet(
    studio: &Studio,
    title: String,
    eyebrow: &'static str,
    mark: Glyph,
    body: Div,
    buttons: Div,
    compact: bool,
) -> impl IntoElement {
    let t = studio.theme;
    let gutter = if compact { 14. } else { 22. };
    div()
        .id("folderpainter-modal-overlay")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p(px(gutter))
        .bg(gpui::rgba(if t.dark { 0x050909aa } else { 0x13272086 }))
        .child(
            column()
                .id("folderpainter-modal-sheet")
                .role(Role::Dialog)
                .aria_label(title.clone())
                .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
                .w_full()
                .max_w(px(520.))
                .max_h(gpui::relative(1.))
                .min_h_0()
                .gap(px(0.))
                .overflow_hidden()
                .rounded(px(16.))
                .border_1()
                .border_color(rgb(t.edge))
                .bg(rgb(t.panel))
                .text_color(rgb(t.ink))
                .child(
                    row()
                        .flex_none()
                        .gap(px(12.))
                        .p(px(gutter))
                        .child(
                            div()
                                .size(px(42.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(11.))
                                .bg(rgb(t.tint))
                                .child(glyph(mark, t.accent, 20.)),
                        )
                        .child(
                            column()
                                .gap(px(2.))
                                .flex_1()
                                .child(studio.hint(eyebrow))
                                .child(
                                    heading(title)
                                        .id("modal-title")
                                        .role(Role::Heading)
                                        .aria_level(2)
                                        .whitespace_normal(),
                                ),
                        ),
                )
                .child(grid_scrollbar::capped_viewport(
                    body.id("modal-scrolling-body")
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&studio.ui_scrolls.review_modal)
                        .pl(px(gutter))
                        .pb(px(gutter)),
                    studio.ui_scrolls.review_modal.clone(),
                    "modal-body-scrollbar",
                    px(if compact { 246. } else { 336. }).into(),
                    t,
                ))
                .child(
                    buttons
                        .flex_none()
                        .p(px(gutter))
                        .border_t_1()
                        .border_color(rgb(t.edge)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_review_localizes_frozen_scope_and_keeps_source_verbatim() {
        use i18n::AppLanguage::Es;
        use launch_ui::ImportReview;

        // These are also translation keys: a source path is user data.
        let single = ImportReview::Icon("Settings".into());
        let copy = ReviewCopy::from_import(Es, &single);
        assert_eq!(copy.destination, "Settings");
        assert_eq!(
            copy.facts,
            vec![
                ("Alcance", "Solo esta imagen".to_owned()),
                ("Destino", "Mis iconos".to_owned()),
            ]
        );
        assert!(copy.caution.contains("No se modificará"));

        for (recursive, skip_duplicates, scope, policy) in [
            (true, true, "Esta carpeta y sus subcarpetas", "Omitir"),
            (false, false, "Solo esta carpeta", "Conservar"),
        ] {
            let folder = ImportReview::Directory {
                path: "My Icons".into(),
                recursive,
                skip_duplicates,
            };
            let copy = ReviewCopy::from_import(Es, &folder);
            assert_eq!(copy.destination, "My Icons");
            assert_eq!(copy.facts[0], ("Alcance", scope.to_owned()));
            assert_eq!(copy.facts[2], ("Duplicados", policy.to_owned()));
        }
    }

    #[test]
    fn default_permanent_icon_is_enabled_and_reflected_in_review_copy() {
        let settings = LibrarySettings::default();
        assert!(settings.default_copy_icon_to_folder);
        let paint_portable = Change::Paint {
            target: Box::new(Target::for_test(vec![std::path::PathBuf::from("C:\\Test")])),
            choice: Choice::Color(NativeBridge::presets()[0].clone()),
            portable: true,
        };
        let copy = ReviewCopy::from_change(&paint_portable);
        assert!(copy.facts.iter().any(
            |(k, v)| *k == "Icon storage" && v.contains("Copy the icon into each destination.")
        ));
    }
}
