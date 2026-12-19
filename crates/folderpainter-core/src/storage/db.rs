use crate::storage::paths::AppPaths;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const CURRENT_SCHEMA_VERSION: i32 = 5;
const BUSY_TIMEOUT_MS: u64 = 5000;
const PENDING_REDO_KEY: &str = "folderpainter_pending_redo_v1";
const PENDING_UNDO_KEY: &str = "folderpainter_pending_undo_v1";

#[derive(Copy, Clone)]
pub(crate) enum HistoryTransition {
    Undo,
    Redo,
}

impl HistoryTransition {
    fn key(self) -> &'static str {
        match self {
            Self::Undo => PENDING_UNDO_KEY,
            Self::Redo => PENDING_REDO_KEY,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Undo => "Undo",
            Self::Redo => "Redo",
        }
    }
    fn stacks(self) -> (&'static str, &'static str) {
        match self {
            Self::Undo => ("undo", "redo"),
            Self::Redo => ("redo", "undo"),
        }
    }
    fn states(self) -> (&'static str, &'static str) {
        match self {
            Self::Undo => ("applied", "undone"),
            Self::Redo => ("undone", "applied"),
        }
    }
}

pub fn canonical_folder_key(path: &str) -> String {
    let trimmed = path.trim();
    let stripped = if let Some(rest) = trimmed.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        trimmed.to_string()
    };
    let mut normalized = stripped.replace('/', "\\");
    while normalized.len() > 3 && normalized.ends_with('\\') {
        normalized.pop();
    }
    if normalized.len() == 2 && normalized.ends_with(':') {
        normalized.push('\\');
    }
    normalized.to_lowercase()
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Deserialize)]
struct LegacyUndoEntry {
    #[serde(default)]
    #[allow(dead_code)]
    id: String,
    folder_path: String,
    #[serde(default)]
    folder_name: String,
    previous_icon: Option<String>,
    new_icon: Option<String>,
    #[serde(default)]
    action_type: String,
    #[serde(default)]
    recursive: bool,
    #[serde(default)]
    timestamp: i64,
    #[serde(default)]
    preview_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegacyHistoryFile {
    #[serde(default)]
    undo_stack: Vec<LegacyUndoEntry>,
    #[serde(default)]
    redo_stack: Vec<LegacyUndoEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationReport {
    pub migrated_undo_count: usize,
    pub migrated_redo_count: usize,
    pub backup_path: Option<String>,
    pub legacy_recursive_flagged: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewOperationItem {
    pub folder_path: String,
    pub original_icon_resource: Option<String>,
    pub original_icon_index: Option<i32>,
    pub original_desktop_ini_existed: bool,
    pub original_desktop_ini_raw: Option<Vec<u8>>,
    pub original_folder_attrs: u32,
    pub applied_icon: Option<String>,
    pub original_portable_ico_existed: bool,
    pub original_portable_ico_raw: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredOperationItem {
    pub id: i64,
    pub operation_id: String,
    pub item_order: i64,
    pub folder_path: String,
    pub folder_key: String,
    pub original_icon_resource: Option<String>,
    pub original_icon_index: Option<i32>,
    pub original_desktop_ini_existed: bool,
    pub original_desktop_ini_raw: Option<Vec<u8>>,
    pub original_folder_attrs: u32,
    pub applied_icon: Option<String>,
    pub applied_desktop_ini_raw: Option<Vec<u8>>,
    pub original_portable_ico_existed: bool,
    pub original_portable_ico_raw: Option<Vec<u8>>,
    pub state: String,
    pub error_message: Option<String>,
    pub previous_design_id: Option<String>,
    pub applied_design_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConflictDetail {
    pub folder_path: String,
    pub reason: String,
    pub conflicting_operation_id: Option<String>,
}

pub type ItemStateUpdate<'a> = (i64, &'a str, Option<Vec<u8>>, Option<String>);

#[derive(Debug, Clone)]
pub struct OperationHandle {
    pub operation_id: String,
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredOperation {
    pub id: String,
    pub action_type: String,
    pub root_folder_path: String,
    pub root_folder_name: String,
    pub target_icon: Option<String>,
    pub recursive: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub status: String,
    pub stack_state: String,
    pub stack_seq: i64,
    pub is_legacy_unrecoverable: bool,
    pub succeeded_count: u32,
    pub failed_count: u32,
    pub skipped_count: u32,
    pub rolled_back_count: u32,
    pub error_summary: Option<String>,
    pub preview_data_url: Option<String>,
}

pub struct StorageStore {
    pub paths: AppPaths,
}

impl StorageStore {
    pub fn open(paths: AppPaths) -> Result<Self, String> {
        paths.ensure_layout()?;
        let store = Self { paths };
        let mut conn = store.connect()?;
        Self::migrate_schema(&mut conn)?;
        if let Some(ref ini_path) = store.paths.portable_ini_path
            && !ini_path.exists()
        {
            let defaults = store.get_library_settings()?;
            crate::storage::portable::ensure_portable_ini_initialized(ini_path, &defaults)?;
        }
        Ok(store)
    }

    pub fn connect(&self) -> Result<Connection, String> {
        let conn = Connection::open(self.paths.db_path())
            .map_err(|e| format!("Failed to open SQLite database: {e}"))?;
        conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
            .map_err(|e| format!("Failed to set SQLite busy_timeout: {e}"))?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| format!("Failed to set synchronous mode: {e}"))?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| format!("Failed to enable foreign_keys: {e}"))?;
        Ok(conn)
    }

    fn migrate_schema(conn: &mut Connection) -> Result<(), String> {
        let fast_version: i32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| format!("Failed to inspect SQLite user_version: {e}"))?;
        if fast_version > CURRENT_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported database schema version {fast_version} (maximum supported: {CURRENT_SCHEMA_VERSION})"
            ));
        }
        if fast_version == CURRENT_SCHEMA_VERSION {
            return Ok(());
        }

        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| format!("Failed to enable WAL journal_mode: {e}"))?;

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start schema migration transaction: {e}"))?;
        let version: i32 = tx
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| format!("Failed to read SQLite user_version: {e}"))?;

        if version > CURRENT_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported database schema version {version} (maximum supported: {CURRENT_SCHEMA_VERSION})"
            ));
        }

        if version < 1 {
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS app_meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS operations (
                    id TEXT PRIMARY KEY,
                    action_type TEXT NOT NULL,
                    root_folder_path TEXT NOT NULL,
                    root_folder_name TEXT NOT NULL,
                    target_icon TEXT,
                    recursive INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    stack_state TEXT NOT NULL,
                    stack_seq INTEGER NOT NULL DEFAULT 0,
                    is_legacy_unrecoverable INTEGER NOT NULL DEFAULT 0,
                    succeeded_count INTEGER NOT NULL DEFAULT 0,
                    failed_count INTEGER NOT NULL DEFAULT 0,
                    skipped_count INTEGER NOT NULL DEFAULT 0,
                    rolled_back_count INTEGER NOT NULL DEFAULT 0,
                    error_summary TEXT,
                    preview_data_url TEXT
                );

                CREATE INDEX IF NOT EXISTS idx_operations_stack
                    ON operations (stack_state, stack_seq DESC);
                CREATE INDEX IF NOT EXISTS idx_operations_status
                    ON operations (status);

                CREATE TABLE IF NOT EXISTS operation_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
                    item_order INTEGER NOT NULL,
                    folder_path TEXT NOT NULL,
                    folder_key TEXT NOT NULL,
                    original_icon_resource TEXT,
                    original_icon_index INTEGER,
                    original_desktop_ini_existed INTEGER NOT NULL DEFAULT 0,
                    original_desktop_ini_raw BLOB,
                    original_folder_attrs INTEGER NOT NULL DEFAULT 0,
                    applied_icon TEXT,
                    applied_desktop_ini_raw BLOB,
                    original_portable_ico_existed INTEGER NOT NULL DEFAULT 0,
                    original_portable_ico_raw BLOB,
                    state TEXT NOT NULL,
                    error_message TEXT
                );

                CREATE INDEX IF NOT EXISTS idx_items_op
                    ON operation_items (operation_id, item_order);
                CREATE INDEX IF NOT EXISTS idx_items_folder_key
                    ON operation_items (folder_key, id DESC);
                ",
            )
            .map_err(|e| format!("Failed to initialize SQLite v1 schema: {e}"))?;
            tx.pragma_update(None, "user_version", 1)
                .map_err(|e| format!("Failed to update SQLite user_version to 1: {e}"))?;
        }

        if version < 2 {
            let now = now_unix_secs();
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS providers (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    is_online INTEGER NOT NULL DEFAULT 0,
                    is_verified INTEGER NOT NULL DEFAULT 1,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    hidden INTEGER NOT NULL DEFAULT 0,
                    license_name TEXT NOT NULL,
                    attribution_text TEXT,
                    homepage_url TEXT,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS icon_assets (
                    id TEXT PRIMARY KEY,
                    sha256 TEXT NOT NULL UNIQUE,
                    file_path TEXT NOT NULL,
                    byte_size INTEGER NOT NULL,
                    variant_count INTEGER NOT NULL DEFAULT 1,
                    max_dimension INTEGER NOT NULL DEFAULT 256,
                    preserved_original_ico INTEGER NOT NULL DEFAULT 0,
                    is_legacy_preserved INTEGER NOT NULL DEFAULT 0,
                    source_format TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_icon_assets_sha256
                    ON icon_assets (sha256);

                CREATE TABLE IF NOT EXISTS icons (
                    id TEXT PRIMARY KEY,
                    asset_id TEXT NOT NULL REFERENCES icon_assets(id) ON DELETE RESTRICT,
                    display_name TEXT NOT NULL,
                    source_type TEXT NOT NULL,
                    provider_id TEXT NOT NULL REFERENCES providers(id),
                    source_sha256 TEXT,
                    original_filename TEXT,
                    attribution TEXT,
                    is_favorite INTEGER NOT NULL DEFAULT 0,
                    pinned_order INTEGER,
                    preview_data_url TEXT,
                    use_count INTEGER NOT NULL DEFAULT 0,
                    last_used_at INTEGER,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_icons_favorite
                    ON icons (is_favorite, updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_icons_recent
                    ON icons (last_used_at DESC);
                CREATE INDEX IF NOT EXISTS idx_icons_source
                    ON icons (source_type);
                CREATE INDEX IF NOT EXISTS idx_icons_source_sha
                    ON icons (source_sha256);

                CREATE TABLE IF NOT EXISTS collections (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE,
                    description TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_collections_order
                    ON collections (sort_order ASC, name ASC);

                CREATE TABLE IF NOT EXISTS collection_memberships (
                    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                    icon_id TEXT NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
                    added_at INTEGER NOT NULL,
                    PRIMARY KEY (collection_id, icon_id)
                );
                CREATE INDEX IF NOT EXISTS idx_memberships_icon
                    ON collection_memberships (icon_id);

                CREATE TABLE IF NOT EXISTS icon_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    icon_id TEXT NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
                    folder_path TEXT NOT NULL,
                    operation_id TEXT,
                    used_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_icon_usage_icon_time
                    ON icon_usage (icon_id, used_at DESC);
                CREATE INDEX IF NOT EXISTS idx_icon_usage_time
                    ON icon_usage (used_at DESC);
                ",
            )
            .map_err(|e| format!("Failed to initialize SQLite v2 library schema: {e}"))?;

            tx.execute(
                "
                INSERT OR IGNORE INTO providers (
                    id, name, kind, is_online, is_verified, enabled, hidden,
                    license_name, attribution_text, homepage_url, updated_at
                ) VALUES
                    ('local-library', 'My Local Library', 'local_library', 0, 1, 1, 0,
                     'User-Owned', 'Icons imported or saved locally by you.', NULL, ?1),
                    ('builtin-presets', 'Built-in Clean-Room Studio', 'builtin', 0, 1, 1, 0,
                     'MIT', 'Original procedural 3D folder artwork by FolderPainter.', NULL, ?1),
                    ('folderico-catalog', 'FolderIco Online Catalog (Legacy)', 'online', 1, 0, 0, 1,
                     'Unverified / Disabled', 'Disabled due to unverified API and artwork redistribution licensing.', NULL, ?1)
                ",
                [now],
            )
            .map_err(|e| format!("Failed to seed default providers: {e}"))?;

            tx.pragma_update(None, "user_version", 2)
                .map_err(|e| format!("Failed to update SQLite user_version to 2: {e}"))?;
        }

        if version < 3 {
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS installed_packs (
                    pack_id TEXT PRIMARY KEY,
                    provider_id TEXT NOT NULL UNIQUE REFERENCES providers(id),
                    name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    version TEXT NOT NULL,
                    author_name TEXT NOT NULL DEFAULT '',
                    author_url TEXT,
                    license_id TEXT NOT NULL,
                    attribution_text TEXT NOT NULL DEFAULT '',
                    homepage_url TEXT,
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    source_kind TEXT NOT NULL,
                    source_url TEXT,
                    pack_sha256 TEXT,
                    preview_data_url TEXT,
                    manifest_json TEXT NOT NULL,
                    is_builtin INTEGER NOT NULL DEFAULT 0,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    hidden INTEGER NOT NULL DEFAULT 0,
                    installed_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS pack_icons (
                    pack_id TEXT NOT NULL REFERENCES installed_packs(pack_id) ON DELETE CASCADE,
                    pack_icon_id TEXT NOT NULL,
                    icon_id TEXT REFERENCES icons(id) ON DELETE SET NULL,
                    asset_sha256 TEXT NOT NULL,
                    collection_id TEXT REFERENCES collections(id) ON DELETE SET NULL,
                    detached_by_user INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (pack_id, pack_icon_id)
                );
                CREATE INDEX IF NOT EXISTS idx_pack_icons_icon_id
                    ON pack_icons (icon_id);
                ",
            )
            .map_err(|e| format!("Failed to initialize SQLite v3 icon pack schema: {e}"))?;

            tx.pragma_update(None, "user_version", 3)
                .map_err(|e| format!("Failed to update SQLite user_version to 3: {e}"))?;
        }

        if version < 4 {
            // Ensure additive v2 operation_items columns exist even for DBs initialized before portable mode support
            for (col_name, col_def) in [
                (
                    "original_portable_ico_existed",
                    "INTEGER NOT NULL DEFAULT 0",
                ),
                ("original_portable_ico_raw", "BLOB"),
            ] {
                let exists: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM pragma_table_info('operation_items') WHERE name = ?1",
                        [col_name],
                        |row| row.get(0),
                    )
                    .map_err(|e| format!("Failed checking operation_items.{col_name}: {e}"))?;
                if exists == 0 {
                    tx.execute(
                        &format!("ALTER TABLE operation_items ADD COLUMN {col_name} {col_def}"),
                        [],
                    )
                    .map_err(|e| format!("Failed adding operation_items.{col_name}: {e}"))?;
                }
            }

            let design_col_exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('icons') WHERE name = 'design_json'",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Failed checking icons.design_json: {e}"))?;
            if design_col_exists == 0 {
                tx.execute("ALTER TABLE icons ADD COLUMN design_json TEXT", [])
                    .map_err(|e| format!("Failed adding icons.design_json: {e}"))?;
            }

            tx.pragma_update(None, "user_version", 4)
                .map_err(|e| format!("Failed to update SQLite user_version to 4: {e}"))?;
        }

        if version < 5 {
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS design_documents (
                    id TEXT PRIMARY KEY,
                    design_sha256 TEXT NOT NULL,
                    ico_sha256 TEXT NOT NULL,
                    ico_path TEXT,
                    design_json TEXT NOT NULL,
                    source_icon_id TEXT,
                    display_name TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE UNIQUE INDEX IF NOT EXISTS idx_design_docs_dedup
                    ON design_documents (design_sha256, ico_sha256);
                CREATE INDEX IF NOT EXISTS idx_design_docs_ico_sha
                    ON design_documents (ico_sha256, updated_at DESC);

                CREATE TABLE IF NOT EXISTS folder_design_links (
                    folder_key TEXT NOT NULL,
                    ico_sha256 TEXT NOT NULL,
                    design_id TEXT NOT NULL REFERENCES design_documents(id) ON DELETE CASCADE,
                    folder_path TEXT NOT NULL,
                    source_icon_id TEXT,
                    operation_id TEXT,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (folder_key, ico_sha256)
                );
                CREATE INDEX IF NOT EXISTS idx_folder_design_links_ico_sha
                    ON folder_design_links (ico_sha256, updated_at DESC);
                ",
            )
            .map_err(|e| {
                format!("Failed to initialize SQLite v5 design persistence schema: {e}")
            })?;

            for (col_name, col_def) in [
                ("previous_design_id", "TEXT"),
                ("applied_design_id", "TEXT"),
            ] {
                let exists: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM pragma_table_info('operation_items') WHERE name = ?1",
                        [col_name],
                        |row| row.get(0),
                    )
                    .map_err(|e| format!("Failed checking operation_items.{col_name}: {e}"))?;
                if exists == 0 {
                    tx.execute(
                        &format!("ALTER TABLE operation_items ADD COLUMN {col_name} {col_def}"),
                        [],
                    )
                    .map_err(|e| format!("Failed adding operation_items.{col_name}: {e}"))?;
                }
            }

            tx.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)
                .map_err(|e| {
                    format!("Failed to update SQLite user_version to {CURRENT_SCHEMA_VERSION}: {e}")
                })?;
        }

        tx.commit()
            .map_err(|e| format!("Failed to commit schema migration: {e}"))?;
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.paths.db_path()
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.connect()?;
        conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| format!("Failed to read metadata key '{key}': {e}"))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("Failed to write metadata key '{key}': {e}"))?;
        Ok(())
    }

    pub fn migrate_legacy_history(&self) -> Result<MigrationReport, String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to begin migration transaction: {e}"))?;

        let status: Option<String> = tx
            .query_row(
                "SELECT value FROM app_meta WHERE key = 'legacy_history_migrated'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed to query migration state: {e}"))?;

        if status.is_some() {
            tx.commit()
                .map_err(|e| format!("Failed to commit migration check: {e}"))?;
            return Ok(MigrationReport::default());
        }

        let candidates = [
            self.paths.local_history_file(),
            self.paths.legacy_history_file(),
        ];
        let existing_files: Vec<PathBuf> = candidates.into_iter().filter(|p| p.exists()).collect();

        if existing_files.is_empty() {
            tx.execute(
                "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('legacy_history_migrated', '1')",
                [],
            )
            .map_err(|e| format!("Failed to record empty migration marker: {e}"))?;
            tx.commit()
                .map_err(|e| format!("Failed to commit migration marker: {e}"))?;
            return Ok(MigrationReport::default());
        }

        let mut report = MigrationReport::default();
        let mut next_seq: i64 = 1;

        for source_path in existing_files {
            let backup_name = format!(
                "history.{}.{}.json.bak",
                now_unix_secs(),
                &Uuid::new_v4().simple().to_string()[..8]
            );
            let backup_dest = self.paths.backups_dir().join(backup_name);
            let raw_bytes = std::fs::read(&source_path).map_err(|e| {
                format!(
                    "Failed to read legacy history {}: {e}",
                    source_path.display()
                )
            })?;
            std::fs::write(&backup_dest, &raw_bytes).map_err(|e| {
                format!(
                    "Failed to create migration backup {}: {e}",
                    backup_dest.display()
                )
            })?;
            report.backup_path = Some(backup_dest.to_string_lossy().into_owned());

            let parsed: LegacyHistoryFile = match serde_json::from_slice(&raw_bytes) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!(
                        "Corrupt legacy history file {} (raw backup preserved at {}): {e}",
                        source_path.display(),
                        backup_dest.display()
                    );
                    tx.execute(
                        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('legacy_history_migrated', 'corrupt_backed_up')",
                        [],
                    )
                    .map_err(|db_e| format!("Failed to store corrupt marker: {db_e}"))?;
                    tx.execute(
                        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('last_migration_error', ?1)",
                        [&msg],
                    )
                    .map_err(|db_e| format!("Failed to store migration error: {db_e}"))?;
                    tx.commit().map_err(|db_e| {
                        format!("Failed to commit corrupt migration state: {db_e}")
                    })?;
                    return Err(msg);
                }
            };

            for (stack_name, entries) in [("undo", parsed.undo_stack), ("redo", parsed.redo_stack)]
            {
                for entry in entries {
                    let folder_name = if entry.folder_name.is_empty() {
                        Path::new(&entry.folder_path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&entry.folder_path)
                            .to_string()
                    } else {
                        entry.folder_name
                    };
                    let action_type = if !entry.action_type.is_empty() {
                        entry.action_type
                    } else if entry.new_icon.is_some() {
                        "apply".to_string()
                    } else {
                        "restore".to_string()
                    };
                    let op_id = Uuid::new_v4().to_string();
                    let is_legacy_unrecoverable = if entry.recursive { 1 } else { 0 };
                    if entry.recursive {
                        report.legacy_recursive_flagged += 1;
                    }
                    let seq = next_seq;
                    next_seq += 1;
                    let ts = if entry.timestamp > 0 {
                        entry.timestamp
                    } else {
                        now_unix_secs()
                    };

                    tx.execute(
                        "
                        INSERT INTO operations (
                            id, action_type, root_folder_path, root_folder_name, target_icon,
                            recursive, created_at, updated_at, status, stack_state, stack_seq,
                            is_legacy_unrecoverable, succeeded_count, failed_count, skipped_count,
                            rolled_back_count, error_summary, preview_data_url
                        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'completed', ?9, ?10, ?11, 1, 0, 0, 0, NULL, ?12)
                        ",
                        params![
                            op_id,
                            action_type,
                            entry.folder_path,
                            folder_name,
                            entry.new_icon,
                            if entry.recursive { 1 } else { 0 },
                            ts,
                            ts,
                            stack_name,
                            seq,
                            is_legacy_unrecoverable,
                            entry.preview_data_url
                        ],
                    )
                    .map_err(|e| format!("Failed to insert migrated operation: {e}"))?;

                    let item_state = if stack_name == "redo" {
                        "undone"
                    } else {
                        "applied"
                    };
                    tx.execute(
                        "
                        INSERT INTO operation_items (
                            operation_id, item_order, folder_path, folder_key,
                            original_icon_resource, original_icon_index,
                            original_desktop_ini_existed, original_desktop_ini_raw,
                            original_folder_attrs, applied_icon, applied_desktop_ini_raw,
                            state, error_message
                        ) VALUES (?1, 0, ?2, ?3, ?4, NULL, ?5, NULL, 0, ?6, NULL, ?7, NULL)
                        ",
                        params![
                            op_id,
                            entry.folder_path,
                            canonical_folder_key(&entry.folder_path),
                            entry.previous_icon,
                            if entry.previous_icon.is_some() { 1 } else { 0 },
                            entry.new_icon,
                            item_state
                        ],
                    )
                    .map_err(|e| format!("Failed to insert migrated operation item: {e}"))?;

                    if stack_name == "undo" {
                        report.migrated_undo_count += 1;
                    } else {
                        report.migrated_redo_count += 1;
                    }
                }
            }
        }

        tx.execute(
            "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('legacy_history_migrated', '1')",
            [],
        )
        .map_err(|e| format!("Failed to record migration completion: {e}"))?;
        if let Some(ref b) = report.backup_path {
            tx.execute(
                "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('migration_backup_path', ?1)",
                [b],
            )
            .map_err(|e| format!("Failed to store migration backup path: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit legacy migration: {e}"))?;
        Ok(report)
    }

    pub fn list_operations_by_stack(
        &self,
        stack_state: &str,
    ) -> Result<Vec<StoredOperation>, String> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "
                SELECT id, action_type, root_folder_path, root_folder_name, target_icon,
                       recursive, created_at, updated_at, status, stack_state, stack_seq,
                       is_legacy_unrecoverable, succeeded_count, failed_count, skipped_count,
                       rolled_back_count, error_summary, preview_data_url
                FROM operations
                WHERE stack_state = ?1
                ORDER BY stack_seq ASC
                ",
            )
            .map_err(|e| format!("Failed to prepare stack query: {e}"))?;
        let rows = stmt
            .query_map([stack_state], row_to_stored_operation)
            .map_err(|e| format!("Failed to query operations: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Failed to decode operation row: {e}"))?);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_operation(
        &self,
        action_type: &str,
        root_folder_path: &str,
        root_folder_name: &str,
        target_icon: Option<&str>,
        recursive: bool,
        preview_data_url: Option<&str>,
        items: &[NewOperationItem],
    ) -> Result<OperationHandle, String> {
        self.begin_operation_inner(
            action_type,
            root_folder_path,
            root_folder_name,
            target_icon,
            recursive,
            preview_data_url,
            items,
            None::<fn(&str, &[i64]) -> crate::storage::recovery::OperationRecoveryEvidence>,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_operation_with_evidence<F>(
        &self,
        action_type: &str,
        root_folder_path: &str,
        root_folder_name: &str,
        target_icon: Option<&str>,
        recursive: bool,
        preview_data_url: Option<&str>,
        items: &[NewOperationItem],
        build_evidence: F,
    ) -> Result<OperationHandle, String>
    where
        F: FnOnce(&str, &[i64]) -> crate::storage::recovery::OperationRecoveryEvidence,
    {
        self.begin_operation_inner(
            action_type,
            root_folder_path,
            root_folder_name,
            target_icon,
            recursive,
            preview_data_url,
            items,
            Some(build_evidence),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_operation_inner<F>(
        &self,
        action_type: &str,
        root_folder_path: &str,
        root_folder_name: &str,
        target_icon: Option<&str>,
        recursive: bool,
        preview_data_url: Option<&str>,
        items: &[NewOperationItem],
        build_evidence: Option<F>,
    ) -> Result<OperationHandle, String>
    where
        F: FnOnce(&str, &[i64]) -> crate::storage::recovery::OperationRecoveryEvidence,
    {
        let mut conn = self.connect()?;
        if build_evidence.is_some() {
            conn.pragma_update(None, "synchronous", "FULL")
                .map_err(|e| format!("Failed to configure durable journal commit: {e}"))?;
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start begin_operation transaction: {e}"))?;
        Self::ensure_no_interrupted_transition_in(&tx)?;

        let op_id = Uuid::new_v4().to_string();
        let now = now_unix_secs();

        tx.execute(
            "
            INSERT INTO operations (
                id, action_type, root_folder_path, root_folder_name, target_icon,
                recursive, created_at, updated_at, status, stack_state, stack_seq,
                is_legacy_unrecoverable, succeeded_count, failed_count, skipped_count,
                rolled_back_count, error_summary, preview_data_url
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'in_progress', 'journal', 0, 0, 0, 0, 0, 0, NULL, ?9)
            ",
            params![
                op_id,
                action_type,
                root_folder_path,
                root_folder_name,
                target_icon,
                if recursive { 1 } else { 0 },
                now,
                now,
                preview_data_url
            ],
        )
        .map_err(|e| format!("Failed to insert operation journal header: {e}"))?;

        let mut item_ids = Vec::with_capacity(items.len());
        {
            let mut stmt = tx
                .prepare_cached(
                    "
                    INSERT INTO operation_items (
                        operation_id, item_order, folder_path, folder_key,
                        original_icon_resource, original_icon_index,
                        original_desktop_ini_existed, original_desktop_ini_raw,
                        original_folder_attrs, applied_icon, applied_desktop_ini_raw,
                        original_portable_ico_existed, original_portable_ico_raw,
                        state, error_message
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11, ?12, 'pending', NULL)
                    ",
                )
                .map_err(|e| format!("Failed to prepare operation item insert: {e}"))?;

            for (idx, item) in items.iter().enumerate() {
                stmt.execute(params![
                    op_id,
                    idx as i64,
                    item.folder_path,
                    canonical_folder_key(&item.folder_path),
                    item.original_icon_resource,
                    item.original_icon_index,
                    if item.original_desktop_ini_existed {
                        1
                    } else {
                        0
                    },
                    item.original_desktop_ini_raw,
                    item.original_folder_attrs,
                    item.applied_icon,
                    if item.original_portable_ico_existed {
                        1
                    } else {
                        0
                    },
                    item.original_portable_ico_raw,
                ])
                .map_err(|e| format!("Failed to insert operation item {idx}: {e}"))?;
                item_ids.push(tx.last_insert_rowid());
            }
        }

        if let Some(build) = build_evidence {
            let evidence = build(&op_id, &item_ids);
            Self::write_recovery_evidence_in(&tx, &evidence)?;
        }

        tx.commit()
            .map_err(|e| format!("Failed to commit begin_operation: {e}"))?;
        Ok(OperationHandle {
            operation_id: op_id,
            item_ids,
        })
    }

    pub(crate) fn write_recovery_evidence_in(
        tx: &rusqlite::Transaction<'_>,
        evidence: &crate::storage::recovery::OperationRecoveryEvidence,
    ) -> Result<(), String> {
        let key = crate::storage::recovery::evidence_meta_key(&evidence.operation_id);
        let value = serde_json::to_string(evidence)
            .map_err(|e| format!("Failed to encode recovery evidence: {e}"))?;
        tx.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("Failed to persist recovery evidence: {e}"))?;
        Ok(())
    }

    pub(crate) fn delete_recovery_evidence_in(
        tx: &rusqlite::Transaction<'_>,
        operation_id: &str,
    ) -> Result<(), String> {
        let key = crate::storage::recovery::evidence_meta_key(operation_id);
        let prefix = crate::storage::recovery::after_evidence_prefix(operation_id);
        tx.execute(
            "DELETE FROM app_meta WHERE key = ?1 OR substr(key, 1, length(?2)) = ?2",
            params![key, prefix],
        )
        .map_err(|e| format!("Failed to clear recovery evidence for {operation_id}: {e}"))?;
        Ok(())
    }

    pub(crate) fn get_recovery_evidence(
        &self,
        operation_id: &str,
    ) -> Result<Option<crate::storage::recovery::OperationRecoveryEvidence>, String> {
        let key = crate::storage::recovery::evidence_meta_key(operation_id);
        let Some(raw) = self.get_meta(&key)? else {
            return Ok(None);
        };
        let evidence: crate::storage::recovery::OperationRecoveryEvidence =
            serde_json::from_str(&raw)
                .map_err(|e| format!("Recovery evidence for {operation_id} is corrupted: {e}"))?;
        if evidence.version != crate::storage::recovery::RECOVERY_EVIDENCE_VERSION
            || evidence.operation_id != operation_id
        {
            return Err(format!(
                "Recovery evidence for {operation_id} has an unexpected version or operation ID."
            ));
        }
        Ok(Some(evidence))
    }

    pub(crate) fn get_item_after_evidence(
        &self,
        operation_id: &str,
        item_id: i64,
    ) -> Result<Option<crate::storage::recovery::DirStateEvidence>, String> {
        let key = crate::storage::recovery::after_evidence_meta_key(operation_id, item_id);
        let Some(raw) = self.get_meta(&key)? else {
            return Ok(None);
        };
        let parsed: crate::storage::recovery::DirStateEvidence = serde_json::from_str(&raw)
            .map_err(|e| {
                format!("Post-write recovery evidence for item {item_id} is corrupted: {e}")
            })?;
        Ok(Some(parsed))
    }

    pub(crate) fn mark_item_applied_with_evidence(
        &self,
        operation_id: &str,
        item_id: i64,
        applied_raw: Option<&[u8]>,
        observed: &crate::storage::recovery::DirStateEvidence,
    ) -> Result<(), String> {
        let mut conn = self.connect()?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(|e| format!("Failed to configure durable item update: {e}"))?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start applied item evidence transaction: {e}"))?;
        let affected = tx
            .execute(
                "UPDATE operation_items
                 SET state = 'applied',
                     applied_desktop_ini_raw = ?2,
                     error_message = NULL
                 WHERE id = ?1 AND operation_id = ?3",
                params![item_id, applied_raw, operation_id],
            )
            .map_err(|e| format!("Failed to mark item {item_id} applied: {e}"))?;
        if affected != 1 {
            return Err(format!(
                "Operation item {item_id} was not found for operation {operation_id}"
            ));
        }
        let key = crate::storage::recovery::after_evidence_meta_key(operation_id, item_id);
        let value = serde_json::to_string(observed)
            .map_err(|e| format!("Failed to encode post-write recovery evidence: {e}"))?;
        tx.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("Failed to persist post-write recovery evidence: {e}"))?;
        tx.commit()
            .map_err(|e| format!("Failed to commit applied item evidence: {e}"))
    }

    pub fn update_items_batch(&self, updates: &[ItemStateUpdate<'_>]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start update_items_batch transaction: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached(
                    "
                    UPDATE operation_items
                    SET state = ?2,
                        applied_desktop_ini_raw = COALESCE(?3, applied_desktop_ini_raw),
                        error_message = ?4
                    WHERE id = ?1
                    ",
                )
                .map_err(|e| format!("Failed to prepare item state update: {e}"))?;
            for (item_id, state, applied_raw, err) in updates {
                stmt.execute(params![item_id, state, applied_raw, err])
                    .map_err(|e| format!("Failed to update item {item_id}: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit update_items_batch: {e}"))?;
        Ok(())
    }

    pub fn set_operation_item_design_ids(
        &self,
        updates: &[(i64, Option<String>, Option<String>)],
    ) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start design id update transaction: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached(
                    "
                    UPDATE operation_items
                    SET previous_design_id = COALESCE(?2, previous_design_id),
                        applied_design_id = COALESCE(?3, applied_design_id)
                    WHERE id = ?1
                    ",
                )
                .map_err(|e| format!("Failed to prepare design id update: {e}"))?;
            for (item_id, prev_id, applied_id) in updates {
                stmt.execute(params![item_id, prev_id, applied_id])
                    .map_err(|e| format!("Failed to update item design ids for {item_id}: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit design id updates: {e}"))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finalize_operation(
        &self,
        operation_id: &str,
        status: &str,
        push_to_undo: bool,
        succeeded: u32,
        failed: u32,
        skipped: u32,
        rolled_back: u32,
        error_summary: Option<&str>,
    ) -> Result<(), String> {
        const MAX_UNDO_HISTORY: i64 = 200;
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start finalize_operation transaction: {e}"))?;
        Self::ensure_no_interrupted_transition_in(&tx)?;

        let now = now_unix_secs();
        let (stack_state, stack_seq) = if push_to_undo {
            tx.execute("DELETE FROM operations WHERE stack_state = 'redo'", [])
                .map_err(|e| format!("Failed to clear superseded redo entries: {e}"))?;
            let max_seq: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(stack_seq), 0) FROM operations WHERE stack_state = 'undo'",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| format!("Failed to compute next undo stack_seq: {e}"))?;
            ("undo", max_seq + 1)
        } else {
            ("journal", 0)
        };

        let affected = tx
            .execute(
                "
                UPDATE operations
                SET status = ?2,
                    stack_state = ?3,
                    stack_seq = ?4,
                    updated_at = ?5,
                    succeeded_count = ?6,
                    failed_count = ?7,
                    skipped_count = ?8,
                    rolled_back_count = ?9,
                    error_summary = ?10
                WHERE id = ?1
                ",
                params![
                    operation_id,
                    status,
                    stack_state,
                    stack_seq,
                    now,
                    succeeded,
                    failed,
                    skipped,
                    rolled_back,
                    error_summary
                ],
            )
            .map_err(|e| format!("Failed to finalize operation {operation_id}: {e}"))?;

        if affected == 0 {
            return Err(format!("Operation '{operation_id}' was not found"));
        }

        if push_to_undo {
            tx.execute(
                "
                DELETE FROM operations
                WHERE id IN (
                    SELECT id FROM operations
                    WHERE stack_state = 'undo'
                    ORDER BY stack_seq DESC
                    LIMIT -1 OFFSET ?1
                )
                ",
                [MAX_UNDO_HISTORY],
            )
            .map_err(|e| format!("Failed to enforce undo retention cap: {e}"))?;
        }

        Self::delete_recovery_evidence_in(&tx, operation_id)?;

        tx.commit()
            .map_err(|e| format!("Failed to commit finalize_operation: {e}"))?;
        Ok(())
    }

    pub fn list_interrupted_operations(&self) -> Result<Vec<StoredOperation>, String> {
        let conn = self.connect()?;
        // Do not offer actions when an older writer changed a marked operation,
        // or when two conflicting transition markers appear in the same profile.
        let inconsistent: bool = conn
            .query_row(
                "SELECT (COUNT(*) > 1) OR EXISTS (
                 SELECT 1 FROM app_meta m
                 WHERE m.key IN (?1, ?2) AND NOT EXISTS (
                     SELECT 1 FROM operations o WHERE o.id = m.value AND o.status = 'completed'
                       AND o.stack_state = CASE m.key WHEN ?1 THEN 'redo' ELSE 'undo' END
                 )
             ) FROM app_meta WHERE key IN (?1, ?2)",
                params![PENDING_REDO_KEY, PENDING_UNDO_KEY],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to inspect History recovery records: {e}"))?;
        if inconsistent {
            return Err("An interrupted transition no longer matches its History entry. Keep the profile intact for recovery.".into());
        }
        let mut stmt = conn
            .prepare(
                "
                SELECT id, action_type, root_folder_path, root_folder_name, target_icon,
                       recursive, created_at, updated_at, status, stack_state, stack_seq,
                       is_legacy_unrecoverable, succeeded_count, failed_count, skipped_count,
                       rolled_back_count, error_summary, preview_data_url
                FROM operations
                WHERE status = 'in_progress'
                   OR id IN (SELECT value FROM app_meta WHERE key IN (?1, ?2))
                ORDER BY created_at DESC
                ",
            )
            .map_err(|e| format!("Failed to prepare interrupted operations query: {e}"))?;
        let rows = stmt
            .query_map(
                params![PENDING_REDO_KEY, PENDING_UNDO_KEY],
                row_to_stored_operation,
            )
            .map_err(|e| format!("Failed to query interrupted operations: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Failed to decode interrupted row: {e}"))?);
        }
        Ok(out)
    }

    pub fn get_operation(&self, operation_id: &str) -> Result<Option<StoredOperation>, String> {
        let conn = self.connect()?;
        conn.query_row(
            "
            SELECT id, action_type, root_folder_path, root_folder_name, target_icon,
                   recursive, created_at, updated_at, status, stack_state, stack_seq,
                   is_legacy_unrecoverable, succeeded_count, failed_count, skipped_count,
                   rolled_back_count, error_summary, preview_data_url
            FROM operations
            WHERE id = ?1
            ",
            [operation_id],
            row_to_stored_operation,
        )
        .optional()
        .map_err(|e| format!("Failed to fetch operation '{operation_id}': {e}"))
    }

    pub fn get_operation_items(
        &self,
        operation_id: &str,
    ) -> Result<Vec<StoredOperationItem>, String> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "
                SELECT id, operation_id, item_order, folder_path, folder_key,
                       original_icon_resource, original_icon_index,
                       original_desktop_ini_existed, original_desktop_ini_raw,
                       original_folder_attrs, applied_icon, applied_desktop_ini_raw,
                       original_portable_ico_existed, original_portable_ico_raw,
                       state, error_message,
                       previous_design_id, applied_design_id
                FROM operation_items
                WHERE operation_id = ?1
                ORDER BY item_order ASC
                ",
            )
            .map_err(|e| format!("Failed to prepare items query: {e}"))?;
        let rows = stmt
            .query_map([operation_id], |row| {
                Ok(StoredOperationItem {
                    id: row.get(0)?,
                    operation_id: row.get(1)?,
                    item_order: row.get(2)?,
                    folder_path: row.get(3)?,
                    folder_key: row.get(4)?,
                    original_icon_resource: row.get(5)?,
                    original_icon_index: row.get(6)?,
                    original_desktop_ini_existed: row.get::<_, i64>(7)? != 0,
                    original_desktop_ini_raw: row.get(8)?,
                    original_folder_attrs: row.get::<_, u32>(9)?,
                    applied_icon: row.get(10)?,
                    applied_desktop_ini_raw: row.get(11)?,
                    original_portable_ico_existed: row.get::<_, i64>(12)? != 0,
                    original_portable_ico_raw: row.get(13)?,
                    state: row.get(14)?,
                    error_message: row.get(15)?,
                    previous_design_id: row.get(16)?,
                    applied_design_id: row.get(17)?,
                })
            })
            .map_err(|e| format!("Failed to query items for '{operation_id}': {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Failed to decode item row: {e}"))?);
        }
        Ok(out)
    }

    pub fn check_selective_undo_conflicts(
        &self,
        operation_id: &str,
    ) -> Result<Vec<ConflictDetail>, String> {
        let conn = self.connect()?;
        let target_seq: Option<(String, i64)> = conn
            .query_row(
                "SELECT stack_state, stack_seq FROM operations WHERE id = ?1",
                [operation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed to look up operation '{operation_id}': {e}"))?;

        let Some((stack_state, stack_seq)) = target_seq else {
            return Err(format!("Operation '{operation_id}' was not found"));
        };
        if stack_state != "undo" {
            return Err(format!(
                "Operation '{operation_id}' is on '{stack_state}' stack, expected 'undo'"
            ));
        }

        let mut stmt = conn
            .prepare(
                "
                SELECT DISTINCT my_item.folder_path, newer_op.id
                FROM operation_items my_item
                JOIN operation_items newer_item
                  ON newer_item.folder_key = my_item.folder_key
                 AND newer_item.state = 'applied'
                JOIN operations newer_op
                  ON newer_op.id = newer_item.operation_id
                WHERE my_item.operation_id = ?1
                  AND my_item.state = 'applied'
                  AND newer_op.stack_state = 'undo'
                  AND newer_op.stack_seq > ?2
                  AND newer_op.id != ?1
                ORDER BY my_item.item_order ASC, newer_op.stack_seq DESC
                ",
            )
            .map_err(|e| format!("Failed to prepare selective undo conflict query: {e}"))?;

        let rows = stmt
            .query_map(params![operation_id, stack_seq], |row| {
                let folder_path: String = row.get(0)?;
                let conflict_op_id: String = row.get(1)?;
                Ok(ConflictDetail {
                    folder_path,
                    reason: format!(
                        "A newer active history operation ({conflict_op_id}) modified this folder"
                    ),
                    conflicting_operation_id: Some(conflict_op_id),
                })
            })
            .map_err(|e| format!("Failed to check selective undo conflicts: {e}"))?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Failed to decode conflict row: {e}"))?);
        }
        Ok(out)
    }

    pub(crate) fn ensure_no_interrupted_transition(&self) -> Result<(), String> {
        Self::ensure_no_interrupted_transition_in(&self.connect()?)
    }

    fn ensure_no_interrupted_transition_in(conn: &Connection) -> Result<(), String> {
        let key: Option<String> = conn
            .query_row(
                "SELECT key FROM app_meta WHERE key IN (?1, ?2) LIMIT 1",
                params![PENDING_REDO_KEY, PENDING_UNDO_KEY],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed to check History recovery state: {e}"))?;
        if let Some(key) = key {
            let label = if key == PENDING_UNDO_KEY {
                "Undo"
            } else {
                "Redo"
            };
            return Err(format!(
                "An interrupted {label} is awaiting review. Check History before changing more folders."
            ));
        }
        Ok(())
    }

    /// An interruption must remain visible without guessing what reached disk.
    /// Older schema-v5 profiles need no changes; the existing Redo key is retained.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn begin_history_transition(
        &self,
        operation_id: &str,
        direction: HistoryTransition,
    ) -> Result<(), String> {
        self.begin_history_transition_with_evidence(operation_id, direction, None)
    }

    pub(crate) fn begin_history_transition_with_evidence(
        &self,
        operation_id: &str,
        direction: HistoryTransition,
        evidence: Option<&crate::storage::recovery::OperationRecoveryEvidence>,
    ) -> Result<(), String> {
        let label = direction.label();
        let (from_stack, _) = direction.stacks();
        let (_, unexpected_state) = direction.states();
        let mut conn = self.connect()?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(|e| format!("Failed to configure the {label} recovery commit: {e}"))?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start {label} recovery transaction: {e}"))?;
        Self::ensure_no_interrupted_transition_in(&tx)?;
        let inserted = tx.execute(
            "INSERT INTO app_meta (key, value)
             SELECT ?1, id FROM operations
             WHERE id = ?2 AND stack_state = ?3 AND status = 'completed'
               AND NOT EXISTS (SELECT 1 FROM operations WHERE status = 'in_progress')
               AND NOT EXISTS (SELECT 1 FROM operation_items WHERE operation_id = ?2 AND state = ?4)",
            params![direction.key(), operation_id, from_stack, unexpected_state],
        ).map_err(|e| format!("Failed to record {label} before changing folders: {e}"))?;
        if inserted != 1 {
            return Err(format!(
                "The {label} history changed or has unresolved work. Check History."
            ));
        }
        if let Some(evidence) = evidence {
            Self::write_recovery_evidence_in(&tx, evidence)?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit {label} recovery state: {e}"))
    }

    pub(crate) fn finish_history_transition<'a>(
        &self,
        operation_id: &str,
        direction: HistoryTransition,
        completed: impl ExactSizeIterator<Item = (i64, Option<&'a [u8]>)>,
    ) -> Result<(), String> {
        let label = direction.label();
        let (from_stack, to_stack) = direction.stacks();
        let (from_state, to_state) = direction.states();
        if completed.len() == 0 {
            return Err(format!("No completed {label} items to commit."));
        }
        let mut conn = self.connect()?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(|e| format!("Failed to configure the {label} completion commit: {e}"))?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start {label} completion transaction: {e}"))?;
        let removed = tx
            .execute(
                "DELETE FROM app_meta WHERE key = ?1 AND value = ?2",
                params![direction.key(), operation_id],
            )
            .map_err(|e| format!("Failed to resolve {label} recovery state: {e}"))?;
        if removed != 1 {
            return Err(format!(
                "The matching {label} recovery record was not found."
            ));
        }
        Self::ensure_no_interrupted_transition_in(&tx)?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE operation_items SET state = ?4,
                    applied_desktop_ini_raw = COALESCE(?3, applied_desktop_ini_raw), error_message = NULL
                 WHERE id = ?1 AND operation_id = ?2 AND state = ?5"
            ).map_err(|e| format!("Failed to prepare {label} item update: {e}"))?;
            for (item_id, raw) in completed {
                let affected = stmt
                    .execute(params![item_id, operation_id, raw, to_state, from_state])
                    .map_err(|e| format!("Failed to update {label} item {item_id}: {e}"))?;
                if affected != 1 {
                    return Err(format!("{label} item {item_id} changed before commit."));
                }
            }
        }
        let remaining: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM operation_items WHERE operation_id = ?1 AND state = ?2)",
            params![operation_id,from_state], |row| row.get(0),
        ).map_err(|e| format!("Failed to verify {label} items: {e}"))?;
        if remaining {
            return Err(format!("The {label} item list changed before commit."));
        }
        Self::transition_stack_header(&tx, operation_id, from_stack, to_stack)?;
        Self::delete_recovery_evidence_in(&tx, operation_id)?;
        tx.commit()
            .map_err(|e| format!("Failed to commit {label} items and stack: {e}"))
    }

    pub fn transition_operation_stack(
        &self,
        operation_id: &str,
        expected_from_stack: &str,
        to_stack: &str,
        new_item_state: &str,
    ) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to start stack transition transaction: {e}"))?;

        Self::ensure_no_interrupted_transition_in(&tx)?;
        Self::transition_stack_header(&tx, operation_id, expected_from_stack, to_stack)?;

        tx.execute(
            "
            UPDATE operation_items
            SET state = ?2
            WHERE operation_id = ?1 AND state IN ('applied', 'undone')
            ",
            params![operation_id, new_item_state],
        )
        .map_err(|e| format!("Failed to update item state during stack transition: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit stack transition: {e}"))?;
        Ok(())
    }

    fn transition_stack_header(
        tx: &rusqlite::Transaction<'_>,
        operation_id: &str,
        expected_from_stack: &str,
        to_stack: &str,
    ) -> Result<(), String> {
        let max_seq: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(stack_seq), 0) FROM operations WHERE stack_state = ?1",
                [to_stack],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to compute stack sequence for '{to_stack}': {e}"))?;

        let updated = tx
            .execute(
                "
                UPDATE operations
                SET stack_state = ?2,
                    stack_seq = ?3,
                    updated_at = ?4
                WHERE id = ?1 AND stack_state = ?5
                ",
                params![
                    operation_id,
                    to_stack,
                    max_seq + 1,
                    now_unix_secs(),
                    expected_from_stack
                ],
            )
            .map_err(|e| format!("Failed to transition operation '{operation_id}': {e}"))?;

        if updated == 0 {
            return Err(format!(
                "Operation '{operation_id}' was not in expected '{expected_from_stack}' stack"
            ));
        }
        Ok(())
    }

    pub fn archive_operation(&self, operation_id: &str) -> Result<(), String> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed to begin archive transaction: {e}"))?;
        Self::ensure_no_interrupted_transition_in(&tx)?;
        let affected = tx
            .execute(
                "UPDATE operations SET stack_state = 'archived', status = CASE WHEN status = 'in_progress' THEN 'abandoned' ELSE status END, updated_at = ?2 WHERE id = ?1",
                params![operation_id, now_unix_secs()],
            )
            .map_err(|e| format!("Failed to archive operation '{operation_id}': {e}"))?;
        if affected == 0 {
            return Err(format!("Operation '{operation_id}' was not found"));
        }
        Self::delete_recovery_evidence_in(&tx, operation_id)?;
        tx.commit()
            .map_err(|e| format!("Failed to commit archive operation: {e}"))?;
        Ok(())
    }
}

