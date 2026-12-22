//! State and commands for Windows Explorer right-click menu customization.
use super::*;
use folderpainter_core::cli::preset_id_from_name;

#[derive(Clone)]
pub(crate) enum Action {
    Open,
    Close,
    ToggleSection(usize),
    MoveSection(usize, bool),
    StepLimit(&'static str, i32),
    ToggleSyncFavorites,
    TogglePreset(String),
    AllPresets,
    ToggleFolderItem(&'static str),
    PinIcon(String),
    UnpinIcon(String),
    MovePin(usize, bool),
    BeginRenamePin(String),
    CommitRenamePin,
    CancelRenamePin,
    Save,
}

#[derive(Default)]
pub(crate) struct MenuEditor {
    pub open: bool,
    pub draft: Option<ContextMenuConfig>,
    pub title_input: Option<Entity<TextInput>>,
    pub pin_query: Option<Entity<TextInput>>,
    pub pinned_ids: Vec<String>,
    pub original_pinned_ids: Vec<String>,
    pub icons: Vec<LibraryIconView>,
    pub editing_pin: Option<(String, Entity<TextInput>)>,
}

impl MenuEditor {
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.draft = None;
        self.title_input = None;
        self.pin_query = None;
        self.pinned_ids.clear();
        self.original_pinned_ids.clear();
        self.icons.clear();
        self.editing_pin = None;
    }

    pub(crate) fn has_focus(&self, w: &Window, cx: &Context<Studio>) -> bool {
        self.title_input
            .as_ref()
            .is_some_and(|field| gpui::Focusable::focus_handle(field, cx).is_focused(w))
            || self
                .pin_query
                .as_ref()
                .is_some_and(|field| gpui::Focusable::focus_handle(field, cx).is_focused(w))
            || self
                .editing_pin
                .as_ref()
                .is_some_and(|(_, field)| gpui::Focusable::focus_handle(field, cx).is_focused(w))
    }

    pub(crate) fn theme_fields(&self, dark: bool, cx: &mut Context<Studio>) {
        if let Some(field) = &self.title_input {
            field.update(cx, |input, cx| input.set_dark(dark, cx));
        }
        if let Some(field) = &self.pin_query {
            field.update(cx, |input, cx| input.set_dark(dark, cx));
        }
        if let Some((_, field)) = &self.editing_pin {
            field.update(cx, |input, cx| input.set_dark(dark, cx));
        }
    }
}

impl Studio {
    pub(super) fn command_menu_editor(
        &mut self,
        action: menu_editor::Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Action::Open => {
                if !self.explorer_controls_available() {
                    return;
                }
                self.explorer_review = None;
                self.run(
                    "Loading menu settings…",
                    false,
                    cx,
                    |b| {
                        let config = b.context_menu_config()?;
                        let icons = b.library(&LibraryQuery::default())?;
                        Ok((config, icons))
                    },
                    |this, (config, icons), cx| {
                        let title_val = config.menu_title.clone();
                        let title_input = cx.new(|cx| {
                            let mut field = TextInput::new("Change Folder Icon", &title_val, cx);
                            field.set_label("Right-click menu title", cx);
                            field
                        });
                        let pin_query = cx.new(|cx| {
                            let mut field = TextInput::new("Search icons to pin", "", cx);
                            field.set_label("Search icons to pin", cx);
                            field
                        });
                        cx.subscribe(&pin_query, |_, _, event: &InputEvent, cx| {
                            if matches!(event, InputEvent::Changed) {
                                cx.notify();
                            }
                        })
                        .detach();
                        let mut pinned: Vec<&LibraryIconView> = icons
                            .iter()
                            .filter(|icon| icon.pinned_order.is_some())
                            .collect();
                        pinned.sort_by_key(|icon| {
                            (
                                icon.pinned_order.unwrap_or(i32::MAX),
                                icon.display_name.to_lowercase(),
                            )
                        });
                        let pinned_ids: Vec<String> =
                            pinned.into_iter().map(|icon| icon.id.clone()).collect();
                        this.menu_editor = MenuEditor {
                            open: true,
                            draft: Some(config),
                            title_input: Some(title_input),
                            pin_query: Some(pin_query),
                            original_pinned_ids: pinned_ids.clone(),
                            pinned_ids,
                            icons,
                            editing_pin: None,
                        };
                    },
                );
            }
            Action::Close => self.menu_editor.close(),
            Action::ToggleSection(idx) => {
                if let Some(cfg) = &mut self.menu_editor.draft
                    && let Some(sec) = cfg.section_order.get_mut(idx)
                {
                    sec.enabled = !sec.enabled;
                }
            }
            Action::MoveSection(idx, up) => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    let target = if up {
                        idx.checked_sub(1)
                    } else {
                        idx.checked_add(1)
                    };
                    if let Some(target) = target.filter(|&t| t < cfg.section_order.len()) {
                        cfg.section_order.swap(idx, target);
                    }
                }
            }
            Action::StepLimit(kind, delta) => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    let (field, min, max) = match kind {
                        "pinned" => (&mut cfg.max_pinned_icons, 1usize, 24usize),
                        "favorites" => (&mut cfg.max_favorite_icons, 1usize, 16usize),
                        "recent" => (&mut cfg.max_recent_icons, 1usize, 16usize),
                        _ => return,
                    };
                    let next = (*field as i32 + delta).clamp(min as i32, max as i32) as usize;
                    *field = next;
                }
            }
            Action::ToggleSyncFavorites => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    cfg.sync_favorites_to_menu = !cfg.sync_favorites_to_menu;
                }
            }
            Action::TogglePreset(preset_id) => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    let all_ids: Vec<String> = self
                        .presets
                        .iter()
                        .map(|p| preset_id_from_name(&p.name))
                        .collect();
                    let mut next = if cfg.enabled_presets.is_empty() {
                        all_ids.clone()
                    } else {
                        cfg.enabled_presets.clone()
                    };
                    if let Some(pos) = next.iter().position(|id| id == &preset_id) {
                        if next.len() <= 1 {
                            self.notice = Notice::Hint(
                                "Keep at least one preset enabled or disable the Color Presets section.".into(),
                            );
                            return;
                        }
                        next.remove(pos);
                    } else {
                        next.push(preset_id);
                    }
                    // Empty vector means all presets are enabled.
                    if all_ids.iter().all(|id| next.contains(id)) {
                        cfg.enabled_presets.clear();
                    } else {
                        cfg.enabled_presets = next;
                    }
                }
            }
            Action::AllPresets => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    cfg.enabled_presets.clear();
                }
            }
            Action::ToggleFolderItem(kind) => {
                if let Some(cfg) = &mut self.menu_editor.draft {
                    match kind {
                        "restore" => cfg.include_restore_action = !cfg.include_restore_action,
                        "import" => cfg.include_import_action = !cfg.include_import_action,
                        "open" => cfg.include_open_app_action = !cfg.include_open_app_action,
                        _ => {}
                    }
                }
            }
            Action::PinIcon(id) => {
                if !self.menu_editor.pinned_ids.contains(&id) {
                    if self
                        .menu_editor
                        .icons
                        .iter()
                        .any(|i| i.id == id && !i.file_exists)
                    {
                        self.notice =
                            Notice::Warn("Cannot pin an icon whose file is missing.".into());
                        return;
                    }
                    self.menu_editor.pinned_ids.push(id);
                }
            }
            Action::UnpinIcon(id) => {
                self.menu_editor.pinned_ids.retain(|entry| entry != &id);
                if self
                    .menu_editor
                    .editing_pin
                    .as_ref()
                    .is_some_and(|(editing, _)| editing == &id)
                {
                    self.menu_editor.editing_pin = None;
                }
                if let Some(cfg) = &mut self.menu_editor.draft {
                    cfg.custom_pin_titles.remove(&id);
                }
            }
            Action::MovePin(idx, up) => {
                let target = if up {
                    idx.checked_sub(1)
                } else {
                    idx.checked_add(1)
                };
                if let Some(target) = target.filter(|&t| t < self.menu_editor.pinned_ids.len()) {
                    self.menu_editor.pinned_ids.swap(idx, target);
                }
            }
            Action::BeginRenamePin(id) => {
                let current = self
                    .menu_editor
                    .draft
                    .as_ref()
                    .and_then(|cfg| cfg.custom_pin_titles.get(&id).cloned())
                    .or_else(|| {
                        self.menu_editor
                            .icons
                            .iter()
                            .find(|i| i.id == id)
                            .map(|i| i.display_name.clone())
                    })
                    .unwrap_or_default();
                let field = cx.new(|cx| {
                    let mut input = TextInput::new("Custom menu label", &current, cx);
                    input.set_label("Custom menu label", cx);
                    input
                });
                let focus = field.clone();
                self.menu_editor.editing_pin = Some((id, field));
                window.on_next_frame(move |w, cx| {
                    gpui::Focusable::focus_handle(&focus, cx).focus(w, cx)
                });
            }
            Action::CommitRenamePin => {
                if let Some((id, field)) = self.menu_editor.editing_pin.take() {
                    let label = field
                        .read(cx)
                        .value()
                        .trim()
                        .chars()
                        .take(64)
                        .collect::<String>();
                    if let Some(cfg) = &mut self.menu_editor.draft {
                        if label.is_empty() {
                            cfg.custom_pin_titles.remove(&id);
                        } else {
                            cfg.custom_pin_titles.insert(id, label);
                        }
                    }
                }
            }
            Action::CancelRenamePin => {
                self.menu_editor.editing_pin = None;
            }
            Action::Save => {
                if let Some((id, field)) = self.menu_editor.editing_pin.take() {
                    let label = field
                        .read(cx)
                        .value()
                        .trim()
                        .chars()
                        .take(64)
                        .collect::<String>();
                    if let Some(cfg) = &mut self.menu_editor.draft {
                        if label.is_empty() {
                            cfg.custom_pin_titles.remove(&id);
                        } else {
                            cfg.custom_pin_titles.insert(id, label);
                        }
                    }
                }
                let Some(mut cfg) = self.menu_editor.draft.clone() else {
                    return;
                };
                if let Some(title_input) = &self.menu_editor.title_input {
                    cfg.menu_title = title_input.read(cx).value().trim().to_owned();
                }
                let next_pins = self.menu_editor.pinned_ids.clone();
                let prev_pins = self.menu_editor.original_pinned_ids.clone();
                let can_refresh = cfg!(all(windows, feature = "installed-shell"))
                    && self
                        .profile
                        .as_ref()
                        .is_some_and(launch_ui::Profile::explorer_available);
                self.run(
                    "Saving menu settings…",
                    false,
                    cx,
                    move |b| {
                        let saved = b.save_context_menu_config(&cfg)?;
                        for id in &prev_pins {
                            if !next_pins.contains(id) {
                                b.set_icon_pinned(id, false)?;
                            }
                        }
                        for id in &next_pins {
                            if !prev_pins.contains(id) {
                                b.set_icon_pinned(id, true)?;
                            }
                        }
                        b.reorder_pinned_icons(&next_pins)?;
                        if can_refresh
                            && let Ok(status) = b.explorer_status()
                        {
                            if status.permits(NativeExplorerAction::RefreshMenu) {
                                let updated = b.change_explorer_menu(
                                    &status,
                                    NativeExplorerAction::RefreshMenu,
                                )?;
                                return Ok((
                                    saved,
                                    Some(updated),
                                    "Menu settings saved and Windows Explorer refreshed.",
                                ));
                            }
                            return Ok((
                                saved,
                                Some(status),
                                "Menu settings saved. Enable or repair the Explorer menu to apply them.",
                            ));
                        }
                        Ok((saved, None, "Menu settings saved."))
                    },
                    |this, (_, status, msg), _| {
                        if let Some(status) = status {
                            this.explorer_status = Some(status);
                        }
                        this.menu_editor.close();
                        this.notice = Notice::Good(msg.into());
                    },
                );
            }
        }
    }
}
