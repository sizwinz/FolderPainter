use super::archive::read_pack_file_checked;
use super::install::install_pack_bytes_with_store;
use super::*;
use crate::commands::icon_library::{DownloadPolicy, download_remote_bytes, validate_remote_url};
use crate::storage::db::StorageStore;
use crate::storage::library::sha256_hex;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn cache_key_for_index(source: &str) -> String {
    let hash = sha256_hex(source.as_bytes());
    format!("index_{}.json", &hash[..16])
}

fn load_community_index_raw(
    store: &StorageStore,
    index_source: &str,
    policy: Option<&DownloadPolicy>,
) -> Result<(CommunityCatalogIndex, bool, bool, String), String> {
    let trimmed = index_source.trim();
    if trimmed.is_empty() {
        return Err("No community catalog index URL or local JSON file configured".to_string());
    }

    let is_http = trimmed.to_ascii_lowercase().starts_with("http://")
        || trimmed.to_ascii_lowercase().starts_with("https://");
    if !is_http {
        if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
            return Err(
                "UNC network paths are prohibited for community catalog indexes".to_string(),
            );
        }
        let local_path = Path::new(trimmed);
        if !local_path.is_file() {
            return Err(format!(
                "Community catalog file does not exist: {}",
                local_path.display()
            ));
        }
        let raw = fs::read(local_path).map_err(|e| format!("Failed reading catalog index: {e}"))?;
        let parsed: CommunityCatalogIndex = serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid community catalog JSON: {e}"))?;
        return Ok((parsed, false, false, trimmed.to_string()));
    }

    let settings = store.get_library_settings()?;
    let cache_dir = store.paths.community_cache_dir();
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed creating community cache directory: {e}"))?;
    let cache_file = cache_dir.join(cache_key_for_index(trimmed));

    if settings.disable_all_online_providers || settings.hide_online_collections {
        if cache_file.is_file() {
            let cached_raw = fs::read(&cache_file)
                .map_err(|e| format!("Failed reading cached community index: {e}"))?;
            let parsed: CommunityCatalogIndex = serde_json::from_slice(&cached_raw)
                .map_err(|e| format!("Invalid cached community index JSON: {e}"))?;
            return Ok((parsed, true, true, trimmed.to_string()));
        }
        return Ok((
            CommunityCatalogIndex {
                catalog_version: "1.0".to_string(),
                catalog_name: "Community Catalog (Offline)".to_string(),
                updated_at: None,
                packs: Vec::new(),
            },
            false,
            true,
            trimmed.to_string(),
        ));
    }

    let active_policy = match policy {
        Some(p) => p.clone(),
        None => {
            let parsed_url = tauri::Url::parse(trimmed)
                .map_err(|e| format!("Invalid community catalog URL: {e}"))?;
            let host = parsed_url
                .host_str()
                .ok_or_else(|| "Community catalog URL missing host".to_string())?
                .to_string();
            DownloadPolicy {
                allowed_hosts: vec![host],
                max_bytes: 2 * 1024 * 1024,
                ..DownloadPolicy::production_strict()
            }
        }
    };

    match download_remote_bytes(trimmed, &active_policy) {
        Ok(bytes) => {
            let parsed: CommunityCatalogIndex = serde_json::from_slice(&bytes)
                .map_err(|e| format!("Invalid community catalog JSON payload: {e}"))?;
            let _ = fs::write(&cache_file, &bytes);
            Ok((parsed, false, false, trimmed.to_string()))
        }
        Err(fetch_err) => {
            if cache_file.is_file() {
                let cached_raw = fs::read(&cache_file).map_err(|_| fetch_err.clone())?;
                let parsed: CommunityCatalogIndex =
                    serde_json::from_slice(&cached_raw).map_err(|_| fetch_err)?;
                return Ok((parsed, true, false, trimmed.to_string()));
            }
            Err(fetch_err)
        }
    }
}

