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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ExportScope {
    Icon { id: String, name: String },
    Icons { ids: Vec<String>, name: String },
    Collection { id: String, name: String },
    Everything,
}

impl ExportScope {
    pub fn label(&self) -> &str {
        match self {
            Self::Icon { name, .. } | Self::Icons { name, .. } | Self::Collection { name, .. } => {
                name
            }
            Self::Everything => "All of My Icons",
        }
    }

    fn selector(&self) -> (Option<String>, Vec<String>, bool) {
        match self {
            Self::Icon { id, .. } => (None, vec![id.clone()], false),
            Self::Icons { ids, .. } => (None, ids.clone(), false),
            Self::Collection { id, .. } => (Some(id.clone()), vec![], false),
            Self::Everything => (None, vec![], true),
        }
    }
}

pub(super) fn is_png_exportable(icon: &LibraryIconView) -> bool {
    icon.file_exists
        && !icon.provider_id.to_ascii_lowercase().contains("folder11")
        && !icon
            .provider_id
            .to_ascii_lowercase()
            .contains("minecraft11")
        && !icon.source_type.to_ascii_lowercase().contains("personal")
}

pub(super) fn selected_export_ids_for_mode(
    selecting: bool,
    checked: &std::collections::BTreeSet<String>,
    active_id: Option<&str>,
) -> Option<Vec<String>> {
    if selecting {
        (!checked.is_empty()).then(|| checked.iter().cloned().collect())
    } else {
        active_id.map(|id| vec![id.to_owned()])
    }
}

