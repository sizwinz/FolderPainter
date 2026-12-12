use super::archive::{lookup_pack_conflict, validate_and_extract_pack_bytes};
use super::*;
use crate::commands::builtin_packs::{self, BuiltinPackSummary};
use crate::storage::db::{StorageStore, now_unix_secs};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

#[allow(clippy::too_many_arguments)]
pub fn install_pack_bytes_with_store<P>(
    store: &StorageStore,
    raw_bytes: &[u8],
    options: &PackInstallOptions,
    source_kind: &str,
    source_url: Option<&str>,
    is_builtin: bool,
    cancel: &AtomicBool,
    mut on_progress: P,
) -> Result<PackInstallReport, String>
where
    P: FnMut(usize, usize, &str),
{
    if cancel.load(Ordering::Relaxed) {
        return Ok(PackInstallReport {
            pack_id: String::new(),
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
    on_progress(0, 1, "Validating .folderpack archive...");
    let validated = validate_and_extract_pack_bytes(raw_bytes)?;
    let pack = &validated.manifest;

    if let Some(conflict) = lookup_pack_conflict(store, &pack.id, &pack.version)?
        && options.conflict_strategy == "skip_if_same"
        && conflict.relation == "same"
    {
        return Ok(PackInstallReport {
            pack_id: pack.id.clone(),
            version: pack.version.clone(),
            status: "skipped".to_string(),
            imported_count: 0,
            updated_count: 0,
            preserved_customized_count: 0,
            skipped_count: validated.icons.len(),
            created_collections: Vec::new(),
            warnings: validated.warnings,
        });
    }

    let provider_id = format!("pack:{}", pack.id);
    let now = now_unix_secs();
    let total = validated.icons.len();
    let mut written_asset_files: Vec<PathBuf> = Vec::new();
    let assets_dir = store.paths.library_assets_dir();
    fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed creating library_assets directory: {e}"))?;

    let install_result: Result<PackInstallReport, String> = (|| {
        let mut conn = store.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("Failed starting pack install transaction: {e}"))?;

        let existing_pack: Option<i64> = tx
            .query_row(
                "SELECT installed_at FROM installed_packs WHERE pack_id = ?1",
                [&pack.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed checking installed_packs: {e}"))?;

        let is_online = source_kind == "community_catalog";
        tx.execute(
            "
            INSERT INTO providers (
                id, name, kind, is_online, is_verified, enabled, hidden,
                license_name, attribution_text, homepage_url, updated_at
            ) VALUES (?1, ?2, 'pack', ?3, 1, 1, 0, ?4, ?5, ?6, ?7)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                is_online = excluded.is_online,
                license_name = excluded.license_name,
                attribution_text = excluded.attribution_text,
                homepage_url = excluded.homepage_url,
                updated_at = excluded.updated_at
            ",
            params![
                provider_id,
                pack.name,
                if is_online { 1 } else { 0 },
                pack.license.id,
                pack.license.attribution,
                pack.homepage,
                now
            ],
        )
        .map_err(|e| format!("Failed upserting pack provider record: {e}"))?;

        let tags_json = serde_json::to_string(&pack.tags).unwrap_or_else(|_| "[]".to_string());
        let manifest_json = serde_json::to_string(&pack)
            .map_err(|e| format!("Failed serializing manifest: {e}"))?;
        let installed_at = existing_pack.unwrap_or(now);

        tx.execute(
            "
            INSERT INTO installed_packs (
                pack_id, provider_id, name, description, version, author_name, author_url,
                license_id, attribution_text, homepage_url, tags_json, source_kind, source_url,
                pack_sha256, preview_data_url, manifest_json, is_builtin, enabled, hidden,
                installed_at, updated_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 1, 0, ?18, ?19
            )
            ON CONFLICT(pack_id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                version = excluded.version,
                author_name = excluded.author_name,
                author_url = excluded.author_url,
                license_id = excluded.license_id,
                attribution_text = excluded.attribution_text,
                homepage_url = excluded.homepage_url,
                tags_json = excluded.tags_json,
                source_kind = excluded.source_kind,
                source_url = COALESCE(excluded.source_url, installed_packs.source_url),
                pack_sha256 = excluded.pack_sha256,
                preview_data_url = COALESCE(excluded.preview_data_url, installed_packs.preview_data_url),
                manifest_json = excluded.manifest_json,
                is_builtin = excluded.is_builtin,
                enabled = 1,
                hidden = 0,
                updated_at = excluded.updated_at
            ",
            params![
                pack.id,
                provider_id,
                pack.name,
                pack.description,
                pack.version,
                pack.author.name,
                pack.author.url,
                pack.license.id,
                pack.license.attribution,
                pack.homepage,
                tags_json,
                source_kind,
                source_url,
                validated.pack_sha256,
                validated.preview_data_url,
                manifest_json,
                if is_builtin { 1 } else { 0 },
                installed_at,
                now
            ],
        )
        .map_err(|e| format!("Failed upserting installed_packs metadata: {e}"))?;

        let mut pack_col_db_ids: HashMap<String, String> = HashMap::new();
        let mut created_collections: Vec<String> = Vec::new();

        let ensure_collection = |name: &str,
                                 desc: Option<&str>|
         -> Result<(String, bool), String> {
            let clean = name.trim();
            let existing_id: Option<String> = tx
                .query_row(
                    "SELECT id FROM collections WHERE LOWER(name) = LOWER(?1)",
                    [clean],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("Failed checking collection '{clean}': {e}"))?;
            if let Some(id) = existing_id {
                return Ok((id, false));
            }
            let max_order: i32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) FROM collections",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| format!("Failed reading collection sort order: {e}"))?;
            let new_col_id = Uuid::new_v4().to_string();
            tx.execute(
                    "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![new_col_id, clean, desc, max_order + 1, now],
                )
                .map_err(|e| format!("Failed creating pack collection '{clean}': {e}"))?;
            Ok((new_col_id, true))
        };

        if options.destination_mode == "pack_collections" {
            for col in &pack.collections {
                let (cid, was_created) = ensure_collection(&col.name, col.description.as_deref())?;
                if was_created {
                    created_collections.push(col.name.clone());
                }
                pack_col_db_ids.insert(col.id.clone(), cid);
            }
            if pack_col_db_ids.is_empty() {
                let (cid, was_created) = ensure_collection(&pack.name, Some(&pack.description))?;
                if was_created {
                    created_collections.push(pack.name.clone());
                }
                pack_col_db_ids.insert("__default__".to_string(), cid);
            }
        }

        struct ExistingPackLink {
            icon_id: Option<String>,
            detached: bool,
            is_favorite: bool,
            is_pinned: bool,
        }
        let mut prior_links: HashMap<String, ExistingPackLink> = HashMap::new();
        {
            let mut stmt = tx
                .prepare(
                    "
                    SELECT pi.pack_icon_id, pi.icon_id, pi.detached_by_user,
                           COALESCE(i.is_favorite, 0), CASE WHEN i.pinned_order IS NULL THEN 0 ELSE 1 END
                    FROM pack_icons pi
                    LEFT JOIN icons i ON i.id = pi.icon_id
                    WHERE pi.pack_id = ?1
                    ",
                )
                .map_err(|e| format!("Failed loading prior pack icon links: {e}"))?;
            let mut rows = stmt
                .query([&pack.id])
                .map_err(|e| format!("Failed querying prior pack icon links: {e}"))?;
            while let Some(r) = rows.next().map_err(|e| format!("Row read error: {e}"))? {
                prior_links.insert(
                    r.get::<_, String>(0).map_err(|e| e.to_string())?,
                    ExistingPackLink {
                        icon_id: r.get(1).map_err(|e| e.to_string())?,
                        detached: r.get::<_, i64>(2).unwrap_or(0) != 0,
                        is_favorite: r.get::<_, i64>(3).unwrap_or(0) != 0,
                        is_pinned: r.get::<_, i64>(4).unwrap_or(0) != 0,
                    },
                );
            }
        }

        let mut imported_count = 0usize;
        let mut updated_count = 0usize;
        let mut preserved_customized_count = 0usize;
        let mut skipped_count = 0usize;

        for (idx, item) in validated.icons.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err("Pack installation cancelled by user".to_string());
            }
            on_progress(idx + 1, total, &item.spec.name);

            let asset_sha = &item.spec.sha256;
            let existing_asset: Option<(String, String)> = tx
                .query_row(
                    "SELECT id, file_path FROM icon_assets WHERE sha256 = ?1",
                    [asset_sha],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| format!("Asset deduplication query failed: {e}"))?;

            let asset_id = if let Some((existing_id, existing_path)) = existing_asset {
                if !Path::new(&existing_path).exists() {
                    if let Some(parent) = Path::new(&existing_path).parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(&existing_path, &item.ico_bytes)
                        .map_err(|e| format!("Failed rewriting missing durable asset: {e}"))?;
                }
                existing_id
            } else {
                let managed_path = assets_dir.join(format!("{}.ico", &asset_sha[..24]));
                if !managed_path.exists() {
                    fs::write(&managed_path, &item.ico_bytes).map_err(|e| {
                        format!(
                            "Failed writing durable pack icon {}: {e}",
                            managed_path.display()
                        )
                    })?;
                    written_asset_files.push(managed_path.clone());
                }
                let new_asset_id = Uuid::new_v4().to_string();
                tx.execute(
                    "
                    INSERT INTO icon_assets (
                        id, sha256, file_path, byte_size, variant_count, max_dimension,
                        preserved_original_ico, is_legacy_preserved, source_format, created_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 0, 'ico', ?7)
                    ",
                    params![
                        new_asset_id,
                        asset_sha,
                        managed_path.to_string_lossy().into_owned(),
                        item.ico_bytes.len() as i64,
                        item.variant_count.max(1) as i64,
                        item.max_dimension.max(16) as i64,
                        now
                    ],
                )
                .map_err(|e| format!("Failed registering icon asset: {e}"))?;
                new_asset_id
            };

            let target_col_id = match options.destination_mode.as_str() {
                "single_collection" => options.target_collection_id.clone(),
                "all_only" => None,
                _ => item
                    .spec
                    .collection_ids
                    .first()
                    .and_then(|cid| pack_col_db_ids.get(cid))
                    .or_else(|| pack_col_db_ids.get("__default__"))
                    .cloned(),
            };

            let item_attribution = item
                .spec
                .attribution
                .as_deref()
                .unwrap_or(&pack.license.attribution);
            let filename = Path::new(&item.spec.path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("icon.ico");

            if let Some(prev) = prior_links.remove(&item.spec.id) {
                if prev.detached {
                    preserved_customized_count += 1;
                    continue;
                }
                if let Some(existing_icon_id) = prev.icon_id {
                    tx.execute(
                        "
                        UPDATE icons
                        SET asset_id = ?2, source_sha256 = ?3, attribution = ?4,
                            preview_data_url = COALESCE(?5, preview_data_url), updated_at = ?6
                        WHERE id = ?1
                        ",
                        params![
                            existing_icon_id,
                            asset_id,
                            asset_sha,
                            item_attribution,
                            item.preview_data_url,
                            now
                        ],
                    )
                    .map_err(|e| format!("Failed updating pack icon metadata: {e}"))?;

                    if let Some(ref cid) = target_col_id {
                        tx.execute(
                            "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                            params![cid, existing_icon_id, now],
                        )
                        .map_err(|e| format!("Failed linking updated icon collection: {e}"))?;
                    }
                    tx.execute(
                        "UPDATE pack_icons SET asset_sha256 = ?3, collection_id = COALESCE(?4, collection_id) WHERE pack_id = ?1 AND pack_icon_id = ?2",
                        params![pack.id, item.spec.id, asset_sha, target_col_id],
                    )
                    .map_err(|e| format!("Failed updating pack_icons link: {e}"))?;
                    updated_count += 1;
                    continue;
                }
            }

            if options.skip_duplicates && existing_pack.is_none() {
                let duplicate_icon: Option<String> = tx
                    .query_row(
                        "SELECT id FROM icons WHERE asset_id = ?1 LIMIT 1",
                        [&asset_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("Failed duplicate library check: {e}"))?;
                if let Some(dup_id) = duplicate_icon {
                    if let Some(ref cid) = target_col_id {
                        tx.execute(
                            "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                            params![cid, dup_id, now],
                        )
                        .map_err(|e| format!("Failed linking duplicate icon to collection: {e}"))?;
                    }
                    skipped_count += 1;
                    continue;
                }
            }

            let new_icon_id = Uuid::new_v4().to_string();
            tx.execute(
                "
                INSERT INTO icons (
                    id, asset_id, display_name, source_type, provider_id,
                    source_sha256, original_filename, attribution, is_favorite,
                    pinned_order, preview_data_url, use_count, last_used_at,
                    created_at, updated_at
                ) VALUES (?1, ?2, ?3, 'pack', ?4, ?5, ?6, ?7, ?8, NULL, ?9, 0, NULL, ?10, ?10)
                ",
                params![
                    new_icon_id,
                    asset_id,
                    item.spec.name,
                    provider_id,
                    asset_sha,
                    filename,
                    item_attribution,
                    if options.mark_favorites { 1 } else { 0 },
                    item.preview_data_url,
                    now
                ],
            )
            .map_err(|e| format!("Failed inserting pack icon record: {e}"))?;

            if options.destination_mode == "pack_collections" {
                let mut linked_any = false;
                for cid_slug in &item.spec.collection_ids {
                    if let Some(db_col_id) = pack_col_db_ids.get(cid_slug) {
                        tx.execute(
                            "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                            params![db_col_id, new_icon_id, now],
                        )
                        .map_err(|e| format!("Failed inserting collection membership: {e}"))?;
                        linked_any = true;
                    }
                }
                if !linked_any && let Some(default_cid) = pack_col_db_ids.get("__default__") {
                    tx.execute(
                        "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                        params![default_cid, new_icon_id, now],
                    )
                    .map_err(|e| format!("Failed inserting default collection membership: {e}"))?;
                }
            } else if let Some(ref cid) = target_col_id {
                tx.execute(
                    "INSERT OR IGNORE INTO collection_memberships (collection_id, icon_id, added_at) VALUES (?1, ?2, ?3)",
                    params![cid, new_icon_id, now],
                )
                .map_err(|e| format!("Failed inserting target collection membership: {e}"))?;
            }

            tx.execute(
                "
                INSERT INTO pack_icons (pack_id, pack_icon_id, icon_id, asset_sha256, collection_id, detached_by_user)
                VALUES (?1, ?2, ?3, ?4, ?5, 0)
                ON CONFLICT(pack_id, pack_icon_id) DO UPDATE SET
                    icon_id = excluded.icon_id,
                    asset_sha256 = excluded.asset_sha256,
                    collection_id = excluded.collection_id,
                    detached_by_user = 0
                ",
                params![pack.id, item.spec.id, new_icon_id, asset_sha, target_col_id],
            )
            .map_err(|e| format!("Failed recording pack_icons link: {e}"))?;

            imported_count += 1;
        }

        // Preserve any favorite, pinned, or detached icons removed from newer pack revision
        for (stale_pack_icon_id, prev) in prior_links {
            if let Some(old_icon_id) = prev.icon_id {
                if prev.detached || prev.is_favorite || prev.is_pinned {
                    tx.execute(
                        "UPDATE icons SET provider_id = 'local-library', updated_at = ?2 WHERE id = ?1",
                        params![old_icon_id, now],
                    )
                    .map_err(|e| format!("Failed detaching customized pack icon: {e}"))?;
                    preserved_customized_count += 1;
                } else {
                    tx.execute("DELETE FROM icons WHERE id = ?1", [&old_icon_id])
                        .map_err(|e| format!("Failed cleaning obsolete pack icon metadata: {e}"))?;
                }
            }
            tx.execute(
                "DELETE FROM pack_icons WHERE pack_id = ?1 AND pack_icon_id = ?2",
                params![pack.id, stale_pack_icon_id],
            )
            .map_err(|e| format!("Failed cleaning obsolete pack_icons link: {e}"))?;
        }

        tx.commit()
            .map_err(|e| format!("Failed committing pack installation: {e}"))?;

        let status = if existing_pack.is_some() {
            "updated"
        } else {
            "installed"
        };
        Ok(PackInstallReport {
            pack_id: pack.id.clone(),
            version: pack.version.clone(),
            status: status.to_string(),
            imported_count,
            updated_count,
            preserved_customized_count,
            skipped_count,
            created_collections,
            warnings: validated.warnings.clone(),
        })
    })();

    if let Err(err) = install_result {
        // Recover cleanly: delete any newly written orphan asset files from this failed attempt
        for path in written_asset_files {
            let _ = fs::remove_file(path);
        }
        if err.contains("cancelled by user") {
            return Ok(PackInstallReport {
                pack_id: pack.id.clone(),
                version: pack.version.clone(),
                status: "cancelled".to_string(),
                imported_count: 0,
                updated_count: 0,
                preserved_customized_count: 0,
                skipped_count: validated.icons.len(),
                created_collections: Vec::new(),
                warnings: validated.warnings,
            });
        }
        return Err(err);
    }

    install_result
}

pub fn list_installed_packs_with_store(
    store: &StorageStore,
) -> Result<Vec<InstalledPackSummary>, String> {
    let conn = store.connect()?;
    let mut stmt = conn
        .prepare(
            "
            SELECT
                p.pack_id, p.provider_id, p.name, p.description, p.version,
                p.author_name, p.author_url, p.license_id, p.attribution_text,
                p.homepage_url, p.tags_json, p.source_kind, p.source_url,
                p.pack_sha256, p.preview_data_url, p.is_builtin,
                COALESCE(prov.enabled, p.enabled), COALESCE(prov.hidden, p.hidden),
                p.installed_at, p.updated_at,
                (SELECT COUNT(*) FROM pack_icons pi WHERE pi.pack_id = p.pack_id AND pi.icon_id IS NOT NULL),
                (SELECT COUNT(*) FROM pack_icons pi
                 LEFT JOIN icons i ON i.id = pi.icon_id
                 WHERE pi.pack_id = p.pack_id AND (pi.detached_by_user = 1 OR i.is_favorite = 1 OR i.pinned_order IS NOT NULL))
            FROM installed_packs p
            LEFT JOIN providers prov ON prov.id = p.provider_id
            ORDER BY p.installed_at DESC, LOWER(p.name) ASC
            ",
        )
        .map_err(|e| format!("Failed querying installed packs: {e}"))?;

    let mut rows = stmt
        .query([])
        .map_err(|e| format!("Failed running installed packs query: {e}"))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next().map_err(|e| format!("Row read error: {e}"))? {
        let tags_raw: String = r.get(10).map_err(|e| e.to_string())?;
        let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
        out.push(InstalledPackSummary {
            pack_id: r.get(0).map_err(|e| e.to_string())?,
            provider_id: r.get(1).map_err(|e| e.to_string())?,
            name: r.get(2).map_err(|e| e.to_string())?,
            description: r.get(3).map_err(|e| e.to_string())?,
            version: r.get(4).map_err(|e| e.to_string())?,
            author_name: r.get(5).map_err(|e| e.to_string())?,
            author_url: r.get(6).map_err(|e| e.to_string())?,
            license_id: r.get(7).map_err(|e| e.to_string())?,
            attribution_text: r.get(8).map_err(|e| e.to_string())?,
            homepage_url: r.get(9).map_err(|e| e.to_string())?,
            tags,
            source_kind: r.get(11).map_err(|e| e.to_string())?,
            source_url: r.get(12).map_err(|e| e.to_string())?,
            pack_sha256: r.get(13).map_err(|e| e.to_string())?,
            preview_data_url: r.get(14).map_err(|e| e.to_string())?,
            is_builtin: r.get::<_, i64>(15).unwrap_or(0) != 0,
            enabled: r.get::<_, i64>(16).unwrap_or(1) != 0,
            hidden: r.get::<_, i64>(17).unwrap_or(0) != 0,
            installed_at: r.get(18).map_err(|e| e.to_string())?,
            updated_at: r.get(19).map_err(|e| e.to_string())?,
            installed_icon_count: r.get::<_, i64>(20).unwrap_or(0).max(0) as usize,
            user_customized_count: r.get::<_, i64>(21).unwrap_or(0).max(0) as usize,
        });
    }
    Ok(out)
}

pub fn set_pack_state_with_store(
    store: &StorageStore,
    pack_id: &str,
    enabled: bool,
    hidden: bool,
) -> Result<(), String> {
    let mut conn = store.connect()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("Failed starting set_pack_state transaction: {e}"))?;
    let now = now_unix_secs();
    let e_int = if enabled { 1 } else { 0 };
    let h_int = if hidden { 1 } else { 0 };
    let changed = tx
        .execute(
            "UPDATE installed_packs SET enabled = ?2, hidden = ?3, updated_at = ?4 WHERE pack_id = ?1",
            params![pack_id, e_int, h_int, now],
        )
        .map_err(|e| format!("Failed updating installed_packs state: {e}"))?;
    if changed == 0 {
        return Err(format!("Installed pack '{pack_id}' not found"));
    }
    let provider_id = format!("pack:{pack_id}");
    tx.execute(
        "UPDATE providers SET enabled = ?2, hidden = ?3, updated_at = ?4 WHERE id = ?1",
        params![provider_id, e_int, h_int, now],
    )
    .map_err(|e| format!("Failed updating pack provider visibility: {e}"))?;
    tx.commit()
        .map_err(|e| format!("Failed committing pack visibility change: {e}"))
}

pub fn detach_pack_icon_with_store(store: &StorageStore, icon_id: &str) -> Result<(), String> {
    let mut conn = store.connect()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("Failed starting detach_pack_icon transaction: {e}"))?;
    let now = now_unix_secs();
    let affected = tx
        .execute(
            "UPDATE icons SET provider_id = 'local-library', updated_at = ?2 WHERE id = ?1",
            params![icon_id, now],
        )
        .map_err(|e| format!("Failed transferring icon ownership: {e}"))?;
    if affected == 0 {
        return Err(format!("Icon '{icon_id}' was not found"));
    }
    tx.execute(
        "UPDATE pack_icons SET detached_by_user = 1 WHERE icon_id = ?1",
        [icon_id],
    )
    .map_err(|e| format!("Failed recording pack detachment: {e}"))?;
    tx.commit()
        .map_err(|e| format!("Failed committing icon detachment: {e}"))
}

pub fn uninstall_pack_with_store(
    store: &StorageStore,
    pack_id: &str,
    keep_customized: bool,
) -> Result<InstalledPackUninstallReport, String> {
    let mut conn = store.connect()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("Failed starting uninstall_pack transaction: {e}"))?;

    let provider_id = format!("pack:{pack_id}");
    let exists: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM installed_packs WHERE pack_id = ?1",
            [pack_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed verifying pack presence: {e}"))?;
    if exists == 0 {
        return Err(format!("Pack '{pack_id}' is not installed"));
    }

    struct LinkedIconRow {
        icon_id: String,
        asset_path: String,
        detached: bool,
        is_favorite: bool,
        is_pinned: bool,
        in_history: bool,
        collection_id: Option<String>,
    }

    let mut linked = Vec::new();
    {
        let mut stmt = tx
            .prepare(
                "
                SELECT i.id, a.file_path, pi.detached_by_user, i.is_favorite,
                       CASE WHEN i.pinned_order IS NULL THEN 0 ELSE 1 END,
                       EXISTS(
                           SELECT 1 FROM operation_items oi
                           WHERE oi.applied_icon = a.file_path
                              OR oi.original_icon_resource LIKE '%' || a.file_path || '%'
                       ),
                       pi.collection_id
                FROM pack_icons pi
                JOIN icons i ON i.id = pi.icon_id
                JOIN icon_assets a ON a.id = i.asset_id
                WHERE pi.pack_id = ?1
                ",
            )
            .map_err(|e| format!("Failed inspecting pack icons for uninstall: {e}"))?;
        let mut rows = stmt
            .query([pack_id])
            .map_err(|e| format!("Failed iterating pack icons for uninstall: {e}"))?;
        while let Some(r) = rows.next().map_err(|e| format!("Row read error: {e}"))? {
            linked.push(LinkedIconRow {
                icon_id: r.get(0).map_err(|e| e.to_string())?,
                asset_path: r.get(1).map_err(|e| e.to_string())?,
                detached: r.get::<_, i64>(2).unwrap_or(0) != 0,
                is_favorite: r.get::<_, i64>(3).unwrap_or(0) != 0,
                is_pinned: r.get::<_, i64>(4).unwrap_or(0) != 0,
                in_history: r.get::<_, i64>(5).unwrap_or(0) != 0,
                collection_id: r.get(6).map_err(|e| e.to_string())?,
            });
        }
    }

    let now = now_unix_secs();
    let mut candidate_cols = HashSet::new();
    let mut preserved_assets = HashSet::new();
    let mut preserved_customized_count = 0usize;
    let mut removed_icon_metadata_count = 0usize;

    for item in linked {
        if let Some(cid) = item.collection_id {
            candidate_cols.insert(cid);
        }
        let should_keep_in_library =
            item.detached || (keep_customized && (item.is_favorite || item.is_pinned));
        if should_keep_in_library {
            tx.execute(
                "UPDATE icons SET provider_id = 'local-library', updated_at = ?2 WHERE id = ?1",
                params![item.icon_id, now],
            )
            .map_err(|e| format!("Failed migrating preserved icon ownership: {e}"))?;
            preserved_customized_count += 1;
            preserved_assets.insert(item.asset_path);
        } else {
            tx.execute("DELETE FROM icons WHERE id = ?1", [&item.icon_id])
                .map_err(|e| format!("Failed removing pack icon metadata: {e}"))?;
            removed_icon_metadata_count += 1;
            if item.in_history || item.is_pinned {
                preserved_assets.insert(item.asset_path);
            } else {
                // Keep all physical .ico assets conservatively so applied Windows folders never break
                preserved_assets.insert(item.asset_path);
            }
        }
    }

    let mut removed_collections = Vec::new();
    for cid in candidate_cols {
        let member_count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM collection_memberships WHERE collection_id = ?1",
                [&cid],
                |r| r.get(0),
            )
            .unwrap_or(1);
        if member_count == 0
            && let Some(col_name) = tx
                .query_row("SELECT name FROM collections WHERE id = ?1", [&cid], |r| {
                    r.get::<_, String>(0)
                })
                .optional()
                .map_err(|e| format!("Failed querying empty pack collection: {e}"))?
        {
            tx.execute("DELETE FROM collections WHERE id = ?1", [&cid])
                .map_err(|e| format!("Failed deleting empty pack collection: {e}"))?;
            removed_collections.push(col_name);
        }
    }

    tx.execute("DELETE FROM installed_packs WHERE pack_id = ?1", [pack_id])
        .map_err(|e| format!("Failed deleting installed_packs entry: {e}"))?;
    tx.execute("DELETE FROM providers WHERE id = ?1", [&provider_id])
        .map_err(|e| format!("Failed deleting pack provider entry: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Failed committing pack uninstall: {e}"))?;

    Ok(InstalledPackUninstallReport {
        pack_id: pack_id.to_string(),
        removed_icon_metadata_count,
        preserved_customized_count,
        preserved_asset_files_count: preserved_assets.len(),
        removed_collections,
    })
}

pub fn list_builtin_packs_with_store(
    store: &StorageStore,
) -> Result<Vec<BuiltinPackSummary>, String> {
    let installed = list_installed_packs_with_store(store)?;
    let versions: Vec<(String, String)> = installed
        .into_iter()
        .map(|p| (p.pack_id, p.version))
        .collect();
    builtin_packs::list_builtin_packs_with_status(&versions)
}

pub fn install_builtin_pack_with_store(
    store: &StorageStore,
    pack_id: &str,
    conflict_strategy: &str,
    cancel: &AtomicBool,
) -> Result<PackInstallReport, String> {
    let bytes = builtin_packs::build_builtin_pack_archive_bytes(pack_id)?;
    install_pack_bytes_with_store(
        store,
        &bytes,
        &PackInstallOptions {
            archive_path: format!("builtin://{pack_id}.folderpack"),
            destination_mode: "pack_collections".to_string(),
            target_collection_id: None,
            conflict_strategy: conflict_strategy.to_string(),
            skip_duplicates: false,
            mark_favorites: false,
        },
        "builtin_pack",
        None,
        true,
        cancel,
        |_, _, _| {},
    )
}
