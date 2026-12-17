#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod emoji_picker;
mod glyph;
mod input;
mod label;
mod model;
mod picture;
mod placement;
mod placement_ctl;
mod preview;
mod sample;
mod symbols;
mod views;

use base64::Engine as _;
use emoji_picker::{EmojiPicker, EmojiPickerEvent};
use folderpainter_lib::native_bridge::*;
use gpui::{
    Bounds, Context, Entity, FocusHandle, KeyBinding, PathPromptOptions, Pixels, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, prelude::*, px, size,
};
use gpui_platform::application;
use input::{InputEvent, TextInput};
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
    Cover,
    Sticker,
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
    Pick(Pick),
    ClearTarget,
    Manage(usize),
    CloseManager,
    RemoveTarget(usize),
    ShowResults(String),
    ResultsPage(usize),
    CloseResults,
    SetRecursive(bool),
    TogglePortable,
    SelectColor(usize),
    CommitHex,
    Save,
    ChooseIcon(usize),
    EditIcon(usize),
    EditCurrent,
    Favorite(usize),
    Filter(Filter),
    LibraryPage(usize),
    Section(symbols::Section),
    SymbolFilters,
    SymbolCategory(Option<String>),
    ResetSymbols,
    SymbolPage(usize),
    SelectSymbol(String),
    SymbolInk(u32),
    Install(String),
    OfflineIcon(String, String),
    RemoveCover,
    RemoveSticker,
    ToggleEmojiPicker,
    ToggleLargeCanvas,
    UndoPlacement,
    ResetPlacement,
    EditPlacement(Channel),
    CommitPlacementValue,
    ClosePlacementValue,
    ToggleFit,
    ToggleTint,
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

struct Results {
    rows: Vec<NativeFolderResult>,
    page: usize,
}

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

enum Modal {
    Change(Box<Change>),
    Notice(String),
}

