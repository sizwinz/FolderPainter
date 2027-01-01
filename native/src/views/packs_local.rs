use super::*;
use crate::pack_hub::{
    EXPORT_LABELS, ExportDraft, ExportFieldNote, ImportDestination, ImportDraft, Screen,
};
use local_packs::InstalledPackSummary;

fn icons(n: usize) -> String {
    format!("{n} icon{}", if n == 1 { "" } else { "s" })
}

impl Studio {
    pub(super) fn pack_workspace(&self, cx: &Context<Self>) -> Option<Div> {
        match &self.pack_hub.screen {
            Screen::Overview => None,
            Screen::Import(draft) => Some(self.pack_import_review(draft, cx)),
            Screen::Export(draft) => Some(self.pack_export_review(draft, cx)),
            Screen::Remove(pack) => Some(self.pack_removal_review(pack, cx)),
        }
    }
    fn pack_back(&self, cx: &Context<Self>, id: &'static str) -> Stateful<Div> {
        self.button(
            cx,
            id,
            self.tr("Cancel"),
            Cmd::BackPacks,
            Style::Ghost,
            true,
        )
    }
    fn pack_card(
        &self,
        title: impl Into<String>,
        status: &str,
        details: String,
        actions: Div,
    ) -> Div {
        self.group()
            .gap(px(5.))
            .p(px(12.))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(label(title).font_weight(FontWeight::SEMIBOLD))
                    .child(self.hint(status)),
            )
            .child(self.hint(details))
            .child(actions.flex_wrap().gap(px(5.)))
    }

    pub(super) fn packs_view(&self, cx: &Context<Self>) -> Div {
        let mut body = column()
            .gap(px(12.))
            .flex_none()
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(heading(self.tr("Packs")))
                    .child(
                        row()
                            .flex_none()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(self.button(
                                cx,
                                "open-pack",
                                self.tr("Open .folderpack…"),
                                Cmd::Pick(Pick::LocalPack),
                                Style::Normal,
                                true,
                            ))
                            .child(self.button(
                                cx,
                                "back-to-my-icons",
                                self.tr("My Icons"),
                                Cmd::Go(Page::Library),
                                Style::Normal,
                                true,
                            )),
                    ),
            )
            .child(label(self.tr("Installed")).font_weight(FontWeight::SEMIBOLD));
        if self.pack_hub.installed.is_empty() && self.packs.offline.is_empty() {
            body = body.child(self.hint("No packs installed yet."));
        }
        for (i, pack) in self.pack_hub.installed.iter().enumerate() {
            let update = self
                .packs
                .items
                .iter()
                .find(|p| p.id == pack.pack_id && p.update_available);
            let state = self.tr(if !pack.enabled {
                "Disabled"
            } else if pack.hidden {
                "Hidden"
            } else {
                "Installed"
            });
            let actions = row()
                .when_some(update, |row, p| {
                    row.child(self.button(
                        cx,
                        ("update-pack", i),
                        self.tr("Update"),
                        Cmd::Install(p.id.clone()),
                        Style::Normal,
                        true,
                    ))
                })
                .child(self.button(
                    cx,
                    ("enable-pack", i),
                    self.tr(if pack.enabled { "Disable" } else { "Enable" }),
                    Cmd::PackState(pack.pack_id.clone(), !pack.enabled, pack.hidden),
                    Style::Ghost,
                    true,
                ))
                .child(self.button(
                    cx,
                    ("hide-pack", i),
                    self.tr(if pack.hidden { "Show" } else { "Hide" }),
                    Cmd::PackState(pack.pack_id.clone(), pack.enabled, !pack.hidden),
                    Style::Ghost,
                    true,
                ))
                .when(gallery::is_gallery_pack(pack), |row| {
                    row.child(self.button(
                        cx,
                        ("pack-gallery", i),
                        self.tr("Browse icons"),
                        Cmd::OpenPackGallery(pack.pack_id.clone()),
                        Style::Ghost,
                        true,
                    ))
                })
                .child(self.button(
                    cx,
                    ("uninstall-pack", i),
                    self.tr("Review removal…"),
                    Cmd::ReviewPackRemoval(pack.pack_id.clone()),
                    Style::Ghost,
                    true,
                ));
            body = body.child(self.pack_card(
                pack.name.clone(),
                state,
                format!(
                    "{} · {} · v{}",
                    icons(pack.installed_icon_count),
                    pack.author_name,
                    pack.version
                ),
                actions,
            ));
        }
        for (i, collection) in self.packs.offline.iter().enumerate() {
            let items =
                column()
                    .min_w_0()
                    .gap(px(4.))
                    .children(collection.icons.iter().enumerate().map(|(j, icon)| {
                        row()
                            .gap(px(8.))
                            .when_some(
                                icon.preview_data_url.as_deref().and_then(from_url),
                                |row, pic| row.child(img(pic).size(px(32.)).flex_none()),
                            )
                            .child(label(&icon.name).flex_1().truncate())
                            .child(self.button(
                                cx,
                                format!("offline-{i}-{j}"),
                                self.tr("Save to My Icons"),
                                Cmd::OfflineIcon(collection.collection_id.clone(), icon.id.clone()),
                                Style::Ghost,
                                true,
                            ))
                    }));
            body = body.child(self.pack_card(
                collection.title.clone(),
                self.tr("Available offline"),
                icons(collection.icon_count),
                row().child(items.flex_1()),
            ));
        }
        body = body.child(
            self.hint("Built-in starter packs are already available under Starter & Pack Artwork."),
        );
        body
    }

    fn pack_import_review(&self, draft: &ImportDraft, cx: &Context<Self>) -> Div {
        let model = draft.review.preview();
        let info = &model.manifest;
        let t = self.theme;
        let mut body=column().gap(px(14.)).flex_none().p(px(21.))
            .child(row().justify_between().flex_wrap().child(heading(self.tr("Review local pack"))).child(self.pack_back(cx, "import-cancel-top")))
            .child(self.group().gap(px(6.)).p(px(12.))
                .child(label(format!("{} · v{}",info.name,info.version)))
                .child(self.hint(format!("{} · {} · {}",icons(model.icon_count),info.author.name,info.license.id)))
                .child(self.hint(&info.license.attribution).line_clamp(3))
                .child(self.hint(format!("{} · SHA-256 {}…",draft.review.archive_path().display(),&draft.review.sha256()[..12])).line_clamp(3))
                .child(self.hint("The author and license are declared by this archive. The file has been checked; the author’s identity has not.")))
            .child(row().gap(px(7.)).flex_wrap().children(draft.thumbs.iter().enumerate().map(|(i,(name, icon))| {
                column().id(("pack-sample",i)).w(px(98.)).h(px(91.)).flex_none().gap(px(3.))
                    .items_center().justify_center().bg(rgb(t.surface)).rounded(px(8.))
                    .child(img(icon.clone()).size(px(50.)))
                    .child(self.hint(name).text_size(px(11.)).w_full().text_center().truncate())
            })));
        if let Some(conflict) = &model.conflict {
            body = body.child(
                self.hint(format!(
                    "Already installed: v{} · {} customized · {}",
                    conflict.existing_version, conflict.user_customized_count, conflict.relation
                ))
                .text_color(rgb(t.warning)),
            );
        }
        for warning in model.warnings.iter().take(5) {
            body = body.child(self.hint(warning).text_color(rgb(t.warning)));
        }
        let mut destinations = row().flex_wrap().gap(px(6.));
        for (id, title, value, selected) in [
            (
                "pack-collections",
                "Create pack collections",
                ImportDestination::Collections,
                matches!(draft.destination, ImportDestination::Collections),
            ),
            (
                "pack-all",
                "My Icons only",
                ImportDestination::LibraryOnly,
                matches!(draft.destination, ImportDestination::LibraryOnly),
            ),
        ] {
            destinations = destinations.child(
                self.button(
                    cx,
                    id,
                    title,
                    Cmd::PackDestination(value),
                    if selected {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .aria_selected(selected),
            );
        }
        for (i, collection) in self.pack_hub.collections.iter().enumerate() {
            let selected =
                matches!(&draft.destination,ImportDestination::Existing(id) if id==&collection.id);
            destinations = destinations.child(
                self.button(
                    cx,
                    ("existing-pack-collection", i),
                    &collection.name,
                    Cmd::PackDestination(ImportDestination::Existing(collection.id.clone())),
                    if selected {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .max_w(px(200.))
                .overflow_hidden()
                .tooltip(super::symbols_grid::caption(
                    collection.name.clone(),
                    self.theme,
                ))
                .aria_selected(selected),
            );
        }
        let duplicate_count = model
            .icons
            .iter()
            .filter(|i| i.is_duplicate_in_library)
            .count();
        body.child(label("Destination in My Icons"))
            .child(destinations)
            .child(row().flex_wrap()
                .child(self.button(cx,"pack-duplicates",format!("Skip duplicates: {}",if draft.skip_duplicates{"On"}else{"Off"}),
                    Cmd::PackSkipDuplicates,Style::Ghost,true).aria_selected(draft.skip_duplicates))
                .child(self.button(cx,"pack-favorite",format!("Mark favorites: {}",if draft.favorites{"On"}else{"Off"}),
                    Cmd::PackFavorites,Style::Ghost,true).aria_selected(draft.favorites))
                .when(model.conflict.as_ref().is_some_and(|c|c.relation=="same"),|e| e.child(
                    self.button(cx,"pack-refresh",format!("Refresh same version: {}",if draft.refresh_same{"On"}else{"Off"}),
                        Cmd::PackRefreshSame,Style::Ghost,true).aria_selected(draft.refresh_same))))
            .child(self.hint(format!("{duplicate_count} matching icon files already in your library. Installing does not paint any folders.")))
            .child(row().justify_end()
                .child(self.pack_back(cx, "import-cancel-bottom"))
                .child(self.button(cx,"install-reviewed-pack",self.tr("Install reviewed pack"),Cmd::InstallReviewedPack,Style::Primary,
                    model.conflict.as_ref().is_none_or(|c|c.relation!="downgrade"))))
    }

    fn pack_export_review(&self, draft: &ExportDraft, cx: &Context<Self>) -> Div {
        let info = draft.review.inspection();
        let validation = draft.validation(cx);
        let t = self.theme;
        let mut body=column().gap(px(14.)).flex_none().p(px(21.))
            .child(row().justify_between().flex_wrap().child(heading(self.tr("Export a folder pack"))).child(self.pack_back(cx, "export-cancel-top")))
            .child(self.group().p(px(12.)).gap(px(4.))
                .child(label(draft.scope.label()))
                .child(self.hint(format!("{} · {} distinct ICO asset(s)",icons(info.total_icons),info.unique_asset_count)))
                .child(self.hint("The archive contains finished ICO files and license notices, not editable layers. Your library and Explorer folders stay unchanged.")));
        for warning in &info.warnings {
            body = body.child(self.hint(warning).text_color(rgb(t.warning)));
        }
        body = body.child(
            column()
                .gap(px(9.))
                .children(draft.fields.iter().enumerate().map(|(i, field)| {
                    column()
                        .gap(px(4.))
                        .child(label(EXPORT_LABELS[i]))
                        .child(field.clone())
                        .when_some(validation.field_notes[i].as_ref(), |col, note| {
                            let (text, color) = match note {
                                ExportFieldNote::Info(msg) => (msg.clone(), t.accent),
                                ExportFieldNote::Error(msg) => (msg.clone(), t.warning),
                            };
                            col.child(
                                self.hint(text)
                                    .text_size(px(12.))
                                    .text_color(rgb(color))
                                    .whitespace_normal(),
                            )
                        })
                })),
        );
        let blocker = validation.blocker.clone();
        body.child(
            self.hint(
                "Pack IDs use lowercase letters, numbers, '-', '_', or '.'. Uppercase letters are converted automatically. Preserve the original credits.",
            ),
        )
        .child(
            self.button(
                cx,
                "export-rights",
                if draft.rights {
                    "✓ I have permission to share these icons"
                } else {
                    "I have permission to share these icons"
                },
                Cmd::PackExportRights,
                Style::Normal,
                true,
            )
            .aria_selected(draft.rights),
        )
        .child(
            row()
                .justify_between()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    self.hint(blocker.clone().unwrap_or_default())
                        .text_size(px(12.))
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal(),
                )
                .child(
                    row()
                        .flex_none()
                        .gap(px(8.))
                        .child(self.pack_back(cx, "export-cancel-bottom"))
                        .child(
                            self.button(
                                cx,
                                "save-reviewed-pack",
                                self.tr("Choose where to save…"),
                                Cmd::SaveReviewedPack,
                                Style::Primary,
                                blocker.is_none(),
                            )
                            .when_some(blocker, |b, reason| {
                                b.tooltip(super::symbols_grid::caption(reason, t))
                            }),
                        ),
                ),
        )
    }

    fn pack_removal_review(&self, pack: &InstalledPackSummary, cx: &Context<Self>) -> Div {
        column().gap(px(13.)).p(px(21.)).flex_none()
            .child(heading(format!("Remove {}?",pack.name)))
            .child(label(format!("Installed v{} · {} icons",pack.version,pack.installed_icon_count)))
            .child(self.hint("This removes the pack from My Icons. Favorites, pinned and detached icons are kept. Files used by Explorer and History remain, so existing folder icons are not removed."))
            .child(row().justify_end().child(self.pack_back(cx, "remove-cancel")).child(self.button(cx,"remove-reviewed-pack",self.tr("Remove pack"),Cmd::RemoveReviewedPack,Style::Normal,true)))
    }
}
