use crate::commands::color_icons::{
    color_design_json, encode_multi_res_ico, encode_png_data_url, tint_windows_folder,
};
use crate::commands::context_menu::sync_active_context_menu_pins;
use crate::commands::icon_designer::{DesignOptions, render_designed_icon_bytes};
use crate::commands::icon_import::{
    BulkImportOptions, BulkImportReport, ImportCancelState, ImportPreviewItem,
    execute_bulk_import_with_store, preview_import_candidates_with_store,
};
use crate::commands::icon_library::{DownloadPolicy, download_remote_ico_bytes};
use crate::commands::providers::{
    CacheClearReport, CatalogBrowseResponse, LegacyDiscoveryReport, LegacyImportResult,
    browse_catalog_with_store, clear_disposable_cache_with_store, discover_legacy_icons_with_store,
    get_disposable_cache_stats_with_store, import_legacy_icons_with_store,
    save_catalog_item_to_library,
};
use crate::commands::undo::UndoManagerState;
use crate::storage::design::{preserve_design_document_assets, sync_design_options_from_json};
use crate::storage::library::{
    DeleteIconsResult, DeletionImpact, LibraryCollection, LibraryIconView, LibraryQuery,
    LibrarySettings, ProviderRecord, SaveIconInput, SavedIconOutcome,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreviewResponse {
    pub items: Vec<ImportPreviewItem>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub fn get_portable_status(
    state: State<'_, UndoManagerState>,
) -> crate::storage::portable::PortableStatusInfo {
    crate::storage::portable::portable_status_from_paths(&state.store.paths)
}

#[tauri::command(async)]
pub async fn library_query_icons(
    query: Option<LibraryQuery>,
    state: State<'_, UndoManagerState>,
) -> Result<Vec<LibraryIconView>, String> {
    let svc = state.inner().clone();
    let q = query.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || svc.store.query_library_icons(&q))
        .await
        .map_err(|e| format!("Library query task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_get_icon(
    icon_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<Option<LibraryIconView>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.get_library_icon(&icon_id))
        .await
        .map_err(|e| format!("Library get icon task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_rename_icon(
    icon_id: String,
    new_name: String,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let was_pinned = svc
            .store
            .get_library_icon(&icon_id)?
            .and_then(|i| i.pinned_order)
            .is_some();
        svc.store.rename_library_icon(&icon_id, &new_name)?;
        if was_pinned {
            let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Library rename task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_set_favorites(
    icon_ids: Vec<String>,
    favorite: bool,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.set_icons_favorite(&icon_ids, favorite))
        .await
        .map_err(|e| format!("Library favorite task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_set_icon_pinned(
    icon_id: String,
    pinned: bool,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store.set_icon_pinned(&icon_id, pinned)?;
        let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        Ok(())
    })
    .await
    .map_err(|e| format!("Library pin task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_get_deletion_impact(
    icon_ids: Vec<String>,
    state: State<'_, UndoManagerState>,
) -> Result<DeletionImpact, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.get_icon_deletion_impact(&icon_ids))
        .await
        .map_err(|e| format!("Library deletion impact task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_delete_icons(
    icon_ids: Vec<String>,
    purge_unused_file: bool,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<DeleteIconsResult, String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let result = svc
            .store
            .delete_library_icons(&icon_ids, purge_unused_file)?;
        let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        Ok(result)
    })
    .await
    .map_err(|e| format!("Library delete task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_list_collections(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<LibraryCollection>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.list_collections())
        .await
        .map_err(|e| format!("List collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_create_collection(
    name: String,
    description: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<LibraryCollection, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store.create_collection(&name, description.as_deref())
    })
    .await
    .map_err(|e| format!("Create collection task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_update_collection(
    collection_id: String,
    name: String,
    description: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store
            .update_collection(&collection_id, &name, description.as_deref())
    })
    .await
    .map_err(|e| format!("Update collection task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_reorder_collections(
    ordered_ids: Vec<String>,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.reorder_collections(&ordered_ids))
        .await
        .map_err(|e| format!("Reorder collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_delete_collection(
    collection_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.delete_collection(&collection_id))
        .await
        .map_err(|e| format!("Delete collection task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_add_to_collection(
    icon_ids: Vec<String>,
    collection_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<usize, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store.add_icons_to_collection(&icon_ids, &collection_id)
    })
    .await
    .map_err(|e| format!("Add to collection task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_remove_from_collection(
    icon_ids: Vec<String>,
    collection_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<usize, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store
            .remove_icons_from_collection(&icon_ids, &collection_id)
    })
    .await
    .map_err(|e| format!("Remove from collection task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_move_between_collections(
    icon_ids: Vec<String>,
    from_collection_id: String,
    to_collection_id: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store
            .move_icons_between_collections(&icon_ids, &from_collection_id, &to_collection_id)
    })
    .await
    .map_err(|e| format!("Move between collections task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_save_color_icon(
    display_name: String,
    hue: f32,
    saturation: f32,
    lightness: f32,
    source_type: Option<String>,
    collection_id: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<SavedIconOutcome, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let canvas = tint_windows_folder(hue, saturation, lightness);
        let preview_data_url = encode_png_data_url(&canvas)?;
        let ico_bytes = encode_multi_res_ico(&canvas)
            .map_err(|e| format!("Failed to encode folder ICO: {e}"))?;
        let st = source_type.unwrap_or_else(|| "generated_color".to_string());
        svc.store.save_icon_to_library(SaveIconInput {
            display_name,
            ico_bytes,
            legacy_preserved_path: None,
            source_type: st,
            provider_id: "builtin-presets".to_string(),
            source_sha256: None,
            original_filename: None,
            attribution: Some(
                "Original procedural 3D folder artwork by FolderPainter (MIT)".to_string(),
            ),
            preview_data_url: Some(preview_data_url),
            variant_count: 4,
            max_dimension: 256,
            preserved_original_ico: false,
            source_format: "ico".to_string(),
            collection_id,
            skip_if_duplicate: false,
            design_json: Some(color_design_json(hue, saturation, lightness)),
        })
    })
    .await
    .map_err(|e| format!("Save color icon task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_save_designed_icon(
    display_name: String,
    mut options: DesignOptions,
    collection_id: Option<String>,
    design_json: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<SavedIconOutcome, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let raw_design = design_json.or_else(|| serde_json::to_string(&options).ok());
        let preserved_design = match raw_design {
            Some(ref json) => {
                let preserved = preserve_design_document_assets(&svc.store.paths, json)?;
                sync_design_options_from_json(&mut options, &preserved);
                Some(preserved)
            }
            None => None,
        };
        let (ico_bytes, preview_data_url) = render_designed_icon_bytes(&options)?;
        let outcome = svc.store.save_icon_to_library(SaveIconInput {
            display_name,
            ico_bytes,
            legacy_preserved_path: None,
            source_type: "designed".to_string(),
            provider_id: "local-library".to_string(),
            source_sha256: None,
            original_filename: None,
            attribution: Some("Designed locally in Icon Studio".to_string()),
            preview_data_url: Some(preview_data_url),
            variant_count: 4,
            max_dimension: 256,
            preserved_original_ico: false,
            source_format: "ico".to_string(),
            collection_id,
            skip_if_duplicate: false,
            design_json: preserved_design.clone(),
        })?;

        if let Some(ref json) = preserved_design {
            let _ = svc.store.record_design_snapshot(
                json,
                &outcome.icon.sha256,
                Some(&outcome.icon.file_path),
                Some(&outcome.icon.id),
                Some(&outcome.icon.display_name),
            );
        }

        Ok(outcome)
    })
    .await
    .map_err(|e| format!("Save designed icon task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_update_designed_icon(
    icon_id: String,
    display_name: Option<String>,
    mut options: DesignOptions,
    design_json: String,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
) -> Result<SavedIconOutcome, String> {
    let svc = state.inner().clone();
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let preserved_design = preserve_design_document_assets(&svc.store.paths, &design_json)?;
        sync_design_options_from_json(&mut options, &preserved_design);
        let (ico_bytes, preview_data_url) = render_designed_icon_bytes(&options)?;
        let outcome = svc.store.update_designed_library_icon(
            &icon_id,
            display_name.as_deref(),
            ico_bytes,
            Some(preview_data_url),
            preserved_design,
        )?;
        if outcome.icon.pinned_order.is_some() || outcome.icon.is_favorite {
            let _ = sync_active_context_menu_pins(&svc.store, res_dir.as_deref());
        }
        Ok(outcome)
    })
    .await
    .map_err(|e| format!("Update designed icon task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_preview_import(
    paths: Vec<String>,
    recursive: Option<bool>,
    preserve_folder_collections: Option<bool>,
    state: State<'_, UndoManagerState>,
) -> Result<ImportPreviewResponse, String> {
    let svc = state.inner().clone();
    let rec = recursive.unwrap_or(false);
    let preserve = preserve_folder_collections.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let (items, warnings) =
            preview_import_candidates_with_store(&svc.store, &paths, rec, preserve)?;
        Ok(ImportPreviewResponse { items, warnings })
    })
    .await
    .map_err(|e| format!("Preview import task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_bulk_import(
    options: BulkImportOptions,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, ImportCancelState>,
) -> Result<BulkImportReport, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();

    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(1);
        execute_bulk_import_with_store(&svc.store, &options, &cancel, |payload| {
            if payload.processed == 0
                || payload.processed >= payload.total
                || last_emit.elapsed().as_millis() >= 50
            {
                last_emit = std::time::Instant::now();
                let _ = app.emit("import-progress", payload);
            }
        })
    })
    .await
    .map_err(|e| format!("Bulk import task error: {e}"))?
}

#[tauri::command]
pub fn library_cancel_import(cancel_state: State<'_, ImportCancelState>) {
    cancel_state.cancel();
}

#[tauri::command(async)]
pub async fn library_list_providers(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<ProviderRecord>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.list_providers())
        .await
        .map_err(|e| format!("List providers task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_set_provider_preferences(
    provider_id: String,
    enabled: bool,
    hidden: bool,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        svc.store
            .set_provider_preferences(&provider_id, enabled, hidden)
    })
    .await
    .map_err(|e| format!("Set provider preference task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_get_settings(
    state: State<'_, UndoManagerState>,
) -> Result<LibrarySettings, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.get_library_settings())
        .await
        .map_err(|e| format!("Get library settings task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_save_settings(
    settings: LibrarySettings,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || svc.store.save_library_settings(&settings))
        .await
        .map_err(|e| format!("Save library settings task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_browse_catalog(
    provider_id: Option<String>,
    collection_id: Option<String>,
    search: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<CatalogBrowseResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        browse_catalog_with_store(
            &svc.store,
            provider_id.as_deref(),
            collection_id.as_deref(),
            search.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Browse catalog task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_save_catalog_item(
    provider_id: String,
    item_id: String,
    collection_id: Option<String>,
    display_name: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<SavedIconOutcome, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        save_catalog_item_to_library(
            &svc.store,
            &provider_id,
            &item_id,
            collection_id,
            display_name,
        )
    })
    .await
    .map_err(|e| format!("Save catalog item task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_get_cache_stats(
    state: State<'_, UndoManagerState>,
) -> Result<CacheClearReport, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || get_disposable_cache_stats_with_store(&svc.store))
        .await
        .map_err(|e| format!("Cache stats task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_clear_disposable_cache(
    state: State<'_, UndoManagerState>,
) -> Result<CacheClearReport, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || clear_disposable_cache_with_store(&svc.store))
        .await
        .map_err(|e| format!("Clear cache task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_discover_legacy_icons(
    state: State<'_, UndoManagerState>,
) -> Result<LegacyDiscoveryReport, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || discover_legacy_icons_with_store(&svc.store))
        .await
        .map_err(|e| format!("Discover legacy icons task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_import_legacy_icons(
    file_paths: Option<Vec<String>>,
    state: State<'_, UndoManagerState>,
) -> Result<LegacyImportResult, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        import_legacy_icons_with_store(&svc.store, file_paths.as_deref())
    })
    .await
    .map_err(|e| format!("Import legacy icons task error: {e}"))?
}

#[tauri::command(async)]
pub async fn library_save_gallery_icon(
    url: String,
    name: String,
    attribution: Option<String>,
    collection_id: Option<String>,
    state: State<'_, UndoManagerState>,
) -> Result<SavedIconOutcome, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::commands::icon_library::ensure_online_providers_enabled(&svc.store)?;
        let policy = DownloadPolicy::upstream_github_catalog();
        let (ico_bytes, rgba, variant_count, max_dimension, preserved_original_ico) =
            download_remote_ico_bytes(&url, &policy)?;
        let preview_data_url = encode_png_data_url(&rgba)?;
        let clean_name = name.trim();
        let final_name = if clean_name.is_empty() {
            "Gallery Icon".to_string()
        } else {
            clean_name.to_string()
        };

        let _ = svc.store.ensure_provider_registered(
            "upstream-github-gallery",
            "Upstream GitHub Icon Gallery",
            "online",
            true,
            false,
            "Mixed (CC0-1.0 / Upstream Terms; Permission Pending)",
            Some("https://github.com/icon11-community/Folder11"),
        );

        svc.store.save_icon_to_library(SaveIconInput {
            display_name: final_name.clone(),
            ico_bytes,
            legacy_preserved_path: None,
            source_type: "online".to_string(),
            provider_id: "upstream-github-gallery".to_string(),
            source_sha256: None,
            original_filename: Some(format!("{final_name}.ico")),
            attribution: attribution.filter(|a| !a.trim().is_empty()),
            preview_data_url: Some(preview_data_url),
            variant_count,
            max_dimension,
            preserved_original_ico,
            source_format: if preserved_original_ico { "ico" } else { "png" }.to_string(),
            collection_id: collection_id.filter(|c| !c.trim().is_empty()),
            skip_if_duplicate: false,
            design_json: None,
        })
    })
    .await
    .map_err(|e| format!("Save gallery icon task error: {e}"))?
}
