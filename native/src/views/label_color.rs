//! This changes text fill, not the folder color, shadow, or embedded artwork.
use super::*;

const SWATCHES: [(&str, &str, u32); 6] = [
    ("White", "#FFFFFF", 0xffffff),
    ("Charcoal", "#18181B", 0x18181b),
    ("Yellow", "#FACC15", 0xfacc15),
    ("Blue", "#60A5FA", 0x60a5fa),
    ("Coral", "#F87171", 0xf87171),
    ("Mint", "#34D399", 0x34d399),
];

fn activates(event: &KeyDownEvent) -> bool {
    !event.is_held
        && !event.keystroke.modifiers.modified()
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

impl Studio {
    pub(super) fn text_color_fields(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let fill = self.label_fill();
        let fill_rgb = u32::from_str_radix(fill.trim_start_matches('#'), 16).unwrap_or(0xffffff);
        let enabled = self.busy.is_none();
        let use_hex = self
            .button(
                cx,
                "label-fill-use-hex",
                "Use color",
                Cmd::CommitBadgeColor,
                Style::Normal,
                enabled,
            )
            .when(enabled, |el| {
                el.on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                    if activates(event) {
                        cx.stop_propagation();
                        this.command(Cmd::CommitBadgeColor, w, cx);
                    }
                }))
            });
        let selected_name = SWATCHES
            .iter()
            .find_map(|(name, hex, _)| (*hex == fill).then_some(*name))
            .unwrap_or("Custom");
        let colors =
            row()
                .w_full()
                .min_w_0()
                .gap(px(4.))
                .flex_wrap()
                .children(SWATCHES.into_iter().map(|(name, hex, swatch)| {
                    let selected = fill == hex;
                    let contrast = if hex == "#18181B" { 0xffffff } else { 0x111919 };
                    let cmd = Cmd::BadgeColor(hex);
                    self.action(
                        cx,
                        format!("label-fill-{name}"),
                        format!("{name} text color, {hex}"),
                        cmd.clone(),
                        enabled,
                    )
                    .aria_selected(selected)
                    .aria_toggled(selected.into())
                    .flex_none()
                    .size(px(36.))
                    .p(px(3.))
                    .when(selected, |el| el.bg(rgb(t.tint)))
                    .when(enabled, |el| {
                        el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                            if activates(event) {
                                cx.stop_propagation();
                                this.command(cmd.clone(), w, cx);
                            }
                        }))
                    })
                    .child(
                        div()
                            .size_full()
                            .rounded(px(6.))
                            .bg(rgb(swatch))
                            .border_1()
                            .border_color(rgb(t.dim))
                            .flex()
                            .justify_center()
                            .items_center()
                            .when(selected, |el| el.child(glyph(Glyph::Check, contrast, 16.))),
                    )
                }));
        column()
            .w_full()
            .min_w_0()
            .gap(px(6.))
            .child(
                row()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(label("Text color"))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(
                                div()
                                    .size(px(13.))
                                    .flex_none()
                                    .rounded(px(3.))
                                    .bg(rgb(fill_rgb))
                                    .border_1()
                                    .border_color(rgb(t.dim)),
                            )
                            .child(self.hint(format!("{selected_name} · {fill}"))),
                    ),
            )
            .child(colors)
            .child(
                row()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(div().flex_1().min_w(px(96.)).child(self.badge_hex.clone()))
                    .child(use_hex),
            )
            .child(if self.badge_hex_error {
                self.hint("Enter a six-digit hex color, like #FACC15.")
                    .whitespace_normal()
                    .text_color(rgb(t.warning))
            } else {
                self.hint("Enter a custom hex color, or choose a swatch. Color emoji keep their own colors.")
                    .whitespace_normal()
            })
    }
}
