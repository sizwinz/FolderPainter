use super::*;

impl Studio {
    pub(super) fn library_view(&self, cx: &Context<Self>) -> Div {
        if let Some(review) = self.library_review_view(cx) {
            return review;
        }
        let lib = &self.library;
        let t = self.theme;
        let query = self.search.read(cx).value().trim().to_lowercase();
        let items = lib
            .icons
            .iter()
            .enumerate()
            .filter(|(_, i)| i.display_name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        let pages = items.len().div_ceil(PAGE_SIZE);
        let page = lib.page.min(pages.saturating_sub(1));
        let mut filters = row().flex_wrap().gap(px(5.));
        for (id, title, filter) in [
            ("all", "All", Filter::All),
            ("stars", "Favorites", Filter::Favorites),
            ("recent", "Recent", Filter::Recent),
        ] {
            filters = filters.child(
                self.button(
                    cx,
                    id,
                    title,
                    Cmd::Filter(filter.clone()),
                    if lib.filter == filter {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .aria_selected(lib.filter == filter),
            );
        }
        for (i, c) in lib.collections.iter().enumerate() {
            let f = Filter::Collection(c.id.clone());
            filters = filters.child(
                self.button(
                    cx,
                    ("collection", i),
                    format!("{} · {}", c.name, c.icon_count),
                    Cmd::Filter(f.clone()),
                    if lib.filter == f {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .max_w(px(205.))
                .overflow_hidden()
                .aria_selected(lib.filter == f),
            );
        }
        let mut list = column().gap(px(3.));
        for &(i, icon) in items.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
            let selected = if self.library_admin.selecting {
                self.library_admin.selected.contains(&icon.id)
            } else {
                matches!(&self.choice,Choice::Saved{id,..} if id==&icon.id)
            };
            let pic = icon.preview_data_url.as_deref().and_then(from_url);
            let title = if icon.file_exists {
                icon.display_name.clone()
            } else {
                format!("{} · missing file", icon.display_name)
            };
            let entry = self
                .action(
                    cx,
                    ("item", i),
                    if self.library_admin.selecting {
                        format!("Select {title}")
                    } else {
                        title.clone()
                    },
                    Cmd::ChooseIcon(i),
                    icon.file_exists || self.library_admin.selecting,
                )
                .flex()
                .items_center()
                .gap(px(12.))
                .flex_1()
                .min_w_0()
                .h(px(54.))
                .px(px(8.))
                .aria_selected(selected)
                .when_some(pic, |el, p| el.child(img(p).size(px(40.)).flex_none()))
                .child(label(title).flex_1().truncate())
                .when(selected, |el| el.child(glyph(Glyph::Check, t.accent, 16.)))
                .when(self.library_admin.selecting && !selected, |el| {
                    el.child(
                        div()
                            .size(px(15.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(t.hover)),
                    )
                });
            list = list.child(
                row()
                    .flex_none()
                    .gap(px(3.))
                    .pr(px(5.))
                    .rounded(px(10.))
                    .when(selected, |el| el.bg(rgb(t.soft)))
                    .child(entry)
                    .when(
                        !self.library_admin.selecting
                            && selected
                            && icon.provider_id.starts_with("pack:"),
                        |el| {
                            el.child(self.button(
                                cx,
                                ("detach-pack-icon", i),
                                "Keep icon",
                                Cmd::DetachPackIcon(icon.id.clone()),
                                Style::Ghost,
                                true,
                            ))
                        },
                    )
                    .when(
                        !self.library_admin.selecting && icon.design_json.is_some(),
                        |el| {
                            el.child(self.button(
                                cx,
                                ("edit", i),
                                if icon.source_type == "gallery_builtin" {
                                    "View artwork"
                                } else {
                                    "Edit design"
                                },
                                Cmd::EditIcon(i),
                                Style::Ghost,
                                icon.file_exists,
                            ))
                        },
                    )
                    .child(
                        self.icon_button(
                            cx,
                            ("favorite", i),
                            if icon.is_favorite {
                                "Remove favorite"
                            } else {
                                "Add favorite"
                            },
                            Glyph::Star,
                            Cmd::Favorite(i),
                            true,
                        )
                        .aria_selected(icon.is_favorite)
                        .when(icon.is_favorite, |el| el.bg(rgb(t.tint))),
                    ),
            );
        }
        let import = if self.settings.default_import_recursive {
            "Import tree…"
        } else {
            "Import folder…"
        };
        column()
            .flex_none()
            .gap(px(13.))
            .p(px(20.))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(heading("My Icons"))
                    .child(
                        row()
                            .child(self.button(
                                cx,
                                "files",
                                "Import files…",
                                Cmd::Pick(Pick::Import),
                                Style::Normal,
                                true,
                            ))
                            .child(self.button(
                                cx,
                                "folder",
                                import,
                                Cmd::Pick(Pick::ImportDirectory),
                                Style::Normal,
                                true,
                            )),
                    ),
            )
            .child(self.search.clone())
            .child(filters)
            .child(self.library_controls(cx))
            .child(row().flex_wrap().justify_between()
                .child(self.hint("Share finished icons as a .folderpack."))
                .child(row().flex_wrap()
                    .when_some(lib.icons.iter().find(|icon|matches!(&self.choice,Choice::Saved{id,..} if id==&icon.id)),|el,icon|el.child(self.button(
                        cx,"export-selected-icon","Export selected…",Cmd::ReviewPackExport(pack_hub::ExportScope::Icon {id:icon.id.clone(), name:icon.display_name.clone()}),Style::Ghost,true
                    )))
                    .when_some(lib.collections.iter().find(|c|matches!(&lib.filter,Filter::Collection(id) if id==&c.id)),|el,c|el.child(self.button(
                        cx,"export-collection","Export collection…",Cmd::ReviewPackExport(pack_hub::ExportScope::Collection {id:c.id.clone(),name:c.name.clone()}),Style::Ghost,c.icon_count>0
                    )))
                    .child(self.button(cx,"export-entire-library","Export library…",Cmd::ReviewPackExport(pack_hub::ExportScope::Everything),Style::Ghost,!lib.icons.is_empty()))))
            .child(self.divider())
            .when(items.is_empty(), |el| {
                el.child(
                    column()
                        .py(px(18.))
                        .items_center()
                        .child(glyph(Glyph::Library, t.dim, 31.))
                        .child(label(if query.is_empty() && lib.filter == Filter::All {
                            "No saved icons yet"
                        } else {
                            "No matching icons"
                        }))
                        .child(
                            self.hint("Save a design or import ICO, PNG, JPEG, BMP or WebP.")
                                .text_center(),
                        )
                        .child(self.button(
                            cx,
                            "packs",
                            "Browse packs",
                            Cmd::Go(Page::Packs),
                            Style::Normal,
                            true,
                        )),
                )
            })
            .when(pages > 1, |el| {
                el.child(
                    row()
                        .justify_between()
                        .child(self.button(
                            cx,
                            "prev",
                            "Previous",
                            Cmd::LibraryPage(page.saturating_sub(1)),
                            Style::Normal,
                            page > 0,
                        ))
                        .child(self.hint(format!("Page {} of {pages}", page + 1)))
                        .child(self.button(
                            cx,
                            "next",
                            "Next",
                            Cmd::LibraryPage(page + 1),
                            Style::Normal,
                            page + 1 < pages,
                        )),
                )
            })
            .child(list)
    }

    pub(super) fn packs_view(&self, cx: &Context<Self>) -> Div {
        let mut body = column()
            .flex_none()
            .gap(px(16.))
            .child(self.local_pack_controls(cx))
            .child(label("Built-in packs").font_weight(FontWeight::SEMIBOLD))
            .child(self.hint("Included with FolderPainter. Install a pack to use it in My Icons."));
        for (i, p) in self.packs.items.iter().enumerate() {
            let installed = p.installed_version.is_some() && !p.update_available;
            body = body.child(self.divider()).child(
                row()
                    .items_start()
                    .gap(px(14.))
                    .when_some(from_url(&p.preview_data_url), |el, pic| {
                        el.child(img(pic).w(px(107.)).h(px(76.)).flex_none())
                    })
                    .child(
                        column()
                            .flex_1()
                            .gap(px(5.))
                            .child(label(&p.name))
                            .child(self.hint(&p.description))
                            .child(self.hint(format!(
                                "{} icons · {} · {}",
                                p.icon_count, p.author_name, p.license_id
                            )))
                            .child(row().child(self.button(
                                cx,
                                ("pack", i),
                                if installed {
                                    "Open My Icons"
                                } else if p.update_available {
                                    "Update pack"
                                } else {
                                    "Install pack"
                                },
                                if installed {
                                    Cmd::Go(Page::Library)
                                } else {
                                    Cmd::Install(p.id.clone())
                                },
                                Style::Normal,
                                true,
                            ))),
                    ),
            );
        }
        for (i, collection) in self.packs.offline.iter().enumerate() {
            body = body.child(self.divider()).child(label(&collection.title));
            for (j, icon) in collection.icons.iter().enumerate() {
                body = body.child(
                    row()
                        .when_some(
                            icon.preview_data_url.as_deref().and_then(from_url),
                            |el, pic| el.child(img(pic).size(px(38.))),
                        )
                        .child(label(&icon.name).flex_1().truncate())
                        .child(self.button(
                            cx,
                            format!("offline-{i}-{j}"),
                            "Save",
                            Cmd::OfflineIcon(collection.collection_id.clone(), icon.id.clone()),
                            Style::Normal,
                            true,
                        )),
                );
            }
        }
        body.child(self.hint("Offline only. No provider or update requests are sent."))
    }

    pub(super) fn history_view(&self, cx: &Context<Self>) -> Div {
        if let Some(results) = &self.results {
            return self.results_view(cx, results);
        }
        let t = self.theme;
        let Some(h) = &self.history else {
            return column()
                .p(px(24.))
                .child(self.hint("History unavailable."))
                .child(self.button(cx, "reload", "Refresh", Cmd::Reload, Style::Normal, true));
        };
        let status = if h.interrupted_operations.is_empty() {
            "Folder history"
        } else {
            "Review interrupted changes"
        };
        let mut body = column().p(px(20.)).gap(px(16.)).flex_none().child(
            self.group().child(
                row()
                    .p(px(18.))
                    .gap(px(14.))
                    .child(glyph(Glyph::History, t.accent, 30.))
                    .child(
                        column()
                            .gap(px(3.))
                            .flex_1()
                            .child(heading(status))
                            .child(self.hint(format!(
                                "{} change{} available to undo · Native preview only",
                                h.undo_count,
                                if h.undo_count == 1 { "" } else { "s" }
                            ))),
                    )
                    .child(self.button(cx, "reload", "Refresh", Cmd::Reload, Style::Normal, true)),
            ),
        );
        if let Some(msg) = &h.storage_warning {
            body = body.child(self.hint(msg).text_color(rgb(t.warning)));
        }
        for (i, e) in h.interrupted_operations.iter().enumerate() {
            body = body.child(
                row()
                    .flex_wrap()
                    .child(
                        column()
                            .gap(px(3.))
                            .flex_1()
                            .child(label(&e.root_folder_path))
                            .child(self.hint(format!(
                                "{} of {} recorded. Check the folders first.",
                                e.applied_items, e.total_items
                            ))),
                    )
                    .child(self.button(
                        cx,
                        ("recover", i),
                        "Review changes…",
                        Cmd::Recover(e.id.clone()),
                        Style::Normal,
                        cfg!(windows),
                    )),
            );
        }
        if let Some(last) = &h.last_redo {
            body = body.child(
                self.group().child(
                    row()
                        .flex_wrap()
                        .p(px(14.))
                        .child(
                            column()
                                .flex_1()
                                .min_w(px(135.))
                                .gap(px(3.))
                                .child(label(&last.folder_name))
                                .child(self.hint(&last.folder_path).whitespace_normal())
                                .child(self.hint("Undone · Next to redo")),
                        )
                        .child(self.history_card_preview(
                            &last.id,
                            "redo-icons",
                            last.affected_count > 1,
                        ))
                        .child(self.button(
                            cx,
                            "redo-details",
                            "Details",
                            Cmd::ShowResults(last.id.clone()),
                            Style::Ghost,
                            true,
                        ))
                        .child(self.button(
                            cx,
                            "redo",
                            "Redo…",
                            Cmd::Redo,
                            Style::Normal,
                            self.can_change() && h.can_redo,
                        )),
                ),
            );
        }
        if h.undo_stack.is_empty() && h.last_redo.is_none() && h.interrupted_operations.is_empty() {
            body = body.child(
                column()
                    .py(px(52.))
                    .items_center()
                    .child(label("No folder changes yet"))
                    .child(
                        self.hint(
                            "Painting a real folder creates history. Trying the sample does not.",
                        )
                        .text_center(),
                    )
                    .child(self.button(
                        cx,
                        "to-colors",
                        "Return to Colors",
                        Cmd::Go(Page::Colors),
                        Style::Normal,
                        true,
                    )),
            );
        }
        use folderpainter_lib::native_bridge::history_preview::HISTORY_CARDS_PER_PAGE;
        let pages = history_preview::Cards::pages(h.undo_stack.len());
        let page = self.history_cards.page.min(pages - 1);
        if pages > 1 {
            body = body.child(self.folder_pager(cx, page, pages, Cmd::HistoryPage));
        }
        for (i, e) in h
            .undo_stack
            .iter()
            .rev()
            .skip(page * HISTORY_CARDS_PER_PAGE)
            .take(HISTORY_CARDS_PER_PAGE)
            .enumerate()
        {
            let verb = if e.action_type == "restore" {
                "Restored default"
            } else {
                "Painted"
            };
            body = body.child(
                self.group().child(
                    row()
                        .gap(px(12.))
                        .flex_wrap()
                        .p(px(14.))
                        .child(
                            column()
                                .flex_1()
                                .min_w(px(135.))
                                .gap(px(3.))
                                .child(label(&e.folder_name).whitespace_normal())
                                .child(self.hint(&e.folder_path).whitespace_normal())
                                .child(self.hint(if e.is_legacy_unrecoverable {
                                    "No undo available".to_string()
                                } else {
                                    format!(
                                        "{verb} · {} · {}",
                                        count(e.affected_count as usize),
                                        e.status.replace('_', " ")
                                    )
                                })),
                        )
                        .child(self.history_card_preview(
                            &e.id,
                            ("undo-icons", i),
                            e.affected_count > 1,
                        ))
                        .when(!e.is_legacy_unrecoverable, |el| {
                            el.child(self.button(
                                cx,
                                ("journal", i),
                                "Details",
                                Cmd::ShowResults(e.id.clone()),
                                Style::Ghost,
                                true,
                            ))
                        })
                        .child(self.button(
                            cx,
                            ("undo", i),
                            "Undo…",
                            Cmd::Undo(e.id.clone()),
                            Style::Normal,
                            self.can_change() && !e.is_legacy_unrecoverable,
                        )),
                ),
            );
        }
        body
    }

    pub(crate) fn explorer_controls_available(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(launch_ui::Profile::explorer_available)
            && self.bridge.is_some()
            && self.page == Page::Settings
            && self.modal.is_none()
            && self.busy.is_none()
    }

    fn explorer_settings(&self, cx: &Context<Self>) -> Div {
        let available = self.explorer_controls_available();
        let mut panel = column().gap(px(8.)).child(label("Windows Explorer"));
        if !cfg!(all(windows, feature = "installed-shell")) {
            return panel
                .child(self.hint("Explorer right-click controls are unavailable in this build."));
        }
        if let Some(action) = self.explorer_review {
            let title = match action {
                NativeExplorerAction::EnableClassic => "Enable the Classic FolderPainter menu?",
                NativeExplorerAction::DisableClassic => "Disable the Classic FolderPainter menu?",
                NativeExplorerAction::RefreshMenu => {
                    "Repair or refresh the detected FolderPainter menu?"
                }
            };
            return panel.child(label(title)).child(
                row()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(self.button(
                        cx,
                        "explorer-cancel",
                        "Cancel",
                        Cmd::CancelExplorer,
                        Style::Normal,
                        available,
                    ))
                    .child(self.button(
                        cx,
                        "explorer-confirm",
                        "Confirm",
                        Cmd::ConfirmExplorer,
                        Style::Normal,
                        available,
                    )),
            );
        }
        panel = panel.child(self.button(
            cx,
            "explorer-read",
            "Check Explorer status",
            Cmd::InspectExplorer,
            Style::Normal,
            available,
        ));
        if let Some(status) = &self.explorer_status {
            panel = panel.child(self.hint(format!(
                "Mode: {:?} · Classic: {:?} · Modern package: {}",
                status.preference,
                status.classic,
                if status.modern_registered {
                    "registered"
                } else {
                    "not registered"
                },
            )));
            let mut actions = row().gap(px(8.)).flex_wrap();
            for (id, title, action) in [
                (
                    "explorer-enable",
                    "Enable Classic…",
                    NativeExplorerAction::EnableClassic,
                ),
                (
                    "explorer-disable",
                    "Disable Classic…",
                    NativeExplorerAction::DisableClassic,
                ),
                (
                    "explorer-refresh",
                    "Repair / Refresh…",
                    NativeExplorerAction::RefreshMenu,
                ),
            ] {
                actions = actions.child(self.button(
                    cx,
                    id,
                    title,
                    Cmd::ReviewExplorer(action),
                    Style::Normal,
                    available && status.permits(action),
                ));
            }
            panel = panel
                .child(actions)
                .child(self.hint("The matching installer manages Windows 11 menu registration."));
        }
        panel
    }

    pub(super) fn settings_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let settings = &self.settings;
        let mut appearance = self.segmented();
        let selected_theme = preferences::theme_choice(&settings.theme);
        for (id, name) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
            let active = selected_theme == id;
            appearance = appearance.child(
                self.button(
                    cx,
                    id,
                    name,
                    Cmd::Theme(id),
                    if active { Style::Active } else { Style::Ghost },
                    true,
                )
                .aria_selected(active),
            );
        }
        let switch = |name: &'static str, cmd: Cmd, value: bool| {
            self.action(cx, name, name, cmd, true)
                .flex()
                .justify_between()
                .items_center()
                .px(px(5.))
                .h(px(45.))
                .role(Role::Switch)
                .aria_toggled(value.into())
                .child(label(name))
                .child(
                    row()
                        .w(px(38.))
                        .h(px(22.))
                        .px(px(3.))
                        .rounded_full()
                        .when(value, |e| e.justify_end())
                        .bg(rgb(if value { t.primary } else { t.hover }))
                        .child(div().size(px(16.)).rounded_full().bg(rgb(if value {
                            t.primary_text
                        } else {
                            0xffffff
                        }))),
                )
        };
        column().flex_none().p(px(24.)).gap(px(17.)).child(heading("Settings"))
            .child(row().justify_between().flex_wrap().child(label("Appearance")).child(appearance))
            .child(switch("High-contrast focus",Cmd::FocusContrast,settings.high_contrast_focus))
            .child(self.divider())
            .child(label("Import to My Icons").font_weight(FontWeight::SEMIBOLD))
            .child(switch("Skip duplicates",Cmd::SkipDuplicates,settings.default_skip_duplicates))
            .child(switch("Include subfolders when importing",Cmd::ImportRecursive,settings.default_import_recursive))
            .child(self.hint("Painting starts with selected folders only. Subfolders are opt-in."))
            .child(self.divider())
            .child(label("Keyboard shortcuts"))
            .child(self.hint("Ctrl+O   Choose folder     ·     Ctrl+Enter   Review paint     ·     Ctrl+H   History"))
            .child(self.hint("Ctrl+1–4   Switch tools     ·     Ctrl+Z / Ctrl+Y   Undo / redo     ·     Ctrl+,   Settings"))
            .child(self.divider())
            .child(self.explorer_settings(cx))
            .child(self.divider())
            .child(self.about_section(cx))
    }
}
