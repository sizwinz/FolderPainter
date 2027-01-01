use super::*;

#[derive(Clone, PartialEq)]
pub(super) enum Pick {
    Destination,
    AddDestinations,
    Import,
    ImportDirectory,
    OfflinePngDir,
    ExportPngDir(Vec<String>),
    ExportCollectionPngDir(String),
    LocalPack,
    Cover,
    Sticker,
    ReplaceSticker(usize),
}

#[derive(Clone, PartialEq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Favorites,
    Recent,
    Collection(String),
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum SettingsTab {
    #[default]
    General,
    Explorer,
    Shortcuts,
    About,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Layer {
    Color,
    Label,
    Photo,
    Sticker,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LibraryPopover {
    Import,
    Export,
}

#[derive(Clone)]
pub(super) enum Cmd {
    Layer(Layer),
    Compare(bool),
    Go(Page),
    InspectExplorer,
    ReviewExplorer(NativeExplorerAction),
    ConfirmExplorer,
    CancelExplorer,
    MenuEditor(menu_editor::Action),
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
    ToggleReviewPermanent,
    SelectColor(usize),
    SelectWindowsAccent,
    CommitHex,
    ToggleGradient,
    SetGradientKind(GradientKind),
    SelectGradientStop(usize),
    AddGradientStop,
    RemoveGradientStop,
    CommitGradientHex,
    BadgeColor(&'static str),
    CommitBadgeColor,
    Save,
    ChooseIcon(usize),
    LibraryCardClick {
        index: usize,
        ctrl: bool,
        shift: bool,
    },
    OpenContextMenu(gpui::Point<Pixels>, ContextMenu),
    CloseContextMenu,
    ExportPngIds(Vec<String>),
    ExportCollectionPng(String),
    EditIcon(String),
    EditCurrent,
    Favorite(String, bool),
    RenameSavedIcon(String),
    Filter(Filter),
    SelectVisibleLibraryIds(Vec<String>, usize),
    ToggleLibraryOrganize,
    SelectLibraryIds(Vec<String>),
    ClearLibrarySelection,
    BeginLibraryEdit(library_admin::Begin),
    LibraryDestination(String),
    ExcludeCollectionIcon(String),
    QuickCreateCollection,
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
    RetrySymbols,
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
    ToggleGridDetails,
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
    UndoDesign,
    RedoDesign,
    TrySample,
    UndoSample,
    Paint,
    Restore,
    Undo(String),
    Redo,
    Recover(String),
    Cancel,
    Theme(&'static str),
    ToggleLanguageMenu,
    CloseLanguageMenu,
    ToggleLibraryPopover(LibraryPopover),
    CloseLibraryPopover,
    TogglePinIcon(String, bool),
    ViewLastSaved,
    ContextLibraryEdit(String, library_admin::Begin),
    ToggleSinglePaintConfirm,
    SettingsTab(SettingsTab),
    Language(crate::i18n::AppLanguage),
    FocusContrast,
    PreviewBackdrop,
    ThumbSize(&'static str),
    AutoCheckUpdates,
    SkipDuplicates,
    ImportRecursive,
    DefaultPermanentIcon,
    ToggleOfflineLock,
    ToggleAddDownloadsToLibrary,
    ResetOfflinePngDir,
    OpenOfflineFolder,
    RefreshOfflineStats,
    Reload,
    Reopen,
    ShowNotice,
    ConfirmReview,
    CancelReview,
    DismissNotice,
}

#[derive(Default)]
pub(super) struct UiScrolls {
    pub(super) collection_modal: gpui::ScrollHandle,
    pub(super) library_modal: gpui::ScrollHandle,
    pub(super) review_modal: gpui::ScrollHandle,
    pub(super) menu_unpinned: gpui::ScrollHandle,
    pub(super) symbol_controls: gpui::ScrollHandle,
    pub(super) community_controls: gpui::ScrollHandle,
    pub(super) community_non_grid: gpui::ScrollHandle,
    pub(super) short_details: gpui::ScrollHandle,
    pub(super) folder_drawer: gpui::ScrollHandle,
    pub(super) inspector_fields: gpui::ScrollHandle,
    pub(super) main_pane: gpui::ScrollHandle,
}

#[derive(Default)]
pub(super) struct Library {
    pub(super) icons: Vec<LibraryIconView>,
    pub(super) starter_mask: saved_workspace::StarterMask,
    pub(super) collections: Vec<LibraryCollection>,
    pub(super) filter: Filter,
    pub(super) filters_scroll: gpui::ScrollHandle,
    pub(super) scroll: gpui::UniformListScrollHandle,
    pub(super) previews: std::collections::HashMap<String, Option<Picture>>,
    pub(super) loading_previews: std::collections::HashSet<String>,
}
#[derive(Default)]
pub(super) struct Packs {
    pub(super) items: Vec<BuiltinPackSummary>,
    pub(super) offline: Vec<OfflineDownloadedCollection>,
}

pub(super) fn from_url(s: &str) -> Option<Picture> {
    NativeBridge::decode_preview(s).ok().map(picture)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitSide {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub(super) struct SplitterDrag {
    pub(super) side: SplitSide,
    pub(super) start_x: f32,
    pub(super) start_width: f32,
}

#[derive(Clone, Copy)]
pub(super) struct SliderDrag {
    pub(super) channel: Channel,
    pub(super) bounds: Bounds<Pixels>,
}
impl SliderDrag {
    pub(super) fn value(self, x: Pixels) -> i32 {
        let (min, max) = self.channel.limits();
        let travel = (f32::from(self.bounds.size.width) - 16.).max(1.);
        let fraction = ((f32::from(x - self.bounds.origin.x) - 8.) / travel).clamp(0., 1.);
        min + ((max - min) as f32 * fraction).round() as i32
    }
}

pub(super) struct LabelRaster {
    pub(super) text: String,
    pub(super) fill: String,
    pub(super) png: String,
    pub(super) shape: AssetShape,
}

#[derive(Clone)]
pub(super) enum ContextMenu {
    MyIcon {
        id: String,
        name: String,
        in_collection: bool,
        editable: bool,
        is_favorite: bool,
        is_pinned: bool,
        png_exportable: bool,
    },
    Sameera {
        id: &'static str,
        ready: bool,
        online: bool,
    },
    #[cfg(feature = "personal-community-testing")]
    Personal { index: usize },
}

pub(super) enum Modal {
    Import(launch_ui::ImportReview),
    Legacy(Box<legacy_ui::LegacyReview>),
    Change(Box<Change>),
    Notice(String),
    Conflict(views::history_conflict::ConflictDialog),
}