pub fn browse_community_catalog_with_store(
    store: &StorageStore,
    index_source: Option<&str>,
    search: Option<&str>,
    tag: Option<&str>,
    policy: Option<&DownloadPolicy>,
) -> Result<CommunityBrowseResponse, String> {
    let settings = store.get_library_settings()?;
    let resolved_source = index_source
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(settings.community_catalog_url.clone());

    let Some(source) = resolved_source else {
        return Ok(CommunityBrowseResponse {
            catalog_name: "Community Catalog (Not Configured)".to_string(),
            source_label: String::new(),
            from_cache: false,
            offline_blocked: settings.disable_all_online_providers,
            trust_notice: COMMUNITY_TRUST_NOTICE.to_string(),
            warnings: vec![
                "No community catalog index URL is configured. Enter a trusted static catalog JSON URL or load a local .folderpack file directly.".to_string(),
            ],
            packs: Vec::new(),
        });
    };

    let (index, from_cache, offline_blocked, source_label) =
        load_community_index_raw(store, &source, policy)?;
    if index.catalog_version.trim() != "1.0" {
        return Err(format!(
            "Unsupported community catalog_version '{}' (supported: '1.0')",
            index.catalog_version
        ));
    }

    let installed_map: HashMap<String, String> = list_installed_packs_with_store(store)?
        .into_iter()
        .map(|p| (p.pack_id, p.version))
        .collect();

    let needle = search
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let tag_needle = tag
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut packs = Vec::new();
    for mut entry in index.packs {
        if !is_valid_slug(&entry.id) {
            continue;
        }
        if let Some(ref q) = needle {
            let hay = format!(
                "{} {} {} {}",
                entry.name,
                entry.description,
                entry.author_name,
                entry.tags.join(" ")
            )
            .to_ascii_lowercase();
            if !hay.contains(q) {
                continue;
            }
        }
        if let Some(ref t) = tag_needle
            && !entry.tags.iter().any(|et| et.eq_ignore_ascii_case(t))
        {
            continue;
        }

        if let Some(inst_ver) = installed_map.get(&entry.id) {
            entry.update_available = compare_versions(inst_ver, &entry.version) == "upgrade";
            entry.installed_version = Some(inst_ver.clone());
        } else {
            entry.update_available = false;
            entry.installed_version = None;
        }
        packs.push(entry);
    }

    let mut warnings = Vec::new();
    if offline_blocked {
        warnings.push(
            "Online catalog requests are disabled in Library Settings (100% offline mode)."
                .to_string(),
        );
    }
    if from_cache {
        warnings.push("Showing offline cached copy of the community index.".to_string());
    }

    Ok(CommunityBrowseResponse {
        catalog_name: index.catalog_name,
        source_label,
        from_cache,
        offline_blocked,
        trust_notice: COMMUNITY_TRUST_NOTICE.to_string(),
        warnings,
        packs,
    })
}

