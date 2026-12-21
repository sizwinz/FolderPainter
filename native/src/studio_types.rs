use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pick {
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
    CommitHex,
    BadgeColor(&'static str),
    CommitBadgeColor,
    Save,
    ChooseIcon(usize),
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
    SettingsTab(SettingsTab),
    Language(crate::i18n::AppLanguage),
    FocusContrast,
    PreviewBackdrop,
    ThumbSize(&'static str),
    AutoCheckUpdates,
    SkipDuplicates,
    ImportRecursive,
    DefaultPermanentIcon,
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
pub(super) struct Library {
    pub(super) icons: Vec<LibraryIconView>,
    pub(super) starter_mask: saved_workspace::StarterMask,
    pub(super) collections: Vec<LibraryCollection>,
    pub(super) filter: Filter,
    pub(super) scroll: gpui::UniformListScrollHandle,
    pub(super) previews: std::collections::HashMap<usize, Option<Picture>>,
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

pub(super) enum Modal {
    Import(launch_ui::ImportReview),
    Legacy(Box<legacy_ui::LegacyReview>),
    Change(Box<Change>),
    Notice(String),
    Conflict(views::history_conflict::ConflictDialog),
}
