//! Durable recovery evidence stored in `app_meta` (keeping SQLite schema v5 intact).
//! Enables strict post-restart verification of interrupted Apply, Restore, Undo, and Redo
//! operations without changing `PRAGMA user_version` or restoring by path alone.

use crate::shell::folder_identity::DurableFolderIdentity;
use serde::{Deserialize, Serialize};

pub(crate) const RECOVERY_EVIDENCE_VERSION: u32 = 1;
pub(crate) const RECOVERY_EVIDENCE_PREFIX: &str = "folderpainter_recovery_evidence_v1:";
pub(crate) const RECOVERY_AFTER_PREFIX: &str = "folderpainter_recovery_after_v1:";

pub(crate) fn evidence_meta_key(operation_id: &str) -> String {
    format!("{RECOVERY_EVIDENCE_PREFIX}{operation_id}")
}

pub(crate) fn after_evidence_prefix(operation_id: &str) -> String {
    format!("{RECOVERY_AFTER_PREFIX}{operation_id}:")
}

pub(crate) fn after_evidence_meta_key(operation_id: &str, item_id: i64) -> String {
    format!("{RECOVERY_AFTER_PREFIX}{operation_id}:{item_id}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DirStateEvidence {
    pub desktop_ini_existed: bool,
    pub desktop_ini_sha256: Option<String>,
    pub desktop_ini_attrs: Option<u32>,
    pub folder_attrs: u32,
    pub portable_ico_existed: bool,
    pub portable_ico_sha256: Option<String>,
    pub portable_ico_attrs: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ItemRecoveryEvidence {
    pub item_id: i64,
    pub folder_path: String,
    pub folder_identity: DurableFolderIdentity,
    pub before: DirStateEvidence,
    pub after_intended: Option<DirStateEvidence>,
    pub previous_design_id: Option<String>,
    pub intended_design_id: Option<String>,
    pub icon_path: Option<String>,
    pub icon_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OperationRecoveryEvidence {
    pub version: u32,
    pub operation_id: String,
    pub kind: String,
    pub items: Vec<ItemRecoveryEvidence>,
}
