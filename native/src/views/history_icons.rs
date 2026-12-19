use super::*;
use crate::history_preview::{DiffView, IconView};
use folderpainter_core::native_bridge::history_preview::Transition;

impl Studio {
    pub(super) fn icon_diff(&self, id: impl Into<ElementId>, diff: &DiffView) -> Stateful<Div> {
        let t = self.theme;
        let description = |icon: &IconView| match icon {
            IconView::DefaultFolder => "Default folder icon",
            IconView::Recorded(_) => "Recorded custom icon",
            IconView::Unavailable => "Icon unavailable",
        };
        let tile = |caption: &'static str, icon: &IconView| {
            let image = match icon {
                IconView::DefaultFolder => Some(self.default_icon.clone()),
                IconView::Recorded(image) => Some(image.clone()),
                IconView::Unavailable => None,
            };
            column()
                .items_center()
                .gap(px(3.))
                .w(px(76.))
                .child(self.hint(self.tr(caption)).text_size(px(12.)))
                .child(
                    row()
                        .size(px(55.))
                        .justify_center()
                        .rounded(px(9.))
                        .bg(rgb(t.surface))
                        .border_1()
                        .border_color(rgb(t.edge))
                        .child(match image {
                            Some(p) => div().child(img(p).size(px(42.))),
                            None => glyph(Glyph::Photo, t.dim, 21.),
                        }),
                )
                .child(
                    self.hint(self.tr(match icon {
                        IconView::DefaultFolder => "Default",
                        IconView::Recorded(_) => "Custom",
                        IconView::Unavailable => "Unavailable",
                    }))
                    .text_size(px(11.)),
                )
        };
        let transition = match diff.transition {
            Transition::Applied => "Recorded change",
            Transition::Undone => "Undo",
            Transition::Unchanged => "No change",
            Transition::Unknown => "Result not verified",
        };
        row()
            .id(id)
            .role(Role::Group)
            .aria_label(format!(
                "{transition}. Before: {}. After: {}.",
                description(&diff.before),
                description(&diff.after)
            ))
            .flex_none()
            .gap(px(1.))
            .child(tile("Before", &diff.before))
            .child(glyph(Glyph::Arrow, t.dim, 17.))
            .child(tile("After", &diff.after))
    }

    pub(super) fn history_card_preview(
        &self,
        operation: &str,
        key: impl Into<ElementId>,
        batch: bool,
    ) -> Div {
        let Some(first) = self.history_cards.rows.get(operation) else {
            return self.hint(self.tr(if self.history_cards.task.is_some() {
                "Loading previews…"
            } else {
                "Preview not recorded"
            }));
        };
        column()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .child(self.icon_diff(key, &first.icons))
            .when(batch, |el| {
                el.child(
                    self.hint(format!(
                        "First recorded folder: {}",
                        basename(std::path::Path::new(&first.path))
                    ))
                    .text_center()
                    .max_w(px(194.)),
                )
            })
    }
}