pub fn install_community_pack_with_progress<P>(
    store: &StorageStore,
    pack_id: &str,
    index_source: Option<&str>,
    conflict_strategy: &str,
    policy: Option<&DownloadPolicy>,
    cancel: &AtomicBool,
    mut on_progress: P,
) -> Result<PackInstallReport, String>
where
    P: FnMut(usize, usize, &str),
{
    if cancel.load(Ordering::Relaxed) {
        return Ok(PackInstallReport {
            pack_id: pack_id.to_string(),
            version: String::new(),
            status: "cancelled".to_string(),
            imported_count: 0,
            updated_count: 0,
            preserved_customized_count: 0,
            skipped_count: 0,
            created_collections: Vec::new(),
            warnings: Vec::new(),
        });
    }
    let settings = store.get_library_settings()?;
    if settings.disable_all_online_providers {
        return Err("Online icon requests are disabled in Library Settings".to_string());
    }
    on_progress(0, 1, "Fetching community catalog...");
    let browse = browse_community_catalog_with_store(store, index_source, None, None, policy)?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(PackInstallReport {
            pack_id: pack_id.to_string(),
            version: String::new(),
            status: "cancelled".to_string(),
            imported_count: 0,
            updated_count: 0,
            preserved_customized_count: 0,
            skipped_count: 0,
            created_collections: Vec::new(),
            warnings: Vec::new(),
        });
    }
    let entry = browse
        .packs
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| format!("Pack '{pack_id}' not found in community catalog"))?;

    let expected_sha = entry.sha256.trim().to_ascii_lowercase();
    if expected_sha.len() != 64 {
        return Err(format!(
            "Community catalog entry '{}' is missing a valid 64-char SHA-256 hash",
            entry.id
        ));
    }

    let dl_trimmed = entry.download_url.trim();
    if dl_trimmed.starts_with(r"\\") || dl_trimmed.starts_with("//") {
        return Err(format!(
            "Blocked UNC network path in pack download_url '{}'",
            entry.download_url
        ));
    }

    let index_source_lower = browse.source_label.to_ascii_lowercase();
    let index_is_remote =
        index_source_lower.starts_with("http://") || index_source_lower.starts_with("https://");
    let dl_lower = dl_trimmed.to_ascii_lowercase();
    let dl_is_http = dl_lower.starts_with("http://") || dl_lower.starts_with("https://");

    if index_is_remote && !dl_is_http {
        return Err(format!(
            "Blocked local or non-HTTPS download_url '{}' inside remote community catalog (must use remote https:// URL)",
            entry.download_url
        ));
    }

    on_progress(
        0,
        entry.icon_count.max(1),
        &format!("Downloading {}...", entry.name),
    );
    let archive_bytes = if !index_is_remote && !dl_is_http && Path::new(dl_trimmed).is_file() {
        read_pack_file_checked(Path::new(dl_trimmed))?
    } else {
        let active_policy = match policy {
            Some(p) => p.clone(),
            None => {
                let parsed = validate_remote_url(
                    dl_trimmed,
                    &DownloadPolicy {
                        allowed_hosts: {
                            let tmp_u = tauri::Url::parse(dl_trimmed)
                                .map_err(|e| format!("Invalid pack download URL: {e}"))?;
                            vec![tmp_u.host_str().unwrap_or_default().to_string()]
                        },
                        max_bytes: MAX_PACK_ARCHIVE_BYTES,
                        ..DownloadPolicy::production_strict()
                    },
                )?;
                DownloadPolicy {
                    allowed_hosts: vec![parsed.host_str().unwrap_or_default().to_string()],
                    max_bytes: MAX_PACK_ARCHIVE_BYTES,
                    ..DownloadPolicy::production_strict()
                }
            }
        };
        download_remote_bytes(dl_trimmed, &active_policy)?
    };

    if cancel.load(Ordering::Relaxed) {
        return Ok(PackInstallReport {
            pack_id: entry.id,
            version: entry.version,
            status: "cancelled".to_string(),
            imported_count: 0,
            updated_count: 0,
            preserved_customized_count: 0,
            skipped_count: 0,
            created_collections: Vec::new(),
            warnings: Vec::new(),
        });
    }

    let actual_sha = sha256_hex(&archive_bytes);
    if actual_sha != expected_sha {
        return Err(format!(
            "Downloaded pack SHA-256 verification failed for '{}': expected {expected_sha}, got {actual_sha}",
            entry.id
        ));
    }

    install_pack_bytes_with_store(
        store,
        &archive_bytes,
        &PackInstallOptions {
            archive_path: entry.download_url.clone(),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: conflict_strategy.to_string(),
            skip_duplicates: false,
            mark_favorites: false,
        },
        "community_catalog",
        Some(&entry.download_url),
        false,
        cancel,
        on_progress,
    )
}

pub fn install_community_pack_with_store(
    store: &StorageStore,
    pack_id: &str,
    index_source: Option<&str>,
    conflict_strategy: &str,
    policy: Option<&DownloadPolicy>,
    cancel: &AtomicBool,
) -> Result<PackInstallReport, String> {
    install_community_pack_with_progress(
        store,
        pack_id,
        index_source,
        conflict_strategy,
        policy,
        cancel,
        |_, _, _| {},
    )
}

// ============================================================================
// Tauri IPC Handlers
// ============================================================================
