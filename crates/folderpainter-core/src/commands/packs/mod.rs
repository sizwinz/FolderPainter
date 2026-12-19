mod archive;
pub use archive::read_pack_file_checked;
mod community;
mod export;
mod install;

pub(crate) use archive::validate_and_extract_pack_bytes;
pub use archive::{preview_pack_bytes_with_store, preview_pack_file_with_store};
pub use community::{
    browse_community_catalog_with_store, install_community_pack_with_progress,
    install_community_pack_with_store,
};
pub(crate) use export::build_export_pack_bytes;
#[cfg(feature = "personal-community-testing")]
pub(crate) use export::{PERSONAL_COMMUNITY_SOURCE, personal_no_export_key};
pub use export::{export_pack_with_store, inspect_export_with_store};
pub use install::{
    detach_pack_icon_with_store, install_builtin_pack_with_store, install_pack_bytes_with_store,
    list_builtin_packs_with_store, list_installed_packs_with_store, set_pack_state_with_store,
    uninstall_pack_with_store,
};

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Managed cancellation handle for pack installation tasks.
#[derive(Debug, Default, Clone)]
pub struct PackInstallCancelState(pub Arc<AtomicBool>);

impl PackInstallCancelState {
    pub fn reset(&self) -> Arc<AtomicBool> {
        self.0.store(false, Ordering::Relaxed);
        self.0.clone()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub const PACK_FORMAT_VERSION: &str = "1.0";
pub const MAX_PACK_ARCHIVE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_PACK_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_PACK_ENTRIES: usize = 512;
pub const MAX_PACK_ICONS: usize = 250;
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const MAX_LICENSE_BYTES: u64 = 256 * 1024;
pub const MAX_PREVIEW_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_PACK_ICO_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_PREVIEW_DIMENSION: u32 = 2048;

pub const COMMUNITY_TRUST_NOTICE: &str = "SHA-256 verifies archive download integrity against tampering, not cryptographic author identity. Only install community packs from repository indexes and authors you trust.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackAuthor {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackLicense {
    pub id: String,
    #[serde(default)]
    pub text_file: Option<String>,
    pub attribution: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackCollectionSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackIconEntry {
    pub id: String,
    pub name: String,
    pub path: String,
    pub sha256: String,
    #[serde(default)]
    pub collection_ids: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackManifest {
    pub format_version: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    pub author: PackAuthor,
    pub license: PackLicense,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub collections: Vec<PackCollectionSpec>,
    pub icons: Vec<PackIconEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackIconPreviewItem {
    pub pack_icon_id: String,
    pub name: String,
    pub archive_path: String,
    pub sha256: String,
    pub variant_count: u32,
    pub max_dimension: u32,
    pub byte_size: u64,
    pub collection_names: Vec<String>,
    pub is_duplicate_in_library: bool,
    pub preview_data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackConflictInfo {
    pub existing_version: String,
    pub existing_source_kind: String,
    pub installed_icon_count: usize,
    pub user_customized_count: usize,
    pub relation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackPreviewResult {
    pub valid: bool,
    pub manifest: PackManifest,
    pub license_text: Option<String>,
    pub preview_data_url: Option<String>,
    pub total_uncompressed_bytes: u64,
    pub icon_count: usize,
    pub conflict: Option<PackConflictInfo>,
    pub warnings: Vec<String>,
    pub icons: Vec<PackIconPreviewItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackInstallOptions {
    pub archive_path: String,
    pub destination_mode: String,
    #[serde(default)]
    pub target_collection_id: Option<String>,
    pub conflict_strategy: String,
    pub skip_duplicates: bool,
    pub mark_favorites: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackInstallProgressPayload {
    pub processed: usize,
    pub total: usize,
    pub current_item: String,
    pub phase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackInstallReport {
    pub pack_id: String,
    pub version: String,
    pub status: String,
    pub imported_count: usize,
    pub updated_count: usize,
    pub preserved_customized_count: usize,
    pub skipped_count: usize,
    pub created_collections: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackExportInspection {
    pub total_icons: usize,
    pub unique_asset_count: usize,
    pub estimated_asset_bytes: u64,
    pub verified_mit_isc_count: usize,
    pub pack_reexport_count: usize,
    pub user_imported_count: usize,
    pub unverified_legacy_count: usize,
    pub requires_license_acknowledgment: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackExportOptions {
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default)]
    pub icon_ids: Vec<String>,
    #[serde(default)]
    pub include_entire_library: bool,
    pub output_path: String,
    pub pack_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    pub author_name: String,
    #[serde(default)]
    pub author_url: Option<String>,
    pub license_id: String,
    pub attribution: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub acknowledge_license_responsibility: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackExportReport {
    pub output_path: String,
    pub pack_id: String,
    pub version: String,
    pub icon_count: usize,
    pub unique_asset_count: usize,
    pub pack_sha256: String,
    pub byte_size: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackSummary {
    pub pack_id: String,
    pub provider_id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_name: String,
    pub author_url: Option<String>,
    pub license_id: String,
    pub attribution_text: String,
    pub homepage_url: Option<String>,
    pub tags: Vec<String>,
    pub source_kind: String,
    pub source_url: Option<String>,
    pub pack_sha256: Option<String>,
    pub preview_data_url: Option<String>,
    pub is_builtin: bool,
    pub enabled: bool,
    pub hidden: bool,
    pub installed_icon_count: usize,
    pub user_customized_count: usize,
    pub installed_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackUninstallReport {
    pub pack_id: String,
    pub removed_icon_metadata_count: usize,
    pub preserved_customized_count: usize,
    pub preserved_asset_files_count: usize,
    pub removed_collections: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityPackEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_name: String,
    #[serde(default)]
    pub author_url: Option<String>,
    pub license_id: String,
    pub attribution: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub icon_count: usize,
    pub download_url: String,
    #[serde(default)]
    pub preview_url: Option<String>,
    pub sha256: String,
    pub byte_size: u64,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub update_available: bool,
    #[serde(default)]
    pub preview_data_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CommunityCatalogIndex {
    pub catalog_version: String,
    pub catalog_name: String,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub packs: Vec<CommunityPackEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityBrowseResponse {
    pub catalog_name: String,
    pub source_label: String,
    pub from_cache: bool,
    pub offline_blocked: bool,
    pub trust_notice: String,
    pub warnings: Vec<String>,
    pub packs: Vec<CommunityPackEntry>,
}

pub fn is_valid_slug(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 64 || raw.contains("..") {
        return false;
    }
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    raw.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && matches!(lower, '-' | '_' | '.' | ' ') {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "custom-pack".to_string()
    } else if out.len() > 60 {
        out[..60].trim_end_matches('-').to_string()
    } else {
        out
    }
}

pub fn compare_versions(installed: &str, candidate: &str) -> &'static str {
    let parse_parts = |s: &str| -> Option<Vec<u64>> {
        let clean = s.trim().trim_start_matches(['v', 'V']);
        if clean.is_empty() {
            return None;
        }
        let main = clean.split(['-', '+']).next().unwrap_or(clean);
        let mut nums = Vec::new();
        for part in main.split('.') {
            nums.push(part.parse::<u64>().ok()?);
        }
        Some(nums)
    };

    if installed.trim() == candidate.trim() {
        return "same";
    }
    if let (Some(mut a), Some(mut b)) = (parse_parts(installed), parse_parts(candidate)) {
        let max_len = a.len().max(b.len());
        a.resize(max_len, 0);
        b.resize(max_len, 0);
        if b > a {
            return "upgrade";
        }
        if b < a {
            return "downgrade";
        }
        return "same";
    }
    "different"
}

pub(super) fn validate_optional_http_url(label: &str, raw: Option<&str>) -> Result<(), String> {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let lower = val.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(format!(
            "Disallowed URL scheme in {label}: only http:// or https:// URLs are permitted"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
