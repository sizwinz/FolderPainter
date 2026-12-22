use crate::storage::db::{StorageStore, canonical_folder_key, now_unix_secs};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryIconView {
    pub id: String,
    pub asset_id: String,
    pub display_name: String,
    pub source_type: String,
    pub provider_id: String,
    pub attribution: Option<String>,
    pub is_favorite: bool,
    pub pinned_order: Option<i32>,
    pub preview_data_url: Option<String>,
    pub file_path: String,
    pub sha256: String,
    pub byte_size: u64,
    pub variant_count: u32,
    pub max_dimension: u32,
    pub preserved_original_ico: bool,
    pub is_legacy_preserved: bool,
    pub source_format: String,
    pub use_count: u32,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub collection_ids: Vec<String>,
    #[serde(default)]
    pub design_json: Option<String>,
    #[serde(default = "default_file_exists")]
    pub file_exists: bool,
}

fn default_file_exists() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryCollection {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub icon_count: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryQuery {
    pub search: Option<String>,
    pub collection_id: Option<String>,
    pub favorites_only: bool,
    pub recent_only: bool,
    pub pinned_only: bool,
    pub source_type: Option<String>,
    pub sort_by: Option<String>,
    #[serde(default)]
    pub provider_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveIconInput {
    pub display_name: String,
    pub ico_bytes: Vec<u8>,
    pub legacy_preserved_path: Option<PathBuf>,
    pub source_type: String,
    pub provider_id: String,
    pub source_sha256: Option<String>,
    pub original_filename: Option<String>,
    pub attribution: Option<String>,
    pub preview_data_url: Option<String>,
    pub variant_count: u32,
    pub max_dimension: u32,
    pub preserved_original_ico: bool,
    pub source_format: String,
    pub collection_id: Option<String>,
    pub skip_if_duplicate: bool,
    pub design_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedIconOutcome {
    pub icon: LibraryIconView,
    pub deduplicated_asset: bool,
    pub already_in_collection: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeletionImpact {
    pub requested_count: usize,
    pub referenced_in_history_count: usize,
    pub pinned_count: usize,
    pub shared_asset_count: usize,
    pub legacy_file_count: usize,
    pub unreferenced_managed_files: Vec<String>,
    pub warning_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteIconsResult {
    pub deleted_metadata_count: usize,
    pub purged_files_count: usize,
    pub preserved_files_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderRecord {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub is_online: bool,
    pub is_verified: bool,
    pub enabled: bool,
    pub hidden: bool,
    pub license_name: String,
    pub attribution_text: Option<String>,
    pub homepage_url: Option<String>,
    pub updated_at: i64,
}

fn default_thumbnail_size() -> String {
    "md".to_string()
}

fn default_copy_icon_to_folder() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySettings {
    pub default_workspace: String,
    pub disable_all_online_providers: bool,
    pub hide_builtin_collections: bool,
    pub hide_online_collections: bool,
    pub community_catalog_url: Option<String>,
    pub language: String,
    pub theme: String,
    pub auto_check_updates: bool,
    pub confirm_before_destructive: bool,
    pub default_import_recursive: bool,
    pub default_skip_duplicates: bool,
    #[serde(default = "default_copy_icon_to_folder")]
    pub default_copy_icon_to_folder: bool,
    pub reduced_motion: bool,
    pub high_contrast_focus: bool,
    pub show_preview_backdrop: bool,
    #[serde(default = "default_thumbnail_size")]
    pub thumbnail_size: String,
    #[serde(default)]
    pub offline_png_dir: Option<String>,
    #[serde(default)]
    pub add_downloads_to_library: bool,
    pub hide_legacy_discovery_banner: bool,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            default_workspace: "presets".to_string(),
            disable_all_online_providers: true,
            hide_builtin_collections: false,
            hide_online_collections: false,
            community_catalog_url: None,
            language: "en".to_string(),
            theme: "light".to_string(),
            auto_check_updates: true,
            confirm_before_destructive: true,
            default_import_recursive: false,
            default_skip_duplicates: true,
            default_copy_icon_to_folder: default_copy_icon_to_folder(),
            reduced_motion: false,
            high_contrast_focus: false,
            show_preview_backdrop: false,
            thumbnail_size: default_thumbnail_size(),
            offline_png_dir: None,
            add_downloads_to_library: false,
            hide_legacy_discovery_banner: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuSectionConfig {
    pub id: String,
    pub enabled: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMenuConfig {
    #[serde(default = "default_menu_sections")]
    pub section_order: Vec<ContextMenuSectionConfig>,
    #[serde(default = "default_max_pinned_icons")]
    pub max_pinned_icons: usize,
    #[serde(default = "default_max_favorite_icons")]
    pub max_favorite_icons: usize,
    #[serde(default = "default_max_recent_icons")]
    pub max_recent_icons: usize,
    #[serde(default)]
    pub sync_favorites_to_menu: bool,
    #[serde(default)]
    pub enabled_presets: Vec<String>,
    #[serde(default = "default_true")]
    pub include_restore_action: bool,
    #[serde(default = "default_true")]
    pub include_open_app_action: bool,
    #[serde(default = "default_true")]
    pub include_import_action: bool,
    #[serde(default)]
    pub custom_pin_titles: HashMap<String, String>,
    #[serde(default = "default_menu_title")]
    pub menu_title: String,
}

fn default_true() -> bool {
    true
}

fn default_max_pinned_icons() -> usize {
    10
}

fn default_max_favorite_icons() -> usize {
    5
}

fn default_max_recent_icons() -> usize {
    5
}

fn default_menu_title() -> String {
    "Change Folder Icon".to_string()
}

pub fn default_menu_sections() -> Vec<ContextMenuSectionConfig> {
    vec![
        ContextMenuSectionConfig {
            id: "pinned".to_string(),
            enabled: true,
            label: "Pinned Icons".to_string(),
        },
        ContextMenuSectionConfig {
            id: "presets".to_string(),
            enabled: true,
            label: "Color Presets".to_string(),
        },
        ContextMenuSectionConfig {
            id: "favorites".to_string(),
            enabled: false,
            label: "Favorite Icons".to_string(),
        },
        ContextMenuSectionConfig {
            id: "recent".to_string(),
            enabled: false,
            label: "Recently Used Icons".to_string(),
        },
        ContextMenuSectionConfig {
            id: "actions".to_string(),
            enabled: true,
            label: "Folder Actions".to_string(),
        },
    ]
}

impl Default for ContextMenuConfig {
    fn default() -> Self {
        Self {
            section_order: default_menu_sections(),
            max_pinned_icons: default_max_pinned_icons(),
            max_favorite_icons: default_max_favorite_icons(),
            max_recent_icons: default_max_recent_icons(),
            sync_favorites_to_menu: false,
            enabled_presets: Vec::new(),
            include_restore_action: true,
            include_open_app_action: true,
            include_import_action: true,
            custom_pin_titles: HashMap::new(),
            menu_title: default_menu_title(),
        }
    }
}

fn normalize_context_menu_config(mut cfg: ContextMenuConfig) -> ContextMenuConfig {
    cfg.max_pinned_icons = cfg.max_pinned_icons.clamp(1, 24);
    cfg.max_favorite_icons = cfg.max_favorite_icons.clamp(1, 16);
    cfg.max_recent_icons = cfg.max_recent_icons.clamp(1, 16);
    if cfg.menu_title.trim().is_empty() {
        cfg.menu_title = default_menu_title();
    } else {
        cfg.menu_title = cfg.menu_title.trim().chars().take(64).collect();
    }
    let defaults = default_menu_sections();
    let allowed: HashSet<&str> = defaults.iter().map(|s| s.id.as_str()).collect();
    let mut seen = HashSet::new();
    let mut cleaned = Vec::new();
    for sec in cfg.section_order {
        if allowed.contains(sec.id.as_str()) && seen.insert(sec.id.clone()) {
            cleaned.push(sec);
        }
    }
    for def in defaults {
        if seen.insert(def.id.clone()) {
            cleaned.push(def);
        }
    }
    cfg.section_order = cleaned;
    cfg
}

pub(crate) fn atomic_write_durable_ico(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if dest.exists() {
        return Ok(());
    }
    let parent = dest
        .parent()
        .ok_or_else(|| format!("Invalid destination path {}", dest.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("Failed to create durable assets dir: {e}"))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".fp_asset_")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| format!("Failed to allocate temp asset file: {e}"))?;
    tmp.write_all(bytes)
        .map_err(|e| format!("Failed to write temp asset file: {e}"))?;
    tmp.flush()
        .map_err(|e| format!("Failed to flush temp asset file: {e}"))?;
    match tmp.persist(dest) {
        Ok(_) => Ok(()),
        Err(e) if dest.exists() => {
            let _ = e;
            Ok(())
        }
        Err(e) => Err(format!("Failed to persist durable ICO asset: {}", e.error)),
    }
}

fn fetch_icon_collections(
    conn: &rusqlite::Connection,
    icon_id: &str,
) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT collection_id FROM collection_memberships WHERE icon_id = ?1 ORDER BY added_at ASC")
        .map_err(|e| format!("Failed to prepare collection membership query: {e}"))?;
    let rows = stmt
        .query_map([icon_id], |r| r.get::<_, String>(0))
        .map_err(|e| format!("Failed to query icon collections: {e}"))?;
    let mut ids = Vec::new();
    for r in rows {
        ids.push(r.map_err(|e| format!("Failed to decode collection id: {e}"))?);
    }
    Ok(ids)
}

fn fetch_collections_map_for_icons(
    conn: &rusqlite::Connection,
    icon_ids: &[String],
) -> Result<HashMap<String, Vec<String>>, String> {
    let mut map: HashMap<String, Vec<String>> = HashMap::with_capacity(icon_ids.len());
    if icon_ids.is_empty() {
        return Ok(map);
    }

    for chunk in icon_ids.chunks(500) {
        let placeholders = (1..=chunk.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT icon_id, collection_id FROM collection_memberships WHERE icon_id IN ({placeholders}) ORDER BY added_at ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("Failed to prepare batch collection lookup: {e}"))?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let mut rows = stmt
            .query(params_refs.as_slice())
            .map_err(|e| format!("Failed executing batch collection lookup: {e}"))?;
        while let Some(row) = rows.next().map_err(|e| format!("Row read error: {e}"))? {
            let icon_id: String = row.get(0).map_err(|e| e.to_string())?;
            let col_id: String = row.get(1).map_err(|e| e.to_string())?;
            map.entry(icon_id).or_default().push(col_id);
        }
    }

    Ok(map)
}

fn map_icon_row_with_collections(
    row: &rusqlite::Row<'_>,
    collection_ids: Vec<String>,
) -> Result<LibraryIconView, String> {
    let file_path: String = row.get(9).map_err(|e| e.to_string())?;
    let file_exists = std::path::Path::new(&file_path).exists();
    Ok(LibraryIconView {
        id: row.get(0).map_err(|e| e.to_string())?,
        asset_id: row.get(1).map_err(|e| e.to_string())?,
        display_name: row.get(2).map_err(|e| e.to_string())?,
        source_type: row.get(3).map_err(|e| e.to_string())?,
        provider_id: row.get(4).map_err(|e| e.to_string())?,
        attribution: row.get(5).map_err(|e| e.to_string())?,
        is_favorite: row.get::<_, i64>(6).map_err(|e| e.to_string())? != 0,
        pinned_order: row.get(7).map_err(|e| e.to_string())?,
        preview_data_url: row.get(8).map_err(|e| e.to_string())?,
        file_path,
        file_exists,
        sha256: row.get(10).map_err(|e| e.to_string())?,
        byte_size: row.get::<_, i64>(11).map_err(|e| e.to_string())?.max(0) as u64,
        variant_count: row.get::<_, i64>(12).map_err(|e| e.to_string())?.max(1) as u32,
        max_dimension: row.get::<_, i64>(13).map_err(|e| e.to_string())?.max(16) as u32,
        preserved_original_ico: row.get::<_, i64>(14).map_err(|e| e.to_string())? != 0,
        is_legacy_preserved: row.get::<_, i64>(15).map_err(|e| e.to_string())? != 0,
        source_format: row.get(16).map_err(|e| e.to_string())?,
        use_count: row.get::<_, i64>(17).map_err(|e| e.to_string())?.max(0) as u32,
        last_used_at: row.get(18).map_err(|e| e.to_string())?,
        created_at: row.get(19).map_err(|e| e.to_string())?,
        updated_at: row.get(20).map_err(|e| e.to_string())?,
        collection_ids,
        design_json: row.get(21).map_err(|e| e.to_string())?,
    })
}

fn map_icon_row(
    conn: &rusqlite::Connection,
    row: &rusqlite::Row<'_>,
) -> Result<LibraryIconView, String> {
    let id: String = row.get(0).map_err(|e| e.to_string())?;
    let collection_ids = fetch_icon_collections(conn, &id)?;
    map_icon_row_with_collections(row, collection_ids)
}

const ICON_SELECT_COLS: &str = "
    i.id, i.asset_id, i.display_name, i.source_type, i.provider_id,
    i.attribution, i.is_favorite, i.pinned_order, i.preview_data_url,
    a.file_path, a.sha256, a.byte_size, a.variant_count, a.max_dimension,
    a.preserved_original_ico, a.is_legacy_preserved, a.source_format,
    i.use_count, i.last_used_at, i.created_at, i.updated_at, i.design_json
";

struct AssetUpsertParams<'a> {
    asset_bytes: &'a [u8],
    legacy_preserved_path: Option<&'a Path>,
    variant_count: u32,
    max_dimension: u32,
    preserved_original_ico: bool,
    source_format: &'a str,
    now: i64,
}

fn ensure_icon_asset_tx(
    tx: &Transaction<'_>,
    paths: &crate::storage::paths::AppPaths,
    params_in: AssetUpsertParams<'_>,
) -> Result<(String, String, bool), String> {
    let asset_sha = sha256_hex(params_in.asset_bytes);
    let existing_asset: Option<(String, String)> = tx
        .query_row(
            "SELECT id, file_path FROM icon_assets WHERE sha256 = ?1",
            [&asset_sha],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Asset deduplication lookup failed: {e}"))?;

    if let Some((existing_id, existing_path)) = existing_asset {
        if Path::new(&existing_path).exists() {
            return Ok((existing_id, asset_sha, true));
        }
        let (target_path, healed_legacy) = if let Some(legacy_p) = params_in.legacy_preserved_path {
            (legacy_p.to_path_buf(), 1i64)
        } else {
            let managed = paths
                .library_assets_dir()
                .join(format!("{}.ico", &asset_sha[..24]));
            atomic_write_durable_ico(&managed, params_in.asset_bytes)?;
            (managed, 0i64)
        };
        tx.execute(
            "UPDATE icon_assets SET file_path = ?2, byte_size = ?3, is_legacy_preserved = ?4 WHERE id = ?1",
            params![
                existing_id,
                target_path.to_string_lossy().into_owned(),
                params_in.asset_bytes.len() as i64,
                healed_legacy
            ],
        )
        .map_err(|e| format!("Failed restoring missing asset path: {e}"))?;
        return Ok((existing_id, asset_sha, false));
    }

    let (durable_path, is_legacy_preserved) =
        if let Some(legacy_p) = params_in.legacy_preserved_path {
            (legacy_p.to_path_buf(), 1i64)
        } else {
            let managed = paths
                .library_assets_dir()
                .join(format!("{}.ico", &asset_sha[..24]));
            atomic_write_durable_ico(&managed, params_in.asset_bytes)?;
            (managed, 0i64)
        };
    let new_asset_id = Uuid::new_v4().to_string();
    tx.execute(
        "
        INSERT INTO icon_assets (
            id, sha256, file_path, byte_size, variant_count, max_dimension,
            preserved_original_ico, is_legacy_preserved, source_format, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        ",
        params![
            new_asset_id,
            asset_sha,
            durable_path.to_string_lossy().into_owned(),
            params_in.asset_bytes.len() as i64,
            params_in.variant_count.max(1) as i64,
            params_in.max_dimension.max(16) as i64,
            if params_in.preserved_original_ico {
                1
            } else {
                0
            },
            is_legacy_preserved,
            params_in.source_format,
            params_in.now
        ],
    )
    .map_err(|e| format!("Failed to register icon_asset: {e}"))?;
    Ok((new_asset_id, asset_sha, false))
}

impl StorageStore {
    pub fn get_library_icon(&self, icon_id: &str) -> Result<Option<LibraryIconView>, String> {
        let conn = self.connect()?;
        let sql = format!(
            "SELECT {ICON_SELECT_COLS} FROM icons i JOIN icon_assets a ON a.id = i.asset_id WHERE i.id = ?1"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("Prepare icon fetch failed: {e}"))?;
        let mut rows = stmt
            .query([icon_id])
            .map_err(|e| format!("Icon query failed: {e}"))?;
        if let Some(row) = rows.next().map_err(|e| format!("Row read failed: {e}"))? {
            Ok(Some(map_icon_row(&conn, row)?))
        } else {
            Ok(None)
        }
    }

    pub fn find_icon_by_source_sha256(
        &self,
        source_sha256: &str,
    ) -> Result<Option<LibraryIconView>, String> {
        let conn = self.connect()?;
        let sql = format!(
            "SELECT {ICON_SELECT_COLS} FROM icons i JOIN icon_assets a ON a.id = i.asset_id WHERE i.source_sha256 = ?1 LIMIT 1"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("Prepare source sha fetch failed: {e}"))?;
        let mut rows = stmt
            .query([source_sha256])
            .map_err(|e| format!("Source sha query failed: {e}"))?;
        if let Some(row) = rows.next().map_err(|e| format!("Row read failed: {e}"))? {
            let view = map_icon_row(&conn, row)?;
            if Path::new(&view.file_path).exists() {
                return Ok(Some(view));
            }
        }
        Ok(None)
    }

    pub fn save_icon_to_library(&self, input: SaveIconInput) -> Result<SavedIconOutcome, String> {
        if input.ico_bytes.is_empty() && input.legacy_preserved_path.is_none() {
            return Err("Cannot save empty icon payload".to_string());
        }
        let asset_bytes = if let Some(ref p) = input.legacy_preserved_path {
            if !input.ico_bytes.is_empty() {
                input.ico_bytes.clone()
            } else {
                fs::read(p)
                    .map_err(|e| format!("Failed to read existing icon {}: {e}", p.display()))?
            }
        } else {
            input.ico_bytes.clone()
        };

        let now = now_unix_secs();

        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting library save transaction: {e}"))?;

        let (asset_id, _asset_sha, deduplicated_asset) = ensure_icon_asset_tx(
            &tx,
            &self.paths,
            AssetUpsertParams {
                asset_bytes: &asset_bytes,
                legacy_preserved_path: input.legacy_preserved_path.as_deref(),
                variant_count: input.variant_count,
                max_dimension: input.max_dimension,
                preserved_original_ico: input.preserved_original_ico,
                source_format: &input.source_format,
                now,
            },
        )?;

        let existing_icon_id: Option<String> = if input.skip_if_duplicate {
            tx.query_row(
                "SELECT id FROM icons WHERE asset_id = ?1 LIMIT 1",
                [&asset_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Icon duplicate check failed: {e}"))?
        } else {
            None
        };

        let icon_id = if let Some(id) = existing_icon_id {
            if input.preview_data_url.is_some() || input.design_json.is_some() {
                tx.execute(
                    "UPDATE icons SET preview_data_url = COALESCE(preview_data_url, ?2), source_sha256 = COALESCE(source_sha256, ?3), design_json = COALESCE(?4, design_json), updated_at = ?5 WHERE id = ?1",
                    params![id, input.preview_data_url, input.source_sha256, input.design_json, now],
                )
                .map_err(|e| format!("Failed updating deduplicated icon metadata: {e}"))?;
            }
            id
        } else {
            let new_id = Uuid::new_v4().to_string();
            let clean_name = if input.display_name.trim().is_empty() {
                "Custom Icon".to_string()
            } else {
                input.display_name.trim().to_string()
            };
            tx.execute(
                "
                INSERT INTO icons (
                    id, asset_id, display_name, source_type, provider_id,
                    source_sha256, original_filename, attribution, is_favorite,
                    pinned_order, preview_data_url, use_count, last_used_at,
                    created_at, updated_at, design_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, NULL, ?9, 0, NULL, ?10, ?10, ?11)
                ",
                params![
                    new_id,
                    asset_id,
                    clean_name,
                    input.source_type,
                    input.provider_id,
                    input.source_sha256,
                    input.original_filename,
                    input.attribution,
                    input.preview_data_url,
                    now,
                    input.design_json
                ],
            )
            .map_err(|e| format!("Failed to insert library icon record: {e}"))?;
            new_id
        };

        let mut already_in_collection = false;
        if let Some(ref col_id) = input.collection_id {
            let inserted = tx
                .execute(
                    "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                    params![col_id, icon_id, now],
                )
                .map_err(|e| format!("Failed adding icon to collection: {e}"))?;
            already_in_collection = inserted == 0;
        }

        tx.commit()
            .map_err(|e| format!("Failed committing library save: {e}"))?;

        let icon = self
            .get_library_icon(&icon_id)?
            .ok_or_else(|| "Saved icon record disappeared immediately".to_string())?;
        Ok(SavedIconOutcome {
            icon,
            deduplicated_asset,
            already_in_collection,
        })
    }

    pub fn update_designed_library_icon(
        &self,
        icon_id: &str,
        display_name: Option<&str>,
        ico_bytes: Vec<u8>,
        preview_data_url: Option<String>,
        design_json: String,
    ) -> Result<SavedIconOutcome, String> {
        self.update_design_in_transaction(
            icon_id,
            display_name,
            ico_bytes,
            preview_data_url,
            design_json,
            None,
        )
    }

    pub(crate) fn update_designed_library_icon_if_current(
        &self,
        icon_id: &str,
        expected_asset: &str,
        expected_document: &str,
        ico_bytes: Vec<u8>,
        preview_data_url: Option<String>,
        design_json: String,
    ) -> Result<SavedIconOutcome, String> {
        self.update_design_in_transaction(
            icon_id,
            None,
            ico_bytes,
            preview_data_url,
            design_json,
            Some((expected_asset, expected_document)),
        )
    }

    fn update_design_in_transaction(
        &self,
        icon_id: &str,
        display_name: Option<&str>,
        ico_bytes: Vec<u8>,
        preview_data_url: Option<String>,
        design_json: String,
        expected: Option<(&str, &str)>,
    ) -> Result<SavedIconOutcome, String> {
        if ico_bytes.is_empty() {
            return Err("Cannot update icon with empty payload".to_string());
        }
        let now = now_unix_secs();

        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting library icon update transaction: {e}"))?;

        let existing = tx
            .query_row(
                "SELECT asset_id, design_json, provider_id, source_type FROM icons WHERE id = ?1",
                [icon_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("Failed looking up icon for update: {e}"))?
            .ok_or_else(|| "Saved icon not found".to_string())?;
        if let Some((asset, document)) = expected
            && (existing.0 != asset
                || existing.2 != "local-library"
                || existing.3 != "designed"
                || existing
                    .1
                    .as_deref()
                    .is_none_or(|raw| sha256_hex(raw.as_bytes()) != document))
        {
            return Err(
                "This saved design changed after you opened it. Reopen it or save a copy.".into(),
            );
        }
        let preserved_json =
            crate::storage::design::preserve_design_document_assets(&self.paths, &design_json)?;

        // Write/deduplicate a brand-new asset row so folders referencing the prior ICO file stay intact.
        let (new_asset_id, asset_sha, deduplicated_asset) = ensure_icon_asset_tx(
            &tx,
            &self.paths,
            AssetUpsertParams {
                asset_bytes: &ico_bytes,
                legacy_preserved_path: None,
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: false,
                source_format: "ico",
                now,
            },
        )?;

        let clean_name = display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        tx.execute(
            "UPDATE icons
             SET asset_id = ?2,
                 display_name = COALESCE(?3, display_name),
                 preview_data_url = COALESCE(?4, preview_data_url),
                 design_json = ?5,
                 updated_at = ?6
             WHERE id = ?1",
            params![
                icon_id,
                new_asset_id,
                clean_name,
                preview_data_url,
                preserved_json,
                now
            ],
        )
        .map_err(|e| format!("Failed updating library icon record: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed committing library icon update: {e}"))?;
        drop(conn);

        let icon = self
            .get_library_icon(icon_id)?
            .ok_or_else(|| "Updated icon record disappeared immediately".to_string())?;
        let _ = self.record_design_snapshot(
            &preserved_json,
            &asset_sha,
            Some(&icon.file_path),
            Some(&icon.id),
            Some(&icon.display_name),
        );
        Ok(SavedIconOutcome {
            icon,
            deduplicated_asset,
            already_in_collection: false,
        })
    }

    pub fn list_collections(&self) -> Result<Vec<LibraryCollection>, String> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "
                SELECT c.id, c.name, c.description, c.sort_order,
                       COUNT(cm.icon_id) AS icon_count,
                       c.created_at, c.updated_at
                FROM collections c
                LEFT JOIN collection_memberships cm ON cm.collection_id = c.id
                GROUP BY c.id
                ORDER BY c.sort_order ASC, LOWER(c.name) ASC
                ",
            )
            .map_err(|e| format!("Failed preparing collections query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LibraryCollection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    sort_order: row.get(3)?,
                    icon_count: row.get::<_, i64>(4)?.max(0) as u32,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })
            .map_err(|e| format!("Failed listing collections: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Failed decoding collection row: {e}"))?);
        }
        Ok(out)
    }

    pub fn create_collection(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<LibraryCollection, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Collection name cannot be empty".to_string());
        }
        let desc = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed beginning create_collection transaction: {e}"))?;

        let dup: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM collections WHERE LOWER(name) = LOWER(?1)",
                [trimmed],
                |r| r.get(0),
            )
            .map_err(|e| format!("Failed checking collection uniqueness: {e}"))?;
        if dup > 0 {
            return Err(format!("A collection named '{trimmed}' already exists"));
        }

        let max_order: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -1) FROM collections",
                [],
                |r| r.get(0),
            )
            .map_err(|e| format!("Failed computing collection order: {e}"))?;
        let id = Uuid::new_v4().to_string();
        let now = now_unix_secs();

        tx.execute(
            "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, trimmed, desc, max_order + 1, now],
        )
        .map_err(|e| format!("Failed creating collection: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed committing collection creation: {e}"))?;

        Ok(LibraryCollection {
            id,
            name: trimmed.to_string(),
            description: desc,
            sort_order: max_order + 1,
            icon_count: 0,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn get_or_create_collection(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<LibraryCollection, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Collection name cannot be empty".to_string());
        }
        let conn = self.connect()?;
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM collections WHERE LOWER(name) = LOWER(?1)",
                [trimmed],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed looking up collection '{trimmed}': {e}"))?;
        if let Some(id) = existing_id
            && let Some(col) = self.list_collections()?.into_iter().find(|c| c.id == id)
        {
            return Ok(col);
        }
        match self.create_collection(trimmed, description) {
            Ok(c) => Ok(c),
            Err(_) => self
                .list_collections()?
                .into_iter()
                .find(|c| c.name.eq_ignore_ascii_case(trimmed))
                .ok_or_else(|| format!("Failed to resolve collection '{trimmed}'")),
        }
    }

    pub fn update_collection(
        &self,
        collection_id: &str,
        new_name: &str,
        description: Option<&str>,
    ) -> Result<(), String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Collection name cannot be empty".to_string());
        }
        let desc = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed beginning update_collection transaction: {e}"))?;

        let conflict: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM collections WHERE LOWER(name) = LOWER(?1) AND id != ?2",
                params![trimmed, collection_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("Failed checking collection rename conflict: {e}"))?;
        if conflict > 0 {
            return Err(format!(
                "Another collection named '{trimmed}' already exists"
            ));
        }

        let affected = tx
            .execute(
                "UPDATE collections SET name = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
                params![collection_id, trimmed, desc, now_unix_secs()],
            )
            .map_err(|e| format!("Failed updating collection: {e}"))?;
        if affected == 0 {
            return Err("Collection not found".to_string());
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn reorder_collections(&self, ordered_ids: &[String]) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting reorder_collections transaction: {e}"))?;
        let now = now_unix_secs();
        for (idx, col_id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE collections SET sort_order = ?2, updated_at = ?3 WHERE id = ?1",
                params![col_id, idx as i32, now],
            )
            .map_err(|e| format!("Failed updating sort order for collection {col_id}: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn delete_collection(&self, collection_id: &str) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting delete_collection transaction: {e}"))?;
        // ON DELETE CASCADE cleans collection_memberships ONLY; icons and icon_assets remain intact.
        let affected = tx
            .execute("DELETE FROM collections WHERE id = ?1", [collection_id])
            .map_err(|e| format!("Failed deleting collection: {e}"))?;
        if affected == 0 {
            return Err("Collection not found".to_string());
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn add_icons_to_collection(
        &self,
        icon_ids: &[String],
        collection_id: &str,
    ) -> Result<usize, String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting add_icons_to_collection transaction: {e}"))?;
        let now = now_unix_secs();
        let mut added = 0usize;
        for icon_id in icon_ids {
            added += tx
                .execute(
                    "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                    params![collection_id, icon_id, now],
                )
                .map_err(|e| format!("Failed assigning icon {icon_id}: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;
        Ok(added)
    }

    pub fn remove_icons_from_collection(
        &self,
        icon_ids: &[String],
        collection_id: &str,
    ) -> Result<usize, String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| {
                format!("Failed starting remove_icons_from_collection transaction: {e}")
            })?;
        let mut removed = 0usize;
        for icon_id in icon_ids {
            removed += tx
                .execute(
                    "DELETE FROM collection_memberships WHERE collection_id = ?1 AND icon_id = ?2",
                    params![collection_id, icon_id],
                )
                .map_err(|e| format!("Failed removing icon {icon_id} from collection: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;
        Ok(removed)
    }

    pub fn move_icons_between_collections(
        &self,
        icon_ids: &[String],
        from_collection_id: &str,
        to_collection_id: &str,
    ) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting move_icons transaction: {e}"))?;
        let now = now_unix_secs();
        for icon_id in icon_ids {
            tx.execute(
                "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                params![to_collection_id, icon_id, now],
            )
            .map_err(|e| format!("Failed linking icon {icon_id} to target collection: {e}"))?;
            tx.execute(
                "DELETE FROM collection_memberships WHERE collection_id = ?1 AND icon_id = ?2",
                params![from_collection_id, icon_id],
            )
            .map_err(|e| format!("Failed unlinking icon {icon_id} from source collection: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn rename_library_icon(&self, icon_id: &str, new_name: &str) -> Result<(), String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("Icon name cannot be empty".to_string());
        }
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting icon rename transaction: {e}"))?;
        let affected = tx
            .execute(
                "UPDATE icons SET display_name = ?2, updated_at = ?3 WHERE id = ?1",
                params![icon_id, trimmed, now_unix_secs()],
            )
            .map_err(|e| format!("Failed updating icon name: {e}"))?;
        if affected == 0 {
            return Err("Icon not found".to_string());
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn query_library_icons(
        &self,
        query: &LibraryQuery,
    ) -> Result<Vec<LibraryIconView>, String> {
        let conn = self.connect()?;
        let mut sql = format!(
            "SELECT DISTINCT {ICON_SELECT_COLS} FROM icons i JOIN icon_assets a ON a.id = i.asset_id LEFT JOIN providers prov ON prov.id = i.provider_id"
        );
        if query.collection_id.is_some() {
            sql.push_str(" JOIN collection_memberships cm ON cm.icon_id = i.id");
        }
        let mut conditions: Vec<String> = vec![
            "(prov.id IS NULL OR prov.kind != 'pack' OR (prov.enabled = 1 AND prov.hidden = 0))"
                .to_string(),
        ];
        let mut bind_vals: Vec<String> = Vec::new();

        if let Some(ref pid) = query.provider_id
            && !pid.trim().is_empty()
        {
            bind_vals.push(pid.trim().to_string());
            conditions.push(format!("i.provider_id = ?{}", bind_vals.len()));
        }

        if let Some(ref col_id) = query.collection_id {
            bind_vals.push(col_id.clone());
            conditions.push(format!("cm.collection_id = ?{}", bind_vals.len()));
        }
        if query.favorites_only {
            conditions.push("i.is_favorite = 1".to_string());
        }
        if query.recent_only {
            conditions.push("i.last_used_at IS NOT NULL".to_string());
        }
        if query.pinned_only {
            conditions.push("i.pinned_order IS NOT NULL".to_string());
        }
        if let Some(ref st) = query.source_type {
            if st == "generated_all" {
                conditions.push(
                    "i.source_type IN ('generated', 'designed', 'generated_color', 'generated_preset')"
                        .to_string(),
                );
            } else if !st.trim().is_empty() {
                bind_vals.push(st.trim().to_string());
                conditions.push(format!("i.source_type = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref search) = query.search {
            let clean = search.trim();
            if !clean.is_empty() {
                let escaped = clean
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_");
                let pat = format!("%{escaped}%");
                bind_vals.push(pat);
                let p_idx = bind_vals.len();
                conditions.push(format!(
                    "(i.display_name LIKE ?{p_idx} ESCAPE '\\' OR COALESCE(i.original_filename, '') LIKE ?{p_idx} ESCAPE '\\' OR COALESCE(i.attribution, '') LIKE ?{p_idx} ESCAPE '\\' OR a.sha256 LIKE ?{p_idx} ESCAPE '\\')"
                ));
            }
        }

        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }

        let order_clause = if query.pinned_only {
            "i.pinned_order ASC, i.updated_at DESC"
        } else {
            match query.sort_by.as_deref().unwrap_or("newest") {
                "name" | "name_asc" => "LOWER(i.display_name) ASC, i.created_at DESC",
                "name_desc" => "LOWER(i.display_name) DESC, i.created_at DESC",
                "recent" => "COALESCE(i.last_used_at, 0) DESC, i.updated_at DESC",
                "most_used" => "i.use_count DESC, COALESCE(i.last_used_at, 0) DESC",
                "favorites" | "favorites_first" => "i.is_favorite DESC, i.updated_at DESC",
                _ => "i.created_at DESC, i.updated_at DESC",
            }
        };
        sql.push_str(" ORDER BY ");
        sql.push_str(order_clause);

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("Failed preparing library query: {e}"))?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = bind_vals
            .iter()
            .map(|s| s as &dyn rusqlite::ToSql)
            .collect();
        let mut rows = stmt
            .query(params_refs.as_slice())
            .map_err(|e| format!("Failed executing library query: {e}"))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(|e| format!("Row error: {e}"))? {
            out.push(map_icon_row_with_collections(row, Vec::new())?);
        }
        drop(rows);
        drop(stmt);

        if !out.is_empty() {
            let icon_ids: Vec<String> = out.iter().map(|icon| icon.id.clone()).collect();
            let mut collections_map = fetch_collections_map_for_icons(&conn, &icon_ids)?;
            for icon in &mut out {
                if let Some(cols) = collections_map.remove(&icon.id) {
                    icon.collection_ids = cols;
                }
            }
        }
        Ok(out)
    }

    pub fn set_icons_favorite(&self, icon_ids: &[String], favorite: bool) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting favorite toggle transaction: {e}"))?;
        let flag = if favorite { 1i64 } else { 0i64 };
        let now = now_unix_secs();
        for icon_id in icon_ids {
            tx.execute(
                "UPDATE icons SET is_favorite = ?2, updated_at = ?3 WHERE id = ?1",
                params![icon_id, flag, now],
            )
            .map_err(|e| format!("Failed updating favorite for {icon_id}: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn set_icon_pinned(&self, icon_id: &str, pinned: bool) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting pin transaction: {e}"))?;
        let now = now_unix_secs();
        if pinned {
            let asset_path: Option<String> = tx
                .query_row(
                    "SELECT a.file_path FROM icons i JOIN icon_assets a ON a.id = i.asset_id WHERE i.id = ?1",
                    [icon_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("Failed checking icon asset path: {e}"))?;
            let Some(path_str) = asset_path else {
                return Err("Icon not found".to_string());
            };
            if !Path::new(&path_str).is_file() {
                return Err(format!(
                    "Cannot pin icon because its .ico asset is missing from disk: {path_str}"
                ));
            }
            let max_order: i32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(pinned_order), 0) FROM icons WHERE pinned_order IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| format!("Failed determining pin order: {e}"))?;
            let affected = tx
                .execute(
                    "UPDATE icons SET pinned_order = COALESCE(pinned_order, ?2), updated_at = ?3 WHERE id = ?1",
                    params![icon_id, max_order + 1, now],
                )
                .map_err(|e| format!("Failed pinning icon: {e}"))?;
            if affected == 0 {
                return Err("Icon not found".to_string());
            }
        } else {
            let affected = tx
                .execute(
                    "UPDATE icons SET pinned_order = NULL, updated_at = ?2 WHERE id = ?1",
                    params![icon_id, now],
                )
                .map_err(|e| format!("Failed unpinning icon: {e}"))?;
            if affected == 0 {
                return Err("Icon not found".to_string());
            }
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn reorder_pinned_icons(&self, ordered_icon_ids: &[String]) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting pin reorder transaction: {e}"))?;
        let now = now_unix_secs();
        let mut next_order: i32 = 1;
        let mut seen = HashSet::new();

        for icon_id in ordered_icon_ids {
            if !seen.insert(icon_id.as_str()) {
                continue;
            }
            let updated = tx
                .execute(
                    "UPDATE icons SET pinned_order = ?2, updated_at = ?3 WHERE id = ?1 AND pinned_order IS NOT NULL",
                    params![icon_id, next_order, now],
                )
                .map_err(|e| format!("Failed reordering pinned icon '{icon_id}': {e}"))?;
            if updated > 0 {
                next_order += 1;
            }
        }

        // Preserve any remaining pinned icons stably after explicit ordered IDs
        let mut remaining_ids = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT id FROM icons WHERE pinned_order IS NOT NULL ORDER BY pinned_order ASC, updated_at DESC")
                .map_err(|e| format!("Failed querying remaining pinned icons: {e}"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Failed reading pinned ids: {e}"))?;
            for id in rows.flatten() {
                if !seen.contains(id.as_str()) {
                    remaining_ids.push(id);
                }
            }
        }
        for id in remaining_ids {
            tx.execute(
                "UPDATE icons SET pinned_order = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, next_order, now],
            )
            .map_err(|e| format!("Failed assigning trailing pin order: {e}"))?;
            next_order += 1;
        }

        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn find_missing_pinned_icons(&self) -> Result<Vec<LibraryIconView>, String> {
        let pinned = self.query_library_icons(&LibraryQuery {
            pinned_only: true,
            ..Default::default()
        })?;
        Ok(pinned
            .into_iter()
            .filter(|icon| !Path::new(&icon.file_path).is_file())
            .collect())
    }

    pub fn unpin_missing_icons(&self) -> Result<usize, String> {
        let missing = self.find_missing_pinned_icons()?;
        if missing.is_empty() {
            return Ok(0);
        }
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting unpin missing transaction: {e}"))?;
        let now = now_unix_secs();
        let mut count = 0usize;
        for icon in &missing {
            let affected = tx
                .execute(
                    "UPDATE icons SET pinned_order = NULL, updated_at = ?2 WHERE id = ?1",
                    params![icon.id, now],
                )
                .map_err(|e| format!("Failed unpinning missing icon '{}': {e}", icon.id))?;
            count += affected;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;
        Ok(count)
    }

    pub fn record_successful_icon_application(
        &self,
        icon_path: &str,
        folder_path: &str,
        operation_id: Option<&str>,
    ) -> Result<usize, String> {
        let target_key = canonical_folder_key(icon_path);
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting usage record transaction: {e}"))?;

        let mut matching_ids = Vec::new();
        {
            let mut stmt = tx
                .prepare(
                    "SELECT i.id, a.file_path FROM icons i JOIN icon_assets a ON a.id = i.asset_id",
                )
                .map_err(|e| format!("Failed preparing usage match scan: {e}"))?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| format!("Failed scanning icons for usage update: {e}"))?;
            for row in rows {
                let (id, fp) = row.map_err(|e| format!("Row read failed: {e}"))?;
                if canonical_folder_key(&fp) == target_key {
                    matching_ids.push(id);
                }
            }
        }

        let now = now_unix_secs();
        let count = matching_ids.len();
        for icon_id in matching_ids {
            tx.execute(
                "UPDATE icons SET use_count = use_count + 1, last_used_at = ?2, updated_at = ?2 WHERE id = ?1",
                params![icon_id, now],
            )
            .map_err(|e| format!("Failed incrementing usage count: {e}"))?;
            tx.execute(
                "INSERT INTO icon_usage (icon_id, folder_path, operation_id, used_at) VALUES (?1, ?2, ?3, ?4)",
                params![icon_id, folder_path, operation_id, now],
            )
            .map_err(|e| format!("Failed inserting icon_usage record: {e}"))?;
        }
        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;
        Ok(count)
    }

    pub fn get_icon_deletion_impact(&self, icon_ids: &[String]) -> Result<DeletionImpact, String> {
        let conn = self.connect()?;
        let id_set: HashSet<&str> = icon_ids.iter().map(String::as_str).collect();
        let mut referenced_history = 0usize;
        let mut pinned = 0usize;
        let mut shared = 0usize;
        let mut legacy = 0usize;
        let mut unreferenced_managed = Vec::new();

        let mut active_history_keys: HashSet<String> = HashSet::new();
        {
            let mut stmt = conn
                .prepare(
                    "
                    SELECT DISTINCT val FROM (
                        SELECT target_icon AS val FROM operations WHERE stack_state IN ('undo', 'redo') OR status = 'in_progress'
                        UNION
                        SELECT applied_icon AS val FROM operation_items
                        UNION
                        SELECT original_icon_resource AS val FROM operation_items
                    ) WHERE val IS NOT NULL
                    ",
                )
                .map_err(|e| format!("Failed preparing history asset scan: {e}"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Failed scanning history references: {e}"))?;
            for path in rows.flatten() {
                active_history_keys.insert(canonical_folder_key(&path));
            }
        }

        let managed_root_key =
            canonical_folder_key(&self.paths.library_assets_dir().to_string_lossy());
        let mut seen_assets = HashSet::new();

        for icon_id in icon_ids {
            let row: Option<(String, String, i64, Option<i32>)> = conn
                .query_row(
                    "
                    SELECT a.id, a.file_path, a.is_legacy_preserved, i.pinned_order
                    FROM icons i
                    JOIN icon_assets a ON a.id = i.asset_id
                    WHERE i.id = ?1
                    ",
                    [icon_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| format!("Failed inspecting icon {icon_id}: {e}"))?;

            let Some((asset_id, file_path, is_legacy, pinned_order)) = row else {
                continue;
            };
            if pinned_order.is_some() {
                pinned += 1;
            }
            if !seen_assets.insert(asset_id.clone()) {
                continue;
            }
            if is_legacy != 0 {
                legacy += 1;
            }
            let remaining_refs: i64 = {
                let mut stmt = conn
                    .prepare("SELECT id FROM icons WHERE asset_id = ?1")
                    .map_err(|e| format!("Failed counting asset refs: {e}"))?;
                let rows = stmt
                    .query_map([&asset_id], |r| r.get::<_, String>(0))
                    .map_err(|e| format!("Failed reading asset refs: {e}"))?;
                let mut rem = 0i64;
                for r in rows {
                    if let Ok(other_id) = r
                        && !id_set.contains(other_id.as_str())
                    {
                        rem += 1;
                    }
                }
                rem
            };
            if remaining_refs > 0 {
                shared += 1;
            }
            let key = canonical_folder_key(&file_path);
            let in_history = active_history_keys.contains(&key);
            if in_history {
                referenced_history += 1;
            }
            if remaining_refs == 0
                && !in_history
                && is_legacy == 0
                && key.starts_with(&managed_root_key)
            {
                unreferenced_managed.push(file_path);
            }
        }

        let warning_message = format!(
            "Removing metadata from My Icons hides entries safely while keeping physical .ico files on disk unless purge is requested. Windows folders copied or customized externally cannot all be tracked automatically: {referenced_history} referenced by undo/redo history, {pinned} pinned to Explorer menu, {legacy} legacy-preserved."
        );

        Ok(DeletionImpact {
            requested_count: icon_ids.len(),
            referenced_in_history_count: referenced_history,
            pinned_count: pinned,
            shared_asset_count: shared,
            legacy_file_count: legacy,
            unreferenced_managed_files: unreferenced_managed,
            warning_message,
        })
    }

    pub fn delete_library_icons(
        &self,
        icon_ids: &[String],
        purge_unused_file: bool,
    ) -> Result<DeleteIconsResult, String> {
        let impact = self.get_icon_deletion_impact(icon_ids)?;
        let allowed_purge_keys: HashSet<String> = if purge_unused_file {
            impact
                .unreferenced_managed_files
                .iter()
                .map(|p| canonical_folder_key(p))
                .collect()
        } else {
            HashSet::new()
        };

        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting delete_library_icons transaction: {e}"))?;

        let mut touched_assets: Vec<(String, String, i64)> = Vec::new();
        let mut deleted_metadata = 0usize;
        for icon_id in icon_ids {
            if let Some((asset_id, file_path, is_legacy)) = tx
                .query_row(
                    "SELECT a.id, a.file_path, a.is_legacy_preserved FROM icons i JOIN icon_assets a ON a.id = i.asset_id WHERE i.id = ?1",
                    [icon_id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
                )
                .optional()
                .map_err(|e| format!("Failed querying asset before delete: {e}"))?
            {
                deleted_metadata += tx
                    .execute("DELETE FROM icons WHERE id = ?1", [icon_id])
                    .map_err(|e| format!("Failed deleting icon {icon_id}: {e}"))?;
                touched_assets.push((asset_id, file_path, is_legacy));
            }
        }

        let mut purge_candidates: Vec<(String, String)> = Vec::new();
        let mut preserved_count = 0usize;
        let mut seen_assets = HashSet::new();
        for (asset_id, file_path, is_legacy) in touched_assets {
            if !seen_assets.insert(asset_id.clone()) {
                continue;
            }
            let remaining: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM icons WHERE asset_id = ?1",
                    [&asset_id],
                    |r| r.get(0),
                )
                .map_err(|e| format!("Failed counting remaining asset refs: {e}"))?;
            let key = canonical_folder_key(&file_path);
            if purge_unused_file
                && remaining == 0
                && is_legacy == 0
                && allowed_purge_keys.contains(&key)
            {
                tx.execute("DELETE FROM icon_assets WHERE id = ?1", [&asset_id])
                    .map_err(|e| format!("Failed pruning orphaned icon_asset: {e}"))?;
                purge_candidates.push((asset_id, file_path));
            } else {
                preserved_count += 1;
            }
        }

        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;

        let mut purged_files = 0usize;
        for (_asset_id, file_path) in purge_candidates {
            let p = Path::new(&file_path);
            if p.exists() && fs::remove_file(p).is_ok() {
                purged_files += 1;
            }
        }

        Ok(DeleteIconsResult {
            deleted_metadata_count: deleted_metadata,
            purged_files_count: purged_files,
            preserved_files_count: preserved_count,
        })
    }

    pub fn list_providers(&self) -> Result<Vec<ProviderRecord>, String> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "
                SELECT id, name, kind, is_online, is_verified, enabled, hidden,
                       license_name, attribution_text, homepage_url, updated_at
                FROM providers
                ORDER BY is_online ASC, name ASC
                ",
            )
            .map_err(|e| format!("Failed preparing providers query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ProviderRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    kind: row.get(2)?,
                    is_online: row.get::<_, i64>(3)? != 0,
                    is_verified: row.get::<_, i64>(4)? != 0,
                    enabled: row.get::<_, i64>(5)? != 0,
                    hidden: row.get::<_, i64>(6)? != 0,
                    license_name: row.get(7)?,
                    attribution_text: row.get(8)?,
                    homepage_url: row.get(9)?,
                    updated_at: row.get(10)?,
                })
            })
            .map_err(|e| format!("Failed querying providers: {e}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| format!("Failed decoding provider row: {e}"))?);
        }
        Ok(out)
    }

    pub fn set_provider_preferences(
        &self,
        provider_id: &str,
        enabled: bool,
        hidden: bool,
    ) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting provider update transaction: {e}"))?;
        let verified: Option<i64> = tx
            .query_row(
                "SELECT is_verified FROM providers WHERE id = ?1",
                [provider_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed checking provider verification status: {e}"))?;
        let Some(is_verified) = verified else {
            return Err(format!("Provider '{provider_id}' not found"));
        };
        if enabled && is_verified == 0 {
            return Err(format!(
                "Provider '{provider_id}' cannot be enabled because its licensing/API terms are unverified"
            ));
        }
        tx.execute(
            "UPDATE providers SET enabled = ?2, hidden = ?3, updated_at = ?4 WHERE id = ?1",
            params![
                provider_id,
                if enabled { 1i64 } else { 0i64 },
                if hidden { 1i64 } else { 0i64 },
                now_unix_secs()
            ],
        )
        .map_err(|e| format!("Failed updating provider preferences: {e}"))?;
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ensure_provider_registered(
        &self,
        provider_id: &str,
        name: &str,
        kind: &str,
        is_online: bool,
        is_verified: bool,
        license_name: &str,
        attribution_text: Option<&str>,
    ) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting provider registration transaction: {e}"))?;
        tx.execute(
            "
            INSERT OR IGNORE INTO providers (
                id, name, kind, is_online, is_verified, enabled, hidden,
                license_name, attribution_text, homepage_url, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, NULL, ?9)
            ",
            params![
                provider_id,
                name,
                kind,
                if is_online { 1i64 } else { 0i64 },
                if is_verified { 1i64 } else { 0i64 },
                if is_verified { 1i64 } else { 0i64 },
                license_name,
                attribution_text,
                now_unix_secs()
            ],
        )
        .map_err(|e| format!("Failed registering provider '{provider_id}': {e}"))?;
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }

    pub fn effective_offline_png_dir(&self) -> PathBuf {
        self.get_library_settings()
            .ok()
            .and_then(|s| s.offline_png_dir)
            .map(|raw| PathBuf::from(raw.trim()))
            .filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
            .unwrap_or_else(|| self.paths.offline_png_dir())
    }

    pub fn get_library_settings(&self) -> Result<LibrarySettings, String> {
        let base = match self.get_meta("library_settings")? {
            Some(raw) => serde_json::from_str::<LibrarySettings>(&raw)
                .map_err(|e| format!("Corrupt library_settings metadata: {e}"))?,
            None => LibrarySettings::default(),
        };
        if let Some(ref ini_path) = self.paths.portable_ini_path {
            return Ok(crate::storage::portable::read_portable_settings(
                ini_path, base,
            ));
        }
        Ok(base)
    }

    pub fn save_library_settings(&self, settings: &LibrarySettings) -> Result<(), String> {
        let json = serde_json::to_string(settings)
            .map_err(|e| format!("Failed serializing library settings: {e}"))?;
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed beginning settings write transaction: {e}"))?;
        tx.execute(
            "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('library_settings', ?1)",
            [json],
        )
        .map_err(|e| format!("Failed persisting library_settings: {e}"))?;
        tx.commit().map_err(|e| format!("Commit failed: {e}"))?;
        if let Some(ref ini_path) = self.paths.portable_ini_path {
            crate::storage::portable::write_portable_settings(ini_path, settings)?;
        }
        Ok(())
    }

    pub fn get_context_menu_config(&self) -> Result<ContextMenuConfig, String> {
        let Some(raw) = self.get_meta("context_menu_config")? else {
            return Ok(ContextMenuConfig::default());
        };
        let parsed = serde_json::from_str::<ContextMenuConfig>(&raw)
            .map_err(|e| format!("Corrupt context_menu_config metadata: {e}"))?;
        Ok(normalize_context_menu_config(parsed))
    }

    pub fn save_context_menu_config(&self, config: &ContextMenuConfig) -> Result<(), String> {
        let normalized = normalize_context_menu_config(config.clone());
        let json = serde_json::to_string(&normalized)
            .map_err(|e| format!("Failed serializing context_menu_config: {e}"))?;
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting context menu config transaction: {e}"))?;
        tx.execute(
            "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('context_menu_config', ?1)",
            [json],
        )
        .map_err(|e| format!("Failed persisting context_menu_config: {e}"))?;
        tx.commit().map_err(|e| format!("Commit failed: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::db::NewOperationItem;
    use crate::storage::paths::AppPaths;
    use tempfile::tempdir;

    #[test]
    fn test_library_deduplication_collections_favorites_pinning_and_safe_deletion() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        let col_work = store
            .create_collection("Work", Some("Project folders"))
            .unwrap();
        let col_dev = store.create_collection("Dev", None).unwrap();

        let bytes = b"fake-ico-payload-unique-1".to_vec();
        let saved1 = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Blue Folder".into(),
                ico_bytes: bytes.clone(),
                legacy_preserved_path: None,
                source_type: "imported".into(),
                provider_id: "local-library".into(),
                source_sha256: Some(sha256_hex(&bytes)),
                original_filename: Some("blue.ico".into()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 256,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: Some(col_work.id.clone()),
                skip_if_duplicate: true,
                design_json: None,
            })
            .expect("first save should succeed");
        assert!(!saved1.deduplicated_asset);
        let physical_path = PathBuf::from(&saved1.icon.file_path);
        assert!(physical_path.exists());

        let saved2 = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Blue Folder Copy".into(),
                ico_bytes: bytes.clone(),
                legacy_preserved_path: None,
                source_type: "imported".into(),
                provider_id: "local-library".into(),
                source_sha256: Some(sha256_hex(&bytes)),
                original_filename: Some("blue2.ico".into()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 256,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: Some(col_dev.id.clone()),
                skip_if_duplicate: true,
                design_json: None,
            })
            .expect("second save should deduplicate");
        assert!(saved2.deduplicated_asset);
        assert_eq!(saved2.icon.file_path, saved1.icon.file_path);

        store
            .set_icons_favorite(std::slice::from_ref(&saved1.icon.id), true)
            .unwrap();
        let favs = store
            .query_library_icons(&LibraryQuery {
                favorites_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(favs.len(), 1);
        assert!(favs[0].pinned_order.is_none());

        store.set_icon_pinned(&saved1.icon.id, true).unwrap();
        store
            .set_icons_favorite(std::slice::from_ref(&saved1.icon.id), false)
            .unwrap();
        let pinned = store
            .query_library_icons(&LibraryQuery {
                pinned_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(pinned.len(), 1);
        assert!(!pinned[0].is_favorite);

        store.delete_collection(&col_work.id).unwrap();
        let remaining = store.query_library_icons(&LibraryQuery::default()).unwrap();
        assert_eq!(remaining.len(), 1);
        assert!(physical_path.exists());

        let del_res = store
            .delete_library_icons(&[saved1.icon.id], false)
            .unwrap();
        assert_eq!(del_res.deleted_metadata_count, 1);
        assert_eq!(del_res.purged_files_count, 0);
        assert!(physical_path.exists());
    }

    #[test]
    fn test_collection_reorder_move_usage_and_history_purge_protection() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();

        let c1 = store.create_collection("Alpha", None).unwrap();
        let c2 = store.create_collection("Beta", None).unwrap();
        store
            .reorder_collections(&[c2.id.clone(), c1.id.clone()])
            .unwrap();
        let ordered = store.list_collections().unwrap();
        assert_eq!(ordered[0].id, c2.id);
        assert_eq!(ordered[1].id, c1.id);

        let ico_a = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Icon A".into(),
                ico_bytes: b"payload-a".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 256,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: Some(c1.id.clone()),
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap()
            .icon;

        let ico_b = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Icon B".into(),
                ico_bytes: b"payload-b".to_vec(),
                legacy_preserved_path: None,
                source_type: "generated".into(),
                provider_id: "builtin-presets".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: false,
                source_format: "generated".into(),
                collection_id: Some(c1.id.clone()),
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap()
            .icon;

        store
            .move_icons_between_collections(std::slice::from_ref(&ico_a.id), &c1.id, &c2.id)
            .unwrap();
        let in_c2 = store
            .query_library_icons(&LibraryQuery {
                collection_id: Some(c2.id),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(in_c2.len(), 1);
        assert_eq!(in_c2[0].id, ico_a.id);

        // Usage recording updates use_count and recent sort
        store
            .record_successful_icon_application(&ico_b.file_path, r"C:\Proj", Some("op-x"))
            .unwrap();
        let recents = store
            .query_library_icons(&LibraryQuery {
                recent_only: true,
                sort_by: Some("recent".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].id, ico_b.id);
        assert_eq!(recents[0].use_count, 1);

        // History-referenced physical file MUST NOT be deleted even with purge_unused_file = true
        let op = store
            .begin_operation(
                "apply",
                r"C:\UsedFolder",
                "UsedFolder",
                Some(&ico_a.file_path),
                false,
                None,
                &[NewOperationItem {
                    folder_path: r"C:\UsedFolder".into(),
                    original_icon_resource: None,
                    original_icon_index: None,
                    original_desktop_ini_existed: false,
                    original_desktop_ini_raw: None,
                    original_folder_attrs: 0x10,
                    applied_icon: Some(ico_a.file_path.clone()),
                    ..Default::default()
                }],
            )
            .unwrap();
        store
            .finalize_operation(&op.operation_id, "completed", true, 1, 0, 0, 0, None)
            .unwrap();

        let impact = store
            .get_icon_deletion_impact(&[ico_a.id.clone(), ico_b.id.clone()])
            .unwrap();
        assert_eq!(impact.referenced_in_history_count, 1);
        assert_eq!(impact.unreferenced_managed_files.len(), 1);

        let purged = store
            .delete_library_icons(&[ico_a.id, ico_b.id], true)
            .unwrap();
        assert_eq!(purged.deleted_metadata_count, 2);
        assert_eq!(purged.purged_files_count, 1);
        assert_eq!(purged.preserved_files_count, 1);
        assert!(Path::new(&ico_a.file_path).exists());
        assert!(!Path::new(&ico_b.file_path).exists());
    }

    #[test]
    fn test_pinned_reordering_custom_titles_missing_assets_and_context_menu_config() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();

        let ico1 = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Alpha".into(),
                ico_bytes: b"\x00\x00\x01\x00\x01\x00alpha".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: Some("alpha.ico".into()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap()
            .icon;

        let ico2 = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Beta".into(),
                ico_bytes: b"\x00\x00\x01\x00\x01\x00beta".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: Some("beta.ico".into()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap()
            .icon;

        store.set_icon_pinned(&ico1.id, true).unwrap();
        store.set_icon_pinned(&ico2.id, true).unwrap();

        // Reorder pins [ico2, ico1]
        store
            .reorder_pinned_icons(&[ico2.id.clone(), ico1.id.clone()])
            .unwrap();
        let pinned = store
            .query_library_icons(&LibraryQuery {
                pinned_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(pinned[0].id, ico2.id);
        assert_eq!(pinned[1].id, ico1.id);
        assert!(!pinned[0].is_favorite);

        // Customize context menu config with limits, sync, and custom label
        let mut cfg = store.get_context_menu_config().unwrap();
        cfg.max_pinned_icons = 6;
        cfg.sync_favorites_to_menu = true;
        cfg.include_import_action = true;
        cfg.custom_pin_titles
            .insert(ico2.id.clone(), "Release Tag".to_string());
        store.save_context_menu_config(&cfg).unwrap();
        let reloaded = store.get_context_menu_config().unwrap();
        assert_eq!(reloaded.max_pinned_icons, 6);
        assert!(reloaded.sync_favorites_to_menu);
        assert_eq!(
            reloaded.custom_pin_titles.get(&ico2.id).map(String::as_str),
            Some("Release Tag")
        );

        // Simulate missing physical file for ico1 -> detected cleanly and unpinnable
        fs::remove_file(&ico1.file_path).unwrap();
        let missing = store.find_missing_pinned_icons().unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, ico1.id);
        let removed_missing = store.unpin_missing_icons().unwrap();
        assert_eq!(removed_missing, 1);
        assert!(store.find_missing_pinned_icons().unwrap().is_empty());
    }

    #[test]
    fn test_library_generated_all_like_escape_and_healed_legacy_flag() {
        let tmp = tempdir().unwrap();
        let store = StorageStore::open(AppPaths::with_roots(
            tmp.path().join("data"),
            tmp.path().join("legacy"),
        ))
        .unwrap();

        store
            .save_icon_to_library(SaveIconInput {
                display_name: "Blue Color".into(),
                ico_bytes: b"ICO_COLOR_1".to_vec(),
                legacy_preserved_path: None,
                source_type: "generated_color".into(),
                provider_id: "builtin-presets".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: false,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        store
            .save_icon_to_library(SaveIconInput {
                display_name: "100%_exact".into(),
                ico_bytes: b"ICO_EXACT_1".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        store
            .save_icon_to_library(SaveIconInput {
                display_name: "100xxfalse".into(),
                ico_bytes: b"ICO_FALSE_1".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        let generated = store
            .query_library_icons(&LibraryQuery {
                source_type: Some("generated_all".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            generated.len(),
            1,
            "generated_all should include generated_color"
        );

        let exact = store
            .query_library_icons(&LibraryQuery {
                search: Some("100%_".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(exact.len(), 1, "LIKE search must escape % and _ wildcards");
        assert_eq!(exact[0].display_name, "100%_exact");

        let legacy_path = tmp.path().join("legacy_gone.ico");
        let legacy_bytes = b"ICO_LEGACY_HEAL".to_vec();
        fs::write(&legacy_path, &legacy_bytes).unwrap();
        let saved_legacy = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Legacy Heal".into(),
                ico_bytes: legacy_bytes.clone(),
                legacy_preserved_path: Some(legacy_path.clone()),
                source_type: "legacy_imported".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();
        assert!(saved_legacy.icon.is_legacy_preserved);
        fs::remove_file(&legacy_path).unwrap();

        let healed = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Managed Copy".into(),
                ico_bytes: legacy_bytes,
                legacy_preserved_path: None,
                source_type: "imported_ico".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: false,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();
        assert!(!healed.icon.is_legacy_preserved);
    }

    #[test]
    fn test_update_designed_library_icon_preserves_other_folders_and_assets() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        let opts_v1 = crate::commands::icon_designer::DesignOptions {
            hue: 205.0,
            saturation: 0.75,
            lightness: 0.50,
            ..Default::default()
        };
        let (ico_v1_bytes, preview_v1) =
            crate::commands::icon_designer::render_designed_icon_bytes(&opts_v1).unwrap();
        let doc_v1 = r#"{"version":1,"hue":205,"badgeText":"V1","showBase":true}"#.to_string();

        let saved_v1 = store
            .save_icon_to_library(SaveIconInput {
                display_name: "Work".into(),
                ico_bytes: ico_v1_bytes.clone(),
                legacy_preserved_path: None,
                source_type: "designed".into(),
                provider_id: "local-library".into(),
                source_sha256: None,
                original_filename: None,
                attribution: None,
                preview_data_url: Some(preview_v1),
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: false,
                source_format: "ico".into(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: Some(doc_v1.clone()),
            })
            .unwrap();

        let folder_a = tmp.path().join("FolderA");
        fs::create_dir_all(&folder_a).unwrap();
        let snap_v1 = store
            .record_design_snapshot(
                &doc_v1,
                &saved_v1.icon.sha256,
                Some(&saved_v1.icon.file_path),
                Some(&saved_v1.icon.id),
                Some(&saved_v1.icon.display_name),
            )
            .unwrap();
        store
            .link_folders_to_design(
                &[folder_a.to_string_lossy().to_string()],
                &saved_v1.icon.sha256,
                &snap_v1.id,
                Some(&saved_v1.icon.id),
                None,
            )
            .unwrap();

        let old_asset_path = Path::new(&saved_v1.icon.file_path).to_path_buf();
        let old_asset_bytes = fs::read(&old_asset_path).unwrap();

        let opts_v2 = crate::commands::icon_designer::DesignOptions {
            hue: 35.0,
            saturation: 0.85,
            lightness: 0.55,
            ..Default::default()
        };
        let (ico_v2_bytes, preview_v2) =
            crate::commands::icon_designer::render_designed_icon_bytes(&opts_v2).unwrap();
        let doc_v2 = r#"{"version":1,"hue":35,"badgeText":"V2","showBase":true}"#.to_string();

        let updated = store
            .update_designed_library_icon(
                &saved_v1.icon.id,
                Some("Work Updated"),
                ico_v2_bytes,
                Some(preview_v2),
                doc_v2.clone(),
            )
            .unwrap();

        assert_eq!(updated.icon.id, saved_v1.icon.id);
        assert_eq!(updated.icon.display_name, "Work Updated");
        assert_ne!(updated.icon.sha256, saved_v1.icon.sha256);
        assert!(
            old_asset_path.is_file(),
            "old asset file must remain intact"
        );
        assert_eq!(fs::read(&old_asset_path).unwrap(), old_asset_bytes);

        let folder_a_resolved = store
            .lookup_design_for_folder_icon(
                folder_a.to_string_lossy().as_ref(),
                &saved_v1.icon.sha256,
            )
            .unwrap()
            .expect("FolderA must retain its original V1 design");
        assert!(folder_a_resolved.design_json.contains("V1"));
        assert!(!folder_a_resolved.is_library_icon_current);
    }

    #[test]
    fn library_settings_defaults_permanent_copy_enabled_for_legacy_json() {
        assert!(LibrarySettings::default().default_copy_icon_to_folder);
        let parsed: LibrarySettings = serde_json::from_str("{}").unwrap();
        assert!(parsed.default_copy_icon_to_folder);
    }
}