pub(super) fn export_scope_for_ids(
    icons: &[LibraryIconView],
    ids: &[String],
) -> Option<ExportScope> {
    let chosen: Vec<&LibraryIconView> = ids
        .iter()
        .filter_map(|id| icons.iter().find(|icon| &icon.id == id))
        .collect();
    match chosen.as_slice() {
        [] => None,
        [only] => Some(ExportScope::Icon {
            id: only.id.clone(),
            name: only.display_name.clone(),
        }),
        many => Some(ExportScope::Icons {
            ids: many.iter().map(|icon| icon.id.clone()).collect(),
            name: "Selected icons".to_owned(),
        }),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ExportFieldNote {
    Info(String),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ExportValidation {
    pub normalized_pack_id: String,
    pub field_notes: [Option<ExportFieldNote>; 7],
    pub blocker: Option<String>,
}

impl ExportValidation {
    pub fn is_valid(&self) -> bool {
        self.blocker.is_none()
    }
}

pub(super) fn validate_export_draft(values: [&str; 7], rights: bool) -> ExportValidation {
    let [
        name,
        raw_pack_id,
        version,
        author_name,
        license_id,
        attribution,
        description,
    ] = values.map(str::trim);
    let normalized_pack_id = raw_pack_id.to_ascii_lowercase();
    let mut field_notes: [Option<ExportFieldNote>; 7] = std::array::from_fn(|_| None);
    let mut missing = Vec::new();
    let mut first_error: Option<String> = None;

    if name.is_empty() {
        missing.push("Pack name");
    } else if name.chars().count() > 120 {
        let msg = "Pack name must be 120 characters or fewer.".to_owned();
        first_error = Some(msg.clone());
        field_notes[0] = Some(ExportFieldNote::Error(msg));
    }

    if raw_pack_id.is_empty() {
        missing.push("Pack ID");
    } else if !folderpainter_core::commands::packs::is_valid_slug(&normalized_pack_id) {
        let msg = "Pack ID must start with a letter or number and use only letters, numbers, '-', '_', or '.' (max 64, no '..').".to_owned();
        if first_error.is_none() {
            first_error = Some("Fix the Pack ID format.".to_owned());
        }
        field_notes[1] = Some(ExportFieldNote::Error(msg));
    } else if raw_pack_id != normalized_pack_id {
        field_notes[1] = Some(ExportFieldNote::Info(format!(
            "Will be saved in lowercase as \"{normalized_pack_id}\"."
        )));
    }

    for (idx, value, label) in [
        (2, version, "Version"),
        (3, author_name, "Author"),
        (4, license_id, "License ID"),
    ] {
        if value.is_empty() {
            missing.push(label);
        } else if value.chars().count() > 120 {
            let msg = format!("{label} must be 120 characters or fewer.");
            if first_error.is_none() {
                first_error = Some(msg.clone());
            }
            field_notes[idx] = Some(ExportFieldNote::Error(msg));
        }
    }

    if attribution.is_empty() {
        missing.push("Attribution");
    } else if attribution.chars().count() > 700 {
        let msg = "Attribution must be 700 characters or fewer.".to_owned();
        if first_error.is_none() {
            first_error = Some(msg.clone());
        }
        field_notes[5] = Some(ExportFieldNote::Error(msg));
    }

    if description.chars().count() > 1500 {
        let msg = "Description must be 1500 characters or fewer.".to_owned();
        if first_error.is_none() {
            first_error = Some(msg.clone());
        }
        field_notes[6] = Some(ExportFieldNote::Error(msg));
    }

    let blocker = if !missing.is_empty() {
        Some(format!("Complete required fields: {}.", missing.join(", ")))
    } else if let Some(err) = first_error {
        Some(err)
    } else if !rights {
        Some("Confirm you have permission to share these icons.".to_owned())
    } else {
        None
    };

    ExportValidation {
        normalized_pack_id,
        field_notes,
        blocker,
    }
}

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
    pub fn validation(&self, cx: &Context<Studio>) -> ExportValidation {
        let values = self
            .fields
            .each_ref()
            .map(|field| field.read(cx).value().trim().to_owned());
        validate_export_draft(values.each_ref().map(String::as_str), self.rights)
    }
    pub fn options(&self, cx: &Context<Studio>) -> Option<PackExportOptions> {
        let [
            name,
            raw_pack_id,
            version,
            author_name,
            license_id,
            attribution,
            description,
        ] = self
            .fields
            .each_ref()
            .map(|field| field.read(cx).value().trim().to_owned());
        let validation = validate_export_draft(
            [
                name.as_str(),
                raw_pack_id.as_str(),
                version.as_str(),
                author_name.as_str(),
                license_id.as_str(),
                attribution.as_str(),
                description.as_str(),
            ],
            self.rights,
        );
        if !validation.is_valid() {
            return None;
        }
        let (collection_id, icon_ids, include_entire_library) = self.scope.selector();
        Some(PackExportOptions {
            collection_id,
            icon_ids,
            include_entire_library,
            output_path: String::new(),
            pack_id: validation.normalized_pack_id,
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
        if matches!(&scope, ExportScope::Icons { ids, .. } if ids.is_empty()) {
            self.notice = Notice::Hint("Select at least one icon to export.".into());
            cx.notify();
            return;
        }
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
    use super::{
        ExportFieldNote, export_directory, selected_export_ids_for_mode, validate_export_draft,
    };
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

    #[test]
    fn multi_selected_export_uses_checked_ids_and_never_stale_active_icon() {
        let mut selected = std::collections::BTreeSet::new();
        assert!(selected_export_ids_for_mode(true, &selected, Some("stale-active")).is_none());

        selected.insert("id-silver".into());
        assert_eq!(
            selected_export_ids_for_mode(true, &selected, Some("stale-active")),
            Some(vec!["id-silver".to_owned()])
        );

        selected.insert("id-coral".into());
        assert_eq!(
            selected_export_ids_for_mode(true, &selected, Some("stale-active")),
            Some(vec!["id-coral".to_owned(), "id-silver".to_owned()])
        );

        assert_eq!(
            selected_export_ids_for_mode(false, &selected, Some("active-only")),
            Some(vec!["active-only".to_owned()])
        );
    }

    #[test]
    fn export_draft_normalizes_uppercase_pack_id_and_reports_field_errors() {
        let valid_upper = validate_export_draft(
            [
                "Pastelles",
                "PSTL",
                "1.0.0",
                "Zacchino",
                "MIT",
                "Zacchino",
                "10 classic pastelle folder icons",
            ],
            true,
        );
        assert!(valid_upper.is_valid());
        assert_eq!(valid_upper.normalized_pack_id, "pstl");
        assert_eq!(
            valid_upper.field_notes[1],
            Some(ExportFieldNote::Info(
                "Will be saved in lowercase as \"pstl\".".to_owned()
            ))
        );
        assert_eq!(valid_upper.blocker, None);

        let invalid_id = validate_export_draft(
            [
                "Pastelles",
                "My Pack!",
                "1.0.0",
                "Zacchino",
                "MIT",
                "Zacchino",
                "",
            ],
            true,
        );
        assert!(!invalid_id.is_valid());
        assert!(matches!(
            invalid_id.field_notes[1],
            Some(ExportFieldNote::Error(_))
        ));
        assert_eq!(
            invalid_id.blocker.as_deref(),
            Some("Fix the Pack ID format.")
        );

        let missing_rights = validate_export_draft(
            [
                "Pastelles",
                "pstl",
                "1.0.0",
                "Zacchino",
                "MIT",
                "Zacchino",
                "",
            ],
            false,
        );
        assert!(!missing_rights.is_valid());
        assert_eq!(
            missing_rights.blocker.as_deref(),
            Some("Confirm you have permission to share these icons.")
        );
    }
}
