use super::*;

impl Studio {
    pub(super) fn library_view(&self, pane_width: f32, height: f32, cx: &Context<Self>) -> Div {
        if let Some(review) = self.library_review_view(cx) {
            return review;
        }
        let lib = &self.library;
        let t = self.theme;
        let query = self.search.read(cx).value().trim().to_lowercase();
        let items: Vec<usize> = lib
            .icons
            .iter()
            .enumerate()
            .filter(|(_, i)| query.is_empty() || i.display_name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
        let all_ids = if self.library_admin.selecting {
            items.iter().map(|&i| lib.icons[i].id.clone()).collect()
        } else {
            Vec::new()
        };
        let short = crate::layout::compact(self.viewport.0, height) && height < 600.;
        let thumb = self.thumb_size();
        let columns = saved_grid::columns_for_pane(pane_width, thumb);
        let item_count = items.len();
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
                    self.tr(title),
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
            let Some(count) = lib.starter_mask.visible_count(c) else {
                continue;
            };
            let f = Filter::Collection(c.id.clone());
            filters = filters.child(
                self.button(
                    cx,
                    ("collection", i),
                    format!("{} · {count}", c.name),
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
        filters = filters.child(self.button(
            cx,
            "collection-create",
            self.tr("New collection…"),
            Cmd::BeginLibraryEdit(crate::library_admin::Begin::NewCollection),
            Style::Normal,
            true,
        ));
        // GPUI asks only for the rows intersecting the viewport. Keep indices
        // into the filtered snapshot so clicks still address the original icon.
        let list = gpui::uniform_list(
            "saved-icon-rows",
            item_count.div_ceil(columns),
            cx.processor(move |this, rows: std::ops::Range<usize>, _, cx| {
                // GPUI also measures row zero separately. Keep those thumbnails
                // plus only the current viewport; scrolling through thousands of
                // saved icons must not decode the same base64 on every frame or
                // accumulate every image in memory.
                let start = rows.start.saturating_mul(columns).min(item_count);
                let end = rows.end.saturating_mul(columns).min(item_count);
                let visible = &items[start..end];
                if rows != (0..1) {
                    let first = &items[..columns.min(item_count)];
                    this.library.previews.retain(|i, _| {
                        first.binary_search(i).is_ok() || visible.binary_search(i).is_ok()
                    });
                }
                for &i in visible {
                    this.library.previews.entry(i).or_insert_with(|| {
                        this.library
                            .icons
                            .get(i)?
                            .preview_data_url
                            .as_deref()
                            .and_then(from_url)
                    });
                }
                rows.map(|r| {
                    let indices = &items[saved_grid::row_span(r, columns, item_count)];
                    row()
                        .w_full()
                        .h(px(thumb.row_stride()))
                        .gap(px(saved_grid::GAP))
                        .items_start()
                        .children(indices.iter().filter_map(|&i| {
                            this.library
                                .icons
                                .get(i)
                                .map(|icon| this.library_card(i, icon, cx))
                        }))
                })
                .collect()
            }),
        )
        .track_scroll(&lib.scroll)
        .size_full();
        let scroll = lib.scroll.clone();
        let focus = self.library_grid_focus.clone();
        let grid = div()
            .id("saved-icon-scroll-area")
            .role(Role::Group)
            .aria_label(self.tr("My Icons"))
            .aria_description("Scroll to browse. Use Page Up, Page Down, Home or End to move through saved icons.")
            .track_focus(&focus)
            .tab_index(0)
            .flex_1().min_w_0().min_h_0().h_full()
            .overflow_hidden()
            .border_1().border_color(gpui::transparent_black())
            .focus_visible(move |s| s.border_color(rgb(t.focus)))
            .on_key_down(move |event, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let base = scroll.0.borrow().base_handle.clone();
                let Some(target) = saved_grid::key_target_for(
                    event.keystroke.key.as_str(),
                    -f32::from(base.offset().y),
                    f32::from(base.bounds().size.height),
                    item_count.div_ceil(columns),
                    thumb,
                ) else { return };
                // A previously focused card may be recycled when moving far.
                focus.focus(window, cx);
                scroll.scroll_to_item_strict(target, gpui::ScrollStrategy::Top);
                window.refresh();
                cx.stop_propagation();
            })
            .child(list);
        let selected_pack_icon = if self.library_admin.selecting {
            None
        } else {
            lib.icons.iter().enumerate().find(|(_, icon)| {
                icon.provider_id.starts_with("pack:")
                    && matches!(&self.choice, Choice::Saved { id, .. } if id == &icon.id)
            })
        };
        let import = if self.settings.default_import_recursive {
            "Import tree…"
        } else {
            "Import folder…"
        };
        let total_label = if item_count == 1 {
            "1 icon".to_owned()
        } else {
            format!("{item_count} icons")
        };
        let controls = column()
            .id("saved-icon-controls")
            .flex_none()
            .max_h(gpui::relative(if short { 0.45 } else { 0.64 }))
            .overflow_y_scroll()
            .child(
                row()
                    .flex_none()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(
                        row()
                            .flex_none()
                            .gap(px(10.))
                            .child(heading(self.tr("My Icons")))
                            .child(self.hint(total_label))
                            .child(self.thumb_size_selector(cx, "library-thumb")),
                    )
                    .child(
                        row()
                            .flex_none()
                            .flex_wrap()
                            .gap(px(6.))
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
                            ))
                            .child(self.button(
                                cx,
                                "open-pack",
                                self.tr("Open .folderpack…"),
                                Cmd::Pick(Pick::LocalPack),
                                Style::Normal,
                                true,
                            )),
                    ),
            )
            .child(self.search.clone())
            .child(filters)
            .child(self.library_controls(cx, columns, all_ids))
            .when_some(selected_pack_icon, |el, (idx, icon)| {
                el.child(
                    row()
                        .flex_none()
                        .justify_between()
                        .flex_wrap()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .bg(rgb(t.surface))
                        .border_1()
                        .border_color(rgb(t.edge))
                        .child(label(&icon.display_name).truncate())
                        .child(self.button(
                            cx,
                            ("detach-pack-icon", idx),
                            "Keep icon",
                            Cmd::DetachPackIcon(icon.id.clone()),
                            Style::Normal,
                            true,
                        )),
                )
            });
        column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .px(px(20.))
            .py(px(if short { 6. } else { 20. }))
            .gap(px(if short { 4. } else { 12. }))
            .child(controls)
            .child(self.divider())
            .when(item_count == 0, |el| {
                el.child(
                    column()
                        .flex_none()
                        .py(px(24.))
                        .items_center()
                        .child(glyph(Glyph::Library, t.dim, 31.))
                        .child(label(self.tr(
                            if query.is_empty() && lib.filter == Filter::All {
                                "No saved icons yet"
                            } else {
                                "No matching icons"
                            },
                        )))
                        .child(
                            self.hint("Save a design or import ICO, PNG, JPEG, BMP or WebP.")
                                .text_center(),
                        )
                        .child(self.button(
                            cx,
                            "browse-artwork-empty",
                            self.tr("Browse artwork"),
                            Cmd::Go(Page::Gallery),
                            Style::Normal,
                            true,
                        )),
                )
            })
            .when(item_count > 0, |el| {
                let handle = lib.scroll.0.borrow().base_handle.clone();
                el.child(grid_scrollbar::viewport(
                    grid,
                    handle,
                    "saved-icons-scrollbar",
                    t,
                ))
            })
    }