struct Studio {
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
    reported: Option<(Notice, String)>,
    selection_page: Option<usize>,
    page: Page,
    layer: Layer,
    emoji_picker: Option<Entity<EmojiPicker>>,
    emoji_focus: FocusHandle,
    placement_focus: FocusHandle,
    canvas_drag: Option<CanvasDrag>,
    placement_undo: Option<(Layer, Placement)>,
    large_canvas: bool,
    placement_edit: Option<Channel>,
    placement_field: Entity<TextInput>,
    showing_before: bool,
    presets: Vec<PresetColor>,
    swatches: Vec<Picture>,
    default_icon: Picture,
    logo: Picture,
    design: DesignOptions,
    choice: Choice,
    preview: Option<Picture>,
    preview_updates: Latest,
    preview_problem: Option<String>,
    preview_job: Option<Task<()>>,
    hex: Entity<TextInput>,
    badge: Entity<TextInput>,
    search: Entity<TextInput>,
    symbol_query: Entity<TextInput>,
    symbols: symbols::Symbols,
    target: Option<Target>,
    portable: bool,
    prior: Option<Picture>,
    sample: sample::Sample,
    library: Library,
    packs: Packs,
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
        initial: Option<PathBuf>,
        smoke: bool,
    ) -> Self {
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
            focus,
            modal: None,
            cancel_focus: cx.focus_handle(),
            confirm_focus: cx.focus_handle(),
            return_focus: None,
            bridge: None,
            active: None,
            settings: LibrarySettings {
                theme: "system".into(),
                ..Default::default()
            },
            history: None,
            results: None,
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
            large_canvas: false,
            placement_edit: None,
            placement_field,
            showing_before: false,
            default_icon: picture(
                include_bytes!("../../src-tauri/assets/windows_default_folder.png").to_vec(),
            ),
            logo: picture(include_bytes!("../../src-tauri/icons/64x64.png").to_vec()),
            design,
            choice: Choice::Color(base),
            preview: None,
            preview_updates: Latest::default(),
            preview_problem: None,
            preview_job: None,
            hex,
            badge,
            search,
            symbol_query,
            symbols: symbols::Symbols::default(),
            target: None,
            portable: false,
            prior: None,
            sample: sample::Sample::default(),
            library: Library::default(),
            packs: Packs::default(),
            notice: Notice::Quiet,
            busy: None,
            can_cancel: false,
            theme: Theme::new(false, false),
            slider: None,
        };
        this.refresh_preview(cx);
        if !smoke {
            this.open(initial, cx);
        }
        this
    }

    fn open(&mut self, initial: Option<PathBuf>, cx: &mut Context<Self>) {
        self.busy = Some("Opening your preview library…");
        let job = cx.background_spawn(async move {
            let b = NativeBridge::open_preview()?;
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
                        this.bridge = Some(b);
                        this.settings = s;
                        if !history.interrupted_operations.is_empty() {
                            this.notice = Notice::Warn(
                                "A change was interrupted. Review it in History before painting."
                                    .into(),
                            );
                            this.page = Page::History;
                        } else if let Some(message) = history.storage_warning.clone() {
                            this.notice = Notice::Warn(message);
                        }
                        this.history = Some(history);
                        if let Some(target) = initial {
                            this.select_targets(vec![target], false, false, cx);
                        }
                    }
                    Err(e) => {
                        this.notice =
                            Notice::Warn(format!("Couldn't open the preview library: {e}"))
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

    fn refresh_preview(&mut self, cx: &mut Context<Self>) {
        self.request_preview(Source::Selection, Mode::Replace, cx);
    }

    fn preview_ready(&self) -> bool {
        self.preview.is_some()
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
            let mut label_cache: Option<(String, String)> = None;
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
                            if let Choice::Design(options, text) = &mut choice
                                && !text.trim().is_empty()
                            {
                                if label_cache
                                    .as_ref()
                                    .is_none_or(|(previous, _)| previous != text)
                                {
                                    label_cache = Some((text.clone(), label::render_label(text)?));
                                }
                                options.text_overlay_data_url =
                                    label_cache.as_ref().map(|(_, png)| png.clone());
                                options.show_text = true;
                            }
                            let surface = Picture::rgba(choice.pixels()?);
                            Ok((choice, surface))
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
                            (Frame::Latest, Ok((choice, frame))) => {
                                this.choice = choice;
                                this.preview = Some(frame);
                            }
                            (Frame::Progress, Ok((_, frame))) => {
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

    fn edit(&mut self, raw: String, cx: &mut Context<Self>) {
        enum EditSource {
            Local(Box<DesignOptions>, String),
            Catalog(Box<Symbol>),
        }
        self.run(
            "Opening editable layers…",
            false,
            cx,
            move |_| {
                if let Some((icon, color, ink)) = catalog::saved_selection(&raw)? {
                    return Ok(EditSource::Catalog(Box::new(Symbol { icon, color, ink })));
                }
                Ok(EditSource::Local(
                    Box::new(NativeBridge::load_design(&raw)?),
                    NativeBridge::badge_text(&raw).unwrap_or_default(),
                ))
            },
            |this, source, cx| {
                let (mut d, text) = match source {
                    EditSource::Catalog(symbol) => {
                        this.show_symbol(*symbol, cx);
                        return;
                    }
                    EditSource::Local(d, text) => (*d, text),
                };
                if !text.is_empty() {
                    d.text_overlay_data_url = None;
                }
                this.layer = if !text.is_empty() {
                    Layer::Label
                } else if d.sticker_data_url.is_some() {
                    Layer::Sticker
                } else if d.custom_cover_data_url.is_some() {
                    Layer::Photo
                } else {
                    Layer::Color
                };
                this.design = d;
                this.placement_undo = None;
                this.placement_edit = None;
                this.page = Page::Create;
                this.badge
                    .update(cx, |input, cx| input.set_value(&text, cx));
                this.sync_hex(cx);
                this.choose_design(cx);
                this.notice = Notice::Hint(
                    "Editing a copy. Save it to My Icons or paint to apply it.".into(),
                );
            },
        );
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
            || ch.read_exact(&self.design) == value
        {
            return;
        }
        let before = if self.page == Page::Create && ch.is_placement() {
            Placement::read(self.layer, &self.design)
        } else {
            None
        };
        ch.write_exact(&mut self.design, value);
        if let Some(previous) = before
            && Placement::read(self.layer, &self.design) != Some(previous)
        {
            self.placement_undo = Some((self.layer, previous));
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
        let value = ch.read_exact(&self.design).to_string();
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
            Pick::Cover => "Choose cover image",
            Pick::Sticker => "Choose sticker image",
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
                self.run(
                    "Importing icons into My Icons…",
                    true,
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
            Pick::Cover | Pick::Sticker => {
                let Some(p) = path.to_str().map(str::to_owned) else {
                    self.notice = Notice::Warn("The image path isn't supported.".into());
                    return;
                };
                let mut d = self.design.clone();
                if what == Pick::Cover {
                    d.custom_cover_path = Some(p);
                    d.show_cover = true;
                } else {
                    d.sticker_path = Some(p);
                    d.selected_emoji = None;
                    d.show_sticker = true;
                }
                self.run(
                    "Preparing image…",
                    false,
                    cx,
                    move |_| NativeBridge::prepare_design(&d),
                    move |this, d, cx| {
                        this.design = d;
                        this.placement_undo = None;
                        if what == Pick::Sticker {
                            this.emoji_picker = None;
                        }
                        this.choose_design(cx);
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
        let selected = self.design.selected_emoji.as_deref();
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
                        move |_| emoji_picker::render_emoji(emoji),
                        move |this, png, cx| {
                            this.placement_undo = None;
                            this.design.selected_emoji = Some(emoji.into());
                            this.design.sticker_path = None;
                            this.design.sticker_data_url = Some(format!(
                                "data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(png)
                            ));
                            this.design.sticker_tint_hex = None;
                            this.design.show_sticker = true;
                            this.emoji_picker = None;
                            this.choose_design(cx);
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
                        Choice::Design(..) => Page::Create,
                        Choice::Saved { .. } => Page::Library,
                    };
                }
                this.update_target(t);
            },
        );
    }

    fn show_results(&mut self, id: String, cx: &mut Context<Self>) {
        self.run(
            "Loading folder results…",
            false,
            cx,
            move |bridge| {
                let mut rows = bridge.batch_results(&id)?;
                rows.sort_by_key(|r| r.error.is_none());
                Ok(rows)
            },
            |this, rows, _| {
                this.results = Some(Results { rows, page: 0 });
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

    fn review(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change() && !matches!(change, Change::Recover { .. }) {
            return;
        }
        if !cfg!(windows) {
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
        match self.modal {
            Some(Modal::Change(_)) => {
                if self.cancel_focus.is_focused(window) {
                    self.confirm_focus.focus(window, cx);
                } else {
                    self.cancel_focus.focus(window, cx);
                }
            }
            Some(Modal::Notice(_)) => self.cancel_focus.focus(window, cx),
            None => {
                if reverse {
                    window.focus_prev(cx)
                } else {
                    window.focus_next(cx)
                }
            }
        }
    }
    fn perform(&mut self, change: Change, cx: &mut Context<Self>) {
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
            |this, (outcome, target, history), _| {
                let (message, id) = outcome.unwrap_or_else(|err| (Notice::Warn(err), None));
                this.notice = message;
                match target {
                    Ok(Some(t)) => this.update_target(t),
                    Ok(None) => this.clear_target(),
                    Err(err) => {
                        this.clear_target();
                        this.notice =
                            Notice::Warn(format!("{} · Refresh failed: {err}", this.notice.text()));
                    }
                }
                match history {
                    Ok(h) => this.history = Some(h),
                    Err(e) => {
                        this.history = None;
                        this.notice = Notice::Warn(format!(
                            "{} · History unavailable: {e}",
                            this.notice.text()
                        ));
                    }
                }
                this.reported = id
                    .filter(|s| !s.is_empty())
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
            Choice::Saved { .. } => {}
        }
    }

    fn load_library(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let q = LibraryQuery {
            collection_id: match &filter {
                Filter::Collection(id) => Some(id.clone()),
                _ => None,
            },
            favorites_only: filter == Filter::Favorites,
            recent_only: filter == Filter::Recent,
            ..Default::default()
        };
        self.run(
            "Opening My Icons…",
            false,
            cx,
            move |b| Ok((b.library(&q)?, b.collections()?)),
            move |this, (items, collections), _| {
                this.library = Library {
                    icons: items,
                    collections,
                    filter,
                    page: 0,
                };
                this.page = Page::Library;
            },
        );
    }
    fn go(&mut self, p: Page, cx: &mut Context<Self>) {
        self.selection_page = None;
        self.results = None;
        self.emoji_picker = None;
        self.placement_edit = None;
        self.symbols.task = None;
        self.slider = None;
        self.showing_before = false;
        match p {
            Page::Library => self.load_library(Filter::All, cx),
            Page::Packs => self.show_section(symbols::Section::Symbols, cx),
            Page::History => self.run(
                "Opening history…",
                false,
                cx,
                |b| b.history(),
                |this, h, _| {
                    this.history = Some(h);
                    this.page = Page::History;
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
            Cmd::ToggleLargeCanvas => self.large_canvas = !self.large_canvas,
            Cmd::UndoPlacement => self.placement_undo(cx),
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
            Cmd::ShowResults(id) => self.show_results(id, cx),
            Cmd::ResultsPage(page) => {
                if let Some(results) = self.results.as_mut() {
                    results.page = page;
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
            Cmd::ChooseIcon(i) => {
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
                if let Some(raw) = self
                    .library
                    .icons
                    .get(i)
                    .and_then(|i| i.design_json.clone())
                {
                    self.edit(raw, cx);
                }
            }
            Cmd::EditCurrent => {
                if let Some(raw) = self.target.as_ref().and_then(|t| t.design_json.clone()) {
                    self.edit(raw, cx);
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
            Cmd::Filter(f) => self.load_library(f, cx),
            Cmd::LibraryPage(n) => self.library.page = n,
            Cmd::Section(section) => self.show_section(section, cx),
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
            Cmd::SymbolPage(n) => self.search_symbols(n, false, cx),
            Cmd::SelectSymbol(id) => self.choose_symbol(&id, cx),
            Cmd::SymbolInk(ink) => {
                if let Choice::Symbol(s) = &mut self.choice
                    && ink != s.ink
                {
                    s.ink = ink;
                    self.refresh_preview(cx);
                }
            }
            Cmd::Install(id) => self.run(
                "Installing into My Icons…",
                true,
                cx,
                move |b| b.install_builtin(&id),
                |this, r, cx| {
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
            Cmd::RemoveCover => {
                self.design.custom_cover_data_url = None;
                self.design.custom_cover_path = None;
                self.choose_design(cx);
            }
            Cmd::ToggleEmojiPicker => {
                if self.page == Page::Create && self.layer == Layer::Sticker {
                    self.toggle_emoji_picker(window, cx);
                }
            }
            Cmd::RemoveSticker => {
                self.design.selected_emoji = None;
                self.emoji_picker = None;
                self.design.sticker_data_url = None;
                self.design.sticker_path = None;
                self.choose_design(cx);
            }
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
                self.design.sticker_tint_hex = if self.design.sticker_tint_hex.is_some() {
                    None
                } else {
                    Some("#FFFFFF".into())
                };
                self.choose_design(cx);
            }
            Cmd::RemoveLabel => {
                self.design.text_overlay_data_url = None;
                self.badge.update(cx, |i, cx| i.set_value("", cx));
                self.choose_design(cx);
            }
            Cmd::NewDesign => {
                let c = color_for(&self.design);
                self.design = Default::default();
                self.emoji_picker = None;
                self.placement_undo = None;
                self.placement_edit = None;
                tint(&mut self.design, &c);
                self.badge.update(cx, |i, cx| i.set_value("", cx));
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
            Cmd::Reopen => self.open(None, cx),
            Cmd::DismissNotice => self.notice = Notice::Quiet,
            Cmd::ShowNotice => {
                self.open_modal(Modal::Notice(self.notice.text().to_owned()), window, cx)
            }
            Cmd::CancelReview if self.placement_edit.is_some() => {
                self.placement_edit = None;
                self.focus.focus(window, cx);
            }
            Cmd::ConfirmReview | Cmd::CancelReview => {}
        }
        cx.notify();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let smoke = args.iter().any(|a| a == "--smoke-test");
    let initial = match folderpainter_lib::cli::parse_cli_args(&args) {
        folderpainter_lib::cli::CliAction::OpenFolder(path) => Some(PathBuf::from(path)),
        _ => None,
    };
    application().run(move |cx| {
        #[cfg(target_os = "windows")]
        cx.set_app_identity(
            "FolderPainter.NativePreview",
            "FolderPainter Native Preview",
        );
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
                    title: Some("FolderPainter · Native Preview".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Studio::new(window, cx, initial, smoke)),
        );
        cx.spawn(async move |cx| match opening.await {
            Ok(_window) => cx.update(|cx| {
                if smoke {
                    cx.quit();
                } else {
                    cx.activate(true);
                }
            }),
            Err(error) => {
                eprintln!("FolderPainter could not open a GPUI window: {error}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
