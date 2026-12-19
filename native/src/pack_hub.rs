//! Offline import/export review state. Entering one of these screens is
//! never an install, archive write or Explorer change.
use super::*;
use local_packs::{
    InstalledPackSummary, LocalPackExportReview, LocalPackReview, PackExportOptions,
    PackInstallOptions,
};
use std::sync::Arc;

const CHOOSING_EXPORT_PATH: &str = "Choose a new .folderpack file…";

fn export_directory(home: PathBuf) -> PathBuf {
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

#[derive(Clone)]
pub(super) enum ExportScope {
    Icon { id: String, name: String },
    Collection { id: String, name: String },
    Everything,
}

impl ExportScope {
    pub fn label(&self) -> &str {
        match self {
            Self::Icon { name, .. } | Self::Collection { name, .. } => name,
            Self::Everything => "All of My Icons",
        }
    }

    fn selector(&self) -> (Option<String>, Vec<String>, bool) {
        match self {
            Self::Icon { id, .. } => (None, vec![id.clone()], false),
            Self::Collection { id, .. } => (Some(id.clone()), vec![], false),
            Self::Everything => (None, vec![], true),
        }
    }
}

#[derive(Clone, Default)]
pub(super) enum ImportDestination {
    #[default]
    Collections,
    LibraryOnly,
    Existing(String),
}

pub(super) struct ImportDraft {
    pub review: Arc<LocalPackReview>,
    pub destination: ImportDestination,
    pub skip_duplicates: bool,
    pub favorites: bool,
    pub refresh_same: bool,
    pub thumbs: Vec<(String, Picture)>,
}

impl ImportDraft {
    fn options(&self) -> PackInstallOptions {
        let (mode, target) = match &self.destination {
            ImportDestination::Collections => ("pack_collections", None),
            ImportDestination::LibraryOnly => ("all_only", None),
            ImportDestination::Existing(id) => ("single_collection", Some(id.clone())),
        };
        PackInstallOptions {
            archive_path: String::new(),
            destination_mode: mode.into(),
            target_collection_id: target,
            conflict_strategy: if self.refresh_same {
                "update"
            } else {
                "skip_if_same"
            }
            .into(),
            skip_duplicates: self.skip_duplicates,
            mark_favorites: self.favorites,
        }
    }
}

pub(super) struct ExportDraft {
    pub scope: ExportScope,
    pub review: Arc<LocalPackExportReview>,
    pub fields: [Entity<TextInput>; 7],
    pub rights: bool,
}

pub(super) const EXPORT_LABELS: [&str; 7] = [
    "Pack name",
    "Pack ID",
    "Version",
    "Author",
    "License ID",
    "Attribution",
    "Description (optional)",
];
const EXAMPLES: [&str; 7] = [
    "Project icons",
    "project-icons",
    "1.0.0",
    "Creator or team name",
    "Your chosen license, e.g. MIT",
    "Required creator credits",
    "What’s included",
];

impl ExportDraft {
    fn new(scope: ExportScope, review: LocalPackExportReview, cx: &mut Context<Studio>) -> Self {
        let values = [
            scope.label().to_owned(),
            folderpainter_core::commands::packs::sanitize_slug(scope.label()),
            "1.0.0".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ];
        let fields = std::array::from_fn(|i| {
            cx.new(|cx| {
                let mut field = TextInput::new(EXAMPLES[i], &values[i], cx);
                field.set_label(EXPORT_LABELS[i], cx);
                field
            })
        });
        for input in &fields {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Changed) {
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            scope,
            review: Arc::new(review),
            fields,
            rights: false,
        }
    }
    pub fn options(&self, cx: &Context<Studio>) -> Option<PackExportOptions> {
        let [
            name,
            pack_id,
            version,
            author_name,
            license_id,
            attribution,
            description,
        ] = self
            .fields
            .each_ref()
            .map(|field| field.read(cx).value().trim().to_owned());
        if !self.rights
            || !folderpainter_core::commands::packs::is_valid_slug(&pack_id)
            || [&name, &version, &author_name, &license_id, &attribution]
                .into_iter()
                .any(|s| s.is_empty())
            || [&name, &version, &author_name, &license_id]
                .into_iter()
                .any(|s| s.chars().count() > 120)
            || attribution.chars().count() > 700
            || description.chars().count() > 1500
        {
            return None;
        }
        let (collection_id, icon_ids, include_entire_library) = self.scope.selector();
        Some(PackExportOptions {
            collection_id,
            icon_ids,
            include_entire_library,
            output_path: String::new(),
            pack_id,
            name,
            description,
            version,
            author_name,
            author_url: None,
            license_id,
            attribution,
            homepage: None,
            tags: vec![],
            acknowledge_license_responsibility: true,
        })
    }
}

#[derive(Default)]
pub(super) enum Screen {
    #[default]
    Overview,
    Import(ImportDraft),
    Export(Box<ExportDraft>),
    Remove(Box<InstalledPackSummary>),
}

#[derive(Default)]
pub(super) struct PackHub {
    pub screen: Screen,
    pub installed: Vec<InstalledPackSummary>,
    pub collections: Vec<LibraryCollection>,
}

impl PackHub {
    pub fn overview(&self) -> bool {
        matches!(self.screen, Screen::Overview)
    }
    pub fn has_focus(&self, window: &Window, cx: &Context<Studio>) -> bool {
        let Screen::Export(draft) = &self.screen else {
            return false;
        };
        draft
            .fields
            .iter()
            .any(|field| gpui::Focusable::focus_handle(field, cx).is_focused(window))
    }
    pub fn theme_fields(&self, dark: bool, cx: &mut Context<Studio>) {
        if let Screen::Export(draft) = &self.screen {
            for field in &draft.fields {
                field.update(cx, |input, cx| input.set_dark(dark, cx));
            }
        }
    }
}

impl Studio {
    pub(super) fn review_pack_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.run(
            "Checking archive and icon credits…",
            false,
            cx,
            move |b| {
                let review = b.preview_local_pack(&path)?;
                let thumbs = review
                    .preview()
                    .icons
                    .iter()
                    .take(9)
                    .filter_map(|icon| {
                        from_url(&icon.preview_data_url).map(|picture| (icon.name.clone(), picture))
                    })
                    .collect::<Vec<_>>();
                Ok((review, b.collections()?, thumbs))
            },
            |this, (review, collections, thumbs), cx| {
                this.page = Page::Packs;
                this.symbols.section = symbols::Section::Packs;
                this.pack_hub.collections = collections;
                this.pack_hub.screen = Screen::Import(ImportDraft {
                    review: Arc::new(review),
                    destination: Default::default(),
                    skip_duplicates: true,
                    favorites: false,
                    refresh_same: false,
                    thumbs,
                });
                this.notice = Notice::Quiet;
                cx.notify();
            },
        );
    }

    pub(super) fn install_reviewed_pack(&mut self, cx: &mut Context<Self>) {
        let (Some(bridge), Screen::Import(draft)) = (&self.bridge, &self.pack_hub.screen) else {
            return;
        };
        let job = bridge.for_pack_install();
        let review = draft.review.clone();
        let options = draft.options();
        self.active = Some(job);
        self.run(
            "Installing the reviewed pack…",
            true,
            cx,
            move |b| b.install_local_pack(&review, &options),
            |this, report, cx| {
                if report.status == "cancelled" {
                    this.notice =
                        Notice::Hint("Install cancelled. No pack changes were kept.".into());
                    return;
                }
                let summary = format!(
                    "{} · {} added · {} updated · {} skipped",
                    match report.status.as_str() {
                        "installed" => "Pack installed".into(),
                        "updated" => "Pack updated".into(),
                        "skipped" => "Already installed".into(),
                        other => other.replace('_', " "),
                    },
                    report.imported_count,
                    report.updated_count,
                    report.skipped_count
                );
                this.notice = match report.warnings.first() {
                    Some(message) => Notice::Hint(format!("{summary}. {message}")),
                    None => Notice::Good(summary),
                };
                this.show_section(symbols::Section::Packs, cx);
            },
        );
    }

    pub(super) fn review_pack_export(&mut self, scope: ExportScope, cx: &mut Context<Self>) {
        let (collection, ids, entire) = scope.selector();
        self.run(
            "Checking which icons and credits can be exported…",
            false,
            cx,
            move |b| b.inspect_local_pack_export(collection.as_deref(), &ids, entire),
            move |this, review, cx| {
                this.page = Page::Packs;
                this.symbols.section = symbols::Section::Packs;
                this.pack_hub.screen =
                    Screen::Export(Box::new(ExportDraft::new(scope, review, cx)));
                this.notice = Notice::Quiet;
            },
        );
    }

    pub(super) fn save_reviewed_pack(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Screen::Export(draft) = &self.pack_hub.screen else {
            return;
        };
        let Some(mut options) = draft.options(cx) else {
            self.notice = Notice::Warn(
                "Complete the pack details and confirm redistribution rights first.".into(),
            );
            return;
        };
        let Some(bridge) = self.bridge.as_ref().map(NativeBridge::for_pack_install) else {
            return;
        };
        let review = draft.review.clone();
        let predicted = format!("{}.folderpack", options.pack_id);
        self.busy = Some(CHOOSING_EXPORT_PATH);
        let directory = cx.background_spawn(async move {
            let home = std::env::home_dir()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));
            export_directory(home)
        });
        cx.spawn(async move |this, cx| {
            let directory = directory.await;
            let Ok(Some(dialog)) = this.update(cx, |this, cx| {
                if this.busy != Some(CHOOSING_EXPORT_PATH) {
                    return None;
                }
                if !this.is_current_export(&review) {
                    this.busy = None;
                    cx.notify();
                    return None;
                }
                Some(cx.prompt_for_new_path(&directory, Some(&predicted)))
            }) else {
                return;
            };
            let result = dialog.await;
            let _ = this.update(cx, move |this, cx| {
                if this.busy != Some(CHOOSING_EXPORT_PATH) {
                    return;
                }
                this.busy = None;
                if !this.is_current_export(&review) {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(Ok(Some(mut destination))) => {
                        if destination.extension().is_none() {
                            destination.set_extension("folderpack");
                        }
                        let Some(path) = destination.to_str() else {
                            this.notice =
                                Notice::Warn("The output filename could not be read.".into());
                            cx.notify();
                            return;
                        };
                        options.output_path = path.to_owned();
                        this.active = Some(bridge);
                        this.run(
                            "Writing the reviewed pack…",
                            false,
                            cx,
                            move |b| b.export_local_pack(&review, &options),
                            |this, report, cx| {
                                this.notice = Notice::Good(format!(
                                    "Exported {} icons to {}.",
                                    report.icon_count, report.output_path
                                ));
                                this.show_section(symbols::Section::Packs, cx);
                            },
                        );
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        this.notice =
                            Notice::Warn(format!("Could not open the save dialog: {error}"))
                    }
                    Err(_) => {
                        this.notice = Notice::Warn("The save dialog closed unexpectedly.".into())
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn is_current_export(&self, review: &Arc<LocalPackExportReview>) -> bool {
        let Screen::Export(draft) = &self.pack_hub.screen else {
            return false;
        };
        Arc::ptr_eq(&draft.review, review)
    }

    pub(super) fn remove_reviewed_pack(&mut self, cx: &mut Context<Self>) {
        let Screen::Remove(pack) = &self.pack_hub.screen else {
            return;
        };
        let pack = pack.clone();
        self.run(
            "Removing pack from My Icons…",
            false,
            cx,
            move |b| b.uninstall_local_pack(&pack, true),
            |this, report, cx| {
                this.notice = Notice::Good(format!(
                    "Pack removed. {} customized icons kept; applied files were preserved.",
                    report.preserved_customized_count
                ));
                this.show_section(symbols::Section::Packs, cx);
            },
        );
    }
}

#[cfg(test)]
mod export_directory_tests {
    use super::export_directory;
    use std::fs;

    #[test]
    fn export_starts_in_downloads_only_if_it_is_a_directory() {
        let home = tempfile::tempdir().unwrap();
        let downloads = home.path().join("Downloads");
        assert_eq!(export_directory(home.path().to_path_buf()), home.path());
        fs::write(&downloads, b"not a directory").unwrap();
        assert_eq!(export_directory(home.path().to_path_buf()), home.path());
        fs::remove_file(&downloads).unwrap();
        fs::create_dir(&downloads).unwrap();
        assert_eq!(export_directory(home.path().to_path_buf()), downloads);
    }
}