    fn library_card(&self, i: usize, icon: &LibraryIconView, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let thumb = self.thumb_size();
        let selected = if self.library_admin.selecting {
            self.library_admin.selected.contains(&icon.id)
        } else {
            matches!(&self.choice, Choice::Saved { id, .. } if id == &icon.id)
        };
        let pic = self.library.previews.get(&i).cloned().flatten();
        let title = if icon.file_exists {
            icon.display_name.clone()
        } else {
            format!("{} · missing file", icon.display_name)
        };
        // Card actions and thumbnail are siblings, so renaming or starring never
        // selects the icon or applies anything to a painted folder.
        let toolbar = if self.library_admin.selecting {
            row().child(
                self.action(
                    cx,
                    ("select-box", i),
                    if selected {
                        format!("Deselect {title}")
                    } else {
                        format!("Select {title}")
                    },
                    Cmd::ChooseIcon(i),
                    true,
                )
                .size(px(24.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(if selected { t.primary } else { t.hover }))
                .bg(rgb(if selected { t.primary } else { t.panel }))
                .aria_selected(selected)
                .when(selected, |el| {
                    el.child(glyph(Glyph::Check, t.primary_text, 14.))
                }),
            )
        } else {
            self.saved_icon_quick_actions(cx, icon)
        };
        let card_select = self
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
            .flex_1()
            .w_full()
            .min_h_0()
            .px(px(4.))
            .py(px(2.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .border_0()
            .aria_selected(selected)
            .when_some(pic, |el, p| {
                el.child(img(p).size(px(thumb.icon_size())).flex_none())
            })
            .when(!icon.file_exists, |el| {
                el.child(glyph(Glyph::Photo, t.dim, thumb.icon_size() * 0.56))
            })
            .child(
                label(title)
                    .text_size(px(12.5))
                    .line_height(px(16.))
                    .w_full()
                    .h(px(32.))
                    .text_center()
                    .line_clamp(2),
            );
        column()
            .flex_none()
            .w(px(thumb.card_width()))
            .h(px(thumb.card_height()))
            .p(px(7.))
            .gap(px(2.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(if selected { t.accent } else { t.edge }))
            .bg(rgb(if selected { t.tint } else { t.surface }))
            .child(toolbar.flex_none().w_full().h(px(28.)))
            .child(card_select)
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
                .child(self.button(
                    cx,
                    "reload",
                    self.tr("Refresh"),
                    Cmd::Reload,
                    Style::Normal,
                    true,
                ));
        };
        let rows = crate::history_rows::HistoryRows::new(h);
        let status = if rows.paused.is_some() {
            "Folder changes paused"
        } else if h.interrupted_operations.is_empty() {
            "Folder history"
        } else {
            "Review interrupted changes"
        };
        let summary = if let Some((_, step)) = rows.paused {
            format!(
                "{} didn't finish. No recovery is available in this build.",
                step.name()
            )
        } else {
            format!(
                "{} change{} available to undo · Native preview only",
                h.undo_count,
                if h.undo_count == 1 { "" } else { "s" }
            )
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
                            .child(self.hint(summary).whitespace_normal()),
                    )
                    .child(self.button(
                        cx,
                        "reload",
                        self.tr("Refresh"),
                        Cmd::Reload,
                        Style::Normal,
                        true,
                    )),
            ),
        );
        if let Some(msg) = &h.storage_warning {
            body = body.child(self.hint(msg).text_color(rgb(t.warning)));
        }
        for (i, e) in h.interrupted_operations.iter().enumerate() {
            if let Some((_, step)) = rows.paused.filter(|(id, _)| *id == e.id.as_str()) {
                body = body.child(
                    self.group().child(
                        column()
                            .p(px(14.))
                            .gap(px(4.))
                            .child(label(format!("Interrupted {}", step.name())))
                            .child(self.hint(&e.root_folder_path).whitespace_normal())
                            .child(
                                self.hint("FolderPainter can't verify which folders changed. The history record is preserved. You can still browse your icons.")
                                    .whitespace_normal(),
                            ),
                    ),
                );
                continue;
            }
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
                            )))
                            .when_some(e.recovery_blocker.as_deref(), |el, reason| {
                                el.child(
                                    self.hint(format!("Read-only: {reason}"))
                                        .text_color(rgb(t.warning))
                                        .whitespace_normal(),
                                )
                            }),
                    )
                    .when(
                        rows.paused.is_none() && e.recovery_blocker.is_none(),
                        |row| {
                            row.child(self.button(
                                cx,
                                ("recover", i),
                                "Review changes…",
                                Cmd::Recover(e.id.clone()),
                                Style::Normal,
                                cfg!(windows),
                            ))
                        },
                    ),
            );
        }
        if let Some(last) = rows.redo_row() {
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
                                .child(self.hint(if rows.paused.is_some() {
                                    "Undone · Redo paused"
                                } else {
                                    "Undone · Next to redo"
                                })),
                        )
                        .child(self.history_card_preview(
                            &last.id,
                            "redo-icons",
                            last.affected_count > 1,
                        ))
                        .child(self.button(
                            cx,
                            "redo-details",
                            self.tr("Details"),
                            Cmd::ShowResults(last.id.clone()),
                            Style::Ghost,
                            true,
                        ))
                        .when(rows.paused.is_none(), |el| {
                            el.child(self.button(
                                cx,
                                "redo",
                                "Redo…",
                                Cmd::Redo,
                                Style::Normal,
                                self.can_change() && h.can_redo,
                            ))
                        }),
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
        use folderpainter_core::native_bridge::history_preview::HISTORY_CARDS_PER_PAGE;
        let pages = history_preview::Cards::pages(rows.undo_count());
        let page = self.history_cards.page.min(pages - 1);
        if pages > 1 {
            body = body.child(self.folder_pager(cx, page, pages, Cmd::HistoryPage));
        }
        for (i, e) in rows
            .undo_rows()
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
                                self.tr("Details"),
                                Cmd::ShowResults(e.id.clone()),
                                Style::Ghost,
                                true,
                            ))
                        })
                        .when(rows.paused.is_none(), |el| {
                            el.child(self.button(
                                cx,
                                ("undo", i),
                                "Undo…",
                                Cmd::Undo(e.id.clone()),
                                Style::Normal,
                                self.can_change() && !e.is_legacy_unrecoverable,
                            ))
                        }),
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
                NativeExplorerAction::EnableModern => {
                    "Enable the Windows 11 top-level FolderPainter menu? (Replaces the Classic entry if registered.)"
                }
                NativeExplorerAction::DisableModern => {
                    "Disable the Windows 11 top-level FolderPainter menu?"
                }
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
        if self.menu_editor.open {
            return panel.child(self.menu_editor_panel(cx));
        }
        panel = panel.child(
            row()
                .flex_none()
                .flex_wrap()
                .gap(px(8.))
                .child(self.button(
                    cx,
                    "explorer-read",
                    "Check Explorer status",
                    Cmd::InspectExplorer,
                    Style::Normal,
                    available,
                ))
                .child(self.button(
                    cx,
                    "explorer-customize",
                    "Customize menu…",
                    Cmd::MenuEditor(crate::menu_editor::Action::Open),
                    Style::Normal,
                    available,
                )),
        );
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
            let buttons: &[(&str, &str, NativeExplorerAction)] = if status.modern_registered {
                &[
                    (
                        "explorer-disable-modern",
                        "Disable Windows 11 Menu…",
                        NativeExplorerAction::DisableModern,
                    ),
                    (
                        "explorer-refresh",
                        "Repair / Refresh…",
                        NativeExplorerAction::RefreshMenu,
                    ),
                ]
            } else if status.modern_supported && status.modern_bundle_present {
                &[
                    (
                        "explorer-enable-modern",
                        "Enable Windows 11 Menu…",
                        NativeExplorerAction::EnableModern,
                    ),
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
                ]
            } else {
                &[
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
                ]
            };
            for &(id, title, action) in buttons {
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
                .when(
                    status.classic
                        == folderpainter_core::commands::context_menu::native::ClassicSurface::Outdated,
                    |el| {
                        el.child(self.hint(
                            "Older Classic menu layout detected (missing Position=Top). Click Repair / Refresh… to update it.",
                        ))
                    },
                )
                .when(
                    status.modern_supported && status.modern_bundle_present && !status.modern_registered,
                    |el| {
                        el.child(self.hint(
                            "Windows 11 top-level menu uses Developer Mode or an Authenticode-signed package. Click Enable Windows 11 Menu… to register it.",
                        ))
                    },
                )
                .when(status.modern_registered, |el| {
                    el.child(self.hint(
                        "Windows 11 top-level menu is registered. Use Repair / Refresh… after changes, or Disable Windows 11 Menu… to switch modes.",
                    ))
                });
        }
        panel
    }

    pub(super) fn settings_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let settings = &self.settings;
        let lang = self.language();
        let tr = |key: &'static str| i18n::translate(lang, key);
        let mut appearance = self.segmented();
        let selected_theme = preferences::theme_choice(&settings.theme);
        for (id, name) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
            let active = selected_theme == id;
            appearance = appearance.child(
                self.button(
                    cx,
                    id,
                    tr(name),
                    Cmd::Theme(id),
                    if active { Style::Active } else { Style::Ghost },
                    true,
                )
                .aria_selected(active),
            );
        }
        let current_lang = i18n::SUPPORTED_LANGUAGES
            .iter()
            .find(|option| option.lang == lang)
            .unwrap_or(&i18n::SUPPORTED_LANGUAGES[0]);
        let language_trigger = self
            .action(
                cx,
                "language-dropdown",
                format!("{}: {}", tr("Language"), current_lang.native_name),
                Cmd::ToggleLanguageMenu,
                true,
            )
            .w(px(260.))
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .rounded(px(9.))
            .bg(rgb(t.surface))
            .border_color(rgb(if self.lang_menu_open {
                t.accent
            } else {
                t.edge
            }))
            .text_color(rgb(t.ink))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .aria_selected(self.lang_menu_open)
            .child(label(current_lang.native_name).text_size(px(13.)))
            .child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(t.dim))
                            .child(current_lang.code),
                    )
                    .child(glyph(
                        if self.lang_menu_open {
                            Glyph::ChevronUp
                        } else {
                            Glyph::ChevronDown
                        },
                        t.dim,
                        14.,
                    )),
            );
        let menu_bg = if t.dark { 0x161c1b } else { 0xffffff };
        let menu_shadow = gpui::BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.50 } else { 0.16 }),
            offset: point(px(0.), px(10.)),
            blur_radius: px(28.),
            spread_radius: px(-2.),
            inset: false,
        };
        let mut language_menu = column()
            .id("language-menu-popover")
            .absolute()
            .top(px(42.))
            .right_0()
            .occlude()
            .flex_none()
            .w(px(260.))
            .p(px(5.))
            .gap(px(1.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(t.hover))
            .bg(rgb(menu_bg))
            .shadow(vec![menu_shadow]);
        for (idx, option) in i18n::SUPPORTED_LANGUAGES.iter().enumerate() {
            let active = lang == option.lang;
            let hover_bg = if active { t.tint } else { t.soft };
            let cmd = Cmd::Language(option.lang);
            language_menu = language_menu.child(
                div()
                    .id(("lang", idx))
                    .role(Role::Button)
                    .aria_label(option.native_name)
                    .aria_selected(active)
                    .focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .w_full()
                    .h(px(31.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .when(active, |el| el.bg(rgb(t.tint)))
                    .hover(move |s| s.bg(rgb(hover_bg)))
                    .focus_visible(move |s| s.border_color(rgb(t.focus)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.command(cmd.clone(), w, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(if active { t.accent } else { t.ink }))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .child(option.native_name),
                    )
                    .child(
                        row()
                            .flex_none()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(if active { t.accent } else { t.dim }))
                                    .child(option.code),
                            )
                            .when(active, |el| el.child(glyph(Glyph::Check, t.accent, 13.))),
                    ),
            );
        }
        let language_control = div()
            .relative()
            .flex_none()
            .w(px(260.))
            .child(language_trigger)
            .when(self.lang_menu_open, |el| {
                el.child(gpui::deferred(language_menu).with_priority(20))
            });
        let switch = |name: &'static str, cmd: Cmd, value: bool| {
            let display = tr(name);
            self.action(cx, name, display, cmd, true)
                .flex()
                .justify_between()
                .items_center()
                .px(px(5.))
                .h(px(45.))
                .role(Role::Switch)
                .aria_toggled(value.into())
                .child(label(display))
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
        let tabs = self
            .segmented()
            .id("settings-tabs")
            .role(Role::TabList)
            .flex_wrap()
            .children(
                [
                    ("settings-tab-general", "General", SettingsTab::General),
                    ("settings-tab-explorer", "Explorer", SettingsTab::Explorer),
                    (
                        "settings-tab-shortcuts",
                        "Shortcuts",
                        SettingsTab::Shortcuts,
                    ),
                    ("settings-tab-about", "About", SettingsTab::About),
                ]
                .map(|(id, title, tab)| {
                    let active = self.settings_tab == tab;
                    self.button(
                        cx,
                        id,
                        title,
                        Cmd::SettingsTab(tab),
                        if active { Style::Active } else { Style::Ghost },
                        true,
                    )
                    .role(Role::Tab)
                    .aria_selected(active)
                    .h(px(29.))
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, w, cx| {
                            if !event.is_held
                                && !event.keystroke.modifiers.modified()
                                && matches!(event.keystroke.key.as_str(), "enter" | "space")
                            {
                                this.command(Cmd::SettingsTab(tab), w, cx);
                                cx.stop_propagation();
                            }
                        },
                    ))
                }),
            );
        let header = row()
            .flex_wrap()
            .gap(px(10.))
            .justify_between()
            .child(heading(tr("Settings")))
            .child(tabs);
        let body = match self.settings_tab {
            SettingsTab::General => column()
                .flex_none()
                .gap(px(17.))
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .child(label(tr("Appearance")))
                        .child(appearance),
                )
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .child(label(tr("Language")))
                        .child(language_control),
                )
                .child(switch(
                    "High-contrast focus",
                    Cmd::FocusContrast,
                    settings.high_contrast_focus,
                ))
                .child(switch(
                    "Decorative preview backdrop",
                    Cmd::PreviewBackdrop,
                    settings.show_preview_backdrop,
                ))
                .child(switch(
                    "Check for updates on startup",
                    Cmd::AutoCheckUpdates,
                    settings.auto_check_updates,
                ))
                .child(switch(
                    "Make icons permanent (copy into folder)",
                    Cmd::DefaultPermanentIcon,
                    settings.default_copy_icon_to_folder,
                ))
                .child(self.hint(
                    "Copies the .ico inside each painted folder so custom icons survive moves or app removal.",
                ))
                .child(self.divider())
                .child(label(self.tr("Import to My Icons")).font_weight(FontWeight::SEMIBOLD))
                .child(switch(
                    "Skip duplicates",
                    Cmd::SkipDuplicates,
                    settings.default_skip_duplicates,
                ))
                .child(switch(
                    "Include subfolders when importing",
                    Cmd::ImportRecursive,
                    settings.default_import_recursive,
                ))
                .child(
                    self.hint("Painting starts with selected folders only. Subfolders are opt-in."),
                )
                .child(self.divider())
                .child(label("Offline PNG Downloads").font_weight(FontWeight::SEMIBOLD))
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(10.))
                        .child(self.hint(match self.community.offline_stats.as_ref() {
                            Some(s) => format!(
                                "{} PNG{} · {}",
                                s.files,
                                if s.files == 1 { "" } else { "s" },
                                super::community_gallery::bytes_label(s.bytes)
                            ),
                            None => "Size not checked yet.".to_owned(),
                        }))
                        .child(
                            row()
                                .gap(px(6.))
                                .child(self.button(
                                    cx,
                                    "settings-refresh-pngs",
                                    "Refresh size",
                                    Cmd::RefreshOfflineStats,
                                    Style::Ghost,
                                    self.bridge.is_some(),
                                ))
                                .child(self.button(
                                    cx,
                                    "settings-open-pngs",
                                    "Open folder",
                                    Cmd::OpenOfflineFolder,
                                    Style::Normal,
                                    self.bridge.is_some(),
                                )),
                        ),
                )
                .child(self.hint(
                    "Saved under your Data folder in offline_icons, organized by source and category.",
                )),
            SettingsTab::Explorer => column()
                .flex_none()
                .gap(px(14.))
                .child(self.explorer_settings(cx)),
            SettingsTab::Shortcuts => {
                let mut rows = column().gap(px(8.)).flex_none();
                for (keys, desc) in [
                    ("Ctrl+O", "Choose destination folder"),
                    ("Ctrl+Enter", "Review and paint selected folder(s)"),
                    ("Ctrl+H", "Open History"),
                    (
                        "Ctrl+1-5",
                        "Switch between Colors, Create, My Icons, Icons & Packs, and Community",
                    ),
                    (
                        "Ctrl+Z / Ctrl+Y",
                        "Undo / Redo (layer edit in Create, folder history elsewhere)",
                    ),
                    ("Ctrl+,", "Open Settings"),
                    ("Tab / Shift+Tab", "Move focus forward / backward"),
                    (
                        "Escape",
                        "Close open menus, dialogs, or placement edit mode",
                    ),
                ] {
                    rows = rows.child(
                        row()
                            .justify_between()
                            .gap(px(12.))
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(9.))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.edge))
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(rgb(t.panel))
                                    .border_1()
                                    .border_color(rgb(t.hover))
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.ink))
                                    .child(keys),
                            )
                            .child(self.hint(desc).text_right().whitespace_normal()),
                    );
                }
                column()
                    .flex_none()
                    .gap(px(12.))
                    .child(label(tr("Keyboard shortcuts")).font_weight(FontWeight::SEMIBOLD))
                    .child(rows)
            }
            SettingsTab::About => column()
                .flex_none()
                .gap(px(14.))
                .child(self.about_section(cx))
                .child(self.divider())
                .child(self.catalog_notices(cx)),
        };
        column()
            .flex_none()
            .p(px(24.))
            .gap(px(18.))
            .child(header)
            .child(self.divider())
            .child(body)
    }
}
