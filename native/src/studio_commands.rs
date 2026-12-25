use super::*;

impl Studio {
    pub(super) fn command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_drag.is_some() {
            if matches!(cmd, Cmd::CancelReview) {
                self.finish_canvas_drag(true, window, cx);
            }
            return;
        }
        if self.modal.is_some() {
            match cmd {
                Cmd::CancelReview => {
                    self.dismiss_modal(window, cx);
                }
                Cmd::ConfirmReview if matches!(self.modal, Some(Modal::Import(_))) => {
                    if let Some(Modal::Import(request)) = self.dismiss_modal(window, cx) {
                        self.confirm_import(request, cx);
                    }
                }
                Cmd::ConfirmReview if matches!(self.modal.as_ref(), Some(Modal::Legacy(review)) if review.draft.is_some()) => {
                    if let Some(Modal::Legacy(review)) = self.dismiss_modal(window, cx)
                        && let Some(copy) = review.draft
                    {
                        self.open_editor_draft(copy.options, copy.assets, None, "", cx);
                    }
                }
                Cmd::ToggleReviewPermanent => {
                    if let Some(Modal::Change(change)) = self.modal.as_mut()
                        && let Change::Paint { portable, .. } = change.as_mut()
                    {
                        *portable = !*portable;
                        self.portable = *portable;
                    }
                }
                Cmd::ToggleSinglePaintConfirm => {
                    let prev = self.settings.clone();
                    let mut next = prev.clone();
                    next.confirm_before_destructive = !next.confirm_before_destructive;
                    self.save_settings_quiet(next, prev, cx);
                }
                Cmd::ConfirmReview if matches!(self.modal, Some(Modal::Change(_))) => {
                    if let Some(Modal::Change(change)) = self.dismiss_modal(window, cx) {
                        // Perform exactly what the modal displayed, never the
                        // current controls or a newly dropped path.
                        self.perform(*change, cx);
                    }
                }
                _ => {}
            }
            return;
        }
        if self.busy.is_some() && !matches!(cmd, Cmd::Cancel) {
            return;
        }
        match cmd {
            Cmd::Go(page) => self.go(page, cx),
            Cmd::InspectExplorer if self.explorer_controls_available() => {
                self.explorer_status = None;
                self.explorer_review = None;
                self.run(
                    "Checking Explorer setup",
                    false,
                    cx,
                    |b| b.explorer_status(),
                    |s, status, _| s.explorer_status = Some(status),
                );
            }
            Cmd::ReviewExplorer(action) if self.explorer_controls_available() => {
                if self
                    .explorer_status
                    .as_ref()
                    .is_some_and(|status| status.permits(action))
                {
                    self.explorer_review = Some(action);
                    cx.notify();
                }
            }
            Cmd::ConfirmExplorer if self.explorer_controls_available() => {
                if let Some((action, shown)) =
                    self.explorer_review.take().zip(self.explorer_status.take())
                    && shown.permits(action)
                {
                    self.run(
                        "Updating Explorer menu",
                        false,
                        cx,
                        move |b| b.change_explorer_menu(&shown, action),
                        |s, status, _| s.explorer_status = Some(status),
                    );
                }
                cx.notify();
            }
            Cmd::CancelExplorer if self.explorer_controls_available() => {
                self.explorer_review = None;
                cx.notify();
            }
            Cmd::InspectExplorer
            | Cmd::ReviewExplorer(_)
            | Cmd::ConfirmExplorer
            | Cmd::CancelExplorer => {}
            Cmd::MenuEditor(action) => self.command_menu_editor(action, window, cx),
            Cmd::GallerySource(source) => {
                if self.page == Page::Gallery && self.gallery.source != source {
                    self.gallery.source = source;
                    self.search_gallery(0, false, cx);
                }
            }
            Cmd::GalleryReset => {
                self.gallery_query
                    .update(cx, |field, cx| field.set_value("", cx));
                self.gallery.source = None;
                self.search_gallery(0, false, cx);
            }
            Cmd::GalleryPage(page) => {
                if self.page == Page::Gallery {
                    self.search_gallery(page, false, cx);
                }
            }
            Cmd::SelectArtwork(source, id) => {
                if self.page == Page::Gallery {
                    self.choose_gallery_item(&source, &id, cx);
                }
            }

            Cmd::ToggleGridDetails => self.compact_grid_details = !self.compact_grid_details,
            Cmd::ToggleLargeCanvas => self.large_canvas = !self.large_canvas,
            Cmd::UndoPlacement => self.placement_undo(cx),
            Cmd::UndoRemove => self.undo_remove(cx),
            Cmd::SelectSticker(index) => {
                self.select_sticker(index, cx);
            }
            Cmd::ReorderSticker(forward) => self.reorder_sticker(forward, cx),
            Cmd::FocusLabel => {
                if self.layer == Layer::Label && !self.label_is_artwork(cx) {
                    let focus = gpui::Focusable::focus_handle(&self.badge, cx);
                    focus.focus(window, cx);
                }
            }
            Cmd::ResetPlacement => {
                if let Some((layer, _)) = self.arrange_layer(cx) {
                    self.push_design_snapshot(cx);
                    self.write_placement(layer, Placement::defaults(layer), true, cx);
                }
            }
            Cmd::EditPlacement(ch) => self.edit_placement_value(ch, window, cx),
            Cmd::CommitPlacementValue => self.commit_placement_value(cx),
            Cmd::ClosePlacementValue => {
                self.placement_edit = None;
                self.focus.focus(window, cx);
            }
            Cmd::Layer(layer) => {
                self.placement_edit = None;
                if layer != Layer::Sticker {
                    self.emoji_picker = None;
                }
                self.layer = layer;
                if layer == Layer::Sticker && self.sticker().is_none() {
                    self.active_sticker = self.stickers().len().checked_sub(1);
                }
            }
            Cmd::Compare(before) => self.showing_before = before,
            Cmd::Pick(what) => self.pick(what, cx),
            Cmd::ClearTarget => {
                self.clear_target();
                self.notice = Notice::Quiet;
            }
            Cmd::Manage(page) => {
                if self.target.is_some() {
                    self.showing_before = false;
                    self.selection_page = Some(page);
                    let focus = self.drawer_focus.clone();
                    window.on_next_frame(move |w, cx| focus.focus(w, cx));
                }
            }
            Cmd::CloseManager => {
                self.selection_page = None;
                self.focus.focus(window, cx);
            }
            Cmd::RemoveTarget(i) => {
                if let Some(t) = &self.target
                    && i < t.roots().len()
                {
                    let mut roots = t.roots().to_vec();
                    roots.remove(i);
                    if roots.is_empty() {
                        self.clear_target();
                        self.notice = Notice::Quiet;
                    } else {
                        self.select_targets(roots, false, true, cx);
                    }
                }
            }
            Cmd::ShowResults(id) => self.show_results(id, 0, cx),
            Cmd::ResultsPage(page) => {
                if let Some(id) = self.results.as_ref().map(|results| results.id.clone()) {
                    self.show_results(id, page, cx);
                }
            }
            Cmd::HistoryPage(page) => {
                if self.page == Page::History && self.results.is_none() {
                    self.load_history_cards(page, cx);
                }
            }
            Cmd::CloseResults => self.go(Page::History, cx),
            Cmd::SetRecursive(include) => {
                if let Some(t) = &self.target
                    && t.recursive != include
                {
                    self.select_targets(
                        t.roots().to_vec(),
                        include,
                        self.selection_page.is_some(),
                        cx,
                    );
                }
            }
            Cmd::TogglePortable => self.portable = !self.portable,
            Cmd::SelectColor(i) => {
                if let Some(p) = self.presets.get(i).cloned() {
                    self.push_design_snapshot(cx);
                    self.using_windows_accent = false;
                    self.design.gradient = None;
                    self.gradient_stop = 0;
                    tint(&mut self.design, &p);
                    self.hex.update(cx, |input, cx| input.set_value(&p.hex, cx));
                    self.hex_error = None;
                    if self.page == Page::Create {
                        self.choose_design(cx);
                    } else if self.page == Page::Packs
                        && let Choice::Symbol(s) = &mut self.choice
                    {
                        s.color = p;
                        self.refresh_preview(cx);
                    } else {
                        self.choice = Choice::Color(p);
                        self.refresh_preview(cx);
                    }
                }
            }
            Cmd::SelectWindowsAccent => {
                let Some(accent) =
                    folderpainter_core::native_bridge::system_accent::read_system_accent()
                else {
                    self.notice =
                        Notice::Hint("Windows accent color is unavailable on this system.".into());
                    return;
                };
                self.push_design_snapshot(cx);
                let changed = self.windows_accent.as_ref().map(|p| p.hex.as_str())
                    != Some(accent.hex.as_str());
                if changed || self.windows_accent_swatch.is_none() {
                    self.windows_accent = Some(accent.clone());
                    let preview_color = accent.clone();
                    let expected_hex = accent.hex.clone();
                    let job = cx.background_spawn(async move {
                        NativeBridge::preview(&preview_color).map(picture)
                    });
                    cx.spawn(async move |this, cx| {
                        if let Ok(swatch) = job.await {
                            this.update(cx, |this, cx| {
                                if this
                                    .windows_accent
                                    .as_ref()
                                    .is_some_and(|p| p.hex == expected_hex)
                                {
                                    this.windows_accent_swatch = Some(swatch);
                                    cx.notify();
                                }
                            })
                            .ok();
                        }
                    })
                    .detach();
                }
                self.apply_windows_accent(accent, cx);
            }
            Cmd::CommitHex => self.commit_hex(cx),
            Cmd::ToggleGradient => {
                self.push_design_snapshot(cx);
                self.using_windows_accent = false;
                if self.design.gradient.is_some() {
                    self.design.gradient = None;
                    self.gradient_stop = 0;
                    self.gradient_hex_error = None;
                } else {
                    let base = self.committed_color().hex;
                    self.design.gradient = Some(GradientOptions {
                        kind: GradientKind::Linear,
                        angle_deg: 0.0,
                        stops: vec![
                            GradientStop {
                                color_hex: base,
                                opacity: 1.0,
                                position: 0.0,
                            },
                            GradientStop {
                                color_hex: "#00ACC1".into(),
                                opacity: 1.0,
                                position: 1.0,
                            },
                        ],
                    });
                    self.gradient_stop = 0;
                    self.sync_gradient_hex(cx);
                }
                if self.page == Page::Create {
                    self.choose_design(cx);
                } else if self.design.gradient.is_some() {
                    self.preview_base_design(cx);
                } else {
                    self.choice = Choice::Color(self.committed_color());
                    self.refresh_preview(cx);
                }
            }
            Cmd::SetGradientKind(kind) => {
                self.push_design_snapshot(cx);
                self.using_windows_accent = false;
                if let Some(g) = &mut self.design.gradient {
                    g.kind = kind;
                    if self.page == Page::Create {
                        self.choose_design(cx);
                    } else {
                        self.preview_base_design(cx);
                    }
                }
            }
            Cmd::SelectGradientStop(index) => {
                if let Some(g) = &self.design.gradient
                    && index < g.stops.len()
                {
                    self.gradient_stop = index;
                    self.gradient_hex_error = None;
                    self.sync_gradient_hex(cx);
                }
            }
            Cmd::AddGradientStop => {
                self.push_design_snapshot(cx);
                if let Some(g) = &mut self.design.gradient
                    && g.stops.len() < 3
                {
                    g.stops.push(GradientStop {
                        color_hex: "#7E57C2".into(),
                        opacity: 1.0,
                        position: 0.5,
                    });
                    self.gradient_stop = g.stops.len() - 1;
                    self.sync_gradient_hex(cx);
                    if self.page == Page::Create {
                        self.choose_design(cx);
                    } else {
                        self.preview_base_design(cx);
                    }
                }
            }
            Cmd::RemoveGradientStop => {
                self.push_design_snapshot(cx);
                if let Some(g) = &mut self.design.gradient
                    && g.stops.len() > 2
                {
                    let idx = self.gradient_stop.min(g.stops.len() - 1);
                    g.stops.remove(idx);
                    self.gradient_stop = idx.min(g.stops.len() - 1);
                    self.sync_gradient_hex(cx);
                    if self.page == Page::Create {
                        self.choose_design(cx);
                    } else {
                        self.preview_base_design(cx);
                    }
                }
            }
            Cmd::CommitGradientHex => self.commit_gradient_hex(cx),
            Cmd::BadgeColor(fill) => self.change_badge_color(fill, cx),
            Cmd::CommitBadgeColor => self.commit_badge_color(cx),
            Cmd::LibraryCardClick { index, ctrl, shift } => {
                self.select_library_click(index, ctrl, shift, cx);
            }
            Cmd::OpenContextMenu(pos, menu) => {
                if let ContextMenu::Sameera { id, .. } = &menu {
                    self.community.selected = Some(id);
                }
                self.library_menu = None;
                self.context_menu = Some((pos, menu));
            }
            Cmd::CloseContextMenu => {
                self.context_menu = None;
            }
            Cmd::ToggleLibraryPopover(which) => {
                self.library_menu = if self.library_menu == Some(which) {
                    None
                } else {
                    Some(which)
                };
            }
            Cmd::CloseLibraryPopover => {
                self.library_menu = None;
            }
            Cmd::ContextLibraryEdit(target_id, begin) => {
                self.begin_library_edit_for(target_id, begin, window, cx);
            }
            Cmd::TogglePinIcon(id, pinned) => {
                let Some(bridge) = self.bridge.clone() else {
                    return;
                };
                if let Some(icon) = self.library.icons.iter_mut().find(|i| i.id == id) {
                    icon.pinned_order = pinned.then_some(0);
                }
                cx.notify();
                let icon_id = id.clone();
                let job =
                    cx.background_spawn(async move { bridge.set_icon_pinned(&icon_id, pinned) });
                cx.spawn(async move |this, cx| {
                    let result = job.await;
                    let _ = this.update(cx, |this, cx| {
                        match result {
                            Ok(()) => {
                                this.notice = Notice::Good(if pinned {
                                    "Pinned to Explorer menu.".into()
                                } else {
                                    "Unpinned from Explorer menu.".into()
                                });
                            }
                            Err(err) => {
                                if let Some(icon) =
                                    this.library.icons.iter_mut().find(|i| i.id == id)
                                {
                                    icon.pinned_order = (!pinned).then_some(0);
                                }
                                this.notice = Notice::Warn(err);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Cmd::ViewLastSaved => {
                if let Some(id) = self.last_saved_icon_id.clone() {
                    self.notice = Notice::Quiet;
                    self.search.update(cx, |i, cx| i.set_value("", cx));
                    self.load_library(Filter::All, cx);
                    self.last_saved_icon_id = Some(id);
                }
            }
            Cmd::ToggleSinglePaintConfirm => {
                let prev = self.settings.clone();
                let mut next = prev.clone();
                next.confirm_before_destructive = !next.confirm_before_destructive;
                self.save_settings_quiet(next, prev, cx);
            }
            Cmd::ExportPngIds(ids) => {
                if !ids.is_empty() {
                    self.pick(Pick::ExportPngDir(ids), cx);
                }
            }
            Cmd::ExportCollectionPng(collection_id) => {
                self.pick(Pick::ExportCollectionPngDir(collection_id), cx);
            }
            Cmd::ChooseIcon(i) => {
                if self.library_admin.selecting {
                    self.mark_library_icon(i, cx);
                    return;
                }
                if let Some(icon) = self.library.icons.get(i) {
                    match Choice::saved(icon) {
                        Ok(choice) => {
                            self.choice = choice;
                            self.refresh_preview(cx);
                        }
                        Err(e) => self.notice = Notice::Warn(e),
                    }
                }
            }
            Cmd::Save => self.save(cx),
            Cmd::EditIcon(id) => {
                if let Some(icon) =
                    self.library.icons.iter().find(|icon| {
                        icon.id == id && icon.file_exists && icon.design_json.is_some()
                    })
                {
                    self.edit(
                        String::new(),
                        Some((icon.id.clone(), icon.display_name.clone())),
                        window,
                        cx,
                    );
                }
            }
            Cmd::EditCurrent => {
                if let Some(raw) = self.target.as_ref().and_then(|t| t.design_json.clone()) {
                    self.edit(raw, None, window, cx);
                }
            }
            Cmd::Favorite(id, favorite) => {
                if self.page == Page::Library && self.library.icons.iter().any(|icon| icon.id == id)
                {
                    let Some(bridge) = self.bridge.clone() else {
                        return;
                    };
                    if let Some(icon) = self.library.icons.iter_mut().find(|icon| icon.id == id) {
                        icon.is_favorite = favorite;
                    }
                    cx.notify();
                    let reviewed_id = id.clone();
                    let job =
                        cx.background_spawn(async move { bridge.set_favorite(&id, favorite) });
                    cx.spawn(async move |this, cx| {
                        let result = job.await;
                        let _ = this.update(cx, |this, cx| match result {
                            Ok(()) => {
                                if !favorite && this.library.filter == Filter::Favorites {
                                    this.load_library(Filter::Favorites, cx);
                                }
                            }
                            Err(err) => {
                                if let Some(icon) = this
                                    .library
                                    .icons
                                    .iter_mut()
                                    .find(|icon| icon.id == reviewed_id)
                                {
                                    icon.is_favorite = !favorite;
                                }
                                this.notice = Notice::Warn(err);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
            }
            Cmd::RenameSavedIcon(id) => self.rename_saved_icon(&id, window, cx),
            Cmd::Filter(f) => {
                self.library_admin.selected.clear();
                self.library_admin.selection_anchor = None;
                self.library_admin.review = None;
                self.load_library(f, cx);
            }
            Cmd::ToggleLibraryOrganize => {
                self.library_admin.selecting = !self.library_admin.selecting;
                self.library_admin.selected.clear();
                self.library_admin.selection_anchor = None;
                self.library_admin.review = None;
            }
            Cmd::SelectLibraryIds(ids) => self.select_library_ids(ids, cx),
            Cmd::ClearLibrarySelection => self.clear_library_selection(cx),
            Cmd::BeginLibraryEdit(begin) => self.begin_library_edit(begin, window, cx),
            Cmd::LibraryDestination(id) => {
                if let Some(library_admin::Form::Collection { destination, .. }) =
                    &mut self.library_admin.review
                {
                    *destination = Some(id);
                }
            }
            Cmd::ExcludeCollectionIcon(id) => {
                if let Some(library_admin::Form::Collection { icons, .. }) =
                    &mut self.library_admin.review
                {
                    icons.retain(|icon| icon.id != id);
                    self.library_admin.selected.remove(&id);
                }
            }
            Cmd::QuickCreateCollection => self.quick_create_collection_in_modal(cx),
            Cmd::ConfirmLibraryReview => {
                if let Some(edit) = self.reviewed_library_edit(cx) {
                    self.commit_library_edit(edit, cx);
                }
            }
            Cmd::CancelLibraryReview => {
                self.library_admin.review = None;
                self.focus.focus(window, cx);
            }
            Cmd::SelectVisibleLibraryIds(ids, columns) => {
                let scroll = self.library.scroll.0.borrow().base_handle.clone();
                let range = saved_grid::visible_span_for(
                    -f32::from(scroll.offset().y),
                    f32::from(scroll.bounds().size.height),
                    columns,
                    ids.len(),
                    self.thumb_size(),
                );
                self.select_library_ids(ids[range].to_vec(), cx);
            }
            Cmd::Section(section) => self.show_section(section, cx),
            Cmd::Community(action) => self.command_community(action, window, cx),
            #[cfg(feature = "personal-community-testing")]
            Cmd::PersonalCommunity(action) => self.command_personal_community(action, cx),
            Cmd::BackPacks => self.show_section(symbols::Section::Packs, cx),
            Cmd::PackDestination(destination) => {
                if let pack_hub::Screen::Import(draft) = &mut self.pack_hub.screen {
                    draft.destination = destination;
                }
            }
            Cmd::PackSkipDuplicates => {
                if let pack_hub::Screen::Import(draft) = &mut self.pack_hub.screen {
                    draft.skip_duplicates = !draft.skip_duplicates;
                }
            }
            Cmd::PackFavorites => {
                if let pack_hub::Screen::Import(draft) = &mut self.pack_hub.screen {
                    draft.favorites = !draft.favorites;
                }
            }
            Cmd::PackRefreshSame => {
                if let pack_hub::Screen::Import(draft) = &mut self.pack_hub.screen {
                    draft.refresh_same = !draft.refresh_same;
                }
            }
            Cmd::InstallReviewedPack => self.install_reviewed_pack(cx),
            Cmd::PackState(id, enabled, hidden) => self.run(
                "Changing pack visibility…",
                false,
                cx,
                move |b| b.set_local_pack_state(&id, enabled, hidden),
                |this, _, cx| this.show_section(symbols::Section::Packs, cx),
            ),
            Cmd::OpenPackGallery(id) => {
                if let Some(pack) = self
                    .pack_hub
                    .installed
                    .iter()
                    .find(|pack| pack.pack_id == id && gallery::is_gallery_pack(pack))
                {
                    let source = format!("local:{id}");
                    self.gallery.source = Some(source.clone());
                    self.gallery.local_source = Some((source, pack.name.clone()));
                    self.gallery_query
                        .update(cx, |field, cx| field.set_value("", cx));
                    self.gallery.page = 0;
                    self.go(Page::Gallery, cx);
                }
            }
            Cmd::ReviewPackRemoval(id) => {
                if let Some(pack) = self
                    .pack_hub
                    .installed
                    .iter()
                    .find(|pack| pack.pack_id == id)
                {
                    self.pack_hub.screen = pack_hub::Screen::Remove(Box::new(pack.clone()));
                }
            }
            Cmd::RemoveReviewedPack => self.remove_reviewed_pack(cx),
            Cmd::DetachPackIcon(id) => {
                let filter = self.library.filter.clone();
                self.run(
                    "Keeping the icon independently…",
                    false,
                    cx,
                    move |b| b.detach_local_pack_icon(&id),
                    move |this, _, cx| {
                        this.notice = Notice::Good(
                            "The icon now stays in My Icons even if its pack is removed.".into(),
                        );
                        this.load_library(filter, cx);
                    },
                );
            }
            Cmd::ReviewPackExport(scope) => self.review_pack_export(scope, cx),
            Cmd::PackExportRights => {
                if let pack_hub::Screen::Export(draft) = &mut self.pack_hub.screen {
                    draft.rights = !draft.rights;
                }
            }
            Cmd::SaveReviewedPack => self.save_reviewed_pack(cx),
            Cmd::SymbolFilters => self.symbols.expanded = !self.symbols.expanded,
            Cmd::SymbolCategory(category) => {
                self.symbols.category = category;
                self.symbols.expanded = false;
                self.search_symbols(false, cx);
            }
            Cmd::ResetSymbols => {
                self.symbol_query
                    .update(cx, |field, cx| field.set_value("", cx));
                self.symbols.category = None;
                self.symbols.expanded = false;
                self.search_symbols(false, cx);
            }
            Cmd::RetrySymbols => self.search_symbols(false, cx),
            Cmd::SelectSymbol(id) => self.choose_symbol(&id, cx),
            Cmd::SymbolInk(ink) => {
                if let Choice::Symbol(s) = &mut self.choice
                    && ink != s.ink
                {
                    s.ink = ink;
                    self.refresh_preview(cx);
                }
            }
            Cmd::Install(id) => self.run_library_job(
                "Installing into My Icons…",
                cx,
                move |b| b.install_builtin(&id),
                |this, r, cx| {
                    if r.status == "cancelled" {
                        this.notice =
                            Notice::Hint("Install cancelled. No pack changes were kept.".into());
                        return;
                    }
                    let summary = format!(
                        "{} · {} added, {} updated, {} skipped",
                        r.status.replace('_', " "),
                        r.imported_count,
                        r.updated_count,
                        r.skipped_count
                    );
                    this.notice = if let Some(w) = r.warnings.first() {
                        Notice::Warn(format!("{summary}. {w}"))
                    } else {
                        Notice::Hint(summary)
                    };
                    this.load_library(Filter::All, cx);
                },
            ),
            Cmd::OfflineIcon(collection, id) => self.run(
                "Adding offline icon…",
                false,
                cx,
                move |b| b.save_offline_icon(&collection, &id),
                Self::imported,
            ),
            Cmd::RemoveCover => self.remove_editor_layer(Layer::Photo, cx),
            Cmd::ToggleEmojiPicker => {
                if self.page == Page::Create && self.layer == Layer::Sticker {
                    self.toggle_emoji_picker(window, cx);
                }
            }
            Cmd::RemoveSticker => self.remove_editor_layer(Layer::Sticker, cx),
            Cmd::ToggleFit => {
                self.push_design_snapshot(cx);
                self.design.cover_fit_mode = Some(
                    if self.design.cover_fit_mode.as_deref() == Some("contain") {
                        "cover"
                    } else {
                        "contain"
                    }
                    .into(),
                );
                self.choose_design(cx);
            }
            Cmd::ToggleTint => {
                self.push_design_snapshot(cx);
                if let Some(sticker) = self.sticker_mut() {
                    sticker.tint_hex = if sticker.tint_hex.is_some() {
                        None
                    } else {
                        Some("#FFFFFF".into())
                    };
                    self.choose_design(cx);
                }
            }
            Cmd::RemoveLabel => self.remove_editor_layer(Layer::Label, cx),
            Cmd::UpdateSavedDesign => self.update_saved_design(cx),
            Cmd::ToggleLayerVisibility(layer) => {
                if self.page == Page::Create {
                    self.push_design_snapshot(cx);
                    let visible = match layer {
                        Layer::Color => &mut self.design.show_base,
                        Layer::Photo => &mut self.design.show_cover,
                        Layer::Sticker => &mut self.design.show_sticker,
                        Layer::Label => &mut self.design.show_text,
                    };
                    *visible = !*visible;
                    self.choose_design(cx);
                }
            }
            Cmd::NewDesign => {
                let snapshot = self.capture_design_snapshot(cx);
                self.design_history.push(snapshot);
                let c = color_for(&self.design);
                self.using_windows_accent = false;
                self.design = Default::default();
                self.edit_origin = None;
                self.active_sticker = None;
                self.layer_assets = LayerAssets::default();
                self.removed_layer = None;
                self.emoji_picker = None;
                self.placement_undo = None;
                self.placement_edit = None;
                self.hex_error = None;
                self.gradient_hex_error = None;
                tint(&mut self.design, &c);
                self.badge.update(cx, |i, cx| i.set_value("", cx));
                self.sync_badge_color(cx);
                self.choose_design(cx);
                self.notice = Notice::Hint("Cleared design.".into());
            }
            Cmd::UndoDesign => {
                let current = self.capture_design_snapshot(cx);
                if let Some(prev) = self.design_history.undo(current) {
                    self.using_windows_accent = false;
                    self.apply_design_snapshot(prev, cx);
                    if self.notice.text() == "Cleared design." {
                        self.notice = Notice::Good("Design restored.".into());
                    }
                }
            }
            Cmd::RedoDesign => {
                let current = self.capture_design_snapshot(cx);
                if let Some(next) = self.design_history.redo(current) {
                    self.using_windows_accent = false;
                    self.apply_design_snapshot(next, cx);
                }
            }
            // A virtual preview can never be promoted into a real operation.
            // Choosing a destination is a separate action, followed by review.
            Cmd::TrySample => {
                if self.target.is_none()
                    && self.preview_ready()
                    && !self.showing_before
                    && let Some(image) = self.preview.as_ref()
                    && self.sample.try_on(self.choice.label(), image)
                {
                    self.notice = Notice::Hint("Tried on the sample. No folders changed.".into());
                }
            }
            Cmd::UndoSample => {
                if self.target.is_none() && self.sample.undo() {
                    self.notice = Notice::Hint("Sample change undone. No folders changed.".into());
                }
            }
            Cmd::Paint => {
                if self.selection_page.is_none()
                    && !matches!(self.page, Page::History | Page::Settings)
                {
                    if self.target.is_none() {
                        self.notice = Notice::Hint(
                            "Choose a folder first before painting, or click Try on sample.".into(),
                        );
                        return;
                    }
                    if self.can_change()
                        && !self.showing_before
                        && self.preview_ready()
                        && let Some(t) = self.target.clone()
                    {
                        let single_non_recursive = !t.multiple() && !t.recursive;
                        let change = Change::Paint {
                            target: Box::new(t),
                            choice: self.choice.clone(),
                            portable: self.portable,
                        };
                        if single_non_recursive && !self.settings.confirm_before_destructive {
                            self.perform(change, cx);
                        } else {
                            self.review(change, window, cx);
                        }
                    }
                }
            }
            Cmd::Restore => {
                if let Some(t) = self.target.clone() {
                    self.review(Change::Restore(Box::new(t)), window, cx);
                }
            }
            Cmd::Undo(id) => {
                if let Some(e) = self.history.as_ref().and_then(|h| {
                    h.undo_stack
                        .iter()
                        .find(|e| e.id == id && !e.is_legacy_unrecoverable)
                }) {
                    self.review(
                        Change::Undo {
                            id,
                            path: e.folder_path.clone(),
                            affected: e.affected_count,
                        },
                        window,
                        cx,
                    );
                }
            }
            Cmd::Redo => {
                if let Some(e) = self.history.as_ref().and_then(|h| h.last_redo.as_ref()) {
                    self.review(
                        Change::Redo {
                            id: e.id.clone(),
                            path: e.folder_path.clone(),
                            affected: e.affected_count,
                        },
                        window,
                        cx,
                    );
                }
            }
            Cmd::Recover(id) => {
                if let Some(e) = self
                    .history
                    .as_ref()
                    .and_then(|h| h.interrupted_operations.iter().find(|e| e.id == id))
                {
                    self.review(
                        Change::Recover {
                            id,
                            path: e.root_folder_path.clone(),
                            applied: e.applied_items,
                            total: e.total_items,
                        },
                        window,
                        cx,
                    );
                }
            }
            Cmd::Cancel => {
                if self.can_cancel
                    && let Some(b) = &self.active
                {
                    b.cancel();
                    self.can_cancel = false;
                    self.busy = Some("Stopping safely…");
                }
            }
            Cmd::ToggleLanguageMenu => self.lang_menu_open = !self.lang_menu_open,
            Cmd::CloseLanguageMenu => self.lang_menu_open = false,
            Cmd::SettingsTab(tab) => {
                self.lang_menu_open = false;
                self.settings_tab = tab;
                if tab == SettingsTab::Explorer {
                    self.inspect_explorer_quiet(cx);
                }
            }
            Cmd::Theme(_)
            | Cmd::Language(_)
            | Cmd::FocusContrast
            | Cmd::PreviewBackdrop
            | Cmd::ThumbSize(_)
            | Cmd::AutoCheckUpdates
            | Cmd::SkipDuplicates
            | Cmd::ImportRecursive
            | Cmd::DefaultPermanentIcon
            | Cmd::ToggleOfflineLock
            | Cmd::ToggleAddDownloadsToLibrary
            | Cmd::ResetOfflinePngDir => {
                if matches!(cmd, Cmd::Language(_)) {
                    self.lang_menu_open = false;
                }
                let mut settings = self.settings.clone();
                match cmd {
                    Cmd::Theme(name) => settings.theme = name.into(),
                    Cmd::Language(lang) => settings.language = lang.code().into(),
                    Cmd::FocusContrast => {
                        settings.high_contrast_focus = !settings.high_contrast_focus
                    }
                    Cmd::PreviewBackdrop => {
                        settings.show_preview_backdrop = !settings.show_preview_backdrop
                    }
                    Cmd::ThumbSize(code) => settings.thumbnail_size = code.into(),
                    Cmd::AutoCheckUpdates => {
                        settings.auto_check_updates = !settings.auto_check_updates
                    }
                    Cmd::SkipDuplicates => {
                        settings.default_skip_duplicates = !settings.default_skip_duplicates
                    }
                    Cmd::ImportRecursive => {
                        settings.default_import_recursive = !settings.default_import_recursive
                    }
                    Cmd::DefaultPermanentIcon => {
                        settings.default_copy_icon_to_folder = !settings.default_copy_icon_to_folder
                    }
                    Cmd::ToggleOfflineLock => {
                        settings.disable_all_online_providers =
                            !settings.disable_all_online_providers
                    }
                    Cmd::ToggleAddDownloadsToLibrary => {
                        settings.add_downloads_to_library = !settings.add_downloads_to_library
                    }
                    Cmd::ResetOfflinePngDir => settings.offline_png_dir = None,
                    _ => unreachable!(),
                }
                let prev = self.settings.clone();
                self.save_settings_quiet(settings, prev, cx);
            }
            Cmd::OpenOfflineFolder => self.open_offline_png_folder(cx),
            Cmd::RefreshOfflineStats => self.refresh_offline_stats(cx),
            Cmd::Reload => self.go(self.page, cx),
            Cmd::Reopen => self.open(cx),
            Cmd::DismissNotice => self.notice = Notice::Quiet,
            Cmd::ShowNotice => {
                let modal = match &self.notice {
                    Notice::Conflict(conflict) => Modal::Conflict(
                        views::history_conflict::ConflictDialog::new(conflict.clone()),
                    ),
                    _ => Modal::Notice(self.notice.text().to_owned()),
                };
                self.open_modal(modal, window, cx)
            }
            Cmd::CancelReview if self.context_menu.is_some() => {
                self.context_menu = None;
            }
            Cmd::CancelReview if self.library_menu.is_some() => {
                self.library_menu = None;
            }
            Cmd::CancelReview if self.selection_page.is_some() => {
                self.selection_page = None;
                self.focus.focus(window, cx);
            }
            Cmd::CancelReview
                if self.page == Page::Library && self.library_admin.review.is_some() =>
            {
                self.library_admin.review = None;
                self.focus.focus(window, cx);
            }
            Cmd::CancelReview if self.page == Page::Settings && self.lang_menu_open => {
                self.lang_menu_open = false;
            }
            Cmd::CancelReview
                if self.page == Page::Settings && self.menu_editor.editing_pin.is_some() =>
            {
                self.menu_editor.editing_pin = None;
            }
            Cmd::CancelReview if self.page == Page::Settings && self.menu_editor.open => {
                self.menu_editor.close();
            }
            Cmd::CancelReview if self.placement_edit.is_some() => {
                self.placement_edit = None;
                self.focus.focus(window, cx);
            }
            Cmd::CancelReview if self.page == Page::Packs && !self.pack_hub.overview() => {
                self.show_section(symbols::Section::Packs, cx);
            }
            Cmd::ConfirmReview | Cmd::CancelReview | Cmd::ToggleReviewPermanent => {}
        }
        cx.notify();
    }
}
