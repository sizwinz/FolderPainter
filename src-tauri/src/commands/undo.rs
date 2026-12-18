use crate::commands::folder_icon;
use crate::shell::folder_identity::{DurableFolderIdentity, FolderIdentity};
use crate::shell::{attributes, desktop_ini, notify};
use crate::storage::db::{
    ConflictDetail, HistoryTransition, ItemStateUpdate, NewOperationItem, StorageStore,
    StoredOperation, StoredOperationItem,
};
use crate::storage::library::sha256_hex;
use crate::storage::paths::AppPaths;
use crate::storage::recovery::{
    DirStateEvidence, ItemRecoveryEvidence, OperationRecoveryEvidence, RECOVERY_EVIDENCE_VERSION,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "tauri-shell")]
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UndoEntry {
    pub id: String,
    pub folder_path: String,
    pub folder_name: String,
    pub previous_icon: Option<String>,
    pub new_icon: Option<String>,
    pub action_type: String,
    pub recursive: bool,
    pub timestamp: u64,
    pub preview_data_url: Option<String>,
    pub affected_count: u32,
    pub is_legacy_unrecoverable: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterruptedOperationInfo {
    pub id: String,
    pub action_type: String,
    pub root_folder_path: String,
    pub root_folder_name: String,
    pub recursive: bool,
    pub created_at: i64,
    pub total_items: usize,
    pub applied_items: usize,
    #[serde(default)]
    pub recovery_blocker: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoStateInfo {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
    pub last_undo: Option<UndoEntry>,
    pub last_redo: Option<UndoEntry>,
    pub undo_stack: Vec<UndoEntry>,
    pub redo_stack: Vec<UndoEntry>,
    pub interrupted_operations: Vec<InterruptedOperationInfo>,
    pub storage_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatchOperationResult {
    pub operation_id: String,
    pub status: String,
    pub succeeded: u32,
    pub failed: u32,
    pub skipped: u32,
    pub rolled_back: u32,
    pub cancelled: bool,
    pub is_atomic: bool,
    pub errors: Vec<String>,
    pub error_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoActionOutcome {
    pub status: String,
    pub entry: Option<UndoEntry>,
    pub conflicts: Vec<ConflictDetail>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationProgressPayload {
    pub processed: usize,
    pub total: usize,
    pub current_folder: String,
    pub phase: String,
}

pub struct StorageService {
    pub store: StorageStore,
    pub startup_warning: Option<String>,
}

impl StorageService {
    pub fn open_default() -> Self {
        let paths = match AppPaths::default_local() {
            Ok(p) => p,
            Err(e) => {
                let fallback = std::env::temp_dir().join("FolderPainterFallback");
                let store = StorageStore::open(AppPaths::with_roots(
                    fallback.clone(),
                    fallback.join("legacy"),
                ))
                .expect("Failed to open fallback SQLite store");
                return Self {
                    store,
                    startup_warning: Some(format!("Using fallback data directory: {e}")),
                };
            }
        };
        Self::open_with_paths(paths)
    }

    pub fn open_with_paths(paths: AppPaths) -> Self {
        let store = StorageStore::open(paths).expect("Failed to initialize SQLite storage");
        let warning = match store.migrate_legacy_history() {
            Ok(_) => store.get_meta("last_migration_error").ok().flatten(),
            Err(err) => Some(err),
        };
        Self {
            store,
            startup_warning: warning,
        }
    }
}

pub type UndoManagerState = Arc<StorageService>;

/// Managed cancellation handle for active apply/restore folder operations.
#[derive(Debug, Default, Clone)]
pub struct OperationCancelState(pub Arc<AtomicBool>);

impl OperationCancelState {
    pub fn reset(&self) -> Arc<AtomicBool> {
        self.0.store(false, Ordering::Relaxed);
        self.0.clone()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn stored_op_to_entry(store: &StorageStore, op: &StoredOperation) -> UndoEntry {
    let first_item_prev = store
        .get_operation_items(&op.id)
        .ok()
        .and_then(|items| items.into_iter().next())
        .and_then(|item| item.original_icon_resource);

    let prev_icon = if op.action_type == "apply" {
        first_item_prev
    } else {
        first_item_prev.or_else(|| op.target_icon.clone())
    };

    UndoEntry {
        id: op.id.clone(),
        folder_path: op.root_folder_path.clone(),
        folder_name: op.root_folder_name.clone(),
        previous_icon: prev_icon,
        new_icon: op.target_icon.clone(),
        action_type: op.action_type.clone(),
        recursive: op.recursive,
        timestamp: op.created_at.max(0) as u64,
        preview_data_url: op.preview_data_url.clone(),
        affected_count: op.succeeded_count.max(1),
        is_legacy_unrecoverable: op.is_legacy_unrecoverable,
        status: op.status.clone(),
    }
}

pub fn build_undo_state_info(service: &StorageService) -> Result<UndoStateInfo, String> {
    let undo_ops = service.store.list_operations_by_stack("undo")?;
    let redo_ops = service.store.list_operations_by_stack("redo")?;
    let interrupted_ops = service.store.list_interrupted_operations()?;

    let undo_stack: Vec<UndoEntry> = undo_ops
        .iter()
        .map(|op| stored_op_to_entry(&service.store, op))
        .collect();
    let redo_stack: Vec<UndoEntry> = redo_ops
        .iter()
        .map(|op| stored_op_to_entry(&service.store, op))
        .collect();

    let mut interrupted = Vec::with_capacity(interrupted_ops.len());
    for op in interrupted_ops {
        let items = service
            .store
            .get_operation_items(&op.id)
            .unwrap_or_default();
        let applied_items = items.iter().filter(|i| i.state == "applied").count();
        let recovery_blocker = if op.status != "in_progress" {
            Some(
                "Interrupted Undo or Redo cannot be safely replayed after restart. Inspect the recorded folders before continuing."
                    .to_string(),
            )
        } else {
            verify_interrupted_operation_evidence(&service.store, &op, &items, false).err()
        };
        interrupted.push(InterruptedOperationInfo {
            id: op.id,
            action_type: op.action_type,
            root_folder_path: op.root_folder_path,
            root_folder_name: op.root_folder_name,
            recursive: op.recursive,
            created_at: op.created_at,
            total_items: items.len(),
            applied_items,
            recovery_blocker,
        });
    }

    Ok(UndoStateInfo {
        can_undo: !undo_stack.is_empty(),
        can_redo: !redo_stack.is_empty(),
        undo_count: undo_stack.len(),
        redo_count: redo_stack.len(),
        last_undo: undo_stack.last().cloned(),
        last_redo: redo_stack.last().cloned(),
        undo_stack,
        redo_stack,
        interrupted_operations: interrupted,
        storage_warning: service.startup_warning.clone(),
    })
}

pub const PORTABLE_ICON_FILENAME: &str = ".folderpainter.ico";

#[derive(Debug, Clone)]
struct DirFullSnapshot {
    desktop_snap: desktop_ini::FolderSnapshot,
    // None records verified absence; Some(empty) is still observed data.
    portable_ico_raw: Option<Vec<u8>>,
    portable_ico_attrs: Option<u32>,
}

fn validate_stored_portable_icon(item: &StoredOperationItem) -> Result<(), String> {
    if item.original_portable_ico_existed != item.original_portable_ico_raw.is_some() {
        return Err(format!(
            "Cannot verify the original portable icon for {}: its saved presence and bytes disagree.",
            item.folder_path
        ));
    }
    Ok(())
}

fn snapshot_from_stored_item(item: &StoredOperationItem) -> Result<DirFullSnapshot, String> {
    snapshot_from_stored_item_with_evidence(item, None)
}

fn snapshot_from_stored_item_with_evidence(
    item: &StoredOperationItem,
    before_evidence: Option<&DirStateEvidence>,
) -> Result<DirFullSnapshot, String> {
    validate_stored_portable_icon(item)?;
    Ok(DirFullSnapshot {
        desktop_snap: desktop_ini::FolderSnapshot {
            desktop_ini_existed: item.original_desktop_ini_existed,
            desktop_ini_raw: item.original_desktop_ini_raw.clone(),
            desktop_ini_attrs: before_evidence.and_then(|ev| ev.desktop_ini_attrs),
            icon_resource: item.original_icon_resource.clone(),
            icon_index: item.original_icon_index,
            folder_attrs: item.original_folder_attrs,
        },
        portable_ico_raw: item.original_portable_ico_raw.clone(),
        portable_ico_attrs: before_evidence.and_then(|ev| ev.portable_ico_attrs),
    })
}

fn dir_state_from_snapshot(snap: &DirFullSnapshot) -> DirStateEvidence {
    DirStateEvidence {
        desktop_ini_existed: snap.desktop_snap.desktop_ini_existed,
        desktop_ini_sha256: snap.desktop_snap.desktop_ini_raw.as_deref().map(sha256_hex),
        desktop_ini_attrs: snap.desktop_snap.desktop_ini_attrs,
        folder_attrs: snap.desktop_snap.folder_attrs,
        portable_ico_existed: snap.portable_ico_raw.is_some(),
        portable_ico_sha256: snap.portable_ico_raw.as_deref().map(sha256_hex),
        portable_ico_attrs: snap.portable_ico_attrs,
    }
}

fn capture_dir_state_evidence(dir: &Path) -> Result<(FolderIdentity, DirStateEvidence), String> {
    let identity = FolderIdentity::capture(dir)
        .map_err(|err| format!("Cannot identify the folder at {}: {err}", dir.display()))?;
    let snap = capture_dir_full_snapshot(dir)?;
    identity.verify(dir)?;
    Ok((identity, dir_state_from_snapshot(&snap)))
}

fn verify_dir_state_matches(
    dir: &Path,
    expected: &DirStateEvidence,
    actual: &DirStateEvidence,
    context: &str,
) -> Result<(), String> {
    if expected.desktop_ini_existed != actual.desktop_ini_existed
        || expected.desktop_ini_sha256 != actual.desktop_ini_sha256
    {
        return Err(format!(
            "{context}: desktop.ini at {} changed after the recorded operation.",
            dir.display()
        ));
    }
    if expected.desktop_ini_attrs != actual.desktop_ini_attrs {
        return Err(format!(
            "{context}: desktop.ini attributes at {} changed after the recorded operation.",
            dir.display()
        ));
    }
    if expected.folder_attrs != actual.folder_attrs {
        return Err(format!(
            "{context}: folder attributes on {} changed after the recorded operation.",
            dir.display()
        ));
    }
    if expected.portable_ico_existed != actual.portable_ico_existed
        || expected.portable_ico_sha256 != actual.portable_ico_sha256
        || expected.portable_ico_attrs != actual.portable_ico_attrs
    {
        return Err(format!(
            "{context}: portable icon file at {} changed after the recorded operation.",
            dir.display()
        ));
    }
    Ok(())
}

fn verify_icon_file_evidence(icon_path: &str, expected_sha256: &str) -> Result<(), String> {
    let path = Path::new(icon_path);
    if attributes::is_reparse_point_or_symlink(path) {
        return Err(format!(
            "Icon file at {icon_path} is a link or reparse point."
        ));
    }
    if !path.is_file() {
        return Err(format!("Icon file at {icon_path} is missing."));
    }
    let actual = crate::storage::design::compute_file_sha256(path)?;
    if actual != expected_sha256 {
        return Err(format!(
            "Icon file at {icon_path} changed since the operation started."
        ));
    }
    Ok(())
}

fn verify_before_evidence_matches_stored(
    item: &StoredOperationItem,
    before: &DirStateEvidence,
) -> Result<(), String> {
    let stored_ini_sha = item.original_desktop_ini_raw.as_deref().map(sha256_hex);
    if before.desktop_ini_existed != item.original_desktop_ini_existed
        || before.desktop_ini_sha256 != stored_ini_sha
        || before.folder_attrs != item.original_folder_attrs
    {
        return Err(format!(
            "Original desktop.ini snapshot evidence for {} does not match the journal.",
            item.folder_path
        ));
    }
    let stored_portable_sha = item.original_portable_ico_raw.as_deref().map(sha256_hex);
    if before.portable_ico_existed != item.original_portable_ico_existed
        || before.portable_ico_sha256 != stored_portable_sha
    {
        return Err(format!(
            "Original portable icon snapshot evidence for {} does not match the journal.",
            item.folder_path
        ));
    }
    Ok(())
}

fn verify_interrupted_operation_evidence(
    store: &StorageStore,
    op: &StoredOperation,
    items: &[StoredOperationItem],
    verify_before_snapshot: bool,
) -> Result<Vec<(i64, ItemRecoveryEvidence, DirStateEvidence)>, String> {
    if let Some(ambiguous) = items
        .iter()
        .find(|item| !matches!(item.state.as_str(), "applied" | "skipped"))
    {
        return Err(format!(
            "Folder {} has unresolved '{}' state after interruption; History stays read-only.",
            ambiguous.folder_path, ambiguous.state
        ));
    }
    let applied: Vec<&StoredOperationItem> = items
        .iter()
        .filter(|item| item.state == "applied")
        .collect();
    if applied.is_empty() {
        return Ok(Vec::new());
    }
    let evidence = store.get_recovery_evidence(&op.id)?.ok_or_else(|| {
        "Missing durable recovery evidence (folder identity, desktop.ini attributes, and post-write hashes). Recovery is blocked to avoid modifying folders by path alone.".to_string()
    })?;
    if evidence.kind != op.action_type {
        return Err(format!(
            "Recovery evidence action '{}' does not match operation '{}'.",
            evidence.kind, op.action_type
        ));
    }
    let mut verified = Vec::with_capacity(applied.len());
    for item in applied {
        let item_ev = evidence
            .items
            .iter()
            .find(|entry| entry.item_id == item.id && entry.folder_path == item.folder_path)
            .ok_or_else(|| {
                format!(
                    "Missing durable recovery evidence for {}; History stays read-only.",
                    item.folder_path
                )
            })?;
        let dir = Path::new(&item.folder_path);
        let (_, live_state) = capture_dir_state_evidence(dir)?;
        FolderIdentity::verify_durable(&item_ev.folder_identity, dir)?;
        let observed = store
            .get_item_after_evidence(&op.id, item.id)?
            .ok_or_else(|| {
                format!(
                    "Missing post-write verification evidence for {}; History stays read-only.",
                    item.folder_path
                )
            })?;
        let stored_applied_sha = item.applied_desktop_ini_raw.as_deref().map(sha256_hex);
        if observed.desktop_ini_sha256 != stored_applied_sha {
            return Err(format!(
                "Recorded post-write desktop.ini bytes for {} disagree with its verification hash.",
                item.folder_path
            ));
        }
        verify_dir_state_matches(
            dir,
            &observed,
            &live_state,
            "Cannot safely recover interrupted change",
        )?;
        if op.action_type == "apply"
            && !live_state.portable_ico_existed
            && let Some(ref icon_path) = item_ev.icon_path
        {
            let expected_sha = item_ev.icon_sha256.as_deref().ok_or_else(|| {
                format!(
                    "Missing icon file hash for {}; ownership cannot be proven.",
                    item.folder_path
                )
            })?;
            verify_icon_file_evidence(icon_path, expected_sha)?;
        }
        if verify_before_snapshot {
            validate_stored_portable_icon(item)?;
            verify_before_evidence_matches_stored(item, &item_ev.before)?;
        }
        verified.push((item.id, item_ev.clone(), observed));
    }
    Ok(verified)
}

fn portable_icon_file_exists(path: &Path) -> Result<bool, String> {
    path.try_exists().map_err(|e| {
        format!(
            "Cannot verify portable icon presence at {}: {e}",
            path.display()
        )
    })
}

fn capture_dir_full_snapshot(dir: &Path) -> Result<DirFullSnapshot, String> {
    let desktop_snap = desktop_ini::capture_folder_snapshot(dir).map_err(|e| {
        format!(
            "Failed capturing desktop.ini snapshot of {}: {e}",
            dir.display()
        )
    })?;
    let portable_path = dir.join(PORTABLE_ICON_FILENAME);
    let (portable_ico_raw, portable_ico_attrs) = match fs::symlink_metadata(&portable_path) {
        Ok(metadata) => {
            #[cfg(windows)]
            let (reparse, attrs) = {
                use std::os::windows::fs::MetadataExt;
                use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
                let attrs = metadata.file_attributes();
                (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0, Some(attrs))
            };
            #[cfg(not(windows))]
            let (reparse, attrs) = (false, None);
            if !metadata.is_file() || reparse {
                return Err(format!(
                    "Refusing to operate on symlinked or nonregular portable icon file: {}",
                    portable_path.display()
                ));
            }
            let bytes = fs::read(&portable_path)
                .map_err(|e| format!("Failed reading {}: {e}", portable_path.display()))?;
            (Some(bytes), attrs)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (None, None),
        Err(err) => {
            return Err(format!(
                "Cannot verify portable icon presence at {}: {err}",
                portable_path.display()
            ));
        }
    };
    Ok(DirFullSnapshot {
        desktop_snap,
        portable_ico_raw,
        portable_ico_attrs,
    })
}

fn write_portable_icon_file(dir: &Path, ico_bytes: &[u8]) -> Result<(), String> {
    let dst = dir.join(PORTABLE_ICON_FILENAME);
    if attributes::is_reparse_point_or_symlink(&dst) {
        return Err(format!(
            "Refusing to overwrite symlinked portable icon file: {}",
            dst.display()
        ));
    }
    if portable_icon_file_exists(&dst)? {
        attributes::clear_file_readonly_hidden_system(&dst)
            .map_err(|e| format!("Failed clearing attributes on {}: {e}", dst.display()))?;
    }
    fs::write(&dst, ico_bytes)
        .map_err(|e| format!("Failed writing portable icon {}: {e}", dst.display()))?;
    attributes::set_file_hidden_system(&dst)
        .map_err(|e| format!("Failed hiding portable icon {}: {e}", dst.display()))?;
    Ok(())
}

fn remove_portable_icon_file(dir: &Path) -> Result<(), String> {
    let dst = dir.join(PORTABLE_ICON_FILENAME);
    if attributes::is_reparse_point_or_symlink(&dst) {
        return Err(format!(
            "Refusing to remove symlinked portable icon file: {}",
            dst.display()
        ));
    }
    if !portable_icon_file_exists(&dst)? {
        return Ok(());
    }
    attributes::clear_file_readonly_hidden_system(&dst)
        .map_err(|e| format!("Failed clearing attributes on {}: {e}", dst.display()))?;
    fs::remove_file(&dst)
        .map_err(|e| format!("Failed removing portable icon {}: {e}", dst.display()))?;
    Ok(())
}

fn restore_dir_full_snapshot(dir: &Path, full: &DirFullSnapshot) -> Result<(), String> {
    if (!full.desktop_snap.desktop_ini_existed || full.desktop_snap.icon_resource.is_none())
        && dir.join("desktop.ini").exists()
    {
        notify::sync_folder_custom_settings(dir, None);
    }
    if let Some(bytes) = full.portable_ico_raw.as_deref() {
        write_portable_icon_file(dir, bytes)?;
        #[cfg(windows)]
        if let Some(attrs) = full.portable_ico_attrs {
            desktop_ini::set_ini_attributes(&dir.join(PORTABLE_ICON_FILENAME), attrs).map_err(
                |e| {
                    format!(
                        "Failed restoring portable icon attributes in {}: {e}",
                        dir.display()
                    )
                },
            )?;
        }
    } else {
        remove_portable_icon_file(dir)?;
    }
    desktop_ini::restore_folder_snapshot(dir, &full.desktop_snap)
        .map_err(|e| format!("Failed restoring folder snapshot in {}: {e}", dir.display()))?;
    Ok(())
}

fn item_was_portable_apply(item: &StoredOperationItem) -> bool {
    if let Some(ref raw) = item.applied_desktop_ini_raw
        && let Ok(text) = desktop_ini::decode_ini_bytes(raw)
    {
        return text
            .lines()
            .any(|line| line.to_ascii_lowercase().contains(".folderpainter.ico"));
    }
    false
}

fn snapshot_to_new_item(
    dir: &Path,
    snap: &DirFullSnapshot,
    applied_icon: Option<&str>,
) -> NewOperationItem {
    NewOperationItem {
        folder_path: dir.to_string_lossy().into_owned(),
        original_icon_resource: snap.desktop_snap.icon_resource.clone(),
        original_icon_index: snap.desktop_snap.icon_index,
        original_desktop_ini_existed: snap.desktop_snap.desktop_ini_existed,
        original_desktop_ini_raw: snap.desktop_snap.desktop_ini_raw.clone(),
        original_folder_attrs: snap.desktop_snap.folder_attrs,
        applied_icon: applied_icon.map(|s| s.to_string()),
        original_portable_ico_existed: snap.portable_ico_raw.is_some(),
        original_portable_ico_raw: snap.portable_ico_raw.clone(),
    }
}

fn mutate_single_dir(
    dir: &Path,
    action_type: &str,
    icon_path: Option<&str>,
    portable_icon_bytes: Option<&[u8]>,
) -> Result<Option<Vec<u8>>, String> {
    if action_type == "apply" {
        let icon = icon_path.ok_or_else(|| "Missing icon path for apply action".to_string())?;
        let resource_target = if let Some(icon_bytes) = portable_icon_bytes {
            write_portable_icon_file(dir, icon_bytes)?;
            PORTABLE_ICON_FILENAME
        } else {
            icon
        };
        desktop_ini::write_icon_resource(dir, resource_target)
            .map_err(|e| format!("Failed to update desktop.ini in {}: {e}", dir.display()))?;
        attributes::set_folder_system(dir)
            .map_err(|e| format!("Failed to set folder attributes on {}: {e}", dir.display()))?;
        let (clean_path, parsed_idx) = desktop_ini::parse_icon_entry(resource_target);
        notify::sync_folder_custom_settings(dir, Some((&clean_path, parsed_idx.unwrap_or(0))));
    } else {
        if dir.join("desktop.ini").exists() {
            notify::sync_folder_custom_settings(dir, None);
        }
        desktop_ini::remove_icon_resource(dir)
            .map_err(|e| format!("Failed to remove icon from {}: {e}", dir.display()))?;
        remove_portable_icon_file(dir)?;
        attributes::clear_folder_system(dir).map_err(|e| {
            format!(
                "Failed to clear folder attributes on {}: {e}",
                dir.display()
            )
        })?;
    }
    let ini_path = dir.join("desktop.ini");
    match fs::read(&ini_path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!(
            "Failed reading desktop.ini after updating {}: {err}",
            dir.display()
        )),
    }
}

fn rollback_snapshots(
    store: &StorageStore,
    applied_records: &[(i64, PathBuf, DirFullSnapshot)],
    check_destination: Option<&FolderGuard<'_>>,
) -> (u32, Vec<String>) {
    let mut rolled_back = 0u32;
    let mut rollback_errors = Vec::new();
    let mut item_updates: Vec<ItemStateUpdate<'_>> = Vec::new();

    for (item_id, dir, snap) in applied_records.iter().rev() {
        match restore_checked(dir, snap, check_destination) {
            Ok(()) => {
                rolled_back += 1;
                item_updates.push((*item_id, "rolled_back", None, None));
            }
            Err(e) => {
                let error = format!("Rollback failed for {}: {e}", dir.display());
                rollback_errors.push(error.clone());
                item_updates.push((*item_id, "rollback_failed", None, Some(error)));
            }
        }
    }
    let _ = store.update_items_batch(&item_updates);
    (rolled_back, rollback_errors)
}

pub(crate) type FolderGuard<'a> = dyn Fn(&Path) -> Result<(), String> + 'a;

pub(crate) struct CollectedBatch<'a> {
    pub roots: &'a [PathBuf],
    pub dirs: &'a [PathBuf],
    pub recursive: bool,
    pub skipped_reparse_count: u32,
    pub check_destination: Option<&'a FolderGuard<'a>>,
}

pub(crate) struct TrackedIcon<'a> {
    pub path: &'a str,
    pub portable: bool,
    pub design_json: Option<&'a str>,
    pub source_icon_id: Option<&'a str>,
}

fn restore_checked(
    dir: &Path,
    snap: &DirFullSnapshot,
    check_destination: Option<&FolderGuard<'_>>,
) -> Result<(), String> {
    if let Some(check) = check_destination {
        check(dir)?;
    }
    restore_dir_full_snapshot(dir, snap)
}

#[allow(clippy::too_many_arguments)]
fn execute_batch_internal<F, P>(
    store: &StorageStore,
    action_type: &str,
    folder: &Path,
    icon_path: Option<&str>,
    recursive: bool,
    portable: bool,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal_with_design(
        store,
        action_type,
        &[folder.to_path_buf()],
        icon_path,
        recursive,
        portable,
        None,
        None,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_batch_internal_with_design<F, P>(
    store: &StorageStore,
    action_type: &str,
    folders: &[PathBuf],
    icon_path: Option<&str>,
    recursive: bool,
    portable: bool,
    design_json: Option<&str>,
    source_icon_id: Option<&str>,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    if folders.is_empty() {
        return Err("At least one target folder is required".to_string());
    }
    let mut all_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut skipped_reparse_count = 0u32;
    for root in folders {
        let tree = folder_icon::collect_directories_safe(root, recursive)?;
        skipped_reparse_count += tree.skipped_reparse.len() as u32;
        for dir in tree.dirs {
            let key = crate::storage::db::canonical_folder_key(&dir.to_string_lossy());
            if seen_keys.insert(key) {
                all_dirs.push(dir);
            }
        }
    }
    let target = match action_type {
        "apply" => Some(TrackedIcon {
            path: icon_path.ok_or_else(|| "Missing icon path".to_string())?,
            portable,
            design_json,
            source_icon_id,
        }),
        _ => None,
    };
    execute_collected_batch_with_store(
        store,
        CollectedBatch {
            roots: folders,
            dirs: &all_dirs,
            recursive,
            skipped_reparse_count,
            check_destination: None,
        },
        target,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

/// Execute exactly the directories the caller collected and checked. Native
/// callers supply a guard for preflight, each write, and each rollback.
pub(crate) fn execute_collected_batch_with_store<F, P>(
    store: &StorageStore,
    selection: CollectedBatch<'_>,
    target: Option<TrackedIcon<'_>>,
    cancel: &AtomicBool,
    mut before_dir_hook: F,
    mut on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    let CollectedBatch {
        roots: folders,
        dirs: all_dirs,
        recursive,
        skipped_reparse_count,
        check_destination,
    } = selection;
    let primary_folder = folders
        .first()
        .ok_or_else(|| "At least one target folder is required".to_string())?;
    if all_dirs.is_empty() {
        return Err("No eligible folders were found".into());
    }
    let reviewed = check_destination.is_some();
    let check_cancel = || {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled before changing any folder.".to_string());
        }
        Ok(())
    };
    let action_type = if target.is_some() { "apply" } else { "restore" };
    let icon_path = target.as_ref().map(|icon| icon.path);
    if let Some(p) = icon_path
        && !Path::new(p).is_file()
    {
        return Err(format!("Icon file does not exist: {p}"));
    }
    // Portable Apply must not start a journal before its icon is readable.
    let portable_icon_bytes = target
        .as_ref()
        .filter(|icon| icon.portable)
        .map(|icon| {
            fs::read(icon.path)
                .map_err(|e| format!("Failed reading icon {} for portable copy: {e}", icon.path))
        })
        .transpose()?;

    let mut identities = std::collections::HashMap::with_capacity(all_dirs.len());
    let mut snapshots = Vec::with_capacity(all_dirs.len());
    let mut new_items = Vec::with_capacity(all_dirs.len());
    let mut prev_design_ids: Vec<Option<String>> = Vec::with_capacity(all_dirs.len());
    for dir in all_dirs {
        if let Some(check) = check_destination {
            check_cancel()?;
            check(dir).map_err(|e| format!("Cannot prepare {}: {e}", dir.display()))?;
        }
        let identity = FolderIdentity::capture(dir)
            .map_err(|err| format!("Cannot identify the folder at {}: {err}", dir.display()))?;
        let prev_design_id = folder_icon::resolve_dir_ico_sha256(dir).and_then(|sha| {
            store
                .lookup_folder_design_id(&dir.to_string_lossy(), &sha)
                .ok()
                .flatten()
        });
        prev_design_ids.push(prev_design_id);
        let snap = capture_dir_full_snapshot(dir)?;
        identity.verify(dir)?;
        identities.insert(dir.as_path(), identity);
        new_items.push(snapshot_to_new_item(dir, &snap, icon_path));
        snapshots.push(snap);
    }

    let preview_data_url = match icon_path {
        Some(p) => crate::commands::icon_convert::get_icon_preview_data_url_sync(p).ok(),
        None => crate::commands::color_icons::get_default_folder_preview().ok(),
    };
    let folder_str = primary_folder.to_string_lossy().into_owned();
    let first_name = primary_folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&folder_str)
        .to_string();
    let folder_name = if folders.len() > 1 {
        format!("{first_name} (+{})", folders.len() - 1)
    } else {
        first_name
    };

    let icon_sha256 = icon_path
        .map(|p| crate::storage::design::compute_file_sha256(Path::new(p)))
        .transpose()?;

    if reviewed {
        check_cancel()?;
    }
    let op_handle = store.begin_operation_with_evidence(
        action_type,
        &folder_str,
        &folder_name,
        icon_path,
        recursive,
        preview_data_url.as_deref(),
        &new_items,
        |operation_id, item_ids| {
            let items = all_dirs
                .iter()
                .zip(snapshots.iter())
                .zip(item_ids.iter().copied())
                .zip(prev_design_ids.iter())
                .map(
                    |(((dir, snap), item_id), prev_design_id)| ItemRecoveryEvidence {
                        item_id,
                        folder_path: dir.to_string_lossy().into_owned(),
                        folder_identity: identities[dir.as_path()].to_durable(),
                        before: dir_state_from_snapshot(snap),
                        after_intended: None,
                        previous_design_id: prev_design_id.clone(),
                        intended_design_id: None,
                        icon_path: icon_path.map(str::to_string),
                        icon_sha256: icon_sha256.clone(),
                    },
                )
                .collect();
            OperationRecoveryEvidence {
                version: RECOVERY_EVIDENCE_VERSION,
                operation_id: operation_id.to_string(),
                kind: action_type.to_string(),
                items,
            }
        },
    )?;

    // Keep the caller's scope check and separately compare the actual
    // directory. The same reviewed pathname may now name a different folder.
    let check_live_target = |dir: &Path| -> Result<(), String> {
        if let Some(check) = check_destination {
            check(dir)?;
        }
        identities
            .get(dir)
            .ok_or_else(|| format!("No captured identity for {}", dir.display()))?
            .verify(dir)
    };
    let total = all_dirs.len();
    let mut applied_records: Vec<(i64, PathBuf, DirFullSnapshot)> = Vec::new();
    let mut failure_at: Option<(usize, String, bool)> = None;
    let mut was_cancelled = false;
    let mut attempted_count = 0;

    for (idx, (dir, snap)) in all_dirs.iter().zip(snapshots.iter()).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            was_cancelled = true;
            break;
        }

        let item_id = op_handle.item_ids[idx];
        on_progress(idx + 1, total, dir);

        let safe = before_dir_hook(dir).and_then(|_| check_live_target(dir));
        if let Err(err) = safe {
            failure_at = Some((idx, format!("{}: {err}", dir.display()), false));
            break;
        }
        if reviewed && cancel.load(Ordering::Relaxed) {
            was_cancelled = true;
            break;
        }

        attempted_count = idx + 1;
        match mutate_single_dir(dir, action_type, icon_path, portable_icon_bytes.as_deref()) {
            Ok(applied_raw) => {
                let after_observed = capture_dir_full_snapshot(dir)
                    .map(|after_snap| dir_state_from_snapshot(&after_snap));
                match after_observed {
                    Ok(observed) => {
                        store.mark_item_applied_with_evidence(
                            &op_handle.operation_id,
                            item_id,
                            applied_raw.as_deref(),
                            &observed,
                        )?;
                        applied_records.push((item_id, dir.clone(), snap.clone()));
                    }
                    Err(err) => {
                        let rollback_error =
                            restore_checked(dir, snap, Some(&check_live_target)).err();
                        let rollback_failed = rollback_error.is_some();
                        let message = match rollback_error {
                            Some(rollback) => {
                                format!("{}: {err}; rollback failed: {rollback}", dir.display())
                            }
                            None => format!("{}: {err}", dir.display()),
                        };
                        failure_at = Some((idx, message, rollback_failed));
                        break;
                    }
                }
            }
            Err(err) => {
                // The failing write may also have changed the directory.
                let rollback_error = restore_checked(dir, snap, Some(&check_live_target)).err();
                let rollback_failed = rollback_error.is_some();
                let message = match rollback_error {
                    Some(rollback) => {
                        format!("{}: {err}; rollback failed: {rollback}", dir.display())
                    }
                    None => format!("{}: {err}", dir.display()),
                };
                failure_at = Some((idx, message, rollback_failed));
                break;
            }
        }
    }

    if reviewed && failure_at.is_none() && cancel.load(Ordering::Relaxed) {
        was_cancelled = true;
    }
    if was_cancelled || failure_at.is_some() {
        let mut errors = Vec::new();
        let mut unattempted_updates: Vec<ItemStateUpdate<'_>> = Vec::new();
        let mut failed_item_rollback = false;
        let start_skipped_idx = if let Some((fail_idx, ref err_msg, rollback_failed)) = failure_at {
            errors.push(err_msg.clone());
            failed_item_rollback = rollback_failed;
            unattempted_updates.push((
                op_handle.item_ids[fail_idx],
                if rollback_failed {
                    "rollback_failed"
                } else {
                    "failed"
                },
                None,
                Some(err_msg.clone()),
            ));
            fail_idx + 1
        } else {
            applied_records.len()
        };

        for &item_id in op_handle.item_ids.iter().skip(start_skipped_idx) {
            unattempted_updates.push((
                item_id,
                "skipped",
                None,
                Some(if was_cancelled {
                    "Cancelled".to_string()
                } else {
                    "Skipped after earlier directory failure".to_string()
                }),
            ));
        }
        let _ = store.update_items_batch(&unattempted_updates);

        let (rolled_back, rollback_errors) =
            rollback_snapshots(store, &applied_records, Some(&check_live_target));
        errors.extend(rollback_errors.iter().cloned());

        let failed_count = u32::from(failure_at.is_some()) + rollback_errors.len() as u32;
        // Never present an unverified rollback as a successful native write.
        let remaining_modified = if reviewed {
            0
        } else {
            applied_records.len() as u32 - rolled_back + u32::from(failed_item_rollback)
        };
        let skipped_total = skipped_reparse_count + (total - start_skipped_idx) as u32;

        let final_status = if failed_item_rollback || !rollback_errors.is_empty() {
            "partial_failed"
        } else if was_cancelled {
            "cancelled"
        } else {
            "rolled_back"
        };
        let summary = if errors.is_empty() {
            Some("Operation cancelled and rolled back cleanly".to_string())
        } else if final_status == "partial_failed" {
            Some(format!(
                "Changes may remain. Check the named folders before retrying. {}",
                errors.join("; ")
            ))
        } else {
            Some(errors.join("; "))
        };

        store.finalize_operation(
            &op_handle.operation_id,
            final_status,
            false,
            remaining_modified,
            failed_count,
            skipped_total,
            rolled_back,
            summary.as_deref(),
        )?;
        refresh_batch(&all_dirs[..attempted_count], folders, check_destination);

        return Ok(BatchOperationResult {
            operation_id: op_handle.operation_id,
            status: final_status.to_string(),
            succeeded: remaining_modified,
            failed: failed_count,
            skipped: skipped_total,
            rolled_back,
            cancelled: was_cancelled,
            is_atomic: total == 1,
            errors,
            error_summary: summary,
        });
    }

    store.finalize_operation(
        &op_handle.operation_id,
        "completed",
        true,
        total as u32,
        0,
        skipped_reparse_count,
        0,
        None,
    )?;

    if action_type == "apply"
        && let Some(applied_path) = icon_path
    {
        let _ = store.record_successful_icon_application(
            applied_path,
            &primary_folder.to_string_lossy(),
            Some(&op_handle.operation_id),
        );

        let design_json = target.as_ref().and_then(|icon| icon.design_json);
        let source_icon_id = target.as_ref().and_then(|icon| icon.source_icon_id);
        let (resolved_json, resolved_source_icon_id) = match design_json {
            Some(raw_json) => (
                Some(raw_json.to_string()),
                source_icon_id.map(str::to_string),
            ),
            None => match store.find_design_for_icon_path(Path::new(applied_path)) {
                Ok(Some((found_json, found_icon_id))) => (
                    Some(found_json),
                    source_icon_id.map(str::to_string).or(found_icon_id),
                ),
                _ => (None, source_icon_id.map(str::to_string)),
            },
        };

        if let Some(ref json_str) = resolved_json
            && let Ok(ico_sha256) =
                crate::storage::design::compute_file_sha256(Path::new(applied_path))
            && let Ok(snapshot) = store.record_design_snapshot(
                json_str,
                &ico_sha256,
                Some(applied_path),
                resolved_source_icon_id.as_deref(),
                None,
            )
        {
            let applied_folder_paths: Vec<String> = all_dirs
                .iter()
                .map(|d| d.to_string_lossy().into_owned())
                .collect();
            let _ = store.link_folders_to_design(
                &applied_folder_paths,
                &ico_sha256,
                &snapshot.id,
                resolved_source_icon_id.as_deref(),
                Some(&op_handle.operation_id),
            );
            let design_updates: Vec<(i64, Option<String>, Option<String>)> = op_handle
                .item_ids
                .iter()
                .zip(prev_design_ids)
                .map(|(&item_id, prev_id)| (item_id, prev_id, Some(snapshot.id.clone())))
                .collect();
            let _ = store.set_operation_item_design_ids(&design_updates);
        }
    }

    refresh_batch(all_dirs, folders, check_destination);

    Ok(BatchOperationResult {
        operation_id: op_handle.operation_id,
        status: "completed".to_string(),
        succeeded: total as u32,
        failed: 0,
        skipped: skipped_reparse_count,
        rolled_back: 0,
        cancelled: false,
        is_atomic: total == 1,
        errors: Vec::new(),
        error_summary: None,
    })
}

// Refresh only attempted paths. Explorer notification helpers also touch
// timestamps; they must not refresh skipped or replaced folders.
fn refresh_batch(
    attempted: &[PathBuf],
    roots: &[PathBuf],
    check_destination: Option<&FolderGuard<'_>>,
) {
    let root_keys: std::collections::HashSet<String> = roots
        .iter()
        .map(|f| crate::storage::db::canonical_folder_key(&f.to_string_lossy()))
        .collect();
    let mut refreshed = 0;
    for dir in attempted {
        if check_destination.is_some_and(|verify| verify(dir).is_err()) {
            continue;
        }
        let key = crate::storage::db::canonical_folder_key(&dir.to_string_lossy());
        if root_keys.contains(&key) {
            notify::refresh_folder(dir);
        } else {
            notify::refresh_folder_lightweight(dir);
        }
        refreshed += 1;
    }
    if refreshed == 1 {
        notify::broadcast_icon_repair();
    } else if refreshed > 1 {
        notify::broadcast_icon_change_nonblocking();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn execute_tracked_apply_portable_with_store<F, P>(
    store: &StorageStore,
    folder: &Path,
    icon_path: &str,
    recursive: bool,
    portable: bool,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal(
        store,
        "apply",
        folder,
        Some(icon_path),
        recursive,
        portable,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_tracked_apply_with_design_and_store<F, P>(
    store: &StorageStore,
    folder: &Path,
    icon_path: &str,
    recursive: bool,
    portable: bool,
    design_json: Option<&str>,
    source_icon_id: Option<&str>,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal_with_design(
        store,
        "apply",
        &[folder.to_path_buf()],
        Some(icon_path),
        recursive,
        portable,
        design_json,
        source_icon_id,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_tracked_apply_batch_with_store<F, P>(
    store: &StorageStore,
    folders: &[PathBuf],
    icon_path: &str,
    recursive: bool,
    portable: bool,
    design_json: Option<&str>,
    source_icon_id: Option<&str>,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal_with_design(
        store,
        "apply",
        folders,
        Some(icon_path),
        recursive,
        portable,
        design_json,
        source_icon_id,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

pub fn execute_tracked_restore_batch_with_store<F, P>(
    store: &StorageStore,
    folders: &[PathBuf],
    recursive: bool,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal_with_design(
        store,
        "restore",
        folders,
        None,
        recursive,
        false,
        None,
        None,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

pub fn execute_tracked_apply_with_store<F, P>(
    store: &StorageStore,
    folder: &Path,
    icon_path: &str,
    recursive: bool,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal(
        store,
        "apply",
        folder,
        Some(icon_path),
        recursive,
        false,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

pub fn execute_tracked_restore_with_store<F, P>(
    store: &StorageStore,
    folder: &Path,
    recursive: bool,
    cancel: &AtomicBool,
    before_dir_hook: F,
    on_progress: P,
) -> Result<BatchOperationResult, String>
where
    F: FnMut(&Path) -> Result<(), String>,
    P: FnMut(usize, usize, &Path),
{
    execute_batch_internal(
        store,
        "restore",
        folder,
        None,
        recursive,
        false,
        cancel,
        before_dir_hook,
        on_progress,
    )
}

fn check_external_modifications(
    op: &StoredOperation,
    items: &[StoredOperationItem],
) -> Vec<ConflictDetail> {
    let mut conflicts = Vec::new();
    for item in items {
        let dir = Path::new(&item.folder_path);
        let ini_path = dir.join("desktop.ini");
        if let Some(expected_raw) = &item.applied_desktop_ini_raw {
            let current_raw = fs::read(&ini_path).ok();
            if current_raw.as_ref() != Some(expected_raw) {
                conflicts.push(ConflictDetail {
                    folder_path: item.folder_path.clone(),
                    reason: "Folder desktop.ini was modified or removed externally".to_string(),
                    conflicting_operation_id: None,
                });
            }
        } else if op.action_type == "restore"
            && !op.is_legacy_unrecoverable
            && let Ok(Some(_)) = desktop_ini::read_icon_resource(dir)
        {
            conflicts.push(ConflictDetail {
                folder_path: item.folder_path.clone(),
                reason: "Folder icon was set externally after restore".to_string(),
                conflicting_operation_id: None,
            });
        }
    }
    conflicts
}

pub fn execute_undo_op_with_store(
    store: &StorageStore,
    operation_id: Option<&str>,
    force: bool,
) -> Result<UndoActionOutcome, String> {
    store.ensure_no_interrupted_transition()?;
    let undo_ops = store.list_operations_by_stack("undo")?;
    let target_op = match operation_id {
        Some(id) => undo_ops.into_iter().find(|op| op.id == id),
        None => undo_ops.into_iter().last(),
    };
    let Some(op) = target_op else {
        return Ok(UndoActionOutcome {
            status: "empty".to_string(),
            entry: None,
            conflicts: Vec::new(),
            message: None,
        });
    };

    let entry = stored_op_to_entry(store, &op);

    if op.is_legacy_unrecoverable && !force {
        return Ok(UndoActionOutcome {
            status: "legacy_unrecoverable".to_string(),
            entry: Some(entry),
            conflicts: Vec::new(),
            message: Some(
                "Legacy recursive entry from pre-v0.2.6 history did not save individual child folder icons. Dismiss it or force root-only restoration."
                    .to_string(),
            ),
        });
    }

    let history_conflicts = store.check_selective_undo_conflicts(&op.id)?;
    if !history_conflicts.is_empty() && !force {
        return Ok(UndoActionOutcome {
            status: "conflict".to_string(),
            entry: Some(entry),
            conflicts: history_conflicts,
            message: Some(
                "One or more folders were modified by a newer active operation. Undo newer changes first or force overwrite."
                    .to_string(),
            ),
        });
    }

    let items: Vec<StoredOperationItem> = store
        .get_operation_items(&op.id)?
        .into_iter()
        .filter(|i| i.state == "applied")
        .collect();

    if items.is_empty() {
        return Err(format!(
            "No applied directory records found for operation {}",
            op.id
        ));
    }

    // Validate the saved evidence and every destination before any writes.
    // Force may override an overwrite conflict, not an unknown saved state.
    for item in &items {
        validate_stored_portable_icon(item)?;
        let dir = Path::new(&item.folder_path);
        folder_icon::validate_target_folder(dir).map_err(|e| {
            format!(
                "Cannot undo because folder is missing, moved, or inaccessible ({}): {e}",
                item.folder_path
            )
        })?;
    }

    if !force {
        let ext_conflicts = check_external_modifications(&op, &items);
        if !ext_conflicts.is_empty() {
            return Ok(UndoActionOutcome {
                status: "conflict".to_string(),
                entry: Some(entry),
                conflicts: ext_conflicts,
                message: Some(
                    "One or more folders were modified externally after this operation. Force undo to overwrite external changes."
                        .to_string(),
                ),
            });
        }
    }

    // Finish every fallible preflight read before durably recording intent.
    // Once a write starts, even its error does not prove the folder stayed intact.
    let mut prepared = Vec::with_capacity(items.len());
    let mut evidence_items = Vec::with_capacity(items.len());
    for item in items.iter().rev() {
        let dir = Path::new(&item.folder_path);
        let (identity, before_evidence) = capture_dir_state_evidence(dir)?;
        let target = snapshot_from_stored_item(item)?;
        evidence_items.push(ItemRecoveryEvidence {
            item_id: item.id,
            folder_path: item.folder_path.clone(),
            folder_identity: identity.to_durable(),
            before: before_evidence,
            after_intended: Some(dir_state_from_snapshot(&target)),
            previous_design_id: item.applied_design_id.clone(),
            intended_design_id: item.previous_design_id.clone(),
            icon_path: item.applied_icon.clone().or_else(|| op.target_icon.clone()),
            icon_sha256: None,
        });
        prepared.push((dir, identity, target));
    }
    let undo_evidence = OperationRecoveryEvidence {
        version: RECOVERY_EVIDENCE_VERSION,
        operation_id: op.id.clone(),
        kind: "undo".to_string(),
        items: evidence_items,
    };
    store.begin_history_transition_with_evidence(
        &op.id,
        HistoryTransition::Undo,
        Some(&undo_evidence),
    )?;
    for (dir, identity, target) in prepared {
        identity.verify(dir)?;
        restore_dir_full_snapshot(dir, &target).map_err(|e| {
            format!(
                "Undo stopped at {}. Check History before retrying: {e}",
                dir.display()
            )
        })?;
    }
    store
        .finish_history_transition(
            &op.id,
            HistoryTransition::Undo,
            items.iter().map(|i| (i.id, None)),
        )
        .map_err(|e| format!("Undo changed folders but could not commit History: {e}"))?;

    for item in &items {
        if let Some(ref prev_design_id) = item.previous_design_id
            && let Some(restored_sha) =
                folder_icon::resolve_dir_ico_sha256(Path::new(&item.folder_path))
        {
            let _ = store.restore_folder_design_link_by_id(
                &item.folder_path,
                &restored_sha,
                prev_design_id,
                Some(&op.id),
            );
        }
    }

    let root = Path::new(&op.root_folder_path);
    for item in &items {
        let p = Path::new(&item.folder_path);
        if p != root {
            notify::refresh_folder_lightweight(p);
        }
    }
    notify::refresh_folder(root);
    if items.len() == 1 {
        notify::broadcast_icon_repair();
    } else {
        notify::broadcast_icon_change_nonblocking();
    }

    Ok(UndoActionOutcome {
        status: "completed".to_string(),
        entry: Some(entry),
        conflicts: Vec::new(),
        message: None,
    })
}

pub fn execute_redo_with_store(
    store: &StorageStore,
    force: bool,
) -> Result<UndoActionOutcome, String> {
    store.ensure_no_interrupted_transition()?;
    let redo_ops = store.list_operations_by_stack("redo")?;
    let Some(op) = redo_ops.into_iter().last() else {
        return Ok(UndoActionOutcome {
            status: "empty".to_string(),
            entry: None,
            conflicts: Vec::new(),
            message: None,
        });
    };

    let entry = stored_op_to_entry(store, &op);
    if op.is_legacy_unrecoverable && !force {
        return Ok(UndoActionOutcome {
            status: "legacy_unrecoverable".to_string(),
            entry: Some(entry),
            conflicts: Vec::new(),
            message: Some(
                "Legacy recursive redo entry lacks per-folder target records.".to_string(),
            ),
        });
    }

    if op.action_type == "apply"
        && let Some(ref icon_path) = op.target_icon
        && !Path::new(icon_path).exists()
    {
        return Err(format!(
            "Cannot redo: icon file no longer exists ({icon_path})"
        ));
    }

    let stored_items = store.get_operation_items(&op.id)?;
    if stored_items.iter().any(|item| item.state == "applied") {
        return Err("Redo has unverified applied items. Check History before retrying.".into());
    }
    let items: Vec<_> = stored_items
        .into_iter()
        .filter(|i| i.state == "undone")
        .collect();
    if items.is_empty() {
        return Err(format!("No undone directory records found for {}", op.id));
    }

    use std::collections::hash_map::Entry;

    let mut prepared = Vec::with_capacity(items.len());
    let mut evidence_items = Vec::with_capacity(items.len());
    let mut portable_cache = std::collections::HashMap::<String, Arc<[u8]>>::new();
    for item in &items {
        let dir = Path::new(&item.folder_path);
        folder_icon::validate_target_folder(dir).map_err(|e| {
            format!(
                "Cannot redo because folder is missing, moved, or inaccessible ({}): {e}",
                item.folder_path
            )
        })?;
        let (identity, before_evidence) = capture_dir_state_evidence(dir)?;
        let icon_src = item.applied_icon.as_deref().or(op.target_icon.as_deref());
        let portable_bytes = if item_was_portable_apply(item) && op.action_type == "apply" {
            let src =
                icon_src.ok_or_else(|| "Missing icon path for portable redo action".to_string())?;
            let bytes = match portable_cache.entry(src.to_owned()) {
                Entry::Occupied(entry) => Arc::clone(entry.get()),
                Entry::Vacant(entry) => {
                    let bytes: Arc<[u8]> = fs::read(src)
                        .map_err(|e| format!("Failed reading icon {src} for portable copy: {e}"))?
                        .into();
                    Arc::clone(entry.insert(bytes))
                }
            };
            Some(bytes)
        } else {
            None
        };
        let icon_sha256 = if op.action_type == "apply" {
            icon_src
                .map(|src| crate::storage::design::compute_file_sha256(Path::new(src)))
                .transpose()?
        } else {
            None
        };
        evidence_items.push(ItemRecoveryEvidence {
            item_id: item.id,
            folder_path: item.folder_path.clone(),
            folder_identity: identity.to_durable(),
            before: before_evidence,
            after_intended: None,
            previous_design_id: item.previous_design_id.clone(),
            intended_design_id: item.applied_design_id.clone(),
            icon_path: icon_src.map(str::to_string),
            icon_sha256,
        });
        prepared.push((item.id, dir, identity, icon_src, portable_bytes));
    }

    // Every input read and target validation above is pre-effect. Beyond
    // this point even a failed filesystem call may have modified the folder.
    let redo_evidence = OperationRecoveryEvidence {
        version: RECOVERY_EVIDENCE_VERSION,
        operation_id: op.id.clone(),
        kind: "redo".to_string(),
        items: evidence_items,
    };
    store.begin_history_transition_with_evidence(
        &op.id,
        HistoryTransition::Redo,
        Some(&redo_evidence),
    )?;
    let mut updated_raws = Vec::with_capacity(prepared.len());
    for (item_id, dir, identity, icon_src, portable_bytes) in prepared {
        identity.verify(dir)?;
        let applied_raw =
            mutate_single_dir(dir, &op.action_type, icon_src, portable_bytes.as_deref()).map_err(
                |e| {
                    // We cannot prove a safe reversal of interrupted writes from
                    // a pathname. Preserve the recovery record and existing files.
                    format!(
                        "Redo stopped at {}. Check History before retrying: {e}",
                        dir.display()
                    )
                },
            )?;
        updated_raws.push((item_id, applied_raw));
    }
    store
        .finish_history_transition(
            &op.id,
            HistoryTransition::Redo,
            updated_raws.iter().map(|(id, raw)| (*id, raw.as_deref())),
        )
        .map_err(|e| format!("Redo changed folders but could not commit History: {e}"))?;

    if op.action_type == "apply" {
        for item in &items {
            if let Some(ref applied_design_id) = item.applied_design_id
                && let Some(applied_sha) =
                    folder_icon::resolve_dir_ico_sha256(Path::new(&item.folder_path))
            {
                let _ = store.restore_folder_design_link_by_id(
                    &item.folder_path,
                    &applied_sha,
                    applied_design_id,
                    Some(&op.id),
                );
            }
        }
    }

    let root = Path::new(&op.root_folder_path);
    for item in &items {
        let p = Path::new(&item.folder_path);
        if p != root {
            notify::refresh_folder_lightweight(p);
        }
    }
    notify::refresh_folder(root);
    if items.len() == 1 {
        notify::broadcast_icon_repair();
    } else {
        notify::broadcast_icon_change_nonblocking();
    }

    Ok(UndoActionOutcome {
        status: "completed".to_string(),
        entry: Some(entry),
        conflicts: Vec::new(),
        message: None,
    })
}

pub fn recover_interrupted_with_store(
    store: &StorageStore,
    operation_id: &str,
    strategy: &str,
) -> Result<BatchOperationResult, String> {
    store.ensure_no_interrupted_transition()?;
    let op = store
        .get_operation(operation_id)?
        .ok_or_else(|| format!("Interrupted operation '{operation_id}' was not found"))?;
    let items = store.get_operation_items(operation_id)?;

    match strategy {
        "dismiss" => {
            store.archive_operation(operation_id)?;
            Ok(BatchOperationResult {
                operation_id: operation_id.to_string(),
                status: "dismissed".to_string(),
                succeeded: 0,
                failed: 0,
                skipped: items.len() as u32,
                rolled_back: 0,
                cancelled: false,
                is_atomic: false,
                errors: Vec::new(),
                error_summary: None,
            })
        }
        "keep" => {
            let verified = verify_interrupted_operation_evidence(store, &op, &items, false)?;
            let applied_count = items.iter().filter(|i| i.state == "applied").count() as u32;
            let skipped_count = items.len() as u32 - applied_count;
            let evidence_by_id: std::collections::HashMap<i64, ItemRecoveryEvidence> =
                verified.into_iter().map(|(id, ev, _)| (id, ev)).collect();
            store.finalize_operation(
                operation_id,
                "completed",
                applied_count > 0,
                applied_count,
                0,
                skipped_count,
                0,
                None,
            )?;
            if op.action_type == "apply" {
                for item in items.iter().filter(|i| i.state == "applied") {
                    let Some(item_ev) = evidence_by_id.get(&item.id) else {
                        continue;
                    };
                    if FolderIdentity::verify_durable(
                        &item_ev.folder_identity,
                        Path::new(&item.folder_path),
                    )
                    .is_err()
                    {
                        continue;
                    }
                    if let Some(applied_sha) =
                        folder_icon::resolve_dir_ico_sha256(Path::new(&item.folder_path))
                    {
                        if let Some(ref applied_design_id) = item.applied_design_id {
                            let _ = store.restore_folder_design_link_by_id(
                                &item.folder_path,
                                &applied_sha,
                                applied_design_id,
                                Some(operation_id),
                            );
                        } else if let Some(ref expected_sha) = item_ev.icon_sha256
                            && applied_sha == *expected_sha
                            && let Some(icon_src) =
                                item_ev.icon_path.as_deref().or(op.target_icon.as_deref())
                            && let Ok(Some((json_str, source_id))) =
                                store.find_design_for_icon_path(Path::new(icon_src))
                            && let Ok(snap) = store.record_design_snapshot(
                                &json_str,
                                &applied_sha,
                                Some(icon_src),
                                source_id.as_deref(),
                                None,
                            )
                        {
                            let _ = store.link_folders_to_design(
                                std::slice::from_ref(&item.folder_path),
                                &applied_sha,
                                &snap.id,
                                source_id.as_deref(),
                                Some(operation_id),
                            );
                        }
                    }
                }
            }
            Ok(BatchOperationResult {
                operation_id: operation_id.to_string(),
                status: "completed".to_string(),
                succeeded: applied_count,
                failed: 0,
                skipped: skipped_count,
                rolled_back: 0,
                cancelled: false,
                is_atomic: false,
                errors: Vec::new(),
                error_summary: None,
            })
        }
        _ => {
            let verified = verify_interrupted_operation_evidence(store, &op, &items, true)?;
            let evidence_by_id: std::collections::HashMap<i64, ItemRecoveryEvidence> =
                verified.into_iter().map(|(id, ev, _)| (id, ev)).collect();
            let mut expected_identities: std::collections::HashMap<PathBuf, DurableFolderIdentity> =
                std::collections::HashMap::new();
            let applied: Vec<(i64, PathBuf, DirFullSnapshot)> = items
                .iter()
                .filter(|i| i.state == "applied")
                .map(|i| {
                    let ev = evidence_by_id.get(&i.id).ok_or_else(|| {
                        format!("Missing verified recovery evidence for {}.", i.folder_path)
                    })?;
                    let path = PathBuf::from(&i.folder_path);
                    expected_identities.insert(path.clone(), ev.folder_identity.clone());
                    Ok((
                        i.id,
                        path,
                        snapshot_from_stored_item_with_evidence(i, Some(&ev.before))?,
                    ))
                })
                .collect::<Result<_, String>>()?;
            let guard = |dir: &Path| -> Result<(), String> {
                let expected = expected_identities.get(dir).ok_or_else(|| {
                    format!(
                        "No verified folder identity recorded for {}.",
                        dir.display()
                    )
                })?;
                FolderIdentity::verify_durable(expected, dir).map(|_| ())
            };
            let (rolled_back, rollback_errors) = rollback_snapshots(store, &applied, Some(&guard));
            let failed_count = rollback_errors.len() as u32;
            let skipped_count = (items.len() - applied.len()) as u32;
            let status = if failed_count == 0 {
                "rolled_back"
            } else {
                "partial_failed"
            };
            let summary = if rollback_errors.is_empty() {
                None
            } else {
                Some(rollback_errors.join("; "))
            };
            store.finalize_operation(
                operation_id,
                status,
                false,
                applied.len() as u32 - rolled_back,
                failed_count,
                skipped_count,
                rolled_back,
                summary.as_deref(),
            )?;
            if rolled_back > 0 {
                notify::refresh_folder(Path::new(&op.root_folder_path));
            }
            Ok(BatchOperationResult {
                operation_id: operation_id.to_string(),
                status: status.to_string(),
                succeeded: applied.len() as u32 - rolled_back,
                failed: failed_count,
                skipped: skipped_count,
                rolled_back,
                cancelled: false,
                is_atomic: false,
                errors: rollback_errors,
                error_summary: summary,
            })
        }
    }
}

#[cfg(feature = "tauri-shell")]
fn emit_progress_throttled(
    app: &AppHandle,
    last_emit: &mut std::time::Instant,
    phase: &str,
    processed: usize,
    total: usize,
    current: &Path,
) {
    if processed == 1 || processed == total || last_emit.elapsed().as_millis() >= 50 {
        *last_emit = std::time::Instant::now();
        let _ = app.emit(
            "operation-progress",
            OperationProgressPayload {
                processed,
                total,
                current_folder: current.to_string_lossy().into_owned(),
                phase: phase.to_string(),
            },
        );
    }
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub async fn apply_icon_tracked(
    folder_path: String,
    icon_path: String,
    recursive: Option<bool>,
    portable: Option<bool>,
    design_json: Option<String>,
    source_icon_id: Option<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    apply_icon_batch_tracked(
        vec![folder_path],
        icon_path,
        recursive,
        portable,
        design_json,
        source_icon_id,
        app,
        state,
        cancel_state,
    )
    .await
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub async fn apply_icon_batch_tracked(
    folder_paths: Vec<String>,
    icon_path: String,
    recursive: Option<bool>,
    portable: Option<bool>,
    design_json: Option<String>,
    source_icon_id: Option<String>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    let cancel = cancel_state.reset();
    let is_rec = recursive.unwrap_or(false);
    let is_portable = portable.unwrap_or(false);
    let roots: Vec<PathBuf> = folder_paths
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(1);
        execute_tracked_apply_batch_with_store(
            &service.store,
            &roots,
            &icon_path,
            is_rec,
            is_portable,
            design_json.as_deref(),
            source_icon_id.as_deref(),
            &cancel,
            |_| Ok(()),
            |processed, total, current| {
                emit_progress_throttled(&app, &mut last_emit, "apply", processed, total, current);
            },
        )
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn restore_icon_tracked(
    folder_path: String,
    recursive: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    restore_icon_batch_tracked(vec![folder_path], recursive, app, state, cancel_state).await
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn restore_icon_batch_tracked(
    folder_paths: Vec<String>,
    recursive: Option<bool>,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OperationCancelState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    let cancel = cancel_state.reset();
    let is_rec = recursive.unwrap_or(false);
    let roots: Vec<PathBuf> = folder_paths
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(1);
        execute_tracked_restore_batch_with_store(
            &service.store,
            &roots,
            is_rec,
            &cancel,
            |_| Ok(()),
            |processed, total, current| {
                emit_progress_throttled(&app, &mut last_emit, "restore", processed, total, current);
            },
        )
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command]
pub fn cancel_current_operation(
    cancel_state: State<'_, OperationCancelState>,
) -> Result<(), String> {
    cancel_state.cancel();
    Ok(())
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn undo_last(
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_undo_op_with_store(&service.store, None, force_flag)
    })
    .await
    .map_err(|e| format!("Undo task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn redo_last(
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_redo_with_store(&service.store, force_flag)
    })
    .await
    .map_err(|e| format!("Redo task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn undo_specific(
    entry_id: String,
    force: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<UndoActionOutcome, String> {
    let service = state.inner().clone();
    let force_flag = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        execute_undo_op_with_store(&service.store, Some(&entry_id), force_flag)
    })
    .await
    .map_err(|e| format!("Selective undo task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn recover_interrupted_operation(
    operation_id: String,
    strategy: String,
    state: State<'_, UndoManagerState>,
) -> Result<BatchOperationResult, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        recover_interrupted_with_store(&service.store, &operation_id, &strategy)
    })
    .await
    .map_err(|e| format!("Recovery task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn dismiss_history_entry(
    operation_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.store.archive_operation(&operation_id))
        .await
        .map_err(|e| format!("Dismiss task error: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn get_undo_state(state: State<'_, UndoManagerState>) -> Result<UndoStateInfo, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || build_undo_state_info(&service))
        .await
        .map_err(|e| format!("Get undo state error: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::{attributes, desktop_ini};
    use tempfile::tempdir;

    fn test_service() -> (tempfile::TempDir, StorageService) {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let svc = StorageService::open_with_paths(paths);
        (tmp, svc)
    }

    #[test]
    fn test_ordinary_folder_replacement_prevents_applying_a_stale_before_image() {
        let (tmp, svc) = test_service();
        let folder = tmp.path().join("Selected");
        let original = tmp.path().join("Moved elsewhere");
        fs::create_dir(&folder).unwrap();
        let ini =
            desktop_ini::encode_utf16le_bom("[.ShellClassInfo]\r\nIconResource=old.ico,0\r\n");
        fs::write(folder.join("desktop.ini"), &ini).unwrap();

        let result = execute_tracked_restore_batch_with_store(
            &svc.store,
            std::slice::from_ref(&folder),
            false,
            &AtomicBool::new(false),
            |dir| {
                // A file manager moves the selected folder; another, ordinary
                // directory takes its old name and even has identical bytes.
                fs::rename(dir, &original).unwrap();
                fs::create_dir(dir).unwrap();
                fs::write(dir.join("desktop.ini"), &ini).unwrap();
                Ok(())
            },
            |_, _, _| {},
        )
        .unwrap();

        assert_eq!(result.status, "rolled_back", "{result:?}");
        assert_eq!((result.succeeded, result.rolled_back), (0, 0));
        assert_eq!(fs::read(folder.join("desktop.ini")).unwrap(), ini);
        assert_eq!(fs::read(original.join("desktop.ini")).unwrap(), ini);
        assert!(
            svc.store
                .list_operations_by_stack("undo")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_ordinary_folder_replacement_prevents_rolling_back_someone_elses_folder() {
        let (tmp, svc) = test_service();
        let folders = [tmp.path().join("First"), tmp.path().join("Second")];
        let original = tmp.path().join("Moved elsewhere");
        let icon = tmp.path().join("selected.ico");
        fs::write(&icon, b"test icon").unwrap();
        for dir in &folders {
            fs::create_dir(dir).unwrap();
        }
        let old_ini =
            desktop_ini::encode_utf16le_bom("[.ShellClassInfo]\r\nIconResource=old.ico,0\r\n");
        fs::write(folders[0].join("desktop.ini"), old_ini).unwrap();

        let result = execute_tracked_apply_batch_with_store(
            &svc.store,
            &folders,
            icon.to_str().unwrap(),
            false,
            false,
            None,
            None,
            &AtomicBool::new(false),
            |dir| {
                if dir == folders[1] {
                    fs::rename(&folders[0], &original).unwrap();
                    fs::create_dir(&folders[0]).unwrap();
                    return Err("ordinary cancellation fixture".into());
                }
                Ok(())
            },
            |_, _, _| {},
        )
        .unwrap();

        assert_eq!(result.status, "partial_failed", "{result:?}");
        assert_eq!(result.rolled_back, 0);
        assert!(!folders[0].join("desktop.ini").exists());
        assert_eq!(
            desktop_ini::read_icon_resource(&original)
                .unwrap()
                .as_deref(),
            icon.to_str()
        );
        let rows = svc.store.get_operation_items(&result.operation_id).unwrap();
        assert!(rows.iter().any(|row| row.state == "rollback_failed"));
    }

    #[cfg(unix)]
    #[test]
    fn test_tracked_restore_refuses_unresolvable_desktop_ini_before_writes() {
        let (tmp, svc) = test_service();
        let folders = [
            tmp.path().join("Known icon"),
            tmp.path().join("Unreadable metadata"),
        ];
        for dir in &folders {
            fs::create_dir(dir).unwrap();
        }
        let known_ini = folders[0].join("desktop.ini");
        let unknown_ini = folders[1].join("desktop.ini");
        let known = desktop_ini::encode_utf16le_bom(
            "[.ShellClassInfo]\r\nIconResource=old.ico,0\r\n[ViewState]\r\nMode=2\r\n",
        );
        fs::write(&known_ini, &known).unwrap();
        // The test-only link stays inside the disposable target and cannot
        // be resolved. A lossy exists() probe mistakes this for absence.
        std::os::unix::fs::symlink("desktop.ini", &unknown_ini).unwrap();
        assert!(fs::metadata(&unknown_ini).is_err());
        assert!(!unknown_ini.exists());

        let result = execute_tracked_restore_batch_with_store(
            &svc.store,
            &folders,
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        );
        let error = result.expect_err("tracked Restore accepted an unreadable desktop.ini");
        assert!(error.contains("desktop.ini"), "{error}");
        assert_eq!(fs::read(&known_ini).unwrap(), known);
        assert_eq!(
            fs::read_link(&unknown_ini).unwrap(),
            PathBuf::from("desktop.ini")
        );
        assert!(
            svc.store
                .list_operations_by_stack("undo")
                .unwrap()
                .is_empty()
        );
        assert!(svc.store.list_interrupted_operations().unwrap().is_empty());
    }

    #[test]
    fn test_tracked_restore_distinguishes_empty_desktop_ini_from_absence() {
        let (tmp, svc) = test_service();
        let folders = [tmp.path().join("Missing ini"), tmp.path().join("Empty ini")];
        for dir in &folders {
            fs::create_dir(dir).unwrap();
        }
        fs::write(folders[1].join("desktop.ini"), []).unwrap();
        let result = execute_tracked_restore_batch_with_store(
            &svc.store,
            &folders,
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(result.status, "completed");
        let items = svc.store.get_operation_items(&result.operation_id).unwrap();
        assert_eq!(items.len(), 2);
        assert!(!items[0].original_desktop_ini_existed);
        assert_eq!(items[0].original_desktop_ini_raw.as_deref(), None);
        assert!(items[1].original_desktop_ini_existed);
        assert_eq!(items[1].original_desktop_ini_raw.as_deref(), Some(&[][..]));
    }

    #[test]
    fn test_undo_refuses_missing_portable_icon_evidence_before_batch_writes() {
        let (tmp, svc) = test_service();
        let store = &svc.store;
        let folders = [
            tmp.path().join("Original bytes"),
            tmp.path().join("Known empty"),
        ];
        let originals: [&[u8]; 2] = [b"\x00\x00\x01\x00\x01\x00old-portable", b""];
        for (folder, raw) in folders.iter().zip(originals) {
            fs::create_dir(folder).unwrap();
            write_portable_icon_file(folder, raw).unwrap();
            desktop_ini::write_icon_resource(folder, PORTABLE_ICON_FILENAME).unwrap();
        }

        let icon = tmp.path().join("paint.ico");
        let paint = b"\x00\x00\x01\x00\x01\x00new-portable";
        fs::write(&icon, paint).unwrap();
        let applied = execute_tracked_apply_batch_with_store(
            store,
            &folders,
            icon.to_str().unwrap(),
            false,
            true,
            None,
            None,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(
            (applied.status.as_str(), applied.succeeded),
            ("completed", 2)
        );
        let id = applied.operation_id;
        let before_ini: Vec<_> = folders
            .iter()
            .map(|folder| fs::read(folder.join("desktop.ini")).unwrap())
            .collect();
        let items = store.get_operation_items(&id).unwrap();
        assert_eq!(items.len(), 2);
        let damaged = &items[0];
        assert_eq!(
            Path::new(&damaged.folder_path).file_name(),
            folders[0].file_name()
        );
        assert!(damaged.original_portable_ico_existed);
        assert_eq!(
            damaged.original_portable_ico_raw.as_deref(),
            Some(originals[0])
        );
        store
            .connect()
            .unwrap()
            .execute(
                "UPDATE operation_items SET original_portable_ico_raw = NULL WHERE id = ?1",
                [damaged.id],
            )
            .unwrap();

        // Undo walks in reverse; the second target must not change while
        // the first target's saved portable bytes are unverifiable.
        for force in [false, true] {
            let outcome = execute_undo_op_with_store(store, Some(&id), force);
            assert_eq!(
                fs::read(folders[0].join(PORTABLE_ICON_FILENAME)).unwrap(),
                paint,
                "Undo replaced an unverified portable icon"
            );
            let error = outcome.unwrap_err();
            assert!(error.contains("original portable icon"), "{error}");
        }
        for (folder, ini) in folders.iter().zip(&before_ini) {
            assert_eq!(&fs::read(folder.join("desktop.ini")).unwrap(), ini);
            assert_eq!(
                fs::read(folder.join(PORTABLE_ICON_FILENAME)).unwrap(),
                paint
            );
        }
        assert_eq!(
            store.get_operation(&id).unwrap().unwrap().stack_state,
            "undo"
        );
        assert!(
            store
                .get_operation_items(&id)
                .unwrap()
                .iter()
                .all(|item| item.state == "applied")
        );

        // Known empty bytes are evidence, unlike NULL. The profiles and
        // normal exact-restore behavior remain compatible.
        store
            .connect()
            .unwrap()
            .execute(
                "UPDATE operation_items SET original_portable_ico_raw = ?2 WHERE id = ?1",
                rusqlite::params![damaged.id, originals[0]],
            )
            .unwrap();
        let undone = execute_undo_op_with_store(store, Some(&id), false).unwrap();
        assert_eq!(undone.status, "completed");
        for (folder, raw) in folders.iter().zip(originals) {
            assert_eq!(fs::read(folder.join(PORTABLE_ICON_FILENAME)).unwrap(), raw);
        }
    }

    #[test]
    fn test_undo_marker_failure_is_pre_effect() {
        let (tmp, svc) = test_service();
        let store = &svc.store;
        let folder = tmp.path().join("Undo marker");
        fs::create_dir(&folder).unwrap();
        let icon = tmp.path().join("blue.ico");
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00fixture").unwrap();
        let id = execute_tracked_apply_with_store(
            store,
            &folder,
            icon.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap()
        .operation_id;
        let ini = folder.join("desktop.ini");
        let original = fs::read(&ini).unwrap();
        store
            .connect()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER refuse_undo_marker BEFORE INSERT ON app_meta
             WHEN NEW.key = 'folderpainter_pending_undo_v1'
             BEGIN SELECT RAISE(ABORT, 'fixture: no durable Undo marker'); END;",
            )
            .unwrap();
        let err = execute_undo_op_with_store(store, Some(&id), false).unwrap_err();
        assert!(err.contains("no durable Undo marker"), "{err}");
        assert_eq!(fs::read(ini).unwrap(), original);
        assert_eq!(store.get_operation_items(&id).unwrap()[0].state, "applied");
        assert!(store.list_interrupted_operations().unwrap().is_empty());
    }

    #[test]
    fn test_undo_marker_survives_failed_stack_commit_and_blocks_replay() {
        let (tmp, svc) = test_service();
        let store = &svc.store;
        let folder = tmp.path().join("Undo commit");
        fs::create_dir(&folder).unwrap();
        let icon = tmp.path().join("blue.ico");
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00fixture").unwrap();
        let id = execute_tracked_apply_with_store(
            store,
            &folder,
            icon.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap()
        .operation_id;
        store
            .connect()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER refuse_undo_header BEFORE UPDATE OF stack_state ON operations
             WHEN OLD.stack_state = 'undo' AND NEW.stack_state = 'redo'
             BEGIN SELECT RAISE(ABORT, 'fixture: no Undo header commit'); END;",
            )
            .unwrap();
        let err = execute_undo_op_with_store(store, Some(&id), false).unwrap_err();
        assert!(err.contains("no Undo header commit"), "{err}");
        let ini = folder.join("desktop.ini");
        assert!(
            !ini.exists(),
            "the filesystem change preceded the injected DB failure"
        );
        let reopened = StorageStore::open(store.paths.clone()).unwrap();
        let pending = reopened.list_interrupted_operations().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, id);
        assert_eq!(
            reopened.get_operation(&id).unwrap().unwrap().stack_state,
            "undo"
        );
        assert_eq!(
            reopened.get_operation_items(&id).unwrap()[0].state,
            "applied"
        );
        reopened
            .connect()
            .unwrap()
            .execute_batch("DROP TRIGGER refuse_undo_header;")
            .unwrap();
        let later = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=8\r\n");
        fs::write(&ini, &later).unwrap();
        for strategy in ["keep", "rollback", "dismiss"] {
            assert!(recover_interrupted_with_store(&reopened, &id, strategy).is_err());
        }
        assert!(reopened.archive_operation(&id).is_err());
        assert!(execute_undo_op_with_store(&reopened, Some(&id), true).is_err());
        assert!(execute_redo_with_store(&reopened, true).is_err());
        assert!(
            execute_tracked_apply_with_store(
                &reopened,
                &folder,
                icon.to_str().unwrap(),
                false,
                &AtomicBool::new(false),
                |_| Ok(()),
                |_, _, _| {},
            )
            .is_err()
        );
        assert_eq!(fs::read(&ini).unwrap(), later);
        assert_eq!(reopened.list_interrupted_operations().unwrap()[0].id, id);

        // An old writer may remove the parent. Do not hide or consume the orphan.
        reopened
            .connect()
            .unwrap()
            .execute("DELETE FROM operations WHERE id=?1", [&id])
            .unwrap();
        assert!(reopened.list_interrupted_operations().is_err());
        assert_eq!(
            reopened.get_meta("folderpainter_pending_undo_v1").unwrap(),
            Some(id)
        );
    }

    #[test]
    fn test_redo_keeps_undone_items_when_stack_transition_fails() {
        let (tmp, svc) = test_service();
        let store = &svc.store;
        let folder = tmp.path().join("Redo fixture");
        fs::create_dir(&folder).unwrap();
        let icon = tmp.path().join("redo.ico");
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00redo").unwrap();

        let operation = execute_tracked_apply_with_store(
            store,
            &folder,
            icon.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(operation.status, "completed");
        let id = operation.operation_id;
        let undo = execute_undo_op_with_store(store, Some(&id), false).unwrap();
        assert_eq!(undo.status, "completed");
        let before = store.get_operation_items(&id).unwrap();
        assert_eq!(before[0].state, "undone");
        assert!(before[0].applied_desktop_ini_raw.is_some());

        // Give Redo a different raw desktop.ini to persist, then fail only
        // the parent stack UPDATE, after all writes to the disposable folder.
        fs::write(
            folder.join("desktop.ini"),
            desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=2\r\n"),
        )
        .unwrap();
        store
            .connect()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER reject_test_redo_transition
                 BEFORE UPDATE OF stack_state ON operations
                 WHEN OLD.stack_state = 'redo' AND NEW.stack_state = 'undo'
                 BEGIN SELECT RAISE(ABORT, 'test refused redo transition'); END;",
            )
            .unwrap();
        let error = execute_redo_with_store(store, false).unwrap_err();
        assert!(error.contains("test refused redo transition"), "{error}");

        // This regression covers SQLite consistency, not crash recovery of
        // the preceding filesystem work, which has already run.
        assert_eq!(
            store.get_operation(&id).unwrap().unwrap().stack_state,
            "redo"
        );
        let after = store.get_operation_items(&id).unwrap();
        assert_eq!(after[0].state, "undone");
        assert_eq!(
            after[0].applied_desktop_ini_raw,
            before[0].applied_desktop_ini_raw
        );

        let reopened = StorageStore::open(store.paths.clone()).unwrap();
        let store = &reopened;
        let awaiting_review = store.list_interrupted_operations().unwrap();
        assert_eq!(awaiting_review.len(), 1);
        assert_eq!(awaiting_review[0].id, id);

        store
            .connect()
            .unwrap()
            .execute_batch("DROP TRIGGER reject_test_redo_transition;")
            .unwrap();
        let newer = desktop_ini::encode_utf16le_bom("[ViewState]\r\nMode=3\r\n");
        let ini = folder.join("desktop.ini");
        attributes::clear_file_readonly_hidden_system(&ini).unwrap();
        fs::write(ini, &newer).unwrap();
        assert!(
            execute_redo_with_store(store, false)
                .unwrap_err()
                .contains("interrupted Redo")
        );
        for strategy in ["keep", "rollback", "dismiss"] {
            assert!(recover_interrupted_with_store(store, &id, strategy).is_err());
        }
        assert!(store.archive_operation(&id).is_err());
        assert!(execute_undo_op_with_store(store, None, false).is_err());
        let untouched = tmp.path().join("Unrelated fixture");
        fs::create_dir(&untouched).unwrap();
        let blocked = execute_tracked_apply_with_store(
            store,
            &untouched,
            icon.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(blocked.contains("interrupted Redo"));
        assert!(!untouched.join("desktop.ini").exists());
        assert_eq!(fs::read(folder.join("desktop.ini")).unwrap(), newer);
        assert_eq!(store.list_interrupted_operations().unwrap()[0].id, id);
    }

    #[test]
    fn test_redo_does_not_replay_an_existing_transition_marker() {
        let (tmp, svc) = test_service();
        let store = &svc.store;
        let folder = tmp.path().join("Redo marker fixture");
        fs::create_dir(&folder).unwrap();
        let icon = tmp.path().join("redo.ico");
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00redo").unwrap();

        let operation = execute_tracked_apply_with_store(
            store,
            &folder,
            icon.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        let id = operation.operation_id;
        execute_undo_op_with_store(store, Some(&id), false).unwrap();
        assert!(!folder.join("desktop.ini").exists());

        // A normal preflight failure does not create an interruption.
        fs::remove_file(&icon).unwrap();
        assert!(execute_redo_with_store(store, false).is_err());
        assert!(store.list_interrupted_operations().unwrap().is_empty());
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00redo").unwrap();

        // Stage only the durable marker in a disposable profile, as a caller
        // would leave it on an interruption before any filesystem effect.
        store
            .set_meta("folderpainter_pending_redo_v1", &id)
            .unwrap();
        assert!(
            execute_redo_with_store(store, false)
                .unwrap_err()
                .contains("interrupted Redo")
        );
        assert!(!folder.join("desktop.ini").exists());
        assert_eq!(
            store.get_operation(&id).unwrap().unwrap().stack_state,
            "redo"
        );

        // An old writer may remove the parent without knowing the new key.
        // That must remain a visible error, not a clean or auto-cleared state.
        store
            .connect()
            .unwrap()
            .execute("DELETE FROM operations WHERE id = ?1", [&id])
            .unwrap();
        assert!(
            store
                .list_interrupted_operations()
                .unwrap_err()
                .contains("no longer matches its History entry")
        );
        assert!(execute_redo_with_store(store, false).is_err());
        assert_eq!(
            store.get_meta("folderpainter_pending_redo_v1").unwrap(),
            Some(id)
        );
        assert!(!folder.join("desktop.ini").exists());
    }

    #[test]
    fn test_recursive_apply_and_exact_per_folder_undo_preserves_distinct_icons_and_attrs() {
        let (tmp, svc) = test_service();
        let root = tmp.path().join("Root");
        let child_a = root.join("ChildA");
        let child_b = root.join("ChildB");
        fs::create_dir_all(&child_a).unwrap();
        fs::create_dir_all(&child_b).unwrap();

        let icon_root = tmp.path().join("root.ico");
        let icon_child_a = tmp.path().join("child_a.ico");
        let icon_new = tmp.path().join("new.ico");
        fs::write(&icon_root, b"dummy").unwrap();
        fs::write(&icon_child_a, b"dummy").unwrap();
        fs::write(&icon_new, b"dummy").unwrap();

        desktop_ini::write_icon_resource(&root, icon_root.to_str().unwrap()).unwrap();
        attributes::set_folder_system(&root).unwrap();

        let child_a_ini = format!(
            "[.ShellClassInfo]\r\n; keep comment\r\nIconResource={},0\r\n[ViewState]\r\nMode=\r\n",
            icon_child_a.to_str().unwrap()
        );
        fs::write(
            child_a.join("desktop.ini"),
            desktop_ini::encode_utf16le_bom(&child_a_ini),
        )
        .unwrap();
        attributes::set_folder_system(&child_a).unwrap();

        let cancel = AtomicBool::new(false);
        let res = execute_tracked_apply_with_store(
            &svc.store,
            &root,
            icon_new.to_str().unwrap(),
            true,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .expect("recursive apply should succeed");

        assert_eq!(res.status, "completed");
        assert_eq!(res.succeeded, 3);
        assert!(!res.is_atomic);
        assert_eq!(
            desktop_ini::read_icon_resource(&child_a).unwrap(),
            Some(icon_new.to_string_lossy().into_owned())
        );
        assert_eq!(
            desktop_ini::read_icon_resource(&child_b).unwrap(),
            Some(icon_new.to_string_lossy().into_owned())
        );

        let undo_res =
            execute_undo_op_with_store(&svc.store, None, false).expect("undo should succeed");
        assert_eq!(undo_res.status, "completed");

        assert_eq!(
            desktop_ini::read_icon_resource(&root).unwrap(),
            Some(icon_root.to_string_lossy().into_owned())
        );
        assert_eq!(
            desktop_ini::read_icon_resource(&child_a).unwrap(),
            Some(icon_child_a.to_string_lossy().into_owned())
        );
        let restored_a =
            desktop_ini::decode_ini_bytes(&fs::read(child_a.join("desktop.ini")).unwrap()).unwrap();
        assert!(restored_a.contains("; keep comment"));
        assert!(restored_a.contains("[ViewState]"));
        assert_eq!(desktop_ini::read_icon_resource(&child_b).unwrap(), None);
        assert!(!child_b.join("desktop.ini").exists());

        // Redo reapplies exact new.ico to all 3 folders
        let redo_res = execute_redo_with_store(&svc.store, false).expect("redo should succeed");
        assert_eq!(redo_res.status, "completed");
        assert!(svc.store.list_interrupted_operations().unwrap().is_empty());
        assert_eq!(
            desktop_ini::read_icon_resource(&child_b).unwrap(),
            Some(icon_new.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn test_partial_failure_triggers_exact_reverse_rollback_and_skips_undo_stack() {
        let (tmp, svc) = test_service();
        let root = tmp.path().join("Tree");
        let sub1 = root.join("01_First");
        let sub2 = root.join("02_Failing");
        let sub3 = root.join("03_Skipped");
        fs::create_dir_all(&sub1).unwrap();
        fs::create_dir_all(&sub2).unwrap();
        fs::create_dir_all(&sub3).unwrap();

        let prev_root = tmp.path().join("prev_root.ico");
        let target_icon = tmp.path().join("target.ico");
        fs::write(&prev_root, b"prev").unwrap();
        fs::write(&target_icon, b"target").unwrap();

        desktop_ini::write_icon_resource(&root, prev_root.to_str().unwrap()).unwrap();
        attributes::set_folder_system(&root).unwrap();

        let cancel = AtomicBool::new(false);
        let res = execute_tracked_apply_with_store(
            &svc.store,
            &root,
            target_icon.to_str().unwrap(),
            true,
            &cancel,
            |dir| {
                if dir.file_name().and_then(|n| n.to_str()) == Some("02_Failing") {
                    Err("Simulated ACL denial".to_string())
                } else {
                    Ok(())
                }
            },
            |_, _, _| {},
        )
        .unwrap();

        assert_eq!(res.status, "rolled_back");
        assert_eq!(res.succeeded, 0);
        assert_eq!(res.failed, 1);
        assert!(res.rolled_back >= 2);
        assert!(res.skipped >= 1);

        // Both root and sub1 must be cleanly rolled back to their original state
        assert_eq!(
            desktop_ini::read_icon_resource(&root).unwrap(),
            Some(prev_root.to_string_lossy().into_owned())
        );
        assert!(!sub1.join("desktop.ini").exists());
        assert!(
            svc.store
                .list_operations_by_stack("undo")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_failed_apply_does_not_record_icon_usage() {
        use crate::storage::library::SaveIconInput;

        let (tmp, svc) = test_service();
        let saved = svc
            .store
            .save_icon_to_library(SaveIconInput {
                display_name: "Rollback Guard".to_string(),
                ico_bytes: b"\x00\x00\x01\x00\x01\x00guard".to_vec(),
                legacy_preserved_path: None,
                source_type: "imported_ico".to_string(),
                provider_id: "local-library".to_string(),
                source_sha256: None,
                original_filename: Some("guard.ico".to_string()),
                attribution: None,
                preview_data_url: None,
                variant_count: 1,
                max_dimension: 16,
                preserved_original_ico: true,
                source_format: "ico".to_string(),
                collection_id: None,
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();

        let root = tmp.path().join("Tree");
        let sub = root.join("FailChild");
        fs::create_dir_all(&sub).unwrap();

        let res = execute_tracked_apply_with_store(
            &svc.store,
            &root,
            &saved.icon.file_path,
            true,
            &AtomicBool::new(false),
            |dir| {
                if dir.file_name().and_then(|n| n.to_str()) == Some("FailChild") {
                    Err("Simulated error".to_string())
                } else {
                    Ok(())
                }
            },
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(res.status, "rolled_back");

        let refreshed = svc.store.get_library_icon(&saved.icon.id).unwrap().unwrap();
        assert_eq!(refreshed.use_count, 0);
        assert!(refreshed.last_used_at.is_none());
    }

    #[test]
    fn test_cancellation_rolls_back_already_modified_folders() {
        let (tmp, svc) = test_service();
        let root = tmp.path().join("CancelTree");
        let sub1 = root.join("A");
        let sub2 = root.join("B");
        fs::create_dir_all(&sub1).unwrap();
        fs::create_dir_all(&sub2).unwrap();

        let icon = tmp.path().join("c.ico");
        fs::write(&icon, b"c").unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_trigger = cancel.clone();

        let res = execute_tracked_apply_with_store(
            &svc.store,
            &root,
            icon.to_str().unwrap(),
            true,
            &cancel,
            |_| Ok(()),
            move |processed, _, _| {
                if processed == 2 {
                    cancel_trigger.store(true, Ordering::Relaxed);
                }
            },
        )
        .unwrap();

        assert_eq!(res.status, "cancelled");
        assert!(res.cancelled);
        assert_eq!(res.rolled_back, 2);
        assert!(!root.join("desktop.ini").exists());
        assert!(!sub1.join("desktop.ini").exists());
    }

    #[test]
    fn test_selective_undo_conflicts_external_mods_and_deleted_folder_error() {
        let (tmp, svc) = test_service();
        let folder = tmp.path().join("Shared");
        fs::create_dir_all(&folder).unwrap();
        let icon1 = tmp.path().join("1.ico");
        let icon2 = tmp.path().join("2.ico");
        fs::write(&icon1, b"1").unwrap();
        fs::write(&icon2, b"2").unwrap();

        let cancel = AtomicBool::new(false);
        let r1 = execute_tracked_apply_with_store(
            &svc.store,
            &folder,
            icon1.to_str().unwrap(),
            false,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();

        let _r2 = execute_tracked_apply_with_store(
            &svc.store,
            &folder,
            icon2.to_str().unwrap(),
            false,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();

        // Selective undo on op1 must refuse by default because op2 is newer on same folder
        let conflict =
            execute_undo_op_with_store(&svc.store, Some(&r1.operation_id), false).unwrap();
        assert_eq!(conflict.status, "conflict");
        assert!(!conflict.conflicts.is_empty());
        assert_eq!(
            desktop_ini::read_icon_resource(&folder).unwrap(),
            Some(icon2.to_string_lossy().into_owned())
        );

        // Undo newest op2 cleanly, then externally edit desktop.ini
        execute_undo_op_with_store(&svc.store, None, false).unwrap();
        desktop_ini::write_icon_resource(&folder, icon2.to_str().unwrap()).unwrap();
        let ext = execute_undo_op_with_store(&svc.store, Some(&r1.operation_id), false).unwrap();
        assert_eq!(ext.status, "conflict");
        assert!(ext.conflicts[0].reason.contains("externally"));

        // Force overwrite succeeds cleanly
        let forced = execute_undo_op_with_store(&svc.store, Some(&r1.operation_id), true).unwrap();
        assert_eq!(forced.status, "completed");

        // Deleted folder redo must fail cleanly without corrupting stack
        fs::remove_dir_all(&folder).unwrap();
        assert!(execute_redo_with_store(&svc.store, false).is_err());
        assert_eq!(svc.store.list_operations_by_stack("redo").unwrap().len(), 2);
    }

    #[test]
    fn test_crash_recovery_rolls_back_and_keeps_interrupted_operations() {
        let (tmp, svc) = test_service();
        let f1 = tmp.path().join("CrashFolder");
        fs::create_dir_all(&f1).unwrap();
        let old_icon = tmp.path().join("old.ico");
        let new_icon = tmp.path().join("new.ico");
        fs::write(&old_icon, b"o").unwrap();
        fs::write(&new_icon, b"n").unwrap();

        desktop_ini::write_icon_resource(&f1, old_icon.to_str().unwrap()).unwrap();
        attributes::set_folder_system(&f1).unwrap();
        let (folder_id, before_ev) = capture_dir_state_evidence(&f1).unwrap();
        let snap = capture_dir_full_snapshot(&f1).unwrap();
        let icon_sha = crate::storage::design::compute_file_sha256(&new_icon).unwrap();

        let h = svc
            .store
            .begin_operation_with_evidence(
                "apply",
                f1.to_str().unwrap(),
                "CrashFolder",
                Some(new_icon.to_str().unwrap()),
                false,
                None,
                &[snapshot_to_new_item(
                    &f1,
                    &snap,
                    Some(new_icon.to_str().unwrap()),
                )],
                |op_id, item_ids| OperationRecoveryEvidence {
                    version: RECOVERY_EVIDENCE_VERSION,
                    operation_id: op_id.to_string(),
                    kind: "apply".to_string(),
                    items: vec![ItemRecoveryEvidence {
                        item_id: item_ids[0],
                        folder_path: f1.to_str().unwrap().to_string(),
                        folder_identity: folder_id.to_durable(),
                        before: before_ev,
                        after_intended: None,
                        previous_design_id: None,
                        intended_design_id: None,
                        icon_path: Some(new_icon.to_str().unwrap().to_string()),
                        icon_sha256: Some(icon_sha),
                    }],
                },
            )
            .unwrap();
        let applied_raw =
            mutate_single_dir(&f1, "apply", Some(new_icon.to_str().unwrap()), None).unwrap();
        let (_, observed) = capture_dir_state_evidence(&f1).unwrap();
        svc.store
            .mark_item_applied_with_evidence(
                &h.operation_id,
                h.item_ids[0],
                applied_raw.as_deref(),
                &observed,
            )
            .unwrap();

        let state = build_undo_state_info(&svc).unwrap();
        assert_eq!(state.interrupted_operations.len(), 1);
        assert_eq!(state.interrupted_operations[0].recovery_blocker, None);

        let rb = recover_interrupted_with_store(&svc.store, &h.operation_id, "rollback").unwrap();
        assert_eq!(rb.status, "rolled_back");
        assert_eq!(rb.rolled_back, 1);
        assert_eq!(
            desktop_ini::read_icon_resource(&f1).unwrap(),
            Some(old_icon.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn test_legacy_recursive_entry_identified_and_never_corrupts_children() {
        let tmp = tempdir().unwrap();
        let data_root = tmp.path().join("data");
        let legacy_root = tmp.path().join("legacy");
        fs::create_dir_all(&legacy_root).unwrap();

        let root = tmp.path().join("LegacyTree");
        let child = root.join("KeepChildIcon");
        fs::create_dir_all(&child).unwrap();
        let root_prev = tmp.path().join("root_prev.ico");
        let child_own = tmp.path().join("child_own.ico");
        let applied = tmp.path().join("applied.ico");
        fs::write(&root_prev, b"r").unwrap();
        fs::write(&child_own, b"c").unwrap();
        fs::write(&applied, b"a").unwrap();

        desktop_ini::write_icon_resource(&root, applied.to_str().unwrap()).unwrap();
        desktop_ini::write_icon_resource(&child, child_own.to_str().unwrap()).unwrap();

        let json = serde_json::json!({
            "undo_stack": [{
                "id": "1700_1",
                "folder_path": root.to_string_lossy(),
                "folder_name": "LegacyTree",
                "previous_icon": root_prev.to_string_lossy(),
                "new_icon": applied.to_string_lossy(),
                "action_type": "apply",
                "recursive": true,
                "timestamp": 1700
            }],
            "redo_stack": []
        });
        fs::write(
            legacy_root.join("history.json"),
            serde_json::to_vec(&json).unwrap(),
        )
        .unwrap();

        let svc = StorageService::open_with_paths(AppPaths::with_roots(data_root, legacy_root));
        let info = build_undo_state_info(&svc).unwrap();
        assert_eq!(info.undo_stack.len(), 1);
        assert!(info.undo_stack[0].is_legacy_unrecoverable);

        let blocked = execute_undo_op_with_store(&svc.store, None, false).unwrap();
        assert_eq!(blocked.status, "legacy_unrecoverable");
        // Child folder untouched
        assert_eq!(
            desktop_ini::read_icon_resource(&child).unwrap(),
            Some(child_own.to_string_lossy().into_owned())
        );

        // Even forced undo only restores root item without touching children
        let forced = execute_undo_op_with_store(&svc.store, None, true).unwrap();
        assert_eq!(forced.status, "completed");
        assert_eq!(
            desktop_ini::read_icon_resource(&root).unwrap(),
            Some(root_prev.to_string_lossy().into_owned())
        );
        assert_eq!(
            desktop_ini::read_icon_resource(&child).unwrap(),
            Some(child_own.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn test_portable_folder_icon_apply_undo_redo_and_restore() {
        let (tmp, svc) = test_service();
        let target = tmp.path().join("PortableDrive");
        fs::create_dir_all(&target).unwrap();

        let source_ico = tmp.path().join("source.ico");
        let payload = b"\x00\x00\x01\x00\x01\x00portable-bytes";
        fs::write(&source_ico, payload).unwrap();

        // Apply in portable mode
        let res = execute_tracked_apply_portable_with_store(
            &svc.store,
            &target,
            source_ico.to_str().unwrap(),
            false,
            true,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(res.status, "completed");

        let local_ico = target.join(".folderpainter.ico");
        assert!(local_ico.is_file());
        assert_eq!(fs::read(&local_ico).unwrap(), payload);
        assert_eq!(
            desktop_ini::read_icon_resource(&target).unwrap(),
            Some(".folderpainter.ico".to_string())
        );

        // Removing original source file leaves portable folder icon working
        fs::remove_file(&source_ico).unwrap();
        assert!(local_ico.is_file());

        // Restore in a fresh copy-paste scenario removes portable .folderpainter.ico & restores on undo
        let restore_res = execute_tracked_restore_with_store(
            &svc.store,
            &target,
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(restore_res.status, "completed");
        assert!(!local_ico.exists());
        assert_eq!(desktop_ini::read_icon_resource(&target).unwrap(), None);

        // Undo restore -> restores both .folderpainter.ico and relative desktop.ini
        let undo_restore = execute_undo_op_with_store(&svc.store, None, false).unwrap();
        assert_eq!(undo_restore.status, "completed");
        assert!(local_ico.is_file());
        assert_eq!(fs::read(&local_ico).unwrap(), payload);
        assert_eq!(
            desktop_ini::read_icon_resource(&target).unwrap(),
            Some(".folderpainter.ico".to_string())
        );

        // Redo restore -> removes .folderpainter.ico again
        let redo_restore = execute_redo_with_store(&svc.store, false).unwrap();
        assert_eq!(redo_restore.status, "completed");
        assert!(!local_ico.exists());

        // Undo back to portable apply, then undo portable apply cleanly
        let _ = execute_undo_op_with_store(&svc.store, None, false).unwrap();
        let undo_apply = execute_undo_op_with_store(&svc.store, None, false).unwrap();
        assert_eq!(undo_apply.status, "completed");
        assert!(!local_ico.exists());
        assert!(!target.join("desktop.ini").exists());
    }

    #[cfg(windows)]
    #[test]
    fn test_apply_flushes_updateitem_synchronously_and_broadcasts_assocchanged() {
        use windows::Win32::UI::Shell::{
            SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_FLUSH, SHCNF_FLUSHNOWAIT,
        };

        let (tmp, svc) = test_service();
        let target = tmp.path().join("InstantContextFolder");
        fs::create_dir_all(&target).unwrap();
        let icon_file = tmp.path().join("custom.ico");
        fs::write(&icon_file, b"\x00\x00\x01\x00\x01\x00icon").unwrap();

        let _ = notify::test_recorder::take_all();
        let res = execute_tracked_apply_with_store(
            &svc.store,
            &target,
            icon_file.to_str().unwrap(),
            false,
            &AtomicBool::new(false),
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(res.status, "completed");

        let events = notify::test_recorder::take_all();
        let target_str = target.to_string_lossy().into_owned();
        let has_flushed_folder_update = events.iter().any(|ev| {
            ev.event == SHCNE_UPDATEITEM.0
                && (ev.flags & SHCNF_FLUSHNOWAIT.0) == SHCNF_FLUSH.0
                && ev.target.as_deref() == Some(target_str.as_str())
        });
        assert!(
            has_flushed_folder_update,
            "SHCNE_UPDATEITEM for folder must flush synchronously (without NOWAIT) before Explorer view refresh; got: {:?}",
            events
        );
        let has_assoc_changed = events.iter().any(|ev| {
            ev.event == SHCNE_ASSOCCHANGED.0 && (ev.flags & SHCNF_FLUSHNOWAIT.0) == SHCNF_FLUSH.0
        });
        assert!(
            has_assoc_changed,
            "Apply should broadcast SHCNE_ASSOCCHANGED so Explorer updates cached icons immediately; got: {:?}",
            events
        );
    }

    #[test]
    fn test_single_dir_apply_reports_atomic_true_and_recursive_false() {
        let (tmp, svc) = test_service();
        let single = tmp.path().join("SingleAtomic");
        let tree_root = tmp.path().join("TreeRoot");
        let child = tree_root.join("Child");
        fs::create_dir_all(&single).unwrap();
        fs::create_dir_all(&child).unwrap();
        let icon = tmp.path().join("icon.ico");
        fs::write(&icon, b"\x00\x00\x01\x00\x01\x00x").unwrap();

        let cancel = AtomicBool::new(false);
        let res_single = execute_tracked_apply_with_store(
            &svc.store,
            &single,
            icon.to_str().unwrap(),
            false,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert!(
            res_single.is_atomic,
            "Single-folder apply must set is_atomic = true"
        );

        let res_tree = execute_tracked_apply_with_store(
            &svc.store,
            &tree_root,
            icon.to_str().unwrap(),
            true,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert!(
            !res_tree.is_atomic,
            "Multi-folder apply must set is_atomic = false"
        );
    }

    #[test]
    fn test_tracked_apply_with_design_persists_and_handles_failure_undo_redo() {
        let (tmp, svc) = test_service();
        let dir_a = tmp.path().join("DirA");
        fs::create_dir_all(&dir_a).unwrap();
        let tree_root = tmp.path().join("TreeDesign");
        let child_one = tree_root.join("ChildOne");
        let child_two = tree_root.join("ChildTwo");
        fs::create_dir_all(&child_one).unwrap();
        fs::create_dir_all(&child_two).unwrap();

        let opts_a = crate::commands::icon_designer::DesignOptions {
            hue: 185.0,
            saturation: 0.72,
            lightness: 0.48,
            ..Default::default()
        };
        let (ico_a_bytes, _) =
            crate::commands::icon_designer::render_designed_icon_bytes(&opts_a).unwrap();
        let ico_a = tmp.path().join("design_a.ico");
        fs::write(&ico_a, &ico_a_bytes).unwrap();

        let opts_b = crate::commands::icon_designer::DesignOptions {
            hue: 310.0,
            saturation: 0.80,
            lightness: 0.52,
            ..Default::default()
        };
        let (ico_b_bytes, _) =
            crate::commands::icon_designer::render_designed_icon_bytes(&opts_b).unwrap();
        let ico_b = tmp.path().join("design_b.ico");
        fs::write(&ico_b, &ico_b_bytes).unwrap();

        let doc_a = r#"{"version":1,"hue":185,"saturation":0.72,"lightness":0.48,"badgeText":"ALPHA","showBase":true,"showCover":false,"showSticker":false,"showText":true,"stickerTintHex":null}"#;
        let doc_b = r#"{"version":1,"hue":310,"saturation":0.80,"lightness":0.52,"badgeText":"BETA","showBase":true,"showCover":false,"showSticker":false,"showText":true,"stickerTintHex":null}"#;

        let cancel = AtomicBool::new(false);

        // 1. Failed apply must NOT persist design metadata.
        let failed = execute_tracked_apply_with_design_and_store(
            &svc.store,
            &dir_a,
            ico_a.to_str().unwrap(),
            false,
            false,
            Some(doc_a),
            None,
            &cancel,
            |_| Err("simulated failure".to_string()),
            |_, _, _| {},
        )
        .unwrap();
        assert_ne!(failed.status, "completed");
        let after_fail = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            dir_a.to_str().unwrap(),
        )
        .unwrap();
        assert!(!after_fail.has_editable_design);

        // 2. Successful portable apply must persist design and survive undo/redo.
        let applied = execute_tracked_apply_with_design_and_store(
            &svc.store,
            &dir_a,
            ico_a.to_str().unwrap(),
            false,
            true,
            Some(doc_a),
            None,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(applied.status, "completed");
        let resolved_applied = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            dir_a.to_str().unwrap(),
        )
        .unwrap();
        assert!(resolved_applied.has_editable_design);
        assert!(
            resolved_applied
                .design_json
                .as_deref()
                .unwrap()
                .contains("ALPHA")
        );

        let undo_res =
            execute_undo_op_with_store(&svc.store, Some(&applied.operation_id), false).unwrap();
        assert_eq!(undo_res.status, "completed");
        let resolved_undone = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            dir_a.to_str().unwrap(),
        )
        .unwrap();
        assert!(!resolved_undone.has_custom_icon);
        assert!(!resolved_undone.has_editable_design);

        let redo_res = execute_redo_with_store(&svc.store, false).unwrap();
        assert_eq!(redo_res.status, "completed");
        let resolved_redone = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            dir_a.to_str().unwrap(),
        )
        .unwrap();
        assert!(resolved_redone.has_editable_design);
        assert!(
            resolved_redone
                .design_json
                .as_deref()
                .unwrap()
                .contains("ALPHA")
        );

        // 3. Recursive apply + editing a single child leaves siblings untouched.
        let rec_res = execute_tracked_apply_with_design_and_store(
            &svc.store,
            &tree_root,
            ico_a.to_str().unwrap(),
            true,
            false,
            Some(doc_a),
            None,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(rec_res.status, "completed");

        execute_tracked_apply_with_design_and_store(
            &svc.store,
            &child_one,
            ico_b.to_str().unwrap(),
            false,
            false,
            Some(doc_b),
            None,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();

        let child_one_design = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            child_one.to_str().unwrap(),
        )
        .unwrap();
        let child_two_design = crate::commands::folder_icon::resolve_folder_design_with_store(
            &svc.store,
            child_two.to_str().unwrap(),
        )
        .unwrap();
        assert!(
            child_one_design
                .design_json
                .as_deref()
                .unwrap()
                .contains("BETA")
        );
        assert!(
            child_two_design
                .design_json
                .as_deref()
                .unwrap()
                .contains("ALPHA")
        );
    }

    #[test]
    fn reviewed_batch_cancel_before_second_write_rolls_back_first() {
        let (tmp, svc) = test_service();
        let roots = ["One", "Two", "Three"].map(|name| tmp.path().join(name));
        for path in &roots {
            fs::create_dir(path).unwrap();
        }
        let ico = tmp.path().join("target.ico");
        fs::write(&ico, b"icon").unwrap();
        let cancel = AtomicBool::new(false);
        let result = execute_collected_batch_with_store(
            &svc.store,
            CollectedBatch {
                roots: &roots,
                dirs: &roots,
                recursive: false,
                skipped_reparse_count: 0,
                check_destination: Some(&folder_icon::validate_target_folder),
            },
            Some(TrackedIcon {
                path: ico.to_str().unwrap(),
                portable: false,
                design_json: None,
                source_icon_id: None,
            }),
            &cancel,
            |_| Ok(()),
            |processed, _, _| {
                if processed == 2 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        )
        .unwrap();
        assert_eq!(result.status, "cancelled");
        assert_eq!(
            (result.succeeded, result.rolled_back, result.skipped),
            (0, 1, 2)
        );
        assert!(roots.iter().all(|p| !p.join("desktop.ini").exists()));
        let items = svc.store.get_operation_items(&result.operation_id).unwrap();
        assert_eq!(items[0].state, "rolled_back");
        assert_eq!(items[1].state, "skipped");
        assert_eq!(items[2].state, "skipped");
        assert!(!build_undo_state_info(&svc).unwrap().can_undo);
    }

    #[test]
    fn unsafe_rollback_is_not_reported_as_successful_change_or_undoable() {
        let (tmp, svc) = test_service();
        let roots = ["One", "Two", "Three"].map(|name| tmp.path().join(name));
        for path in &roots {
            fs::create_dir(path).unwrap();
        }
        let ico = tmp.path().join("target.ico");
        fs::write(&ico, b"icon").unwrap();
        // Simulate an external replacement of the first target after its
        // successful write. The guard must not attempt to restore it.
        let changed = std::cell::Cell::new(false);
        let check = |path: &Path| {
            if path == roots[0] && changed.get() {
                return Err("Target changed during the operation".to_owned());
            }
            Ok(())
        };
        let result = execute_collected_batch_with_store(
            &svc.store,
            CollectedBatch {
                roots: &roots,
                dirs: &roots,
                recursive: false,
                skipped_reparse_count: 0,
                check_destination: Some(&check),
            },
            Some(TrackedIcon {
                path: ico.to_str().unwrap(),
                portable: false,
                design_json: None,
                source_icon_id: None,
            }),
            &AtomicBool::new(false),
            |path| {
                if path == roots[1] {
                    changed.set(true);
                    return Err("Simulated write denial".into());
                }
                Ok(())
            },
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(result.status, "partial_failed");
        assert_eq!((result.succeeded, result.failed, result.skipped), (0, 2, 1));
        assert!(result.error_summary.unwrap().contains("Changes may remain"));
        let items = svc.store.get_operation_items(&result.operation_id).unwrap();
        assert_eq!(items[0].state, "rollback_failed");
        assert!(items[0].error_message.as_deref().unwrap().contains("One"));
        assert_eq!(items[1].state, "failed");
        assert!(items[1].error_message.as_deref().unwrap().contains("Two"));
        assert_eq!(items[2].state, "skipped");
        assert!(roots[0].join("desktop.ini").exists());
        assert!(!roots[1].join("desktop.ini").exists());
        assert!(!roots[2].join("desktop.ini").exists());
        assert!(!build_undo_state_info(&svc).unwrap().can_undo);
    }

    #[test]
    fn test_batch_multi_folder_apply_undo_and_restore() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let legacy = tmp.path().join("legacy");
        let svc = StorageService::open_with_paths(AppPaths::with_roots(data, legacy));
        let cancel = AtomicBool::new(false);

        let dir1 = tmp.path().join("One");
        let dir2 = tmp.path().join("Two");
        let dir3 = tmp.path().join("Three");
        for d in [&dir1, &dir2, &dir3] {
            fs::create_dir_all(d).unwrap();
        }
        let ico = tmp.path().join("sample.ico");
        let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([20, 120, 220, 255]));
        let bytes = crate::commands::color_icons::encode_multi_res_ico(&img).unwrap();
        fs::write(&ico, bytes).unwrap();

        let folders = vec![dir1.clone(), dir2.clone(), dir3.clone()];
        let apply_res = execute_tracked_apply_batch_with_store(
            &svc.store,
            &folders,
            ico.to_str().unwrap(),
            false,
            false,
            None,
            None,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(apply_res.status, "completed");
        assert_eq!(apply_res.succeeded, 3);
        for d in &folders {
            assert!(desktop_ini::read_icon_resource(d).unwrap().is_some());
        }

        // Single undo reverts all 3 folders at once
        let undo_res =
            execute_undo_op_with_store(&svc.store, Some(&apply_res.operation_id), false).unwrap();
        assert_eq!(undo_res.status, "completed");
        for d in &folders {
            assert_eq!(desktop_ini::read_icon_resource(d).unwrap(), None);
        }

        // Re-apply and test batch restore
        let _ = execute_redo_with_store(&svc.store, false).unwrap();
        for d in &folders {
            assert!(desktop_ini::read_icon_resource(d).unwrap().is_some());
        }
        let restore_res = execute_tracked_restore_batch_with_store(
            &svc.store,
            &folders,
            false,
            &cancel,
            |_| Ok(()),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(restore_res.status, "completed");
        assert_eq!(restore_res.succeeded, 3);
        for d in &folders {
            assert_eq!(desktop_ini::read_icon_resource(d).unwrap(), None);
        }
    }
}
