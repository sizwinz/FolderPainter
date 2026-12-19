//! A bounded, inspectable list of explicit roots is separate from the
//! post-operation results: one set can contain many more journaled items.
use super::*;
const ROWS: usize = 10;

impl Studio {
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

    pub(super) fn folder_list(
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
        let mut body=column()
            .flex_none().w_full().max_w(px(820.)).p(px(20.)).gap(px(13.))
            .child(row().justify_between().flex_wrap()
                .child(heading(format!("{} selected",count(paths.len()))))
                .child(row().flex_wrap()
                    .child(self.button(cx,"add-destinations",self.tr("Add folders"),Cmd::Pick(Pick::AddDestinations),Style::Normal,true))
                    .child(self.button(cx,"clear-all",self.tr("Clear all"),Cmd::ClearTarget,Style::Ghost,true))))
            .child(self.hint("Adding or removing folders resets the scope to selected folders only. Overlapping subfolders are counted once."))
            .child(self.group().p(px(14.)).gap(px(9.))
                .child(row().justify_between().flex_wrap()
                    .child(label(target.scope()).font_weight(FontWeight::SEMIBOLD))
                    .child(self.scope_switch(cx,target).w(px(315.))))
                .child(self.hint("Return to the preview to compare the first folder’s icon before reviewing the change.")))
            .when(compact,|el|el.child(self.button(cx,"compact-done",self.tr("Back to preview"),Cmd::CloseManager,Style::Primary,true)))
            .when(pages>1,|el|el.child(self.folder_pager(cx,page,pages,Cmd::Manage)));
        for (index, path) in paths.iter().enumerate().skip(page * ROWS).take(ROWS) {
            let name = basename(path);
            let path = path.display().to_string();
            body = body.child(self.divider()).child(
                row()
                    .gap(px(12.))
                    .child(glyph(Glyph::Folder, t.dim, 19.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(label(name).truncate())
                            .child(self.hint(path)),
                    )
                    .child(self.button(
                        cx,
                        ("remove-destination", index),
                        self.tr("Remove"),
                        Cmd::RemoveTarget(index),
                        Style::Ghost,
                        true,
                    )),
            );
        }
        column()
            .id(("destination-page", page))
            .size_full()
            .overflow_y_scroll()
            .items_center()
            .bg(rgb(t.panel))
            .child(body)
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
