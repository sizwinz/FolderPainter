use folderpainter_lib::commands::color_icons::{
    encode_multi_res_ico, encode_png_data_url, list_preset_colors, tint_windows_folder,
};
use folderpainter_lib::commands::context_menu::{
    build_manifest_with_config, provision_context_menu_files_with_pins,
};
use folderpainter_lib::commands::icon_designer::{DesignOptions, render_designed_icon_bytes};
use folderpainter_lib::commands::undo::{
    execute_tracked_apply_with_store, execute_tracked_restore_with_store,
};
use folderpainter_lib::storage::db::StorageStore;
use folderpainter_lib::storage::library::{ContextMenuConfig, LibraryQuery, SaveIconInput};
use folderpainter_lib::storage::paths::AppPaths;
use std::fs;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use tempfile::tempdir;

fn median_ms(samples: &mut [f64]) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    samples[samples.len() / 2]
}

#[test]
#[ignore = "Manual performance benchmark harness; run with cargo test --test perf_benchmark --release -- --ignored --nocapture"]
fn run_phase5_backend_benchmarks() {
    println!("=== FolderPainter Backend Performance Benchmark ===");

    // 1. StorageStore cold & warm open
    let tmp = tempdir().unwrap();
    let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
    let t0 = Instant::now();
    let store = StorageStore::open(paths.clone()).unwrap();
    let cold_open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    drop(store);

    let mut warm_opens = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let s = StorageStore::open(paths.clone()).unwrap();
        warm_opens.push(t.elapsed().as_secs_f64() * 1000.0);
        drop(s);
    }
    println!("StorageStore::open cold: {:.3} ms", cold_open_ms);
    println!(
        "StorageStore::open warm median (5 runs): {:.3} ms",
        median_ms(&mut warm_opens)
    );

    // 2. Large-library SQLite query (1,000 icons across 10 collections, 3 memberships each)
    let store = StorageStore::open(paths.clone()).unwrap();
    let mut col_ids = Vec::new();
    for c in 0..10 {
        let col = store
            .create_collection(&format!("Collection {c}"), Some("Bench"))
            .unwrap();
        col_ids.push(col.id);
    }

    // Encode base ICO once and mutate minimal pixel data per icon for distinct assets without paying 1000 ICO encodes in setup
    let seed_img = tint_windows_folder(200.0, 0.8, 0.5);
    let seed_ico = encode_multi_res_ico(&seed_img).unwrap();

    for i in 0..1000u32 {
        let mut ico_bytes = seed_ico.clone();
        // Tweak tail pixel bytes inside 64x64 BMP payload cleanly so sha256 differs without breaking header
        let len = ico_bytes.len();
        ico_bytes[len - 4] = (i & 0xFF) as u8;
        ico_bytes[len - 3] = ((i >> 8) & 0xFF) as u8;
        let col_idx = (i as usize) % col_ids.len();
        let saved = store
            .save_icon_to_library(SaveIconInput {
                display_name: format!("Bench Icon {i:04}"),
                ico_bytes,
                legacy_preserved_path: None,
                source_type: if i % 3 == 0 {
                    "designed".to_string()
                } else {
                    "imported".to_string()
                },
                provider_id: "local-library".to_string(),
                source_sha256: Some(format!("bench-src-{i:04}")),
                original_filename: Some(format!("icon_{i:04}.ico")),
                attribution: Some("Benchmark Fixture".to_string()),
                preview_data_url: None,
                variant_count: 4,
                max_dimension: 256,
                preserved_original_ico: true,
                source_format: "ico".to_string(),
                collection_id: Some(col_ids[col_idx].clone()),
                skip_if_duplicate: false,
                design_json: None,
            })
            .unwrap();
        let extra = [
            col_ids[(col_idx + 1) % col_ids.len()].clone(),
            col_ids[(col_idx + 2) % col_ids.len()].clone(),
        ];
        store
            .add_icons_to_collection(std::slice::from_ref(&saved.icon.id), &extra[0])
            .unwrap();
        store
            .add_icons_to_collection(&[saved.icon.id], &extra[1])
            .unwrap();
    }

    let mut full_query_samples = Vec::new();
    let mut returned_count = 0usize;
    for _ in 0..5 {
        let t = Instant::now();
        let rows = store.query_library_icons(&LibraryQuery::default()).unwrap();
        full_query_samples.push(t.elapsed().as_secs_f64() * 1000.0);
        returned_count = rows.len();
    }
    println!(
        "query_library_icons (1000 icons) median (5 runs, rows={}): {:.3} ms",
        returned_count,
        median_ms(&mut full_query_samples)
    );

    let mut search_samples = Vec::new();
    let search_q = LibraryQuery {
        search: Some("042".to_string()),
        ..Default::default()
    };
    for _ in 0..5 {
        let t = Instant::now();
        let _ = store.query_library_icons(&search_q).unwrap();
        search_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "query_library_icons search=\"042\" median (5 runs): {:.3} ms",
        median_ms(&mut search_samples)
    );

    // 3. Preset tinting (all 13 presets) & multi-res ICO encode
    let presets = list_preset_colors();
    let mut tint_samples = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        for p in &presets {
            let _ = tint_windows_folder(p.hue, p.saturation, p.lightness);
        }
        tint_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let tint_med = median_ms(&mut tint_samples);
    println!(
        "tint_windows_folder x{} presets median (5 runs): {:.3} ms ({:.3} ms/preset)",
        presets.len(),
        tint_med,
        tint_med / presets.len() as f64
    );

    let sample_rgba = tint_windows_folder(210.0, 0.85, 0.45);
    let mut ico_encode_samples = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let _ = encode_multi_res_ico(&sample_rgba).unwrap();
        ico_encode_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "encode_multi_res_ico (256->multi-res) median (5 runs): {:.3} ms",
        median_ms(&mut ico_encode_samples)
    );

    // 4. Designer 256x256 full render (tint + 256x256 cover + 256x256 sticker)
    let mut cover_img = tint_windows_folder(120.0, 0.7, 0.5);
    for (idx, chunk) in cover_img.as_mut().chunks_exact_mut(4).enumerate() {
        chunk[0] = (idx & 255) as u8;
        chunk[1] = ((idx >> 8) & 255) as u8;
        chunk[2] = 180;
        chunk[3] = 220;
    }
    let cover_url = encode_png_data_url(&cover_img).unwrap();
    let sticker_url = encode_png_data_url(&tint_windows_folder(30.0, 0.85, 0.55)).unwrap();

    let design_opts = DesignOptions {
        hue: 205.0,
        saturation: 0.8,
        lightness: 0.48,
        custom_cover_path: None,
        custom_cover_data_url: Some(cover_url),
        cover_fit_mode: Some("cover".to_string()),
        cover_scale: Some(1.1),
        cover_offset_x: Some(4.0),
        cover_offset_y: Some(-4.0),
        sticker_path: None,
        sticker_data_url: Some(sticker_url),
        sticker_scale: 0.45,
        sticker_offset_x: 12.0,
        sticker_offset_y: 8.0,
        sticker_opacity: 0.9,
        sticker_tint_hex: Some("#FFFFFF".to_string()),
        ..Default::default()
    };

    let mut designer_samples = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let _ = render_designed_icon_bytes(&design_opts).unwrap();
        designer_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "render_designed_icon_bytes (cover+sticker) median (5 runs): {:.3} ms",
        median_ms(&mut designer_samples)
    );

    // 5. Recursive apply & restore across 25 isolated temp directories
    let target_root = tmp.path().join("recursive_bench");
    fs::create_dir_all(&target_root).unwrap();
    for idx in 0..24 {
        fs::create_dir_all(target_root.join(format!("sub_{idx:02}"))).unwrap();
    }
    let test_ico_path = tmp.path().join("apply_test.ico");
    fs::write(&test_ico_path, &seed_ico).unwrap();
    let cancel = AtomicBool::new(false);

    let t_apply = Instant::now();
    let apply_res = execute_tracked_apply_with_store(
        &store,
        &target_root,
        test_ico_path.to_str().unwrap(),
        true,
        &cancel,
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    let apply_ms = t_apply.elapsed().as_secs_f64() * 1000.0;

    let t_restore = Instant::now();
    let restore_res = execute_tracked_restore_with_store(
        &store,
        &target_root,
        true,
        &cancel,
        |_| Ok(()),
        |_, _, _| {},
    )
    .unwrap();
    let restore_ms = t_restore.elapsed().as_secs_f64() * 1000.0;
    println!(
        "recursive_apply ({} dirs): {:.3} ms ({:.3} ms/dir)",
        apply_res.succeeded,
        apply_ms,
        apply_ms / apply_res.succeeded.max(1) as f64
    );
    println!(
        "recursive_restore ({} dirs): {:.3} ms ({:.3} ms/dir)",
        restore_res.succeeded,
        restore_ms,
        restore_ms / restore_res.succeeded.max(1) as f64
    );

    // 6. Context menu provisioning + manifest generation latency
    let menu_dir = tmp.path().join("menu_stage");
    let exe_stub = tmp.path().join("folderpainter.exe");
    fs::write(&exe_stub, b"stub").unwrap();
    let mut cfg = ContextMenuConfig::default();
    let t_menu = Instant::now();
    provision_context_menu_files_with_pins(&menu_dir, &exe_stub, None, "0.2.5", false, &[])
        .unwrap();
    let provision_ms = t_menu.elapsed().as_secs_f64() * 1000.0;
    cfg.menu_title = "FolderPainter".to_string();
    let t_manifest = Instant::now();
    let _ =
        build_manifest_with_config(&menu_dir, &exe_stub, None, "0.2.5", false, &cfg, &[]).unwrap();
    let manifest_ms = t_manifest.elapsed().as_secs_f64() * 1000.0;
    println!("context_menu provision (cold): {:.3} ms", provision_ms);
    println!("context_menu manifest build: {:.3} ms", manifest_ms);
}
