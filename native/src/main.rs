#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(all(feature = "installed-shell", feature = "personal-community-testing"))]
compile_error!("Personal community testing cannot be combined with installed-shell.");

mod community_gallery;
mod emoji_picker;
mod gallery_browse;
mod glyph;
mod history_preview;
mod history_rows;
mod input;
mod label;
mod launch;
mod launch_ui;
mod layer_assets;
mod layout;
mod legacy_ui;
mod library_admin;
mod model;
mod pack_hub;
mod picture;
mod placement;
mod placement_ctl;
mod preferences;
mod preview;
mod sample;
mod sticker_tools;
mod symbols;
mod views;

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
        OpenPacks,
        OpenGallery,
        OpenSettings,
        UndoChange,
        RedoChange
    ]
);

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Destination,
    AddDestinations,
    Import,
    ImportDirectory,
    LocalPack,
    Cover,
    Sticker,
    ReplaceSticker(usize),
}

#[derive(Clone, PartialEq, Default)]
enum Filter {
    #[default]
    All,
    Favorites,
    Recent,
    Collection(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layer {
    Color,
    Label,
    Photo,
    Sticker,
}

#[derive(Clone)]
enum Cmd {
    Layer(Layer),
    Compare(bool),
    Go(Page),
    InspectExplorer,
    ReviewExplorer(NativeExplorerAction),
    ConfirmExplorer,
    CancelExplorer,
    Pick(Pick),
    ClearTarget,
    Manage(usize),
    CloseManager,
    RemoveTarget(usize),
    ShowResults(String),
    ResultsPage(usize),
    HistoryPage(usize),
    CloseResults,
    SetRecursive(bool),
    TogglePortable,
    SelectColor(usize),
    CommitHex,
    BadgeColor(&'static str),
    CommitBadgeColor,
    Save,
    ChooseIcon(usize),
    EditIcon(usize),
    EditCurrent,
    Favorite(usize),
    Filter(Filter),
    LibraryPage(usize),
    ToggleLibraryOrganize,
    BeginLibraryEdit(library_admin::Begin),
    LibraryDestination(String),
    ConfirmLibraryReview,
    CancelLibraryReview,
    Section(symbols::Section),
    Community(community_gallery::Action),
    #[cfg(feature = "personal-community-testing")]
    PersonalCommunity(views::personal_community::Action),
    GallerySource(Option<String>),
    GalleryReset,
    GalleryPage(usize),
    SelectArtwork(String, String),
    SymbolFilters,
    SymbolCategory(Option<String>),
    ResetSymbols,
    SymbolOffset(usize),
    SelectSymbol(String),
    SymbolInk(u32),
    Install(String),
    BackPacks,
    PackDestination(pack_hub::ImportDestination),
    PackSkipDuplicates,
    PackFavorites,
    PackRefreshSame,
    InstallReviewedPack,
    PackState(String, bool, bool),
    OpenPackGallery(String),
    ReviewPackRemoval(String),
    RemoveReviewedPack,
    DetachPackIcon(String),
    ReviewPackExport(pack_hub::ExportScope),
    PackExportRights,
    SaveReviewedPack,

    OfflineIcon(String, String),
    RemoveCover,
    RemoveSticker,
    SelectSticker(usize),
    ReorderSticker(bool),
    UndoRemove,
    FocusLabel,
    ToggleEmojiPicker,
    ToggleLargeCanvas,
    UndoPlacement,
    ResetPlacement,
    EditPlacement(Channel),
    CommitPlacementValue,
    ClosePlacementValue,
    ToggleFit,
    ToggleTint,
    ToggleLayerVisibility(Layer),
    UpdateSavedDesign,
    RemoveLabel,
    NewDesign,
    TrySample,
    UndoSample,
    Paint,
    Restore,
    Undo(String),
    Redo,
    Recover(String),
    Cancel,
    Theme(&'static str),
    FocusContrast,
    SkipDuplicates,
    ImportRecursive,
    Reload,
    Reopen,
    ShowNotice,
    ConfirmReview,
    CancelReview,
    DismissNotice,
}

#[derive(Default)]
struct Library {
    icons: Vec<LibraryIconView>,
    starter_mask: saved_workspace::StarterMask,
    collections: Vec<LibraryCollection>,
    filter: Filter,
    page: usize,
}
#[derive(Default)]
struct Packs {
    items: Vec<BuiltinPackSummary>,
    offline: Vec<OfflineDownloadedCollection>,
}

fn from_url(s: &str) -> Option<Picture> {
    NativeBridge::decode_preview(s).ok().map(picture)
}
const PAGE_SIZE: usize = 16;

#[derive(Clone, Copy)]
struct SliderDrag {
    channel: Channel,
    bounds: Bounds<Pixels>,
}
impl SliderDrag {
    fn value(self, x: Pixels) -> i32 {
        let (min, max) = self.channel.limits();
        let travel = (f32::from(self.bounds.size.width) - 16.).max(1.);
        let fraction = ((f32::from(x - self.bounds.origin.x) - 8.) / travel).clamp(0., 1.);
        min + ((max - min) as f32 * fraction).round() as i32
    }
}

struct LabelRaster {
    text: String,
    fill: String,
    png: String,
    shape: AssetShape,
}

enum Modal {
    Import(launch_ui::ImportReview),
    Legacy(Box<legacy_ui::LegacyReview>),
    Change(Box<Change>),
    Notice(String),
    Conflict(views::history_conflict::ConflictDialog),
}

struct Studio {
    explorer_status: Option<NativeExplorerStatus>,
    explorer_review: Option<NativeExplorerAction>,
    profile: Option<launch_ui::Profile>,
    focus: FocusHandle,
    modal: Option<Modal>,
    cancel_focus: FocusHandle,
    confirm_focus: FocusHandle,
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
    placement_edit: Option<Channel>,
    placement_field: Entity<TextInput>,
    showing_before: bool,
    presets: Vec<PresetColor>,
    swatches: Vec<Picture>,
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
    theme: Theme,
    slider: Option<SliderDrag>,
}

impl Studio {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        profile: Option<launch_ui::Profile>,
    ) -> Self {
        let viewport = window.viewport_size();
        let symbol_grid =
            layout::SymbolGrid::for_viewport(f32::from(viewport.width), f32::from(viewport.height));
        let community_grid = layout::CommunityGrid::for_viewport(
            f32::from(viewport.width),
            f32::from(viewport.height),
        );
        cx.observe_window_bounds(window, |this, w, cx| {
            let viewport = w.viewport_size();
            this.resize_community(
                layout::CommunityGrid::for_viewport(
                    f32::from(viewport.width),
                    f32::from(viewport.height),
                ),
                cx,
            );
            this.resize_symbols(f32::from(viewport.width), f32::from(viewport.height), cx);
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
            if !w.is_window_active() {
                this.finish_canvas_drag(false, w, cx);
                this.slider = None;
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, w, cx| {
            this.finish_canvas_drag(false, w, cx);
            this.slider = None;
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
                this.search_symbols(0, matches!(event, InputEvent::Changed), cx);
            }
        })
        .detach();
        cx.subscribe(&hex, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Submitted) && this.busy.is_none() {
                this.commit_hex(cx);
            }
        })
        .detach();
        cx.subscribe(&badge, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Changed) && this.page == Page::Create {
                this.choose_design(cx);
            }
        })
        .detach();
        cx.subscribe(&search, |this, _, _: &InputEvent, cx| {
            this.library.page = 0;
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
            modal: None,
            cancel_focus: cx.focus_handle(),
            confirm_focus: cx.focus_handle(),
            return_focus: None,
            explorer_status: None,
            explorer_review: None,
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
            page: Page::Colors,
            layer: Layer::Label,
            emoji_picker: None,
            emoji_focus: cx.focus_handle(),
            placement_focus: cx.focus_handle(),
            canvas_drag: None,
            placement_undo: None,
            active_sticker: None,
            layer_assets: LayerAssets::default(),
            removed_layer: None,
            large_canvas: false,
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
            portable: false,
            prior: None,
            sample: sample::Sample::default(),
            library: Library::default(),
            library_admin: library_admin::LibraryAdmin::default(),
            packs: Packs::default(),
            pack_hub: pack_hub::PackHub::default(),
            notice: Notice::Quiet,
            busy: None,
            can_cancel: false,
            theme: Theme::new(false, false),
            slider: None,
        };
        this.refresh_preview(cx);
        this.open(cx);
        this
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
                        this.settings = s;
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
                    let request = this.preview_updates.next()?;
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
                        if disposition == Frame::Latest {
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
        self.emoji_picker = None;
        self.page = Page::Create;
        self.badge.update(cx, |input, cx| input.set_value(text, cx));
        self.sync_badge_color(cx);
        self.sync_hex(cx);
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

    fn sync_hex(&self, cx: &mut Context<Self>) {
        let hex = self.committed_color().hex;
        self.hex.update(cx, |i, cx| i.set_value(&hex, cx));
    }
    fn committed_color(&self) -> PresetColor {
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
    fn commit_hex(&mut self, cx: &mut Context<Self>) {
        match from_hex(self.hex.read(cx).value()) {
            Ok(c) => {
                self.design.hue = c.h * 360.;
                self.design.saturation = c.s;
                self.design.lightness = c.l;
                self.customize(cx);
            }
            Err(e) => {
                self.notice = Notice::Warn(e);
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
        if ch.is_sticker() {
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
            self.sync_hex(cx);
        }
        if self.page == Page::Create {
            self.request_preview(Source::Draft, Mode::Adjust, cx);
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
            Pick::Destination | Pick::AddDestinations | Pick::ImportDirectory
        );
        let prompt = match what {
            Pick::Destination => "Choose folders",
            Pick::AddDestinations => "Add folders",
            Pick::Import => "Import into My Icons",
            Pick::ImportDirectory => "Import icons from folder",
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
                if manage || t.multiple() {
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
            let can_confirm = match modal {
                Modal::Change(_) | Modal::Import(_) => true,
                Modal::Legacy(review) => review.draft.is_some(),
                Modal::Notice(_) | Modal::Conflict(_) => false,
            };
            if can_confirm && self.cancel_focus.is_focused(window) {
                self.confirm_focus.focus(window, cx);
            } else {
                self.cancel_focus.focus(window, cx);
            }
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
                |this, _, _| this.notice = Notice::Good("Color saved to My Icons.".into()),
            ),
            Choice::Design(d, text) => self.run(
                "Saving design…",
                false,
                cx,
                move |b| b.save_design_with_badge(&d, &text),
                |this, icon, _| {
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name))
                },
            ),
            Choice::Symbol(s) => self.run(
                "Saving symbol…",
                false,
                cx,
                move |b| b.save_bundled_icon(&s.icon.id, &s.color, s.ink, None),
                |this, icon, _| {
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name))
                },
            ),
            Choice::Artwork(item) => self.run(
                "Saving folder artwork…",
                false,
                cx,
                move |b| b.save_gallery_item(&item, None),
                |this, icon, _| {
                    this.notice = Notice::Good(format!("Saved {} in My Icons.", icon.display_name))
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
                this.library = Library {
                    icons: items,
                    starter_mask,
                    collections,
                    filter,
                    page: 0,
                };
                this.page = Page::Library;
            },
        );
    }
    fn go(&mut self, p: Page, cx: &mut Context<Self>) {
        if self.page == Page::Community && p != Page::Community {
            self.close_community_thumbnails();
        }
        #[cfg(feature = "personal-community-testing")]
        if p != Page::Community {
            self.close_personal_thumbnails();
        }
        self.explorer_status = None;
        self.explorer_review = None;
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
            Page::Settings => self.page = p,
        }
    }
    fn command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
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
                }
            }
            Cmd::CloseManager => self.selection_page = None,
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
                    tint(&mut self.design, &p);
                    self.hex.update(cx, |input, cx| input.set_value(&p.hex, cx));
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
            Cmd::CommitHex => self.commit_hex(cx),
            Cmd::BadgeColor(fill) => self.change_badge_color(fill, cx),
            Cmd::CommitBadgeColor => self.commit_badge_color(cx),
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
            Cmd::EditIcon(i) => {
                if let Some(icon) = self
                    .library
                    .icons
                    .get(i)
                    .filter(|icon| icon.design_json.is_some())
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
            Cmd::Favorite(i) => {
                if let Some(icon) = self.library.icons.get(i) {
                    let id = icon.id.clone();
                    let favorite = !icon.is_favorite;
                    self.run(
                        "Updating favorites…",
                        false,
                        cx,
                        move |b| b.set_favorite(&id, favorite),
                        move |this, _, cx| {
                            if let Some(icon) = this.library.icons.get_mut(i) {
                                icon.is_favorite = favorite;
                            }
                            if this.library.filter == Filter::Favorites {
                                this.load_library(Filter::Favorites, cx);
                            }
                        },
                    );
                }
            }
            Cmd::Filter(f) => {
                self.library_admin.selected.clear();
                self.library_admin.review = None;
                self.load_library(f, cx);
            }
            Cmd::ToggleLibraryOrganize => {
                self.library_admin.selecting = !self.library_admin.selecting;
                self.library_admin.selected.clear();
                self.library_admin.review = None;
            }
            Cmd::BeginLibraryEdit(begin) => self.begin_library_edit(begin, window, cx),
            Cmd::LibraryDestination(id) => {
                if let Some(library_admin::Form::Collection { destination, .. }) =
                    &mut self.library_admin.review
                {
                    *destination = Some(id);
                }
            }
            Cmd::ConfirmLibraryReview => {
                if let Some(edit) = self.reviewed_library_edit(cx) {
                    self.commit_library_edit(edit, cx);
                }
            }
            Cmd::CancelLibraryReview => self.library_admin.review = None,
            Cmd::LibraryPage(n) => self.library.page = n,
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
                self.search_symbols(0, false, cx);
            }
            Cmd::ResetSymbols => {
                self.symbol_query
                    .update(cx, |field, cx| field.set_value("", cx));
                self.symbols.category = None;
                self.symbols.expanded = false;
                self.search_symbols(0, false, cx);
            }
            Cmd::SymbolOffset(n) => self.search_symbols(n, false, cx),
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
                let c = color_for(&self.design);
                self.design = Default::default();
                self.edit_origin = None;
                self.active_sticker = None;
                self.layer_assets = LayerAssets::default();
                self.removed_layer = None;
                self.emoji_picker = None;
                self.placement_undo = None;
                self.placement_edit = None;
                tint(&mut self.design, &c);
                self.badge.update(cx, |i, cx| i.set_value("", cx));
                self.sync_badge_color(cx);
                self.choose_design(cx);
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
                    && self.can_change()
                    && !self.showing_before
                    && self.preview_ready()
                    && let Some(t) = self.target.clone()
                {
                    self.review(
                        Change::Paint {
                            target: Box::new(t),
                            choice: self.choice.clone(),
                            portable: self.portable,
                        },
                        window,
                        cx,
                    );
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
            Cmd::Theme(_) | Cmd::FocusContrast | Cmd::SkipDuplicates | Cmd::ImportRecursive => {
                let mut settings = self.settings.clone();
                match cmd {
                    Cmd::Theme(name) => settings.theme = name.into(),
                    Cmd::FocusContrast => {
                        settings.high_contrast_focus = !settings.high_contrast_focus
                    }
                    Cmd::SkipDuplicates => {
                        settings.default_skip_duplicates = !settings.default_skip_duplicates
                    }
                    Cmd::ImportRecursive => {
                        settings.default_import_recursive = !settings.default_import_recursive
                    }
                    _ => unreachable!(),
                }
                self.run(
                    "Saving preferences…",
                    false,
                    cx,
                    move |b| {
                        b.save_settings(&settings)?;
                        Ok(settings)
                    },
                    |this, s, _| this.settings = s,
                );
            }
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
            Cmd::CancelReview if self.placement_edit.is_some() => {
                self.placement_edit = None;
                self.focus.focus(window, cx);
            }
            Cmd::CancelReview if self.page == Page::Packs && !self.pack_hub.overview() => {
                self.show_section(symbols::Section::Packs, cx);
            }
            Cmd::CancelReview
                if self.page == Page::Library && self.library_admin.review.is_some() =>
            {
                self.library_admin.review = None;
            }
            Cmd::ConfirmReview | Cmd::CancelReview => {}
        }
        cx.notify();
    }
}

fn main() {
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
            KeyBinding::new("ctrl-4", OpenPacks, None),
            KeyBinding::new("ctrl-5", OpenGallery, None),
            KeyBinding::new("ctrl-,", OpenSettings, None),
            KeyBinding::new("ctrl-z", UndoChange, None),
            KeyBinding::new("ctrl-y", RedoChange, None),
            KeyBinding::new("ctrl-shift-z", RedoChange, None),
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
                px(1120.).min(available.width * 0.94),
                px(746.).min(available.height * 0.91),
            ),
            cx,
        );
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(540.), px(430.))),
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
