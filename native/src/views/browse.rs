use super::*;

const FILTER_TAB_HEIGHT: f32 = 32.;
const FILTER_TAB_GAP: f32 = 5.;

fn library_filter_row_max_height(viewport_height: f32) -> f32 {
    let rows = if viewport_height >= 720. {
        4.
    } else if viewport_height >= 580. {
        3.
    } else {
        2.
    };
    rows * FILTER_TAB_HEIGHT + (rows - 1.) * FILTER_TAB_GAP
}

impl Studio {
    pub(super) fn library_view(&self, pane_width: f32, height: f32, cx: &Context<Self>) -> Div {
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
        let mut filters = row().w_full().flex_wrap().gap(px(FILTER_TAB_GAP));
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
                .h(px(FILTER_TAB_HEIGHT))
                .aria_selected(lib.filter == filter),
            );
        }
        for (i, c) in lib.collections.iter().enumerate() {
            let Some(count) = lib.starter_mask.visible_count(c) else {
                continue;
            };
            let f = Filter::Collection(c.id.clone());
            let tab_label = format!("{} · {count}", c.name);
            filters = filters.child(
                self.button(
                    cx,
                    ("collection", i),
                    tab_label.clone(),
                    Cmd::Filter(f.clone()),
                    if lib.filter == f {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .h(px(FILTER_TAB_HEIGHT))
                .max_w(px(205.))
                .overflow_hidden()
                .tooltip(super::symbols_grid::caption(tab_label, t))
                .aria_selected(lib.filter == f),
            );
        }
        let new_collection_button = self
            .button(
                cx,
                "collection-create",
                self.tr("New collection…"),
                Cmd::BeginLibraryEdit(crate::library_admin::Begin::NewCollection),
                Style::Normal,
                true,
            )
            .h(px(FILTER_TAB_HEIGHT));
        let max_filter_h = library_filter_row_max_height(height);
        // GPUI asks only for the rows intersecting the viewport. Keep decoded
        // previews keyed by (id, sha256) and decode asynchronously off the UI thread.
        let list = gpui::uniform_list(
            "saved-icon-rows",
            item_count.div_ceil(columns),
            cx.processor(move |this, rows: std::ops::Range<usize>, _, cx| {
                let start = rows.start.saturating_mul(columns).min(item_count);
                let end = rows.end.saturating_mul(columns).min(item_count);
                let visible = &items[start..end];
                let mut pending = Vec::new();
                for &i in visible {
                    if let Some(icon) = this.library.icons.get(i) {
                        let key = format!("{}:{}", icon.id, icon.sha256);
                        if !this.library.previews.contains_key(&key)
                            && let Some(url) = icon.preview_data_url.clone()
                        {
                            pending.push((key, url));
                        }
                    }
                }
                if !pending.is_empty() {
                    let view = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |this, cx| {
                            for (key, url) in pending {
                                this.decode_library_preview_async(key, url, cx);
                            }
                        });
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
        let key_all_ids = all_ids.clone();
        let key_selecting = self.library_admin.selecting;
        let key_has_sel = !self.library_admin.selected.is_empty();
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
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let mods = event.keystroke.modifiers;
                if mods.control && !mods.alt && !mods.shift && event.keystroke.key == "a" && key_selecting {
                    this.select_library_ids(key_all_ids.clone(), cx);
                    cx.stop_propagation();
                    return;
                }
                if !mods.modified() && event.keystroke.key == "delete" && key_selecting && key_has_sel {
                    this.begin_library_edit(crate::library_admin::Begin::ForgetIcons, window, cx);
                    cx.stop_propagation();
                    return;
                }
                if mods.modified() {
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
            }))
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
        let import_open = self.library_menu == Some(LibraryPopover::Import);
        let menu_bg = if t.dark { 0x161c1b } else { 0xffffff };
        let menu_shadow = gpui::BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.54 } else { 0.18 }),
            offset: point(px(0.), px(10.)),
            blur_radius: px(28.),
            spread_radius: px(-2.),
            inset: false,
        };
        let popover_row = |id: &'static str, text: String, cmd: Cmd, enabled: bool| {
            let hover_bg = t.soft;
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text.clone())
                .when(enabled, |d| {
                    d.focusable()
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(hover_bg)))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.library_menu = None;
                            this.command(cmd.clone(), w, cx);
                        }))
                })
                .when(!enabled, |d| d.opacity(0.45))
                .w_full()
                .h(px(32.))
                .px(px(10.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .text_color(rgb(t.ink))
                .child(text)
        };
        let import_trigger = div()
            .relative()
            .flex_none()
            .child(
                self.button(
                    cx,
                    "library-import-menu",
                    if import_open {
                        "Import ▴"
                    } else {
                        "Import ▾"
                    },
                    Cmd::ToggleLibraryPopover(LibraryPopover::Import),
                    if import_open {
                        Style::Active
                    } else {
                        Style::Normal
                    },
                    true,
                )
                .h(px(34.))
                .aria_selected(import_open),
            )
            .when(import_open, |el| {
                el.child(
                    gpui::deferred(
                        column()
                            .id("library-import-popover")
                            .absolute()
                            .top(px(38.))
                            .right_0()
                            .occlude()
                            .w(px(210.))
                            .p(px(5.))
                            .gap(px(2.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(rgb(t.hover))
                            .bg(rgb(menu_bg))
                            .shadow(vec![menu_shadow])
                            .child(popover_row(
                                "files",
                                "Import files…".into(),
                                Cmd::Pick(Pick::Import),
                                true,
                            ))
                            .child(popover_row(
                                "folder",
                                import.into(),
                                Cmd::Pick(Pick::ImportDirectory),
                                true,
                            ))
                            .child(popover_row(
                                "open-pack",
                                self.tr("Open .folderpack…").into(),
                                Cmd::Pick(Pick::LocalPack),
                                true,
                            )),
                    )
                    .with_priority(22),
                )
            });
        let controls = column()
            .id("saved-icon-controls")
            .flex_none()
            .gap(px(if short { 6. } else { 10. }))
            .child(
                row()
                    .flex_none()
                    .w_full()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(
                        row()
                            .flex_none()
                            .gap(px(8.))
                            .child(heading(self.tr("My Icons")))
                            .child(self.hint(total_label)),
                    )
                    .child(div().flex_1().min_w(px(120.)).child(self.search.clone()))
                    .child(
                        row()
                            .flex_none()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(self.thumb_size_selector(cx, "library-thumb"))
                            .child(import_trigger),
                    ),
            )
            .child(
                row()
                    .flex_none()
                    .w_full()
                    .justify_between()
                    .items_start()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(grid_scrollbar::bounded_viewport(
                        div()
                            .id("library-filters-scroll")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&lib.filters_scroll)
                            .child(filters),
                        lib.filters_scroll.clone(),
                        "library-filters-scrollbar",
                        220.,
                        max_filter_h,
                        t,
                    ))
                    .child(
                        row()
                            .flex_none()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(new_collection_button)
                            .child(self.library_controls(cx, columns, all_ids.clone())),
                    ),
            )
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
            .py(px(if short { 6. } else { 16. }))
            .gap(px(if short { 4. } else { 10. }))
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
            .when(self.library_admin.selecting, |el| {
                el.child(self.library_organize_bar(cx, columns, all_ids))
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
        let preview_key = format!("{}:{}", icon.id, icon.sha256);
        let pic = self.library.previews.get(&preview_key).cloned().flatten();
        let title = if icon.file_exists {
            if icon.source_type == "generated_color"
                && !icon.display_name.contains('#')
                && let Some(raw) = icon.design_json.as_deref()
                && let Ok(design) = NativeBridge::load_design(raw)
            {
                let hex = color_for(&design).hex;
                format!("{} · {hex}", icon.display_name)
            } else {
                icon.display_name.clone()
            }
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
        let icon_exists = icon.file_exists;
        let ctx_id = icon.id.clone();
        let ctx_name = icon.display_name.clone();
        let ctx_editable = icon.file_exists && icon.design_json.is_some();
        let ctx_favorite = icon.is_favorite;
        let ctx_pinned = icon.pinned_order.is_some();
        let ctx_png_exportable = pack_hub::is_png_exportable(icon);
        let in_collection = matches!(self.library.filter, Filter::Collection(_));
        let card_select = div()
            .id(("item", i))
            .role(Role::Button)
            .aria_label(if self.library_admin.selecting {
                format!("Select {title}")
            } else {
                title.clone()
            })
            .focusable()
            .tab_index(0)
            .cursor_pointer()
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, w, cx| {
                let mods = e.modifiers();
                if icon_exists || this.library_admin.selecting || mods.control || mods.shift {
                    this.command(
                        Cmd::LibraryCardClick {
                            index: i,
                            ctrl: mods.control || mods.platform,
                            shift: mods.shift,
                        },
                        w,
                        cx,
                    );
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                if !event.is_held
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                {
                    this.command(Cmd::ChooseIcon(i), w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                    this.command(
                        Cmd::OpenContextMenu(
                            e.position,
                            ContextMenu::MyIcon {
                                id: ctx_id.clone(),
                                name: ctx_name.clone(),
                                in_collection,
                                editable: ctx_editable,
                                is_favorite: ctx_favorite,
                                is_pinned: ctx_pinned,
                                png_exportable: ctx_png_exportable,
                            },
                        ),
                        w,
                        cx,
                    );
                    cx.stop_propagation();
                }),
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
            .tooltip(super::symbols_grid::caption(title.clone(), t))
            .aria_selected(selected)
            .when_some(pic, |el, p| {
                el.child(
                    div()
                        .size(px(thumb.icon_size() + 8.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.))
                        .bg(rgb(if t.dark { 0x1d2322 } else { 0xffffff }))
                        .border_1()
                        .border_color(rgb(t.edge))
                        .child(img(p).size(px(thumb.icon_size())).flex_none()),
                )
            })
            .when(
                !icon.file_exists || !self.library.previews.contains_key(&preview_key),
                |el| {
                    el.child(glyph(
                        Glyph::Photo,
                        t.dim,
                        thumb.icon_size() * if icon.file_exists { 0.42 } else { 0.56 },
                    ))
                },
            )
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
        } else if cfg!(feature = "installed-shell") {
            format!(
                "{} change{} available to undo",
                h.undo_count,
                if h.undo_count == 1 { "" } else { "s" }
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
            let mode_label = explorer_preference_label(status.preference);
            let classic_label = classic_surface_label(status.classic);
            panel = panel
                .child(self.hint(format!(
                    "Mode: {mode_label} · Classic: {classic_label} · Windows 11 menu: {}",
                    if status.modern_registered {
                        "Registered"
                    } else {
                        "Not registered"
                    },
                )))
                .when(status.missing_pinned_icons > 0, |el| {
                    el.child(
                        self.hint(format!(
                            "{} pinned icon file{} missing. Open Customize menu… to unpin or fix.",
                            status.missing_pinned_icons,
                            if status.missing_pinned_icons == 1 {
                                " is"
                            } else {
                                "s are"
                            }
                        ))
                        .text_color(rgb(self.theme.warning)),
                    )
                });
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
            .role(Role::ListBox)
            .aria_label(tr("Language"))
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
            .shadow(vec![menu_shadow])
            .on_key_down(|event: &KeyDownEvent, w, cx| {
                if !event.keystroke.modifiers.modified() {
                    match event.keystroke.key.as_str() {
                        "down" => {
                            w.focus_next(cx);
                            cx.stop_propagation();
                        }
                        "up" => {
                            w.focus_prev(cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                }
            });
        for (idx, option) in i18n::SUPPORTED_LANGUAGES.iter().enumerate() {
            let active = lang == option.lang;
            let hover_bg = if active { t.tint } else { t.soft };
            let cmd = Cmd::Language(option.lang);
            language_menu = language_menu.child(
                div()
                    .id(("lang", idx))
                    .role(Role::ListItem)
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
                        tr(title),
                        Cmd::SettingsTab(tab),
                        if active { Style::Active } else { Style::Ghost },
                        true,
                    )
                    .role(Role::Tab)
                    .aria_selected(active)
                    .h(px(29.))
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, w, cx| {
                            if event.is_held || event.keystroke.modifiers.modified() {
                                return;
                            }
                            match event.keystroke.key.as_str() {
                                "enter" | "space" => {
                                    this.command(Cmd::SettingsTab(tab), w, cx);
                                    cx.stop_propagation();
                                }
                                "right" => {
                                    w.focus_next(cx);
                                    cx.stop_propagation();
                                }
                                "left" => {
                                    w.focus_prev(cx);
                                    cx.stop_propagation();
                                }
                                _ => {}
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
                .when(settings.disable_all_online_providers, |el| {
                    el.child(
                        self.hint("Paused while Offline mode is on.")
                            .text_size(px(12.))
                            .text_color(rgb(t.warning)),
                    )
                })
                .child(switch(
                    "Copy icon into folder (permanent)",
                    Cmd::DefaultPermanentIcon,
                    settings.default_copy_icon_to_folder,
                ))
                .child(self.hint(
                    "Copies the .ico inside each painted folder so custom icons survive moves or app removal.",
                ))
                .child(self.divider())
                .child(label(tr("Privacy & Network")).font_weight(FontWeight::SEMIBOLD))
                .child(switch(
                    "Offline mode (block updates & remote icons)",
                    Cmd::ToggleOfflineLock,
                    settings.disable_all_online_providers,
                ))
                .child(self.hint(
                    "When on, update checks and uncached Community previews pause. Saved icons, Symbols, and cached artwork stay available offline.",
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
                .child(label(tr("Offline PNG Downloads")).font_weight(FontWeight::SEMIBOLD))
                .child(
                    switch(
                        "Also add downloaded icons to My Icons",
                        Cmd::ToggleAddDownloadsToLibrary,
                        settings.add_downloads_to_library,
                    ),
                )
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(10.))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(self.hint(match self.community.offline_stats.as_ref() {
                                    Some(s) => format!(
                                        "{} PNG{} · {}",
                                        s.files,
                                        if s.files == 1 { "" } else { "s" },
                                        super::community_gallery::bytes_label(s.bytes)
                                    ),
                                    None => "Size not checked yet.".to_owned(),
                                }))
                                .child({
                                    let resolved = self
                                        .settings
                                        .offline_png_dir
                                        .clone()
                                        .or_else(|| {
                                            self.community
                                                .offline_stats
                                                .as_ref()
                                                .map(|s| s.path.display().to_string())
                                        })
                                        .unwrap_or_else(|| "Checking default folder…".to_owned());
                                    self.hint(resolved.clone())
                                        .id("offline-png-path")
                                        .text_size(px(11.5))
                                        .truncate()
                                        .tooltip(super::symbols_grid::caption(resolved, t))
                                }),
                        )
                        .child(
                            row()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(self.button(
                                    cx,
                                    "settings-choose-pngs",
                                    tr("Choose folder…"),
                                    Cmd::Pick(Pick::OfflinePngDir),
                                    Style::Normal,
                                    self.bridge.is_some(),
                                ))
                                .when(settings.offline_png_dir.is_some(), |el| {
                                    el.child(self.button(
                                        cx,
                                        "settings-reset-pngs",
                                        tr("Reset default"),
                                        Cmd::ResetOfflinePngDir,
                                        Style::Ghost,
                                        self.bridge.is_some(),
                                    ))
                                })
                                .child(self.button(
                                    cx,
                                    "settings-refresh-pngs",
                                    tr("Refresh size"),
                                    Cmd::RefreshOfflineStats,
                                    Style::Ghost,
                                    self.bridge.is_some(),
                                ))
                                .child(self.button(
                                    cx,
                                    "settings-open-pngs",
                                    tr("Open folder"),
                                    Cmd::OpenOfflineFolder,
                                    Style::Normal,
                                    self.bridge.is_some(),
                                )),
                        ),
                )
                .child(self.hint(
                    "Organized by source and category subfolders. Change the destination folder above at any time.",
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
                        "Switch between Colors, Create, My Icons, Community (Icons & Packs), and Symbols",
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
                    (
                        "Home / End / PgUp / PgDn",
                        "Navigate icon and symbol grids",
                    ),
                    ("Ctrl+Click / Shift+Click", "Multi-select icons in My Icons"),
                    (
                        "Arrows / Q / E / + / - / Del",
                        "Move, rotate, resize, or remove active layer in Create (Shift for larger steps)",
                    ),
                ] {
                    rows = rows.child(
                        row()
                            .justify_between()
                            .flex_wrap()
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
                            .child(
                                self.hint(desc)
                                    .flex_1()
                                    .min_w(px(140.))
                                    .text_right()
                                    .whitespace_normal(),
                            ),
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

pub(super) fn explorer_preference_label(
    pref: folderpainter_core::commands::context_menu::native::MenuPreference,
) -> &'static str {
    use folderpainter_core::commands::context_menu::native::MenuPreference;
    match pref {
        MenuPreference::Automatic => "Automatic",
        MenuPreference::Off => "Off",
        MenuPreference::Classic => "Classic",
        MenuPreference::Modern => "Windows 11",
    }
}

pub(super) fn classic_surface_label(
    surface: folderpainter_core::commands::context_menu::native::ClassicSurface,
) -> &'static str {
    use folderpainter_core::commands::context_menu::native::ClassicSurface;
    match surface {
        ClassicSurface::Absent => "Not installed",
        ClassicSurface::Current => "Active",
        ClassicSurface::Outdated => "Update available",
        ClassicSurface::NeedsRepair => "Needs repair",
    }
}

#[cfg(test)]
mod explorer_label_tests {
    use super::*;
    use folderpainter_core::commands::context_menu::native::{ClassicSurface, MenuPreference};

    #[test]
    fn explorer_status_formats_human_labels() {
        assert_eq!(
            explorer_preference_label(MenuPreference::Automatic),
            "Automatic"
        );
        assert_eq!(explorer_preference_label(MenuPreference::Off), "Off");
        assert_eq!(
            explorer_preference_label(MenuPreference::Classic),
            "Classic"
        );
        assert_eq!(
            explorer_preference_label(MenuPreference::Modern),
            "Windows 11"
        );
        assert_eq!(
            classic_surface_label(ClassicSurface::Absent),
            "Not installed"
        );
        assert_eq!(classic_surface_label(ClassicSurface::Current), "Active");
        assert_eq!(
            classic_surface_label(ClassicSurface::Outdated),
            "Update available"
        );
        assert_eq!(
            classic_surface_label(ClassicSurface::NeedsRepair),
            "Needs repair"
        );
    }

    #[test]
    fn library_filter_bar_caps_wrapped_rows_by_viewport_height() {
        assert_eq!(library_filter_row_max_height(520.), 69.);
        assert_eq!(library_filter_row_max_height(640.), 106.);
        assert_eq!(library_filter_row_max_height(746.), 143.);
    }
}