fn row_to_stored_operation(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredOperation> {
    Ok(StoredOperation {
        id: row.get(0)?,
        action_type: row.get(1)?,
        root_folder_path: row.get(2)?,
        root_folder_name: row.get(3)?,
        target_icon: row.get(4)?,
        recursive: row.get::<_, i64>(5)? != 0,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        status: row.get(8)?,
        stack_state: row.get(9)?,
        stack_seq: row.get(10)?,
        is_legacy_unrecoverable: row.get::<_, i64>(11)? != 0,
        succeeded_count: row.get::<_, u32>(12)?,
        failed_count: row.get::<_, u32>(13)?,
        skipped_count: row.get::<_, u32>(14)?,
        rolled_back_count: row.get::<_, u32>(15)?,
        error_summary: row.get(16)?,
        preview_data_url: row.get(17)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::tempdir;

    #[test]
    fn test_sqlite_wal_schema_and_future_version_rejection() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));

        let store = StorageStore::open(paths.clone()).expect("StorageStore::open should succeed");
        let conn = Connection::open(store.db_path()).unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");

        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA_VERSION);

        for table in ["app_meta", "operations", "operation_items"] {
            let exists: i32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "missing table {table}");
        }
        drop(conn);

        let bump_conn = Connection::open(paths.db_path()).unwrap();
        bump_conn.pragma_update(None, "user_version", 99).unwrap();
        drop(bump_conn);

        let err = StorageStore::open(paths)
            .err()
            .expect("should reject newer schema version");
        assert!(err.contains("Unsupported database schema version"));
    }

    #[test]
    fn test_legacy_history_migration_creates_backup_and_flags_recursive() {
        let tmp = tempdir().unwrap();
        let data_root = tmp.path().join("data");
        let legacy_root = tmp.path().join("legacy");
        std::fs::create_dir_all(&legacy_root).unwrap();

        let legacy_json = serde_json::json!({
            "undo_stack": [
                {
                    "id": "1700000000_1",
                    "folder_path": "C:\\Folders\\Single",
                    "folder_name": "Single",
                    "previous_icon": null,
                    "new_icon": "C:\\Icons\\red.ico",
                    "action_type": "apply",
                    "recursive": false,
                    "timestamp": 1700000000
                },
                {
                    "id": "1700000000_1",
                    "folder_path": "C:\\Folders\\Tree",
                    "folder_name": "Tree",
                    "previous_icon": "C:\\Icons\\old_root.ico",
                    "new_icon": "C:\\Icons\\blue.ico",
                    "action_type": "apply",
                    "recursive": true,
                    "timestamp": 1700000001
                }
            ],
            "redo_stack": [
                {
                    "id": "1700000002_1",
                    "folder_path": "C:\\Folders\\Redone",
                    "folder_name": "Redone",
                    "previous_icon": "C:\\Icons\\a.ico",
                    "new_icon": null,
                    "action_type": "restore",
                    "recursive": false,
                    "timestamp": 1700000002
                }
            ]
        });
        std::fs::write(
            legacy_root.join("history.json"),
            serde_json::to_vec_pretty(&legacy_json).unwrap(),
        )
        .unwrap();

        let paths = AppPaths::with_roots(data_root, legacy_root);
        let store = StorageStore::open(paths.clone()).unwrap();
        let report = store
            .migrate_legacy_history()
            .expect("migration should succeed");

        assert_eq!(report.migrated_undo_count, 2);
        assert_eq!(report.migrated_redo_count, 1);
        assert_eq!(report.legacy_recursive_flagged, 1);
        let backup = report.backup_path.expect("backup path should exist");
        assert!(std::path::Path::new(&backup).exists());

        let undo_ops = store.list_operations_by_stack("undo").unwrap();
        assert_eq!(undo_ops.len(), 2);
        assert_ne!(
            undo_ops[0].id, undo_ops[1].id,
            "must deduplicate legacy colliding IDs"
        );
        let rec_op = undo_ops
            .iter()
            .find(|o| o.root_folder_name == "Tree")
            .unwrap();
        assert!(rec_op.is_legacy_unrecoverable);
        let single_op = undo_ops
            .iter()
            .find(|o| o.root_folder_name == "Single")
            .unwrap();
        assert!(!single_op.is_legacy_unrecoverable);

        let redo_ops = store.list_operations_by_stack("redo").unwrap();
        assert_eq!(redo_ops.len(), 1);

        // Idempotent on second call
        let second = store.migrate_legacy_history().unwrap();
        assert_eq!(second.migrated_undo_count, 0);
        assert_eq!(store.list_operations_by_stack("undo").unwrap().len(), 2);
    }

    #[test]
    fn test_operation_journal_crash_recovery_and_selective_conflicts() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths.clone()).unwrap();

        let op1 = store
            .begin_operation(
                "apply",
                r"C:\Proj",
                "Proj",
                Some(r"C:\Icons\red.ico"),
                true,
                None,
                &[
                    NewOperationItem {
                        folder_path: r"C:\Proj".into(),
                        original_icon_resource: None,
                        original_icon_index: None,
                        original_desktop_ini_existed: false,
                        original_desktop_ini_raw: None,
                        original_folder_attrs: 0x10,
                        applied_icon: Some(r"C:\Icons\red.ico".into()),
                        ..Default::default()
                    },
                    NewOperationItem {
                        folder_path: r"C:\Proj\Sub".into(),
                        original_icon_resource: Some(r"C:\Icons\old.ico".into()),
                        original_icon_index: Some(0),
                        original_desktop_ini_existed: true,
                        original_desktop_ini_raw: Some(b"raw".to_vec()),
                        original_folder_attrs: 0x15,
                        applied_icon: Some(r"C:\Icons\red.ico".into()),
                        ..Default::default()
                    },
                ],
            )
            .expect("begin_operation should succeed");

        store
            .update_items_batch(&[
                (op1.item_ids[0], "applied", Some(b"ini1".to_vec()), None),
                (op1.item_ids[1], "applied", Some(b"ini2".to_vec()), None),
            ])
            .unwrap();

        // Simulate crash recovery from a fresh store handle BEFORE finalize
        let reopened = StorageStore::open(paths).unwrap();
        let interrupted = reopened.list_interrupted_operations().unwrap();
        assert_eq!(interrupted.len(), 1);
        assert_eq!(interrupted[0].id, op1.operation_id);

        reopened
            .finalize_operation(&op1.operation_id, "completed", true, 2, 0, 0, 0, None)
            .unwrap();
        assert!(reopened.list_interrupted_operations().unwrap().is_empty());

        // Second op modifies normalized C:/Proj/Sub/ -> overlaps with op1
        let op2 = reopened
            .begin_operation(
                "apply",
                r"c:/Proj/Sub/",
                "Sub",
                Some(r"C:\Icons\blue.ico"),
                false,
                None,
                &[NewOperationItem {
                    folder_path: r"c:/Proj/Sub/".into(),
                    original_icon_resource: Some(r"C:\Icons\red.ico".into()),
                    original_icon_index: Some(0),
                    original_desktop_ini_existed: true,
                    original_desktop_ini_raw: Some(b"ini2".to_vec()),
                    original_folder_attrs: 0x15,
                    applied_icon: Some(r"C:\Icons\blue.ico".into()),
                    ..Default::default()
                }],
            )
            .unwrap();
        reopened
            .update_items_batch(&[(op2.item_ids[0], "applied", Some(b"ini3".to_vec()), None)])
            .unwrap();
        reopened
            .finalize_operation(&op2.operation_id, "completed", true, 1, 0, 0, 0, None)
            .unwrap();

        let conflicts = reopened
            .check_selective_undo_conflicts(&op1.operation_id)
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(
            conflicts[0].conflicting_operation_id.as_deref(),
            Some(op2.operation_id.as_str())
        );

        // Moving op2 to redo clears the conflict on op1
        reopened
            .transition_operation_stack(&op2.operation_id, "undo", "redo", "undone")
            .unwrap();
        assert!(
            reopened
                .check_selective_undo_conflicts(&op1.operation_id)
                .unwrap()
                .is_empty()
        );

        // Failed op must NOT clear redo and must NOT enter undo
        let op3 = reopened
            .begin_operation(
                "apply",
                r"C:\Other",
                "Other",
                Some(r"C:\Icons\green.ico"),
                false,
                None,
                &[],
            )
            .unwrap();
        reopened
            .finalize_operation(
                &op3.operation_id,
                "rolled_back",
                false,
                0,
                1,
                0,
                0,
                Some("access denied"),
            )
            .unwrap();
        assert_eq!(reopened.list_operations_by_stack("redo").unwrap().len(), 1);
        assert_eq!(reopened.list_operations_by_stack("undo").unwrap().len(), 1);
    }

    #[test]
    fn test_corrupt_legacy_history_preserves_backup_and_returns_error() {
        let tmp = tempdir().unwrap();
        let data_root = tmp.path().join("data");
        let legacy_root = tmp.path().join("legacy");
        std::fs::create_dir_all(&legacy_root).unwrap();
        let raw_corrupt = b"{ not valid json at all";
        std::fs::write(legacy_root.join("history.json"), raw_corrupt).unwrap();

        let paths = AppPaths::with_roots(data_root.clone(), legacy_root.clone());
        let store = StorageStore::open(paths.clone()).unwrap();
        let err = store
            .migrate_legacy_history()
            .expect_err("corrupt history.json must not silently fall back to empty");
        assert!(err.contains("Corrupt legacy history file"));

        let err_meta = store.get_meta("last_migration_error").unwrap();
        assert!(err_meta.is_some());

        // Raw backup must exist with exact original bytes
        let backups: Vec<_> = std::fs::read_dir(paths.backups_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(backups[0].path()).unwrap(), raw_corrupt);
    }

    #[test]
    fn test_concurrent_sqlite_operations_no_busy_or_lost_writes() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let init_store = StorageStore::open(paths.clone()).unwrap();
        init_store.migrate_legacy_history().unwrap();

        let mut handles = Vec::new();
        for worker in 0..4 {
            let p = paths.clone();
            handles.push(std::thread::spawn(move || {
                let s = StorageStore::open(p).unwrap();
                for idx in 0..10 {
                    let folder = format!(r"C:\Concurrent\W{worker}\F{idx}");
                    let h = s
                        .begin_operation(
                            "apply",
                            &folder,
                            &format!("F{idx}"),
                            Some(r"C:\Icons\red.ico"),
                            false,
                            None,
                            &[NewOperationItem {
                                folder_path: folder.clone(),
                                original_icon_resource: None,
                                original_icon_index: None,
                                original_desktop_ini_existed: false,
                                original_desktop_ini_raw: None,
                                original_folder_attrs: 0x10,
                                applied_icon: Some(r"C:\Icons\red.ico".into()),
                                ..Default::default()
                            }],
                        )
                        .expect("concurrent begin_operation should not fail");
                    s.update_items_batch(&[(h.item_ids[0], "applied", Some(b"ok".to_vec()), None)])
                        .expect("concurrent update_items_batch should not fail");
                    s.finalize_operation(&h.operation_id, "completed", true, 1, 0, 0, 0, None)
                        .expect("concurrent finalize_operation should not fail");
                }
            }));
        }

        for h in handles {
            h.join().expect("worker thread panicked");
        }

        let ops = init_store.list_operations_by_stack("undo").unwrap();
        assert_eq!(ops.len(), 40);
        let unique_ids: std::collections::HashSet<_> = ops.iter().map(|o| &o.id).collect();
        assert_eq!(unique_ids.len(), 40);
    }

    #[test]
    fn test_sqlite_schema_v2_migration_preserves_v1_operations_and_creates_library_tables() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        // Simulate existing Phase 1 v1 DB with one operation record
        {
            let conn = Connection::open(paths.db_path()).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE operations (
                    id TEXT PRIMARY KEY,
                    action_type TEXT NOT NULL,
                    root_folder_path TEXT NOT NULL,
                    root_folder_name TEXT NOT NULL,
                    target_icon TEXT,
                    recursive INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    stack_state TEXT NOT NULL,
                    stack_seq INTEGER NOT NULL DEFAULT 0,
                    is_legacy_unrecoverable INTEGER NOT NULL DEFAULT 0,
                    succeeded_count INTEGER NOT NULL DEFAULT 0,
                    failed_count INTEGER NOT NULL DEFAULT 0,
                    skipped_count INTEGER NOT NULL DEFAULT 0,
                    rolled_back_count INTEGER NOT NULL DEFAULT 0,
                    error_summary TEXT,
                    preview_data_url TEXT
                );
                CREATE TABLE operation_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
                    item_order INTEGER NOT NULL,
                    folder_path TEXT NOT NULL,
                    folder_key TEXT NOT NULL,
                    original_icon_resource TEXT,
                    original_icon_index INTEGER,
                    original_desktop_ini_existed INTEGER NOT NULL DEFAULT 0,
                    original_desktop_ini_raw BLOB,
                    original_folder_attrs INTEGER NOT NULL DEFAULT 0,
                    applied_icon TEXT,
                    applied_desktop_ini_raw BLOB,
                    original_portable_ico_existed INTEGER NOT NULL DEFAULT 0,
                    original_portable_ico_raw BLOB,
                    state TEXT NOT NULL,
                    error_message TEXT
                );
                INSERT INTO operations (
                    id, action_type, root_folder_path, root_folder_name, target_icon,
                    recursive, created_at, updated_at, status, stack_state, stack_seq
                ) VALUES ('v1-op-1', 'apply', 'C:\\Demo', 'Demo', 'C:\\Demo.ico', 0, 100, 100, 'completed', 'undo', 1);
                PRAGMA user_version = 1;
                ",
            )
            .unwrap();
        }

        let store = StorageStore::open(paths.clone()).unwrap();
        let conn = Connection::open(store.db_path()).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            version, CURRENT_SCHEMA_VERSION,
            "must migrate v1 DB cleanly to current schema version"
        );

        for table in [
            "providers",
            "icon_assets",
            "icons",
            "collections",
            "collection_memberships",
            "icon_usage",
        ] {
            let exists: i32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "missing v2 table {table}");
        }

        let preserved: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM operations WHERE id = 'v1-op-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(preserved, 1, "must preserve pre-existing v1 operation row");

        let provider_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM providers", [], |r| r.get(0))
            .unwrap();
        assert!(provider_count >= 3, "must seed built-in provider registry");
    }

    #[test]
    fn test_sqlite_schema_v3_migration_preserves_v2_library_and_adds_pack_tables() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        {
            let conn = Connection::open(paths.db_path()).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE operations (
                    id TEXT PRIMARY KEY,
                    action_type TEXT NOT NULL,
                    root_folder_path TEXT NOT NULL,
                    root_folder_name TEXT NOT NULL,
                    target_icon TEXT,
                    recursive INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    stack_state TEXT NOT NULL,
                    stack_seq INTEGER NOT NULL DEFAULT 0,
                    is_legacy_unrecoverable INTEGER NOT NULL DEFAULT 0,
                    succeeded_count INTEGER NOT NULL DEFAULT 0,
                    failed_count INTEGER NOT NULL DEFAULT 0,
                    skipped_count INTEGER NOT NULL DEFAULT 0,
                    rolled_back_count INTEGER NOT NULL DEFAULT 0,
                    error_summary TEXT,
                    preview_data_url TEXT
                );
                CREATE TABLE operation_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
                    item_order INTEGER NOT NULL,
                    folder_path TEXT NOT NULL,
                    folder_key TEXT NOT NULL,
                    original_icon_resource TEXT,
                    original_icon_index INTEGER,
                    original_desktop_ini_existed INTEGER NOT NULL DEFAULT 0,
                    original_desktop_ini_raw BLOB,
                    original_folder_attrs INTEGER NOT NULL DEFAULT 0,
                    applied_icon TEXT,
                    applied_desktop_ini_raw BLOB,
                    original_portable_ico_existed INTEGER NOT NULL DEFAULT 0,
                    original_portable_ico_raw BLOB,
                    state TEXT NOT NULL,
                    error_message TEXT
                );
                CREATE TABLE providers (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    is_online INTEGER NOT NULL DEFAULT 0,
                    is_verified INTEGER NOT NULL DEFAULT 1,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    hidden INTEGER NOT NULL DEFAULT 0,
                    license_name TEXT NOT NULL,
                    attribution_text TEXT,
                    homepage_url TEXT,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE icon_assets (
                    id TEXT PRIMARY KEY,
                    sha256 TEXT NOT NULL UNIQUE,
                    file_path TEXT NOT NULL,
                    byte_size INTEGER NOT NULL,
                    variant_count INTEGER NOT NULL DEFAULT 1,
                    max_dimension INTEGER NOT NULL DEFAULT 256,
                    preserved_original_ico INTEGER NOT NULL DEFAULT 0,
                    is_legacy_preserved INTEGER NOT NULL DEFAULT 0,
                    source_format TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE icons (
                    id TEXT PRIMARY KEY,
                    asset_id TEXT NOT NULL REFERENCES icon_assets(id) ON DELETE RESTRICT,
                    display_name TEXT NOT NULL,
                    source_type TEXT NOT NULL,
                    provider_id TEXT NOT NULL REFERENCES providers(id),
                    source_sha256 TEXT,
                    original_filename TEXT,
                    attribution TEXT,
                    is_favorite INTEGER NOT NULL DEFAULT 0,
                    pinned_order INTEGER,
                    preview_data_url TEXT,
                    use_count INTEGER NOT NULL DEFAULT 0,
                    last_used_at INTEGER,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE collections (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE,
                    description TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE collection_memberships (
                    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                    icon_id TEXT NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
                    added_at INTEGER NOT NULL,
                    PRIMARY KEY (collection_id, icon_id)
                );
                CREATE TABLE icon_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    icon_id TEXT NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
                    folder_path TEXT NOT NULL,
                    operation_id TEXT,
                    used_at INTEGER NOT NULL
                );
                INSERT INTO providers (id, name, kind, is_online, is_verified, enabled, hidden, license_name, updated_at)
                    VALUES ('local-library', 'My Local Library', 'local_library', 0, 1, 1, 0, 'User-Owned', 100);
                INSERT INTO icon_assets (id, sha256, file_path, byte_size, source_format, created_at)
                    VALUES ('asset-1', 'abc123', 'C:\\v2.ico', 64, 'ico', 100);
                INSERT INTO icons (id, asset_id, display_name, source_type, provider_id, is_favorite, created_at, updated_at)
                    VALUES ('icon-1', 'asset-1', 'V2 Icon', 'imported_ico', 'local-library', 1, 100, 100);
                PRAGMA user_version = 2;
                ",
            )
            .unwrap();
        }

        let store = StorageStore::open(paths).unwrap();
        let conn = Connection::open(store.db_path()).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            version, CURRENT_SCHEMA_VERSION,
            "must migrate v2 DB cleanly to current user_version"
        );

        for table in ["installed_packs", "pack_icons"] {
            let exists: i32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "missing v3 table {table}");
        }

        let icon_name: String = conn
            .query_row(
                "SELECT display_name FROM icons WHERE id = 'icon-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(icon_name, "V2 Icon");
    }

    #[test]
    fn test_sqlite_schema_v3_to_v4_migration_preserves_icons_and_adds_design_json() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        {
            let conn = Connection::open(paths.db_path()).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE operations (
                    id TEXT PRIMARY KEY,
                    action_type TEXT NOT NULL,
                    root_folder_path TEXT NOT NULL,
                    root_folder_name TEXT NOT NULL,
                    target_icon TEXT,
                    recursive INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    stack_state TEXT NOT NULL,
                    stack_seq INTEGER NOT NULL DEFAULT 0,
                    is_legacy_unrecoverable INTEGER NOT NULL DEFAULT 0,
                    succeeded_count INTEGER NOT NULL DEFAULT 0,
                    failed_count INTEGER NOT NULL DEFAULT 0,
                    skipped_count INTEGER NOT NULL DEFAULT 0,
                    rolled_back_count INTEGER NOT NULL DEFAULT 0,
                    error_summary TEXT,
                    preview_data_url TEXT
                );
                CREATE TABLE operation_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL,
                    item_order INTEGER NOT NULL,
                    folder_path TEXT NOT NULL,
                    folder_key TEXT NOT NULL,
                    original_icon_resource TEXT,
                    original_icon_index INTEGER,
                    original_desktop_ini_existed INTEGER NOT NULL DEFAULT 0,
                    original_desktop_ini_raw BLOB,
                    original_folder_attrs INTEGER NOT NULL DEFAULT 0,
                    applied_icon TEXT,
                    applied_desktop_ini_raw BLOB,
                    original_portable_ico_existed INTEGER NOT NULL DEFAULT 0,
                    original_portable_ico_raw BLOB,
                    state TEXT NOT NULL,
                    error_message TEXT
                );
                CREATE TABLE providers (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL,
                    is_online INTEGER NOT NULL DEFAULT 0, is_verified INTEGER NOT NULL DEFAULT 1,
                    enabled INTEGER NOT NULL DEFAULT 1, hidden INTEGER NOT NULL DEFAULT 0,
                    license_name TEXT NOT NULL, attribution_text TEXT, homepage_url TEXT,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE icon_assets (
                    id TEXT PRIMARY KEY, sha256 TEXT NOT NULL UNIQUE, file_path TEXT NOT NULL,
                    byte_size INTEGER NOT NULL, variant_count INTEGER NOT NULL DEFAULT 1,
                    max_dimension INTEGER NOT NULL DEFAULT 256, preserved_original_ico INTEGER NOT NULL DEFAULT 0,
                    is_legacy_preserved INTEGER NOT NULL DEFAULT 0, source_format TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE icons (
                    id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES icon_assets(id),
                    display_name TEXT NOT NULL, source_type TEXT NOT NULL, provider_id TEXT NOT NULL,
                    source_sha256 TEXT, original_filename TEXT, attribution TEXT,
                    is_favorite INTEGER NOT NULL DEFAULT 0, pinned_order INTEGER, preview_data_url TEXT,
                    use_count INTEGER NOT NULL DEFAULT 0, last_used_at INTEGER,
                    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
                );
                CREATE TABLE collections (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, description TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
                );
                CREATE TABLE collection_memberships (
                    collection_id TEXT NOT NULL, icon_id TEXT NOT NULL, added_at INTEGER NOT NULL,
                    PRIMARY KEY (collection_id, icon_id)
                );
                CREATE TABLE icon_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, icon_id TEXT NOT NULL,
                    folder_path TEXT NOT NULL, operation_id TEXT, used_at INTEGER NOT NULL
                );
                CREATE TABLE installed_packs (
                    pack_id TEXT PRIMARY KEY, provider_id TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '', version TEXT NOT NULL, author_name TEXT NOT NULL DEFAULT '',
                    author_url TEXT, license_id TEXT NOT NULL, attribution_text TEXT NOT NULL DEFAULT '',
                    homepage_url TEXT, tags_json TEXT NOT NULL DEFAULT '[]', source_kind TEXT NOT NULL,
                    source_url TEXT, pack_sha256 TEXT, preview_data_url TEXT, manifest_json TEXT NOT NULL,
                    is_builtin INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
                    hidden INTEGER NOT NULL DEFAULT 0, installed_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
                );
                CREATE TABLE pack_icons (
                    pack_id TEXT NOT NULL, pack_icon_id TEXT NOT NULL, icon_id TEXT,
                    asset_sha256 TEXT NOT NULL, collection_id TEXT, detached_by_user INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (pack_id, pack_icon_id)
                );
                INSERT INTO providers VALUES ('local-library', 'My Local Library', 'local_library', 0, 1, 1, 0, 'User-Owned', NULL, NULL, 100);
                INSERT INTO icon_assets VALUES ('asset-v3', 'sha-v3', 'C:\\v3.ico', 64, 1, 256, 0, 0, 'ico', 100);
                INSERT INTO icons VALUES ('icon-v3', 'asset-v3', 'V3 Icon', 'designed', 'local-library', NULL, NULL, NULL, 1, NULL, NULL, 2, 100, 100, 100);
                PRAGMA user_version = 3;
                ",
            )
            .unwrap();
        }

        let store = StorageStore::open(paths).unwrap();
        let conn = Connection::open(store.db_path()).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            version, CURRENT_SCHEMA_VERSION,
            "must migrate v3 DB cleanly to current user_version"
        );

        let has_design_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('icons') WHERE name = 'design_json'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            has_design_col, 1,
            "icons.design_json column must exist in v4"
        );

        let icon = store.get_library_icon("icon-v3").unwrap().unwrap();
        assert_eq!(icon.display_name, "V3 Icon");
        assert_eq!(icon.design_json, None);
    }

    #[test]
    fn test_sqlite_schema_v4_to_v5_migration_preserves_data_and_creates_design_tables() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        paths.ensure_layout().unwrap();

        {
            let conn = Connection::open(paths.db_path()).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE operations (
                    id TEXT PRIMARY KEY,
                    action_type TEXT NOT NULL,
                    root_folder_path TEXT NOT NULL,
                    root_folder_name TEXT NOT NULL,
                    target_icon TEXT,
                    recursive INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    stack_state TEXT NOT NULL,
                    stack_seq INTEGER NOT NULL DEFAULT 0,
                    is_legacy_unrecoverable INTEGER NOT NULL DEFAULT 0,
                    succeeded_count INTEGER NOT NULL DEFAULT 0,
                    failed_count INTEGER NOT NULL DEFAULT 0,
                    skipped_count INTEGER NOT NULL DEFAULT 0,
                    rolled_back_count INTEGER NOT NULL DEFAULT 0,
                    error_summary TEXT,
                    preview_data_url TEXT
                );
                CREATE TABLE operation_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    operation_id TEXT NOT NULL,
                    item_order INTEGER NOT NULL,
                    folder_path TEXT NOT NULL,
                    folder_key TEXT NOT NULL,
                    original_icon_resource TEXT,
                    original_icon_index INTEGER,
                    original_desktop_ini_existed INTEGER NOT NULL DEFAULT 0,
                    original_desktop_ini_raw BLOB,
                    original_folder_attrs INTEGER NOT NULL DEFAULT 0,
                    applied_icon TEXT,
                    applied_desktop_ini_raw BLOB,
                    original_portable_ico_existed INTEGER NOT NULL DEFAULT 0,
                    original_portable_ico_raw BLOB,
                    state TEXT NOT NULL,
                    error_message TEXT
                );
                CREATE TABLE providers (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL,
                    is_online INTEGER NOT NULL DEFAULT 0, is_verified INTEGER NOT NULL DEFAULT 1,
                    enabled INTEGER NOT NULL DEFAULT 1, hidden INTEGER NOT NULL DEFAULT 0,
                    license_name TEXT NOT NULL, attribution_text TEXT, homepage_url TEXT,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE icon_assets (
                    id TEXT PRIMARY KEY, sha256 TEXT NOT NULL UNIQUE, file_path TEXT NOT NULL,
                    byte_size INTEGER NOT NULL, variant_count INTEGER NOT NULL DEFAULT 1,
                    max_dimension INTEGER NOT NULL DEFAULT 256, preserved_original_ico INTEGER NOT NULL DEFAULT 0,
                    is_legacy_preserved INTEGER NOT NULL DEFAULT 0, source_format TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE icons (
                    id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES icon_assets(id),
                    display_name TEXT NOT NULL, source_type TEXT NOT NULL, provider_id TEXT NOT NULL,
                    source_sha256 TEXT, original_filename TEXT, attribution TEXT,
                    is_favorite INTEGER NOT NULL DEFAULT 0, pinned_order INTEGER, preview_data_url TEXT,
                    use_count INTEGER NOT NULL DEFAULT 0, last_used_at INTEGER,
                    created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, design_json TEXT
                );
                CREATE TABLE collections (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, description TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
                );
                CREATE TABLE collection_memberships (
                    collection_id TEXT NOT NULL, icon_id TEXT NOT NULL, added_at INTEGER NOT NULL,
                    PRIMARY KEY (collection_id, icon_id)
                );
                CREATE TABLE icon_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, icon_id TEXT NOT NULL,
                    folder_path TEXT NOT NULL, operation_id TEXT, used_at INTEGER NOT NULL
                );
                CREATE TABLE installed_packs (
                    pack_id TEXT PRIMARY KEY, provider_id TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '', version TEXT NOT NULL, author_name TEXT NOT NULL DEFAULT '',
                    author_url TEXT, license_id TEXT NOT NULL, attribution_text TEXT NOT NULL DEFAULT '',
                    homepage_url TEXT, tags_json TEXT NOT NULL DEFAULT '[]', source_kind TEXT NOT NULL,
                    source_url TEXT, pack_sha256 TEXT, preview_data_url TEXT, manifest_json TEXT NOT NULL,
                    is_builtin INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
                    hidden INTEGER NOT NULL DEFAULT 0, installed_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
                );
                CREATE TABLE pack_icons (
                    pack_id TEXT NOT NULL, pack_icon_id TEXT NOT NULL, icon_id TEXT,
                    asset_sha256 TEXT NOT NULL, collection_id TEXT, detached_by_user INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (pack_id, pack_icon_id)
                );
                INSERT INTO providers VALUES ('local-library', 'My Local Library', 'local_library', 0, 1, 1, 0, 'User-Owned', NULL, NULL, 100);
                INSERT INTO icon_assets VALUES ('asset-v4', 'sha-v4', 'C:\\v4.ico', 64, 1, 256, 0, 0, 'ico', 100);
                INSERT INTO icons VALUES ('icon-v4', 'asset-v4', 'V4 Design', 'designed', 'local-library', NULL, NULL, NULL, 1, NULL, NULL, 2, 100, 100, 100, '{\"version\":1,\"hue\":210}');
                PRAGMA user_version = 4;
                ",
            )
            .unwrap();
        }

        let store = StorageStore::open(paths).unwrap();
        let conn = Connection::open(store.db_path()).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 5, "must migrate v4 DB cleanly to user_version = 5");

        for table in ["design_documents", "folder_design_links"] {
            let exists: i32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(exists, 1, "missing v5 table {table}");
        }

        for col in ["previous_design_id", "applied_design_id"] {
            let has_col: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('operation_items') WHERE name = ?1",
                    [col],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(has_col, 1, "missing operation_items.{col}");
        }

        let icon = store.get_library_icon("icon-v4").unwrap().unwrap();
        assert_eq!(icon.display_name, "V4 Design");
        assert_eq!(
            icon.design_json.as_deref(),
            Some("{\"version\":1,\"hue\":210}")
        );
    }
}
