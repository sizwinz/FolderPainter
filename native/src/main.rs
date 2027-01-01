#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(all(
    feature = "msi-rehearsal",
    any(feature = "installed-shell", feature = "personal-community-testing")
))]
compile_error!(
    "MSI rehearsal must be built separately from installed shells and personal previews."
);

mod community_gallery;
mod design_history;
mod emoji_picker;
mod gallery_browse;
mod glyph;
mod history_preview;
mod history_rows;
mod i18n;
mod input;
mod label;
mod launch;
mod launch_ui;
mod layer_assets;
mod layout;
mod legacy_ui;
mod library_admin;
mod menu_editor;
mod model;
mod pack_hub;
mod picture;
mod placement;
mod placement_ctl;
mod preferences;
mod preview;
mod sample;
mod saved_grid;
mod sticker_tools;
mod studio_commands;
mod studio_types;
mod symbols;
mod views;
mod window_chrome;
use studio_types::*;

use base64::Engine as _;
use emoji_picker::{EmojiPicker, EmojiPickerEvent};
use folderpainter_core::commands::context_menu::native::{
    NativeExplorerAction, NativeExplorerStatus,
};
use folderpainter_core::native_bridge::*;
use gpui::{
    Bounds, Context, Entity, FocusHandle, KeyBinding, PathPromptOptions, Pixels, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, prelude::*, px, size,
};
use gpui_platform::application;
use history_preview::Results;
use input::{InputEvent, TextInput};
use layer_assets::{AssetShape, LayerAssets};
use model::*;
use picture::{Picture, picture};
use placement::Placement;
use placement_ctl::CanvasDrag;
use preview::{Frame, Latest, Mode, Source};
use std::{path::PathBuf, time::Duration};
use views::Theme;

actions!(
    native,
    [
        Next,
        Previous,
        EscapeDialog,
        ChooseFolder,
        ShowHistory,
        ReviewPaint,
        OpenColors,
        OpenCreate,
        OpenLibrary,
        OpenCommunity,
        OpenSymbols,
        OpenSettings,
        UndoChange,
        RedoChange,
        FocusSearch
    ]
);

struct Studio {
    explorer_status: Option<NativeExplorerStatus>,
    explorer_review: Option<NativeExplorerAction>,
    menu_editor: menu_editor::MenuEditor,
    profile: Option<launch_ui::Profile>,
    focus: FocusHandle,
    library_grid_focus: FocusHandle,
    modal: Option<Modal>,
    cancel_focus: FocusHandle,
    confirm_focus: FocusHandle,
    review_toggle_focus: FocusHandle,
    drawer_focus: FocusHandle,
    library_modal_focus: FocusHandle,
    ui_scrolls: UiScrolls,
    return_focus: Option<FocusHandle>,
    bridge: Option<NativeBridge>,
    active: Option<NativeBridge>,
    settings: LibrarySettings,
    history: Option<UndoStateInfo>,
    results: Option<Results>,
    history_cards: history_preview::Cards,
    reported: Option<(Notice, String)>,
    selection_page: Option<usize>,
    page: Page,
    layer: Layer,
    emoji_picker: Option<Entity<EmojiPicker>>,
    emoji_focus: FocusHandle,
    placement_focus: FocusHandle,
    canvas_drag: Option<CanvasDrag>,
    placement_undo: Option<(Layer, Option<usize>, Placement)>,
    active_sticker: Option<usize>,
    layer_assets: LayerAssets,
    removed_layer: Option<sticker_tools::RemovedLayer>,
    large_canvas: bool,
    compact_grid_details: bool,
    placement_edit: Option<Channel>,
    placement_field: Entity<TextInput>,
    showing_before: bool,
    presets: Vec<PresetColor>,
    swatches: Vec<Picture>,
    windows_accent: Option<PresetColor>,
    windows_accent_swatch: Option<Picture>,
    using_windows_accent: bool,
    default_icon: Picture,
    logo: Picture,
    design: DesignOptions,
    edit_origin: Option<SavedDesignRevision>,
    choice: Choice,
    preview: Option<Picture>,
    preview_updates: Latest,
    preview_problem: Option<String>,
    preview_job: Option<Task<()>>,
    hex: Entity<TextInput>,
    hex_error: Option<String>,
    gradient_hex: Entity<TextInput>,
    gradient_hex_error: Option<String>,
    gradient_stop: usize,
    design_history: design_history::DesignHistory,
    last_saved_icon_id: Option<String>,
    download_progress: Option<(usize, usize)>,
    library_menu: Option<LibraryPopover>,
    badge: Entity<TextInput>,
    badge_hex: Entity<TextInput>,
    badge_hex_error: bool,
    search: Entity<TextInput>,
    symbol_query: Entity<TextInput>,
    gallery_query: Entity<TextInput>,
    gallery: gallery_browse::Gallery,
    community: community_gallery::CommunityGallery,
    #[cfg(feature = "personal-community-testing")]
    personal_community: views::personal_community::State,
    symbols: symbols::Symbols,
    target: Option<Target>,
    portable: bool,
    prior: Option<Picture>,
    sample: sample::Sample,
    library: Library,
    library_admin: library_admin::LibraryAdmin,
    packs: Packs,
    pack_hub: pack_hub::PackHub,
    notice: Notice,
    busy: Option<&'static str>,
    can_cancel: bool,
    available_update: Option<folderpainter_core::updater::AvailableUpdate>,
    update_state: views::about::UpdateState,
    update_checked_startup: bool,
    settings_tab: SettingsTab,
    lang_menu_open: bool,
    context_menu: Option<(gpui::Point<Pixels>, ContextMenu)>,
    viewport: (f32, f32),
    left_pane_width: f32,
    right_pane_width: f32,
    splitter_drag: Option<SplitterDrag>,
    theme: Theme,
    window_chrome: Option<(bool, bool, u32, u32)>,
    slider: Option<SliderDrag>,
}

