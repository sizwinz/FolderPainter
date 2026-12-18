//! Offline preflight for disposable Windows release rehearsals. Never installs,
//! accesses a profile, or writes the verified bundle to disk.
use folderpainter_core::updater::{BundleKind, evaluate_manifest_update, verify_local_update};
use std::{env, fs::File, io::Read, path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [bundle, current, manifest, artifact] = args.as_slice() else {
        return Err("Usage: verify_native_update <nsis|msi|portable> <installed-version> <latest.json> <artifact>".into());
    };
    let kind = match bundle.to_str() {
        Some("nsis") => BundleKind::Nsis,
        Some("msi") => BundleKind::Msi,
        Some("portable") => BundleKind::Portable,
        _ => return Err("Unknown bundle type.".into()),
    };
    let open =
        |p| File::open(PathBuf::from(p)).map_err(|e| format!("Cannot open release fixture: {e}"));
    let mut json = String::new();
    open(manifest)?
        .take(1_048_577)
        .read_to_string(&mut json)
        .map_err(|e| format!("Cannot read release manifest: {e}"))?;
    if json.len() > 1_048_576 {
        return Err("Manifest exceeds 1 MiB.".into());
    }
    let current = current.to_str().ok_or("Invalid current version.")?;
    let update = evaluate_manifest_update(&json, current, "windows", "x86_64", Some(kind))?
        .ok_or("No newer release in manifest.")?;
    let verified = verify_local_update(open(artifact)?, &update, kind)?;
    println!(
        "Verified {} ({} bytes) for {}. No installation was performed.",
        verified.version(),
        verified.as_bytes().len(),
        kind.suffix()
    );
    Ok(())
}
