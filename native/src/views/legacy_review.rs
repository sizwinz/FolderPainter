//! App-native preview, compatibility explanation and explicit Copy action.
use super::*;
use crate::legacy_ui::LegacyReview;

fn is_activation(event: &KeyDownEvent) -> bool {
    !event.is_held
        && !event.keystroke.modifiers.modified()
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

pub(super) fn dialog(
    cx: &Context<Studio>,
    studio: &Studio,
    legacy: &LegacyReview,
    compact: bool,
) -> impl IntoElement {
    let t = studio.theme;
    let title = studio.tr(if legacy.draft.is_some() {
        "Open an editable copy?"
    } else {
        "Keep the original design"
    });
    let body = column()
        .gap(px(12.))
        .child(
            row()
                .gap(px(14.))
                .p(px(12.))
                .min_h(px(82.))
                .rounded(px(10.))
                .bg(rgb(t.surface))
                .when_some(legacy.image.clone(), |el, icon| {
                    el.child(img(icon).size(px(62.)).flex_none())
                })
                .child(
                    column()
                        .gap(px(3.))
                        .flex_1()
                        .min_w_0()
                        .child(studio.hint(studio.tr("Original icon")))
                        .child(label(legacy.name.clone()).whitespace_normal()),
                ),
        )
        .child(
            label(legacy.explanation())
                .id("legacy-explanation")
                .role(Role::Label)
                .whitespace_normal(),
        )
        .child(
            studio
                .hint("Your original icon, settings and painted folders will not change.")
                .whitespace_normal(),
        )
        .when_some(legacy.blocker.as_ref(), |el, blocker| {
            el.child(
                studio
                    .hint(blocker.clone())
                    .text_color(rgb(t.warning))
                    .whitespace_normal(),
            )
        })
        .when_some(legacy.assessment.font_note(), |el, note| {
            el.child(studio.hint(note).whitespace_normal())
        })
        .children(
            legacy
                .assessment
                .notices
                .iter()
                .enumerate()
                .map(|(i, notice)| {
                    studio
                        .hint(notice.message())
                        .id(("legacy-notice", i))
                        .role(Role::Label)
                        .whitespace_normal()
                }),
        );

    let buttons = row()
        .justify_end()
        .flex_wrap()
        .child(
            studio
                .button(
                    cx,
                    "legacy-close",
                    studio.tr(if legacy.draft.is_some() {
                        "Cancel"
                    } else {
                        "Close"
                    }),
                    Cmd::CancelReview,
                    Style::Normal,
                    true,
                )
                .track_focus(&studio.cancel_focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if is_activation(event) && this.cancel_focus.is_focused(window) {
                        this.command(Cmd::CancelReview, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .focus(move |style| style.shadow(vec![review::modal_focus_ring(t)]))
                .h(px(38.)),
        )
        .when(legacy.draft.is_some(), |el| {
            el.child(
                studio
                    .button(
                        cx,
                        "legacy-copy",
                        studio.tr("Open copy"),
                        Cmd::ConfirmReview,
                        Style::Primary,
                        true,
                    )
                    .track_focus(&studio.confirm_focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if is_activation(event) && this.confirm_focus.is_focused(window) {
                            this.command(Cmd::ConfirmReview, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .focus(move |style| style.shadow(vec![review::modal_focus_ring(t)]))
                    .h(px(38.)),
            )
        });

    review::sheet(
        studio,
        title.into(),
        studio.tr("Older FolderPainter design"),
        Glyph::Create,
        body,
        buttons,
        compact,
    )
}