impl Studio {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        profile: Option<launch_ui::Profile>,
    ) -> Self {
        let viewport = window.viewport_size();
        let vp = (f32::from(viewport.width), f32::from(viewport.height));
        let symbol_grid = layout::SymbolGrid::for_viewport(vp.0, vp.1);
        let community_grid = layout::CommunityGrid::for_viewport(vp.0, vp.1);
        cx.observe_window_bounds(window, |this, w, cx| {
            let viewport = w.viewport_size();
            let vp = (f32::from(viewport.width), f32::from(viewport.height));
            this.viewport = vp;
            this.sync_grid_layout(cx);
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let presets = NativeBridge::presets();
        let base = presets
            .iter()
            .find(|p| p.name == "Cobalt Blue")
            .unwrap_or(&presets[0])
            .clone();
        let mut design = DesignOptions::default();
        tint(&mut design, &base);
        let hex = cx.new(|cx| TextInput::new("#1E88E5", &base.hex, cx));
        hex.update(cx, |input, cx| input.set_label("Folder color hex", cx));
        let gradient_hex = cx.new(|cx| TextInput::new("#1E88E5", &base.hex, cx));
        gradient_hex.update(cx, |input, cx| input.set_label("Gradient stop hex", cx));
        cx.subscribe(
            &gradient_hex,
            |this, _, event: &InputEvent, cx| match event {
                InputEvent::Submitted if this.busy.is_none() => {
                    this.commit_gradient_hex(cx);
                }
                InputEvent::Changed if this.busy.is_none() && this.modal.is_none() => {
                    this.try_apply_gradient_hex(cx);
                }
                _ => {}
            },
        )
        .detach();
        let badge = cx.new(|cx| TextInput::new("Text or emoji", "", cx));
        let badge_hex = cx.new(|cx| TextInput::new("e.g. #FACC15", label::DEFAULT_FILL, cx));
        badge_hex.update(cx, |input, cx| input.set_label("Text color hex", cx));
        cx.subscribe(&badge_hex, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Submitted if this.busy.is_none() && this.modal.is_none() => {
                this.commit_badge_color(cx);
            }
            InputEvent::Changed if this.badge_hex_error => {
                this.badge_hex_error = false;
                cx.notify();
            }
            _ => {}
        })
        .detach();
        let search = cx.new(|cx| TextInput::new("Search your icons", "", cx));
        let placement_field = cx.new(|cx| TextInput::new("Exact value", "", cx));
        cx.subscribe(&placement_field, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.commit_placement_value(cx);
            }
        })
        .detach();
        cx.observe_window_activation(window, |this, w, cx| {
            if w.is_window_active() {
                this.refresh_windows_accent(cx);
            } else {
                this.finish_canvas_drag(false, w, cx);
                this.slider = None;
                this.splitter_drag = None;
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, w, cx| {
            this.finish_canvas_drag(false, w, cx);
            this.slider = None;
            this.splitter_drag = None;
        })
        .detach();
        let gallery_query = cx.new(|cx| TextInput::new("Search finished folder icons", "", cx));
        gallery_query.update(cx, |input, cx| input.set_label("Search Folder Gallery", cx));
        cx.subscribe(&gallery_query, |this, _, event: &InputEvent, cx| {
            if this.page == Page::Gallery {
                this.search_gallery(0, matches!(event, InputEvent::Changed), cx);
            }
        })
        .detach();
        let symbol_query = cx.new(|cx| TextInput::new("Search symbols, e.g. camera", "", cx));
        cx.subscribe(&symbol_query, |this, _, event: &InputEvent, cx| {
            if this.page == Page::Packs && this.symbols.section == symbols::Section::Symbols {
                this.search_symbols(matches!(event, InputEvent::Changed), cx);
            }
        })
        .detach();
        cx.subscribe(&hex, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Submitted if this.busy.is_none() => {
                this.commit_hex(cx);
            }
            InputEvent::Changed if this.busy.is_none() && this.modal.is_none() => {
                this.try_apply_hex(cx);
            }
            _ => {}
        })
        .detach();
        cx.subscribe(&badge, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Changed) && this.page == Page::Create {
                this.choose_design(cx);
            }
        })
        .detach();
        cx.subscribe(&search, |this, _, _: &InputEvent, cx| {
            this.library_admin.selection_anchor = None;
            this.library
                .scroll
                .scroll_to_item_strict(0, gpui::ScrollStrategy::Top);
            cx.notify();
        })
        .detach();
        let entity = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            entity
                .update(cx, |this, cx| {
                    if this.busy.is_some() {
                        this.notice = Notice::Hint(
                            "Wait for this operation to finish before closing.".into(),
                        );
                        cx.notify();
                        false
                    } else {
                        true
                    }
                })
                .unwrap_or(true)
        });
        let mut this = Self {
            profile,
            focus,
            library_grid_focus: cx.focus_handle(),
            modal: None,
            cancel_focus: cx.focus_handle(),
            confirm_focus: cx.focus_handle(),
            review_toggle_focus: cx.focus_handle(),
            drawer_focus: cx.focus_handle(),
            library_modal_focus: cx.focus_handle(),
            ui_scrolls: UiScrolls::default(),
            return_focus: None,
            explorer_status: None,
            explorer_review: None,
            menu_editor: menu_editor::MenuEditor::default(),
            bridge: None,
            active: None,
            settings: LibrarySettings::default(),
            history: None,
            results: None,
            history_cards: history_preview::Cards::default(),
            reported: None,
            selection_page: None,
            presets,
            swatches: vec![],
            windows_accent: None,
            windows_accent_swatch: None,
            using_windows_accent: false,
            page: Page::Colors,
            layer: Layer::Color,
            emoji_picker: None,
            emoji_focus: cx.focus_handle(),
            placement_focus: cx.focus_handle(),
            canvas_drag: None,
            placement_undo: None,
            active_sticker: None,
            layer_assets: LayerAssets::default(),
            removed_layer: None,
            large_canvas: false,
            compact_grid_details: false,
            placement_edit: None,
            placement_field,
            showing_before: false,
            default_icon: picture(
                include_bytes!("../../src-tauri/assets/windows_default_folder.png").to_vec(),
            ),
            logo: picture(include_bytes!("../../src-tauri/icons/64x64.png").to_vec()),
            design,
            edit_origin: None,
            choice: Choice::Color(base),
            preview: None,
            preview_updates: Latest::default(),
            preview_problem: None,
            preview_job: None,
            hex,
            hex_error: None,
            gradient_hex,
            gradient_hex_error: None,
            gradient_stop: 0,
            design_history: design_history::DesignHistory::default(),
            last_saved_icon_id: None,
            download_progress: None,
            library_menu: None,
            badge,
            badge_hex,
            badge_hex_error: false,
            search,
            symbol_query,
            gallery_query,
            gallery: gallery_browse::Gallery::default(),
            community: community_gallery::CommunityGallery::new(cx, community_grid),
            #[cfg(feature = "personal-community-testing")]
            personal_community: Default::default(),
            symbols: symbols::Symbols::for_grid(symbol_grid),
            target: None,
            portable: true,
            prior: None,
            sample: sample::Sample::default(),
            library: Library::default(),
            library_admin: library_admin::LibraryAdmin::default(),
            packs: Packs::default(),
            pack_hub: pack_hub::PackHub::default(),
            notice: Notice::Quiet,
            busy: None,
            can_cancel: false,
            available_update: None,
            update_state: views::about::UpdateState::default(),
            update_checked_startup: false,
            settings_tab: SettingsTab::General,
            lang_menu_open: false,
            context_menu: None,
            viewport: vp,
            left_pane_width: layout::DEFAULT_LEFT,
            right_pane_width: layout::DEFAULT_RIGHT,
            splitter_drag: None,
            theme: Theme::new(false, false),
            window_chrome: None,
            slider: None,
        };
        this.refresh_preview(cx);
        this.open(cx);
        this
    }

    fn thumb_size(&self) -> saved_grid::ThumbSize {
        saved_grid::ThumbSize::from_setting(&self.settings.thumbnail_size)
    }

    fn is_portable_app(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(launch_ui::Profile::is_portable)
    }

    fn center_pane_width(&self, width: f32, height: f32) -> f32 {
        if layout::compact(width, height) {
            (width - 60.).max(200.)
        } else {
            let (left, right) =
                layout::resolve_split(width - 16., self.left_pane_width, self.right_pane_width);
            (width - 16. - left - right - layout::SPLITTER_WIDTH * 2. - 56.).max(240.)
        }
    }

    fn sync_grid_layout(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.viewport;
        let compact = layout::compact(w, h);
        let center = self.center_pane_width(w, h);
        self.resize_community(
            layout::CommunityGrid::for_center_width(center, h, compact, self.thumb_size()),
            cx,
        );
        self.resize_symbols(layout::SymbolGrid::for_center_width(center, h, compact), cx);
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        // A smoke window has no profile. Retry can only reuse the originally
        // approved context, never promote a preview or redirect user storage.
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let restore_workspace = profile.restores_workspace();
        self.busy = Some("Opening your library…");
        let job = cx.background_spawn(async move {
            let b = profile.open()?;
            let s = b.settings()?;
            let history = b.history()?;
            Ok::<_, String>((b, s, history))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok((b, s, history)) => {
                        let initial_page = preferences::initial_page(
                            &s,
                            restore_workspace,
                            !history.interrupted_operations.is_empty(),
                        );
                        this.bridge = Some(b);
                        this.portable = s.default_copy_icon_to_folder;
                        this.settings = s;
                        this.sync_grid_layout(cx);
                        if initial_page == Some(Page::History) {
                            this.notice = Notice::Warn(
                                "A change was interrupted. Review it in History before painting."
                                    .into(),
                            );
                            this.page = Page::History;
                        } else if let Some(message) = history.storage_warning.clone() {
                            this.notice = Notice::Warn(message);
                        }
                        this.history = Some(history);
                        if this.page == Page::History {
                            this.load_history_cards(0, cx);
                        }
                        if let Some(page) = initial_page
                            && page != this.page
                        {
                            this.go(page, cx);
                        }
                        this.refresh_installed_packs_quiet(cx);
                        this.auto_check_updates(cx);
                    }
                    Err(e) => {
                        this.notice = Notice::Warn(format!("Couldn't open your library: {e}"))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        let colors = self.presets.clone();
        let job = cx.background_spawn(async move {
            colors
                .iter()
                .map(|p| NativeBridge::preview(p).map(picture))
                .collect::<Result<Vec<_>, _>>()
        });
        cx.spawn(async move |this, cx| {
            if let Ok(swatches) = job.await {
                this.update(cx, |this, cx| {
                    this.swatches = swatches;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        self.refresh_windows_accent(cx);
    }

    fn refresh_windows_accent(&mut self, cx: &mut Context<Self>) {
        let Some(accent) = folderpainter_core::native_bridge::system_accent::read_system_accent()
        else {
            return;
        };
        let prev_hex = self.windows_accent.as_ref().map(|p| p.hex.clone());
        let changed = prev_hex.as_deref() != Some(accent.hex.as_str());
        if !changed && self.windows_accent_swatch.is_some() {
            return;
        }
        self.windows_accent = Some(accent.clone());
        let preview_color = accent.clone();
        let expected_hex = accent.hex.clone();
        let job =
            cx.background_spawn(async move { NativeBridge::preview(&preview_color).map(picture) });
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
        if changed
            && self.using_windows_accent
            && self.design.gradient.is_none()
            && self.modal.is_none()
            && self.busy.is_none()
        {
            let should_sync_choice = self.page == Page::Create
                || matches!(self.choice, Choice::Color(_))
                || matches!(&self.choice, Choice::Symbol(s) if prev_hex.as_deref() == Some(s.color.hex.as_str()));
            if should_sync_choice {
                self.apply_windows_accent(accent, cx);
            }
        }
    }

    fn apply_windows_accent(&mut self, accent: PresetColor, cx: &mut Context<Self>) {
        self.using_windows_accent = true;
        self.design.gradient = None;
        self.gradient_stop = 0;
        tint(&mut self.design, &accent);
        self.hex
            .update(cx, |input, cx| input.set_value(&accent.hex, cx));
        self.hex_error = None;
        if self.page == Page::Create {
            self.choose_design(cx);
        } else if self.page == Page::Packs
            && let Choice::Symbol(s) = &mut self.choice
        {
            s.color = accent;
            self.refresh_preview(cx);
        } else {
            self.choice = Choice::Color(accent);
            self.refresh_preview(cx);
        }
    }

    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        cancel: bool,
        cx: &mut Context<Self>,
        job: impl FnOnce(NativeBridge) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(b) = self.active.clone().or_else(|| self.bridge.clone()) else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label);
        self.can_cancel = cancel;
        self.slider = None;
        self.active = Some(b.clone());
        let task = cx.background_spawn(async move { job(b) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.can_cancel = false;
                this.active = None;
                match result {
                    Ok(v) => done(this, v, cx),
                    Err(e) => this.notice = Notice::Warn(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn run_library_job<T: Send + 'static>(
        &mut self,
        label: &'static str,
        cx: &mut Context<Self>,
        job: impl FnOnce(NativeBridge) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(bridge) = self.bridge.as_ref().filter(|_| self.busy.is_none()) else {
            return;
        };
        self.active = Some(bridge.for_library_job());
        self.run(label, true, cx, job, done);
    }

    fn refresh_preview(&mut self, cx: &mut Context<Self>) {
        self.request_preview(Source::Selection, Mode::Replace, cx);
    }

    fn preview_ready(&self) -> bool {
        self.preview.is_some()
            && self.browse_selection_ready()
            && (self.page != Page::Packs || self.pack_hub.overview())
            && (self.page != Page::Library || !self.library_admin.management_active())
            && !self.preview_updates.waiting()
            && self.preview_problem.is_none()
            && self.canvas_drag.is_none()
            && self.placement_edit.is_none()
    }

    fn request_preview(&mut self, source: Source, mode: Mode, cx: &mut Context<Self>) {
        self.showing_before = false;
        self.preview_updates.submit(source, mode);
        cx.notify(); // Every input updates its slider and numeric value immediately.
        if self.preview_job.is_some() {
            return;
        }
        self.preview_job = Some(cx.spawn(async move |this, cx| {
            let mut label_cache: Option<LabelRaster> = None;
            loop {
                let Ok(Some((request, mut choice))) = this.update(cx, |this, cx| {
                    let request = this.preview_updates.next();
                    if request.is_none() {
                        this.preview_job = None;
                        return None;
                    }
                    let request = request?;
                    let choice = match request.source {
                        Source::Selection => this.choice.clone(),
                        Source::Draft => Choice::Design(
                            Box::new(this.design.clone()),
                            this.badge.read(cx).value().trim().to_owned(),
                        ),
                    };
                    Some((request, choice))
                }) else {
                    return;
                };
                let (result, returned_cache) = cx
                    .background_spawn(async move {
                        let result = (|| -> Result<_, String> {
                            let mut text_shape = None;
                            if let Choice::Design(options, text) = &mut choice
                                && !text.trim().is_empty()
                            {
                                let fill = options.text_color_hex.as_deref().unwrap_or(label::DEFAULT_FILL);
                                if label_cache.as_ref().is_none_or(|previous| previous.text != *text || previous.fill != fill) {
                                    let png = label::render_label(text, fill)?;
                                    let shape = AssetShape::from_url(&png)?;
                                    label_cache = Some(LabelRaster {
                                        text: text.clone(), fill: fill.to_owned(), png, shape,
                                    });
                                }
                                if let Some(raster) = &label_cache {
                                    options.text_overlay_data_url = Some(raster.png.clone());
                                    text_shape = Some(raster.shape);
                                }
                            }
                            let pixels = choice.pixels()?;
                            let empty = matches!(&choice, Choice::Design(..))
                                && !pixels.pixels().any(|p| p[3] != 0);
                            let surface = Picture::rgba(pixels);
                            Ok((choice, surface, text_shape, empty))
                        })();
                        (result, label_cache)
                    })
                    .await;
                label_cache = returned_cache;
                let more = this
                    .update(cx, |this, cx| {
                        let disposition = this.preview_updates.finish(request);
                        let waiting = this.preview_updates.waiting();
                        if disposition == Frame::Latest || !waiting {
                            this.preview_job = None;
                            // Clear only the warning issued by the previous preview.
                            if let Some(previous) = this.preview_problem.take()
                                && this.notice == Notice::Warn(previous)
                            {
                                this.notice = Notice::Quiet;
                            }
                        }
                        match (disposition, result) {
                            (Frame::Latest, Ok((choice, frame, shape, empty))) => {
                                if let Choice::Design(d, text) = &choice
                                    && (!text.is_empty() || d.text_overlay_data_url.is_none())
                                {
                                    this.layer_assets.label = shape;
                                }
                                this.choice = choice;
                                this.preview = Some(frame);
                                if empty {
                                    let message = "Nothing is visible. Move a layer back onto the canvas or start over.".to_string();
                                    this.preview_problem = Some(message.clone());
                                    this.notice = Notice::Warn(message);
                                }
                            }
                            (Frame::Progress, Ok((_, frame, _, _))) => {
                                // Intermediate frames are visible but never actionable.
                                this.preview = Some(frame);
                            }
                            (Frame::Latest, Err(err)) => {
                                this.preview_problem = Some(err.clone());
                                this.notice = Notice::Warn(err);
                            }
                            _ => {}
                        }
                        cx.notify();
                        this.preview_updates.waiting()
                    })
                    .unwrap_or(false);
                if !more {
                    return;
                }
            }
        }));
    }

    fn choose_design(&mut self, cx: &mut Context<Self>) {
        self.request_preview(Source::Draft, Mode::Replace, cx);
    }

    fn edit(
        &mut self,
        raw: String,
        saved: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use folderpainter_core::native_bridge::legacy_design as older;

        enum EditSource {
            Local(
                Box<(DesignOptions, LayerAssets, Option<SavedDesignRevision>)>,
                String,
            ),
            Catalog(Box<Symbol>),
            Artwork(Box<gallery::GalleryItem>),
            Legacy(Box<legacy_ui::LegacyReview>),
        }

        let Some(bridge) = self.bridge.clone().filter(|_| self.busy.is_none()) else {
            return;
        };
        let prior = self.prior.clone();
        let folder = self
            .target
            .as_ref()
            .map(|t| (t.name(), t.saved_source.clone()));
        self.busy = Some("Opening editable layers…");
        self.slider = None;
        let job = cx.background_spawn(async move {
            let (raw, revision) = if let Some((id, _)) = &saved {
                bridge.open_saved_design(id)?
            } else {
                (raw, None)
            };
            if let Some(item) = bridge.gallery_saved_selection(&raw)? {
                return Ok(EditSource::Artwork(Box::new(item)));
            }
            if let Some((icon, color, ink)) = catalog::saved_selection(&raw)? {
                return Ok(EditSource::Catalog(Box::new(Symbol { icon, color, ink })));
            }
            match older::assess_legacy_design(&raw, None) {
                Ok(assessment) => {
                    let review = if let Some((id, name)) = saved {
                        match bridge.review_legacy_saved_design(&id, None) {
                            Ok(result) => legacy_ui::LegacyReview::prepared(name, result)?,
                            Err(error) => legacy_ui::LegacyReview::view_only(
                                name,
                                None,
                                assessment,
                                Some(error.to_string()),
                            ),
                        }
                    } else {
                        let (name, source) =
                            folder.unwrap_or_else(|| ("Current folder".into(), None));
                        let reviewed = source.map(|source| {
                            bridge.review_tracked_legacy_saved_design(
                                &source.id,
                                &raw,
                                &source.ico_sha256,
                                None,
                            )
                        });
                        match reviewed {
                            Some(Ok(result)) => legacy_ui::LegacyReview::prepared(name, result)?,
                            Some(Err(error)) => legacy_ui::LegacyReview::view_only(
                                name,
                                prior,
                                assessment,
                                Some(error.to_string()),
                            ),
                            None => {
                                legacy_ui::LegacyReview::view_only(name, prior, assessment, None)
                            }
                        }
                    };
                    return Ok(EditSource::Legacy(Box::new(review)));
                }
                Err(older::LegacyReviewError::UnsupportedDocument) => {}
                Err(error) => return Err(error.to_string()),
            }
            let (design, assets) = legacy_ui::editable_layers(NativeBridge::load_design(&raw)?)?;
            Ok(EditSource::Local(
                Box::new((design, assets, revision)),
                NativeBridge::badge_text(&raw).unwrap_or_default(),
            ))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(EditSource::Artwork(item)) => this.show_gallery_item(*item, cx),
                    Ok(EditSource::Catalog(symbol)) => this.show_symbol(*symbol, cx),
                    Ok(EditSource::Legacy(review)) => {
                        this.open_modal(Modal::Legacy(review), window, cx);
                    }
                    Ok(EditSource::Local(draft, text)) => {
                        let (design, assets, origin) = *draft;
                        this.open_editor_draft(design, assets, origin, &text, cx);
                    }
                    Err(error) => this.notice = Notice::Warn(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn capture_design_snapshot(&mut self, cx: &Context<Self>) -> design_history::DesignSnapshot {
        let badge = self.badge.read(cx).value().to_owned();
        self.design_history.capture(
            &self.design,
            &badge,
            self.active_sticker,
            self.layer,
            self.layer_assets.clone(),
            self.edit_origin.clone(),
        )
    }

    fn commit_design_gesture(&mut self, cx: &Context<Self>) {
        let badge = self.badge.read(cx).value();
        self.design_history.commit_gesture_state(
            &self.design,
            badge,
            self.active_sticker,
            self.layer,
            self.edit_origin.as_ref(),
        );
    }

    fn push_design_snapshot(&mut self, cx: &Context<Self>) {
        if self.page == Page::Create {
            let snap = self.capture_design_snapshot(cx);
            self.design_history.push(snap);
        }
    }

    fn apply_design_snapshot(
        &mut self,
        snap: design_history::DesignSnapshot,
        cx: &mut Context<Self>,
    ) {
        let (design, badge, active_sticker, layer, layer_assets, edit_origin) = snap.take_parts();
        self.design = design;
        self.active_sticker = active_sticker;
        self.layer = layer;
        self.layer_assets = layer_assets;
        self.edit_origin = edit_origin;
        self.hex_error = None;
        self.gradient_hex_error = None;
        self.placement_edit = None;
        self.emoji_picker = None;
        self.badge.update(cx, |i, cx| i.set_value(&badge, cx));
        self.sync_badge_color(cx);
        self.sync_hex(cx);
        self.sync_gradient_hex(cx);
        self.choose_design(cx);
    }

    fn preview_base_design(&mut self, cx: &mut Context<Self>) {
        let base = DesignOptions {
            hue: self.design.hue,
            saturation: self.design.saturation,
            lightness: self.design.lightness,
            gradient: self.design.gradient.clone(),
            show_base: true,
            ..Default::default()
        };
        self.choice = Choice::Design(Box::new(base), String::new());
        self.refresh_preview(cx);
    }

    fn save_settings_quiet(
        &mut self,
        next: LibrarySettings,
        prev: LibrarySettings,
        cx: &mut Context<Self>,
    ) {
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let sync_permanent = next.default_copy_icon_to_folder != prev.default_copy_icon_to_folder;
        let resize_thumb = next.thumbnail_size != prev.thumbnail_size;
        let refresh_png = next.offline_png_dir != prev.offline_png_dir;
        let toggled_offline =
            next.disable_all_online_providers != prev.disable_all_online_providers;
        if sync_permanent {
            self.portable = next.default_copy_icon_to_folder;
        }
        let went_online = toggled_offline && !next.disable_all_online_providers;
        self.settings = next.clone();
        if resize_thumb {
            self.sync_grid_layout(cx);
        }
        if went_online && self.page == Page::Community {
            self.open_community(cx);
        }
        if went_online {
            self.auto_check_updates(cx);
        }
        cx.notify();
        let job = cx.background_spawn(async move {
            bridge.save_settings(&next)?;
            Ok::<_, String>(())
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(err) = result {
                    if sync_permanent {
                        this.portable = prev.default_copy_icon_to_folder;
                    }
                    this.settings = prev;
                    if resize_thumb {
                        this.sync_grid_layout(cx);
                    }
                    this.notice = Notice::Warn(format!("Couldn't save preference: {err}"));
                    cx.notify();
                } else if refresh_png {
                    this.refresh_offline_stats(cx);
                }
            });
        })
        .detach();
    }

    fn decode_library_preview_async(&mut self, key: String, url: String, cx: &mut Context<Self>) {
        if self.library.previews.contains_key(&key)
            || !self.library.loading_previews.insert(key.clone())
        {
            return;
        }
        let job = cx.background_spawn(async move { from_url(&url) });
        cx.spawn(async move |this, cx| {
            let decoded = job.await;
            let _ = this.update(cx, |this, cx| {
                this.library.loading_previews.remove(&key);
                this.library.previews.insert(key, decoded);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_editor_draft(
        &mut self,
        mut design: DesignOptions,
        assets: LayerAssets,
        origin: Option<SavedDesignRevision>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        if !text.is_empty() {
            design.text_overlay_data_url = None;
        }
        self.active_sticker = design
            .sticker_layers
            .as_deref()
            .and_then(|layers| layers.len().checked_sub(1));
        self.layer = if !text.is_empty() || design.text_overlay_data_url.is_some() {
            Layer::Label
        } else if self.active_sticker.is_some() {
            Layer::Sticker
        } else if design.custom_cover_data_url.is_some() {
            Layer::Photo
        } else {
            Layer::Color
        };
        self.design = design;
        self.edit_origin = origin;
        self.layer_assets = assets;
        self.removed_layer = None;
        self.placement_undo = None;
        self.placement_edit = None;
        self.design_history.clear();
        self.emoji_picker = None;
        self.page = Page::Create;
        self.badge.update(cx, |input, cx| input.set_value(text, cx));
        self.sync_badge_color(cx);
        self.sync_hex(cx);
        self.gradient_stop = 0;
        self.sync_gradient_hex(cx);
        self.choose_design(cx);
        self.notice = Notice::Hint(if self.edit_origin.is_some() {
            "Editing a saved design. Updating it won’t change folders already painted.".into()
        } else {
            "Editing a copy. Save it to My Icons or paint to apply it.".into()
        });
    }

    fn label_is_artwork(&self, cx: &Context<Self>) -> bool {
        self.badge.read(cx).value().is_empty() && self.design.text_overlay_data_url.is_some()
    }

    fn label_fill(&self) -> &str {
        self.design
            .text_color_hex
            .as_deref()
            .unwrap_or(label::DEFAULT_FILL)
    }

    fn sync_badge_color(&mut self, cx: &mut Context<Self>) {
        self.badge_hex_error = false;
        let fill = self.label_fill().to_owned();
        self.badge_hex
            .update(cx, |field, cx| field.set_value(&fill, cx));
    }

    fn change_badge_color(&mut self, raw: &str, cx: &mut Context<Self>) {
        if self.page != Page::Create || self.layer != Layer::Label || self.label_is_artwork(cx) {
            return;
        }
        match NativeBridge::normalize_text_color(raw) {
            Ok(fill) => {
                let changed = fill != self.label_fill();
                self.design.text_color_hex = Some(fill);
                self.sync_badge_color(cx);
                if changed {
                    self.choose_design(cx);
                }
            }
            Err(_) => self.badge_hex_error = true,
        }
        cx.notify();
    }

    fn commit_badge_color(&mut self, cx: &mut Context<Self>) {
        let input = self.badge_hex.read(cx).value().to_owned();
        self.change_badge_color(&input, cx);
    }

    fn sync_gradient_hex(&self, cx: &mut Context<Self>) {
        if let Some(hex) = self
            .design
            .gradient
            .as_ref()
            .and_then(|g| g.stops.get(self.gradient_stop))
            .map(|s| s.color_hex.clone())
        {
            self.gradient_hex.update(cx, |i, cx| i.set_value(&hex, cx));
        }
    }
    fn try_apply_gradient_hex(&mut self, cx: &mut Context<Self>) {
        let raw = self.gradient_hex.read(cx).value().trim().to_owned();
        if from_hex(&raw).is_ok() {
            self.gradient_hex_error = None;
            if let Some(g) = &mut self.design.gradient
                && let Some(stop) = g.stops.get_mut(self.gradient_stop)
            {
                let clean = raw.strip_prefix('#').unwrap_or(&raw).to_ascii_uppercase();
                stop.color_hex = format!("#{clean}");
                if self.page == Page::Create {
                    self.choose_design(cx);
                } else {
                    self.preview_base_design(cx);
                }
            }
        } else if self.gradient_hex_error.is_some() {
            self.gradient_hex_error = None;
            cx.notify();
        }
    }
    fn commit_gradient_hex(&mut self, cx: &mut Context<Self>) {
        let raw = self.gradient_hex.read(cx).value().trim().to_owned();
        match from_hex(&raw) {
            Ok(_) => {
                self.push_design_snapshot(cx);
                self.gradient_hex_error = None;
                if let Some(g) = &mut self.design.gradient
                    && let Some(stop) = g.stops.get_mut(self.gradient_stop)
                {
                    let clean = raw.strip_prefix('#').unwrap_or(&raw).to_ascii_uppercase();
                    stop.color_hex = format!("#{clean}");
                }
                self.sync_gradient_hex(cx);
                if self.page == Page::Create {
                    self.choose_design(cx);
                } else {
                    self.preview_base_design(cx);
                }
            }
            Err(e) => {
                self.gradient_hex_error = Some(e);
                cx.notify();
            }
        }
    }
    fn sync_hex(&self, cx: &mut Context<Self>) {
        let hex = self.committed_color().hex;
        self.hex.update(cx, |i, cx| i.set_value(&hex, cx));
    }
    fn committed_color(&self) -> PresetColor {
        if self.using_windows_accent
            && let Some(accent) = &self.windows_accent
            && (accent.hue, accent.saturation, accent.lightness)
                == (
                    self.design.hue,
                    self.design.saturation,
                    self.design.lightness,
                )
        {
            return accent.clone();
        }
        // Named presets use rounded HSL. Keep their published color code
        // consistent across the palette, editable field and Layers list.
        self.presets
            .iter()
            .find(|p| {
                (p.hue, p.saturation, p.lightness)
                    == (
                        self.design.hue,
                        self.design.saturation,
                        self.design.lightness,
                    )
            })
            .cloned()
            .unwrap_or_else(|| color_for(&self.design))
    }
    fn try_apply_hex(&mut self, cx: &mut Context<Self>) {
        if let Ok(c) = from_hex(self.hex.read(cx).value()) {
            self.using_windows_accent = false;
            self.hex_error = None;
            self.design.gradient = None;
            self.design.hue = c.h * 360.;
            self.design.saturation = c.s;
            self.design.lightness = c.l;
            if self.page == Page::Create {
                self.choose_design(cx);
            } else {
                self.choice = Choice::Color(self.committed_color());
                self.refresh_preview(cx);
            }
        } else if self.hex_error.is_some() {
            self.hex_error = None;
            cx.notify();
        }
    }
    fn commit_hex(&mut self, cx: &mut Context<Self>) {
        match from_hex(self.hex.read(cx).value()) {
            Ok(c) => {
                self.push_design_snapshot(cx);
                self.using_windows_accent = false;
                self.hex_error = None;
                self.design.gradient = None;
                self.design.hue = c.h * 360.;
                self.design.saturation = c.s;
                self.design.lightness = c.l;
                self.customize(cx);
            }
            Err(e) => {
                self.hex_error = Some(e);
                cx.notify();
            }
        }
    }
    fn customize(&mut self, cx: &mut Context<Self>) {
        self.sync_hex(cx);
        if self.page == Page::Create {
            self.choose_design(cx);
        } else {
            self.choice = Choice::Color(self.committed_color());
            self.refresh_preview(cx);
        }
    }
    fn set_channel(&mut self, ch: Channel, value: i32, cx: &mut Context<Self>) {
        let value = ch.clamp(value) as f32;
        self.set_exact_channel(ch, value, cx);
    }

    fn set_exact_channel(&mut self, ch: Channel, value: f32, cx: &mut Context<Self>) {
        if self.busy.is_some()
            || self.modal.is_some()
            || self.canvas_drag.is_some()
            || self.channel_value(ch) == value
        {
            return;
        }
        let before = if self.page == Page::Create && ch.is_placement() {
            self.active_placement(self.layer)
        } else {
            None
        };
        if ch.is_gradient() {
            let Some(g) = &mut self.design.gradient else {
                return;
            };
            ch.write_gradient(g, self.gradient_stop, value);
        } else if ch.is_sticker() {
            let Some(sticker) = self.sticker_mut() else {
                return;
            };
            ch.write_sticker(sticker, value);
        } else {
            ch.write_exact(&mut self.design, value);
        }
        if let Some(previous) = before
            && self.active_placement(self.layer) != Some(previous)
        {
            self.placement_undo = Some((self.layer, self.placement_sticker(self.layer), previous));
        }
        if matches!(ch, Channel::Hue | Channel::Saturation | Channel::Lightness) {
            self.using_windows_accent = false;
            self.sync_hex(cx);
        }
        if self.page == Page::Create {
            self.request_preview(Source::Draft, Mode::Adjust, cx);
        } else if self.design.gradient.is_some() {
            self.preview_base_design(cx);
        } else {
            self.choice = Choice::Color(self.committed_color());
            self.request_preview(Source::Selection, Mode::Adjust, cx);
        }
    }

    fn edit_placement_value(&mut self, ch: Channel, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Create || !ch.is_placement() {
            return;
        }
        self.placement_edit = Some(ch);
        let value = self.channel_value(ch).to_string();
        self.placement_field.update(cx, |field, cx| {
            field.set_label(format!("{} in {}", ch.label(), ch.unit()), cx);
            field.set_value(&value, cx);
        });
        let handle = self.placement_field.clone();
        window.on_next_frame(move |window, cx| {
            let focus = gpui::Focusable::focus_handle(&handle, cx);
            focus.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_placement_value(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.modal.is_some() || self.page != Page::Create {
            return;
        }
        let Some(channel) = self.placement_edit else {
            return;
        };
        let text = self.placement_field.read(cx).value();
        match channel.parse_exact(text) {
            Ok(value) => {
                self.placement_edit = None;
                self.set_exact_channel(channel, value, cx);
                cx.notify();
            }
            Err(e) => {
                self.notice = Notice::Warn(e);
                cx.notify();
            }
        }
    }
    fn pick(&mut self, what: Pick, cx: &mut Context<Self>) {
        let folders = matches!(
            what,
            Pick::Destination
                | Pick::AddDestinations
                | Pick::ImportDirectory
                | Pick::OfflinePngDir
                | Pick::ExportPngDir(_)
                | Pick::ExportCollectionPngDir(_)
        );
        let prompt = match what {
            Pick::Destination => "Choose folders",
            Pick::AddDestinations => "Add folders",
            Pick::Import => "Import into My Icons",
            Pick::ImportDirectory => "Import icons from folder",
            Pick::OfflinePngDir => "Choose offline PNG download folder",
            Pick::ExportPngDir(_) => "Choose folder for exported PNGs",
            Pick::ExportCollectionPngDir(_) => "Choose folder for collection PNG export",
            Pick::LocalPack => "Open a local folder pack",
            Pick::Cover => "Choose cover image",
            Pick::Sticker => "Add a sticker image",
            Pick::ReplaceSticker(_) => "Replace the selected sticker image",
        };
        self.busy = Some("Waiting for selection…");
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: matches!(
                what,
                Pick::Import | Pick::Destination | Pick::AddDestinations
            ),
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = picked.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => this.accept_paths(what, paths, cx),
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => {
                        this.notice = Notice::Warn(format!("Couldn't open the file picker: {e}"))
                    }
                    Err(_) => {
                        this.notice = Notice::Warn("The file picker closed unexpectedly.".into())
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn accept_paths(&mut self, what: Pick, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(path) = paths.first().cloned() else {
            return;
        };
        match what {
            Pick::Destination => self.select_targets(paths, false, false, cx),
            Pick::AddDestinations => {
                let mut roots = self
                    .target
                    .as_ref()
                    .map_or_else(Vec::new, |t| t.roots().to_vec());
                roots.extend(paths);
                self.select_targets(roots, false, true, cx);
            }
            Pick::Import if paths.len() == 1 => self.run(
                "Importing icon…",
                false,
                cx,
                move |b| b.import_file(&path),
                Self::imported,
            ),
            Pick::Import | Pick::ImportDirectory => {
                let Ok(paths) = paths
                    .into_iter()
                    .map(|p| p.into_os_string().into_string())
                    .collect::<Result<Vec<_>, _>>()
                else {
                    self.notice =
                        Notice::Warn("This path can't be read. Try a different folder.".into());
                    return;
                };
                let opts = BulkImportOptions {
                    paths,
                    recursive: what == Pick::ImportDirectory
                        && self.settings.default_import_recursive,
                    preserve_folder_collections: what == Pick::ImportDirectory,
                    target_collection_id: None,
                    skip_duplicates: self.settings.default_skip_duplicates,
                };
                self.run_library_job(
                    "Importing icons into My Icons…",
                    cx,
                    move |b| b.import_files(&opts),
                    |this, r, cx| {
                        let text = format!(
                            "{} added · {} duplicates · {} failed · {} skipped",
                            r.imported_count, r.duplicate_count, r.failed_count, r.skipped_count
                        );
                        this.notice = if r.failed_count > 0 || r.cancelled {
                            Notice::Warn(format!(
                                "{text}. {}",
                                r.warnings
                                    .first()
                                    .map(String::as_str)
                                    .unwrap_or("Check the original files.")
                            ))
                        } else {
                            Notice::Good(text)
                        };
                        this.load_library(Filter::All, cx);
                    },
                );
            }
            Pick::OfflinePngDir => {
                let Some(dir) = path.to_str().map(str::to_owned) else {
                    self.notice = Notice::Warn("This folder path can't be read.".into());
                    return;
                };
                let mut settings = self.settings.clone();
                settings.offline_png_dir = Some(dir);
                self.run(
                    "Saving download folder…",
                    false,
                    cx,
                    move |b| {
                        b.save_settings(&settings)?;
                        Ok(settings)
                    },
                    |this, s, cx| {
                        this.settings = s;
                        this.refresh_offline_stats(cx);
                        this.notice = Notice::Good("Updated offline PNG download folder.".into());
                    },
                );
            }
            Pick::ExportPngDir(ids) => {
                let target = path.clone();
                self.run(
                    "Exporting PNGs…",
                    false,
                    cx,
                    move |b| b.export_icons_as_png(&ids, &target),
                    |this, report, _| {
                        let summary = format!(
                            "Exported {} PNG{} · {} skipped",
                            report.exported,
                            if report.exported == 1 { "" } else { "s" },
                            report.skipped
                        );
                        this.notice = if let Some(w) = report.warnings.first() {
                            Notice::Warn(format!("{summary}. {w}"))
                        } else {
                            Notice::Good(summary)
                        };
                    },
                );
            }
            Pick::ExportCollectionPngDir(collection_id) => {
                let target = path.clone();
                self.run(
                    "Exporting collection PNGs…",
                    false,
                    cx,
                    move |b| b.export_collection_as_png(&collection_id, &target),
                    |this, report, _| {
                        let summary = format!(
                            "Exported {} PNG{} · {} skipped",
                            report.exported,
                            if report.exported == 1 { "" } else { "s" },
                            report.skipped
                        );
                        this.notice = if let Some(w) = report.warnings.first() {
                            Notice::Warn(format!("{summary}. {w}"))
                        } else {
                            Notice::Good(summary)
                        };
                    },
                );
            }
            Pick::LocalPack => self.review_pack_file(path, cx),
            Pick::Cover => {
                let Some(p) = path.to_str().map(str::to_owned) else {
                    self.notice = Notice::Warn("The image path isn’t supported.".into());
                    return;
                };
                let mut d = self.design.clone();
                d.custom_cover_path = Some(p);
                d.show_cover = true;
                self.run(
                    "Preparing photo…",
                    false,
                    cx,
                    move |_| {
                        let d = NativeBridge::prepare_design(&d)?;
                        let image = d
                            .custom_cover_data_url
                            .as_deref()
                            .ok_or("No photo was loaded.")?;
                        let shape = AssetShape::from_url(image)?;
                        Ok((d, shape))
                    },
                    |this, (d, shape), cx| {
                        this.push_design_snapshot(cx);
                        this.design = d;
                        this.layer_assets.cover = Some(shape);
                        this.placement_undo = None;
                        this.choose_design(cx);
                    },
                );
            }
            Pick::Sticker | Pick::ReplaceSticker(_) => {
                let replacing = match what {
                    Pick::ReplaceSticker(index) => Some(index),
                    _ => None,
                };
                self.run(
                    "Preparing sticker…",
                    false,
                    cx,
                    move |_| {
                        let sticker = NativeBridge::sticker_layer_from_file(&path)?;
                        let shape = AssetShape::from_url(&sticker.data_url)?;
                        Ok((sticker, shape))
                    },
                    move |this, (sticker, shape), cx| {
                        this.commit_sticker(sticker, shape, replacing, cx)
                    },
                );
            }
        }
    }

    fn toggle_emoji_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.emoji_picker.take().is_some() {
            self.emoji_focus.focus(window, cx);
            cx.notify();
            return;
        }
        let palette = self.theme.emoji_palette();
        if self.stickers().len() >= MAX_STICKER_LAYERS {
            self.notice = Notice::Warn(format!(
                "Remove a sticker before adding more than {MAX_STICKER_LAYERS}."
            ));
            cx.notify();
            return;
        }
        let selected = None;
        let picker = cx.new(|cx| EmojiPicker::new(palette, selected, cx));
        let owner = window.window_handle();
        cx.subscribe(
            &picker,
            move |this, _, event: &EmojiPickerEvent, cx| match event {
                EmojiPickerEvent::Cancel => {
                    this.emoji_picker = None;
                    let focus = this.emoji_focus.clone();
                    cx.defer(move |cx| {
                        owner
                            .update(cx, |_, window, cx| focus.focus(window, cx))
                            .ok();
                    });
                    cx.notify();
                }
                EmojiPickerEvent::Selected(emoji) => {
                    let emoji = *emoji;
                    this.run(
                        "Drawing emoji sticker…",
                        false,
                        cx,
                        move |_| {
                            let png = emoji_picker::render_emoji(emoji)?;
                            let shape = AssetShape::from_png(&png)?;
                            let layer = StickerLayer {
                                name: format!("Emoji {emoji}"),
                                selected_emoji: Some(emoji.into()),
                                data_url: format!(
                                    "data:image/png;base64,{}",
                                    base64::engine::general_purpose::STANDARD.encode(png)
                                ),
                                ..Default::default()
                            };
                            Ok((NativeBridge::prepare_sticker_layer(&layer)?, shape))
                        },
                        move |this, (sticker, shape), cx| {
                            this.commit_sticker(sticker, shape, None, cx);
                            let focus = this.emoji_focus.clone();
                            cx.defer(move |cx| {
                                owner
                                    .update(cx, |_, window, cx| focus.focus(window, cx))
                                    .ok();
                            });
                        },
                    );
                }
            },
        )
        .detach();
        self.emoji_picker = Some(picker.clone());
        window.on_next_frame(move |window, cx| {
            picker.update(cx, |picker, cx| picker.focus_search(window, cx));
        });
        cx.notify();
    }

    fn before_image(&self) -> &Picture {
        if self.target.is_some() {
            self.prior.as_ref().unwrap_or(&self.default_icon)
        } else {
            self.sample
                .current()
                .map_or(&self.default_icon, |(_, picture)| picture)
        }
    }
    fn update_target(&mut self, t: Target) {
        self.showing_before = false;
        self.sample.reset();
        self.prior = Some(
            t.current_png
                .clone()
                .map(picture)
                .unwrap_or_else(|| self.default_icon.clone()),
        );
        self.target = Some(t);
    }
    fn clear_target(&mut self) {
        self.showing_before = false;
        self.target = None;
        self.selection_page = None;
        self.prior = None;
    }
    fn select_targets(
        &mut self,
        roots: Vec<PathBuf>,
        recursive: bool,
        manage: bool,
        cx: &mut Context<Self>,
    ) {
        // Changing the set always starts at selected folders only. A rejected
        // replacement must never leave an old set armed for painting.
        self.clear_target();
        self.run(
            "Checking destinations…",
            false,
            cx,
            move |b| Target::load(&b, roots, recursive),
            move |this, t, _| {
                this.notice = if this
                    .history
                    .as_ref()
                    .is_some_and(|h| !h.interrupted_operations.is_empty())
                {
                    Notice::Warn("Review interrupted changes in History before painting.".into())
                } else {
                    Notice::Quiet
                };
                if views::folder_list::should_open_folder_drawer(manage) {
                    this.selection_page = Some(0);
                }
                if matches!(this.page, Page::Settings | Page::History)
                    && this
                        .history
                        .as_ref()
                        .is_some_and(|h| h.interrupted_operations.is_empty())
                {
                    this.page = match this.choice {
                        Choice::Color(_) => Page::Colors,
                        Choice::Symbol(_) => Page::Packs,
                        Choice::Artwork(ref item) if item.source_id == folderpainter_core::native_bridge::community_gallery::SAMEERA_PROVIDER_ID => Page::Community,
                        Choice::Artwork(_) => Page::Gallery,
                        #[cfg(feature = "personal-community-testing")]
                        Choice::PersonalArtwork(_) => Page::Community,
                        Choice::Design(..) => Page::Create,
                        Choice::Saved { .. } => Page::Library,
                    };
                }
                this.update_target(t);
            },
        );
    }

    fn show_results(&mut self, id: String, page: usize, cx: &mut Context<Self>) {
        self.run(
            "Loading folder results…",
            false,
            cx,
            move |bridge| {
                bridge
                    .history_icon_folder_page(&id, page)
                    .map(Results::from)
            },
            |this, rows, _| {
                this.results = Some(rows);
                this.selection_page = None;
                this.page = Page::History;
            },
        );
    }
    fn can_change(&self) -> bool {
        cfg!(windows)
            && self.busy.is_none()
            && self.bridge.is_some()
            && self
                .history
                .as_ref()
                .is_some_and(|h| h.interrupted_operations.is_empty())
    }

    fn can_review_change(&self, change: &Change) -> bool {
        match change {
            Change::Recover { id, .. } => {
                cfg!(windows)
                    && self.busy.is_none()
                    && self.bridge.is_some()
                    && self
                        .history
                        .as_ref()
                        .is_some_and(|h| history_rows::HistoryRows::new(h).can_review(id))
            }
            _ => self.can_change(),
        }
    }

    fn review(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_review_change(&change) {
            return;
        }
        self.open_modal(Modal::Change(Box::new(change)), window, cx);
    }
    fn open_modal(&mut self, modal: Modal, window: &mut Window, cx: &mut Context<Self>) {
        self.return_focus = window.focused(cx);
        self.slider = None;
        self.modal = Some(modal);
        self.cancel_focus.focus(window, cx);
        cx.notify();
    }
    fn dismiss_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Modal> {
        let dialog = self.modal.take()?;
        self.return_focus
            .take()
            .unwrap_or_else(|| self.focus.clone())
            .focus(window, cx);
        cx.notify();
        Some(dialog)
    }
    fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = self.modal.as_ref() {
            let has_toggle = matches!(
                modal,
                Modal::Change(change) if matches!(change.as_ref(), Change::Paint { .. })
            );
            let can_confirm = match modal {
                Modal::Change(_) | Modal::Import(_) => true,
                Modal::Legacy(review) => review.draft.is_some(),
                Modal::Notice(_) | Modal::Conflict(_) => false,
            };
            let order: Vec<&FocusHandle> = [
                has_toggle.then_some(&self.review_toggle_focus),
                Some(&self.cancel_focus),
                can_confirm.then_some(&self.confirm_focus),
            ]
            .into_iter()
            .flatten()
            .collect();
            let current = order.iter().position(|handle| handle.is_focused(window));
            let next = match (current, reverse) {
                (Some(idx), false) => (idx + 1) % order.len(),
                (Some(idx), true) => (idx + order.len() - 1) % order.len(),
                (None, _) => 0,
            };
            order[next].focus(window, cx);
        } else if reverse {
            window.focus_prev(cx)
        } else {
            window.focus_next(cx)
        }
    }
    fn perform(&mut self, change: Change, cx: &mut Context<Self>) {
        if !self.can_review_change(&change) {
            self.notice =
                Notice::Warn("History changed. Refresh History before changing folders.".into());
            return;
        }
        let current = self
            .target
            .as_ref()
            .map(|t| (t.roots().to_vec(), t.recursive));
        let cancellable = change.can_cancel();
        self.active = self.bridge.as_ref().and_then(|b| change.reviewed_job(b));
        self.results = None;
        self.reported = None;
        self.run(
            "Updating folders…",
            cancellable,
            cx,
            move |b| {
                let outcome = change.run(&b);
                let target = current
                    .map(|(path, recursive)| Target::load(&b, path, recursive))
                    .transpose();
                let history = b.history();
                Ok((outcome, target, history))
            },
            |this, (outcome, target, history), cx| {
                let (message, id) = outcome.unwrap_or_else(|err| (Notice::Warn(err), None));
                this.notice = message;
                match target {
                    Ok(Some(t)) => this.update_target(t),
                    Ok(None) => this.clear_target(),
                    Err(err) => {
                        this.clear_target();
                        this.notice.append_warning(format!("Refresh failed: {err}"));
                    }
                }
                match history {
                    Ok(h) => this.history = Some(h),
                    Err(e) => {
                        this.history = None;
                        this.notice
                            .append_warning(format!("History unavailable: {e}"));
                    }
                }
                if this.page == Page::History {
                    this.load_history_cards(0, cx);
                }
                // A rejected Undo made no new changes. Old batch rows are
                // not the details of this failure; review its frozen snapshot.
                this.reported = id
                    .filter(|s| !s.is_empty() && !matches!(this.notice, Notice::Conflict(_)))
                    .map(|id| (this.notice.clone(), id));
            },
        );
    }
    fn imported(&mut self, icon: LibraryIconView, cx: &mut Context<Self>) {
        match Choice::saved(&icon) {
            Ok(c) => {
                self.choice = c;
                self.refresh_preview(cx);
                self.notice = Notice::Good(format!("{} is ready in My Icons.", icon.display_name));
            }
            Err(e) => self.notice = Notice::Warn(e),
        }
        self.search.update(cx, |i, cx| i.set_value("", cx));
        self.load_library(Filter::All, cx);
    }
    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.preview_ready() || self.showing_before {
            return;
        }
        match self.choice.clone() {
            Choice::Color(c) => self.run(
                "Saving color…",
                false,
                cx,
                move |b| b.save_color(&c),
                |this, (), _| {
                    this.last_saved_icon_id = Some(String::new());
                    this.notice = Notice::Good("Color saved to My Icons.".into());
                },
            ),
            Choice::Design(d, text) => self.run(
                "Saving design…",
                false,
                cx,
                move |b| b.save_design_with_badge(&d, &text),
                |this, icon, _| {
                    this.last_saved_icon_id = Some(icon.id);
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name));
                },
            ),
            Choice::Symbol(s) => self.run(
                "Saving symbol…",
                false,
                cx,
                move |b| b.save_bundled_icon(&s.icon.id, &s.color, s.ink, None),
                |this, icon, _| {
                    this.last_saved_icon_id = Some(icon.id);
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name));
                },
            ),
            Choice::Artwork(item) => self.run(
                "Saving folder artwork…",
                false,
                cx,
                move |b| b.save_gallery_item(&item, None),
                |this, icon, _| {
                    this.last_saved_icon_id = Some(icon.id);
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name));
                },
            ),
            #[cfg(feature = "personal-community-testing")]
            Choice::PersonalArtwork(_) => {
                self.command_personal_community(views::personal_community::Action::Keep, cx)
            }
            Choice::Saved { .. } => {}
        }
    }

    fn update_saved_design(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Create || !self.preview_ready() || self.showing_before {
            return;
        }
        let (Some(origin), Choice::Design(design, text)) =
            (self.edit_origin.clone(), self.choice.clone())
        else {
            return;
        };
        self.run(
            "Updating saved design…",
            false,
            cx,
            move |b| {
                let icon = b.update_reviewed_design(&origin, &design, &text)?;
                let revision = NativeBridge::saved_design_revision(&icon);
                Ok((icon.display_name, revision))
            },
            |this, (name, revision), _| {
                this.edit_origin = revision;
                this.notice = Notice::Good(format!(
                    "Updated {name} in My Icons. Existing folder icons were unchanged."
                ));
            },
        );
    }

    fn load_library(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let q = preferences::library_query(&filter);
        self.run(
            "Opening My Icons…",
            false,
            cx,
            move |b| {
                let mask = b.saved_workspace_mask()?;
                let mut items = b.library(&q)?;
                items.retain(|icon| !mask.hides(&icon.id));
                Ok((items, b.collections()?, mask))
            },
            move |this, (items, collections, starter_mask), _| {
                let filters_scroll = this.library.filters_scroll.clone();
                let scroll = if this.library.filter == filter {
                    this.library.scroll.clone()
                } else {
                    gpui::UniformListScrollHandle::new()
                };
                let previews = std::mem::take(&mut this.library.previews);
                let loading_previews = std::mem::take(&mut this.library.loading_previews);
                this.library = Library {
                    icons: items,
                    starter_mask,
                    collections,
                    filter,
                    filters_scroll,
                    scroll,
                    previews,
                    loading_previews,
                };
                this.page = Page::Library;
            },
        );
    }
    fn refresh_installed_packs_quiet(&mut self, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let job = cx.background_spawn(async move { bridge.installed_packs() });
        cx.spawn(async move |this, cx| {
            if let Ok(installed) = job.await {
                let _ = this.update(cx, |this, cx| {
                    this.pack_hub.installed = installed;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn inspect_explorer_quiet(&mut self, cx: &mut Context<Self>) {
        if !cfg!(all(windows, feature = "installed-shell"))
            || self.explorer_status.is_some()
            || !self
                .profile
                .as_ref()
                .is_some_and(launch_ui::Profile::explorer_available)
        {
            return;
        }
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let job = cx.background_spawn(async move { bridge.explorer_status() });
        cx.spawn(async move |this, cx| {
            if let Ok(status) = job.await {
                let _ = this.update(cx, |this, cx| {
                    if this.explorer_status.is_none() {
                        this.explorer_status = Some(status);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn go(&mut self, p: Page, cx: &mut Context<Self>) {
        if self.page != p {
            self.ui_scrolls.main_pane = gpui::ScrollHandle::new();
        }
        if self.page == Page::Community && p != Page::Community {
            self.close_community_thumbnails();
        }
        #[cfg(feature = "personal-community-testing")]
        if p != Page::Community {
            self.close_personal_thumbnails();
        }
        self.explorer_status = None;
        self.explorer_review = None;
        self.menu_editor.close();
        self.lang_menu_open = false;
        self.library_menu = None;
        self.context_menu = None;
        if p != Page::History {
            self.history_cards.task = None;
        }
        self.selection_page = None;
        self.results = None;
        self.emoji_picker = None;
        self.placement_edit = None;
        self.symbols.task = None;
        self.gallery.task = None;
        self.pack_hub.screen = pack_hub::Screen::Overview;
        self.library_admin = library_admin::LibraryAdmin::default();
        self.slider = None;
        self.showing_before = false;
        match p {
            Page::Library => self.load_library(Filter::All, cx),
            Page::Packs => self.show_section(symbols::Section::Symbols, cx),
            Page::Community => {
                self.page = p;
                self.open_community(cx);
            }
            Page::Gallery => {
                self.page = p;
                self.search_gallery(self.gallery.page, false, cx);
            }
            Page::History => self.run(
                "Opening history…",
                false,
                cx,
                |b| b.history(),
                |this, h, cx| {
                    this.history = Some(h);
                    this.page = Page::History;
                    this.load_history_cards(0, cx);
                },
            ),
            Page::Create => {
                self.page = p;
                self.choose_design(cx);
            }
            Page::Colors => {
                self.page = p;
                if !matches!(self.choice, Choice::Color(_)) || self.preview_updates.waiting() {
                    self.customize(cx);
                }
            }
            Page::Settings => {
                self.page = p;
                self.refresh_offline_stats(cx);
                if self.settings_tab == SettingsTab::Explorer {
                    self.inspect_explorer_quiet(cx);
                }
            }
        }
    }
}

fn main() {
    // This private, opt-in command neither opens a profile nor starts GPUI.
    // Ordinary preview/release builds have no installation entry point.
    #[cfg(all(feature = "msi-rehearsal", windows, target_arch = "x86_64"))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--rehearse-signed-msi"))
    {
        folderpainter_core::cli::attach_parent_console_if_needed();
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        let result = match args.as_slice() {
            [confirm, manifest, msi] if confirm == "--disposable-vm-confirmed" => {
                folderpainter_core::updater::msi_rehearsal::install_staged_msi(
                    std::path::Path::new(manifest),
                    std::path::Path::new(msi),
                )
            }
            _ => Err(
                "Usage: --rehearse-signed-msi --disposable-vm-confirmed MANIFEST SIGNED_MSI".into(),
            ),
        };
        match result {
            Ok(message) => {
                println!("{message}");
                return;
            }
            Err(error) => {
                eprintln!("MSI rehearsal: {error}");
                std::process::exit(1);
            }
        }
    }
    let (profile, session) = match launch_ui::prepare() {
        Ok(Some((profile, session))) => (Some(profile), Some(session)),
        Ok(None) => (None, None),
        Err(message) => {
            folderpainter_core::cli::attach_parent_console_if_needed();
            eprintln!("FolderPainter could not start: {message}");
            std::process::exit(1);
        }
    };
    let smoke = profile.is_none();
    application().run(move |cx| {
        if !smoke {
            cx.set_app_identity(launch::APP_ID, launch_ui::TITLE);
        }
        input::init(cx);
        cx.bind_keys([
            KeyBinding::new("tab", Next, None),
            KeyBinding::new("shift-tab", Previous, None),
            KeyBinding::new("escape", EscapeDialog, None),
            KeyBinding::new("ctrl-o", ChooseFolder, None),
            KeyBinding::new("ctrl-h", ShowHistory, None),
            KeyBinding::new("ctrl-enter", ReviewPaint, None),
            KeyBinding::new("ctrl-1", OpenColors, None),
            KeyBinding::new("ctrl-2", OpenCreate, None),
            KeyBinding::new("ctrl-3", OpenLibrary, None),
            KeyBinding::new("ctrl-4", OpenCommunity, None),
            KeyBinding::new("ctrl-5", OpenSymbols, None),
            KeyBinding::new("ctrl-,", OpenSettings, None),
            KeyBinding::new("ctrl-z", UndoChange, None),
            KeyBinding::new("ctrl-y", RedoChange, None),
            KeyBinding::new("ctrl-shift-z", RedoChange, None),
            KeyBinding::new("ctrl-f", FocusSearch, None),
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let available = cx
            .primary_display()
            .map(|d| d.visible_bounds().size)
            .unwrap_or(size(px(1280.), px(800.)));
        let bounds = Bounds::centered(
            None,
            size(
                px(1200.).min(available.width * 0.94),
                px(746.).min(available.height * 0.91),
            ),
            cx,
        );
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1024.), px(700.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(launch_ui::TITLE.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Studio::new(window, cx, profile)),
        );
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                cx.update(|cx| {
                    if smoke {
                        cx.quit();
                    } else {
                        cx.activate(true);
                    }
                });
                if let Some(session) = session {
                    session.run(window, cx).await;
                }
            }
            Err(error) => {
                eprintln!("FolderPainter could not open a GPUI window: {error}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
