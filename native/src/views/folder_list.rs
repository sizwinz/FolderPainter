//! A bounded, inspectable list of explicit roots is separate from the
//! post-operation results: one set can contain many more journaled items.
use super::*;
const ROWS: usize = 10;

pub(crate) fn should_open_folder_drawer(manage: bool) -> bool {
    manage
}

pub(crate) fn compact_roots_summary(roots: &[PathBuf]) -> String {
    let Some(first) = roots.first() else {
        return String::new();
    };
    if roots.len() == 1 {
        return first.display().to_string();
    }
    let parent = first.parent().unwrap_or(first);
    let same_parent = roots.iter().all(|p| p.parent() == Some(parent));
    let shown = if same_parent { parent } else { first };
    let text = shown.display().to_string();
    if text.chars().count() <= 44 {
        return text;
    }
    let tail: String = text
        .chars()
        .rev()
        .take(36)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

impl Studio {
    pub(super) fn multi_folder_bar(&self, cx: &Context<Self>, target: &Target) -> Div {
        let t = self.theme;
        let count_num = target.roots().len();
        let summary = compact_roots_summary(target.roots());
        row()
            .flex_none()
            .w_full()
            .px(px(20.))
            .py(px(10.))
            .gap(px(12.))
            .items_center()
            .justify_between()
            .flex_wrap()
            .bg(rgb(t.surface))
            .border_b_1()
            .border_color(rgb(t.edge))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .child(glyph(Glyph::Folder, t.accent, 16.).flex_none())
                    .child(
                        label(format!("{count_num} folders selected"))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_none(),
                    )
                    .when(!summary.is_empty(), |el| {
                        el.child(self.hint(summary).text_size(px(12.)).truncate().min_w_0())
                    }),
            )
            .child(
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(
                        self.button(
                            cx,
                            "bar-manage-folders",
                            "Manage…",
                            Cmd::Manage(0),
                            Style::Normal,
                            true,
                        )
                        .h(px(28.))
                        .flex_none(),
                    )
                    .child(
                        self.button(
                            cx,
                            "bar-add-folders",
                            "Add…",
                            Cmd::Pick(Pick::AddDestinations),
                            Style::Normal,
                            self.bridge.is_some(),
                        )
                        .h(px(28.))
                        .flex_none(),
                    )
                    .child(
                        self.button(
                            cx,
                            "bar-clear-folders",
                            "Clear",
                            Cmd::ClearTarget,
                            Style::Ghost,
                            true,
                        )
                        .h(px(28.))
                        .flex_none(),
                    ),
            )
    }

    pub(super) fn folder_drawer(
        &self,
        cx: &Context<Self>,
        target: &Target,
        page: usize,
        compact: bool,
    ) -> Stateful<Div> {
        let t = self.theme;
        let paths = target.roots();
        let pages = paths.len().div_ceil(ROWS).max(1);
        let page = page.min(pages - 1);
        let mut list = column().flex_none().gap(px(8.)).w_full();
        for (index, path) in paths.iter().enumerate().skip(page * ROWS).take(ROWS) {
            let name = basename(path);
            let full_path = path.display().to_string();
            list = list.child(
                row()
                    .w_full()
                    .gap(px(10.))
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.edge))
                    .child(glyph(Glyph::Folder, t.accent, 18.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(label(name).text_size(px(13.)).truncate())
                            .child(self.hint(full_path).text_size(px(11.5)).truncate()),
                    )
                    .child(
                        self.button(
                            cx,
                            ("remove-destination", index),
                            self.tr("Remove"),
                            Cmd::RemoveTarget(index),
                            Style::Ghost,
                            true,
                        )
                        .h(px(28.)),
                    ),
            );
        }
        let drawer_shadow = gpui::BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.55 } else { 0.18 }),
            offset: point(px(-6.), px(0.)),
            blur_radius: px(28.),
            spread_radius: px(0.),
            inset: false,
        };
        let drawer = column()
            .id("folder-drawer-panel")
            .role(Role::Dialog)
            .aria_label("Manage Selected Folders")
            .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
            .track_focus(&self.drawer_focus)
            .occlude()
            .w(if compact {
                gpui::relative(0.95).into()
            } else {
                gpui::Length::Definite(px(408.).into())
            })
            .h_full()
            .bg(rgb(t.panel))
            .border_l_1()
            .border_color(rgb(t.edge))
            .shadow(vec![drawer_shadow])
            .child(
                row()
                    .flex_none()
                    .p(px(16.))
                    .gap(px(8.))
                    .justify_between()
                    .child(
                        row()
                            .gap(px(8.))
                            .min_w_0()
                            .flex_1()
                            .child(glyph(Glyph::Folder, t.accent, 20.))
                            .child(
                                heading("Manage Selected Folders")
                                    .text_size(px(17.))
                                    .truncate(),
                            ),
                    )
                    .child(
                        self.icon_button(
                            cx,
                            "drawer-close",
                            "Close folder manager",
                            Glyph::Close,
                            Cmd::CloseManager,
                            true,
                        )
                        .tooltip(super::symbols_grid::caption("Close (Esc)".into(), t)),
                    ),
            )
            .child(self.divider())
            .child(
                row()
                    .flex_none()
                    .px(px(16.))
                    .py(px(10.))
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        label(format!(
                            "{} selected · {}",
                            count(paths.len()),
                            if target.recursive {
                                "Include subfolders"
                            } else {
                                "Selected only"
                            }
                        ))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate(),
                    )
                    .child(
                        row()
                            .flex_none()
                            .gap(px(6.))
                            .child(
                                self.button(
                                    cx,
                                    "add-destinations",
                                    self.tr("Add folders"),
                                    Cmd::Pick(Pick::AddDestinations),
                                    Style::Normal,
                                    true,
                                )
                                .h(px(28.)),
                            )
                            .child(
                                self.button(
                                    cx,
                                    "clear-all",
                                    self.tr("Clear all"),
                                    Cmd::ClearTarget,
                                    Style::Ghost,
                                    true,
                                )
                                .h(px(28.)),
                            ),
                    ),
            )
            .child(grid_scrollbar::viewport(
                column()
                    .id(("destination-page", page))
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.ui_scrolls.folder_drawer)
                    .pl(px(16.))
                    .pb(px(12.))
                    .gap(px(10.))
                    .when(pages > 1, |el| {
                        el.child(self.folder_pager(cx, page, pages, Cmd::Manage))
                    })
                    .child(list)
                    .child(
                        self.hint(
                            "Adding or removing folders resets the scope to selected folders only.",
                        )
                        .text_size(px(11.5))
                        .whitespace_normal(),
                    ),
                self.ui_scrolls.folder_drawer.clone(),
                "folder-drawer-scrollbar",
                t,
            ))
            .child(self.divider())
            .child({
                let can_paint = self.can_change() && self.preview_ready() && !self.showing_before;
                let disabled_tip = self.paint_disabled_tip();
                column()
                    .flex_none()
                    .p(px(16.))
                    .gap(px(10.))
                    .child(self.scope_switch(cx, target))
                    .child(
                        self.button(
                            cx,
                            "drawer-apply",
                            format!("Review & paint ({})", target.folders),
                            Cmd::Paint,
                            Style::Primary,
                            can_paint,
                        )
                        .when_some(disabled_tip, |b, tip| {
                            b.tooltip(super::symbols_grid::caption(tip.into(), t))
                        })
                        .w_full(),
                    )
            });
        div()
            .id("folder-drawer-overlay")
            .absolute()
            .inset_0()
            .flex()
            .flex_row()
            .justify_end()
            .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.24 }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.command(Cmd::CloseManager, w, cx);
                }),
            )
            .child(drawer)
    }
    pub(super) fn folder_pager(
        &self,
        cx: &Context<Self>,
        page: usize,
        pages: usize,
        command: fn(usize) -> Cmd,
    ) -> Div {
        row()
            .justify_between()
            .child(self.button(
                cx,
                "folder-prev",
                self.tr("Previous"),
                command(page.saturating_sub(1)),
                Style::Normal,
                page > 0,
            ))
            .child(self.hint(format!("Page {} of {pages}", page + 1)))
            .child(self.button(
                cx,
                "folder-next",
                self.tr("Next"),
                command(page + 1),
                Style::Normal,
                page + 1 < pages,
            ))
    }

    pub(super) fn results_view(&self, cx: &Context<Self>, results: &Results) -> Div {
        let t = self.theme;
        use folderpainter_core::native_bridge::history_preview::HISTORY_FOLDERS_PER_PAGE;
        let pages = results.total.div_ceil(HISTORY_FOLDERS_PER_PAGE).max(1);
        let page = results.page.min(pages - 1);
        let mut body = column()
            .flex_none()
            .p(px(22.))
            .gap(px(15.))
            .child(
                row()
                    .justify_between()
                    .child(heading(self.tr("Folder results")))
                    .child(self.button(
                        cx,
                        "return-to-history",
                        self.tr("Back to History"),
                        Cmd::CloseResults,
                        Style::Normal,
                        true,
                    )),
            )
            .child(self.hint(format!(
                "{} in this operation. Errors appear first. Status comes from the change history.",
                count(results.total)
            )))
            .when(pages > 1, |el| {
                el.child(self.folder_pager(cx, page, pages, Cmd::ResultsPage))
            });
        for (index, item) in results.rows.iter().enumerate() {
            let ink = if item.error.is_some() {
                t.warning
            } else {
                t.dim
            };
            body = body.child(self.divider()).child(
                column()
                    .gap(px(4.))
                    .flex_none()
                    .child(
                        row()
                            .justify_between()
                            .flex_wrap()
                            .child(
                                label(basename(std::path::Path::new(&item.path)))
                                    .truncate()
                                    .flex_1(),
                            )
                            .child(
                                self.hint(item.status.replace('_', " "))
                                    .text_color(rgb(ink)),
                            ),
                    )
                    .child(self.hint(&item.path).whitespace_normal())
                    .child(self.icon_diff(("folder-result-icons", index), &item.icons))
                    .when_some(item.error.as_ref(), |e, s| {
                        e.child(self.hint(s).text_color(rgb(t.warning)))
                    }),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_folder_selection_keeps_design_visible_and_summarizes_parent() {
        let roots = vec![
            PathBuf::from(r"C:\Users\Demo\Desktop\Temp\Folder A"),
            PathBuf::from(r"C:\Users\Demo\Desktop\Temp\Folder B"),
        ];
        assert!(!should_open_folder_drawer(false));
        assert!(should_open_folder_drawer(true));
        let summary = compact_roots_summary(&roots);
        assert!(summary.contains("Temp"), "expected parent dir in {summary}");
    }
}
