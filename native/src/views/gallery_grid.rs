use super::*;

impl Studio {
    pub(super) fn gallery_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let state = &self.gallery;
        let heading = column().gap(px(5.))
            .child(heading(self.tr("Starter & Pack Artwork")))
            .child(self.hint("Ready-to-use, full-color folder icons. For artwork you can recolor and layer, open Icons & Packs → Symbols."))
            .child(row().flex_wrap().children(
                std::iter::once((None, self.tr("All artwork").to_owned())).chain(
                    state.sources.iter().map(|source| (Some(source.id.clone()), source.name.clone()))
                ).chain(state.local_source.iter().map(|(id,name)|(Some(id.clone()),name.clone())))
                  .map(|(source, title)| {
                    let selected = state.source == source;
                    self.button(cx, format!("artwork-source-{}", source.as_deref().unwrap_or("all")),
                        title, Cmd::GallerySource(source), if selected {Style::Active} else {Style::Ghost}, true)
                        .aria_selected(selected)
                })
            ))
            .child(self.gallery_query.clone());
        let mut panel = column()
            .gap(px(14.))
            .flex_none()
            .px(px(20.))
            .py(px(19.))
            .child(heading);
        if state.task.is_some() {
            return panel.child(self.hint(self.tr("Loading folder artwork…")));
        }
        if let Some(error) = &state.error {
            return panel
                .child(self.hint(error).text_color(rgb(t.warning)))
                .child(self.button(
                    cx,
                    "retry-artwork",
                    self.tr("Try again"),
                    Cmd::GalleryPage(state.page),
                    Style::Normal,
                    true,
                ));
        }
        panel = panel.child(
            row()
                .justify_between()
                .flex_wrap()
                .child(self.hint(gallery_browse::range(state.page, state.total)))
                .when(
                    state.page > 0 || gallery_browse::next_available(state.page, state.total),
                    |e| {
                        e.child(
                            row()
                                .child(self.button(
                                    cx,
                                    "artwork-previous",
                                    self.tr("Previous"),
                                    Cmd::GalleryPage(state.page.saturating_sub(1)),
                                    Style::Ghost,
                                    state.page > 0,
                                ))
                                .child(self.button(
                                    cx,
                                    "artwork-next",
                                    self.tr("Next"),
                                    Cmd::GalleryPage(state.page.saturating_add(1)),
                                    Style::Ghost,
                                    gallery_browse::next_available(state.page, state.total),
                                )),
                        )
                    },
                ),
        );
        if state.tiles.is_empty() {
            return panel.child(
                column()
                    .items_start()
                    .p(px(14.))
                    .bg(rgb(t.surface))
                    .rounded(px(12.))
                    .child(label(self.tr("No designs match")))
                    .child(self.hint("Try another search or look through all artwork."))
                    .child(self.button(
                        cx,
                        "clear-artwork-search",
                        self.tr("Show all artwork"),
                        Cmd::GalleryReset,
                        Style::Normal,
                        true,
                    )),
            );
        }
        if let Choice::Artwork(item) = &self.choice {
            panel = panel.child(
                column()
                    .gap(px(4.))
                    .px(px(12.))
                    .py(px(9.))
                    .bg(rgb(t.surface))
                    .rounded(px(11.))
                    .child(
                        row()
                            .justify_between()
                            .flex_wrap()
                            .child(label(&item.name))
                            .child(self.button(
                                cx,
                                "save-artwork",
                                self.tr("Save to My Icons"),
                                Cmd::Save,
                                Style::Normal,
                                self.preview_ready() && !self.showing_before,
                            )),
                    )
                    .child(self.hint(format!(
                        "{} · {} · {}",
                        item.collection_name, item.author, item.license
                    ))),
            );
        }
        panel.child(row().gap(px(8.)).flex_wrap().children(state.tiles.iter().map(|(item, preview)| {
            let selected = matches!(&self.choice, Choice::Artwork(active) if active.id == item.id && active.source_id == item.source_id);
            self.action(
                cx, format!("artwork-{}-{}", item.source_id, item.id),
                format!("Preview {} from {}", item.name, item.collection_name),
                Cmd::SelectArtwork(item.source_id.clone(), item.id.clone()), true,
            )
            .aria_selected(selected)
            .flex_none().w(px(138.)).h(px(142.)).px(px(8.)).py(px(7.))
            .flex().flex_col().items_center().justify_center()
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(if selected { t.accent } else { t.edge }))
            .bg(rgb(if selected { t.tint } else { t.surface }))
            .child(img(preview.clone()).size(px(83.)))
            .child(label(&item.name).text_size(px(13.)).line_height(px(16.)).w_full().h(px(32.)).text_center().line_clamp(2))
        })))
    }
}
