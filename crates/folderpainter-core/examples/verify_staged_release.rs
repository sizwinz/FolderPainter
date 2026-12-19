//! Offline, read-only inventory and signature check for a Windows x64 cutover.
//! Run: `cargo run --locked -p folderpainter-core --example verify_staged_release -- 0.4.1 <stage-dir>`
//! Stage *only* latest.json, the NSIS EXE, both localized MSIs, the portable
//! ZIP and each payload's base64 minisign .sig. Use the release public key
//! already embedded in core. No URL is fetched, no payload is executed or
//! written. The generic legacy feed target must remain NSIS; today's updater
//! can route only one MSI language. An alternate MSI sidecar is verified
//! separately, not falsely reported as an automatically selected update.
use folderpainter_core::updater::{
    AvailableUpdate, BundleKind, evaluate_manifest_update, verify_local_update,
};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

type Check<T> = Result<T, String>;

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    url: String,
    signature: String,
}

// An explicit schema (rather than a JSON map) rejects duplicate target keys.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Platforms {
    #[serde(rename = "windows-x86_64")]
    legacy_nsis: Entry,
    #[serde(rename = "windows-x86_64-nsis")]
    nsis: Option<Entry>,
    #[serde(rename = "windows-x86_64-msi")]
    msi: Entry,
    #[serde(rename = "windows-x86_64-portable")]
    portable: Entry,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    platforms: Platforms,
    #[serde(rename = "notes")]
    _notes: Option<String>,
    #[serde(rename = "pub_date")]
    _pub_date: Option<String>,
}

struct Artifact {
    kind: BundleKind,
    filename: String,
    route: Option<AvailableUpdate>,
}

fn asset_url(version: &Version, name: &str) -> String {
    format!("https://github.com/sizwinz/FolderPainter/releases/download/v{version}/{name}")
}

fn plan(json: &str, current: &str) -> Check<(Version, Vec<Artifact>)> {
    let manifest: Manifest =
        serde_json::from_str(json).map_err(|e| format!("Invalid staging manifest: {e}"))?;
    let version =
        Version::parse(&manifest.version).map_err(|e| format!("Invalid candidate version: {e}"))?;
    let base = format!("FolderPainter_{version}_x64");
    let nsis = format!("{base}-setup.exe");
    let portable = format!("{base}-portable.zip");
    let languages = [format!("{base}_en-US.msi"), format!("{base}_zh-CN.msi")];
    let p = &manifest.platforms;
    if p.legacy_nsis.url != asset_url(&version, &nsis)
        || p.nsis.as_ref().is_some_and(|e| e != &p.legacy_nsis)
        || p.portable.url != asset_url(&version, &portable)
    {
        return Err("Unexpected NSIS or portable URL, or conflicting NSIS alias.".into());
    }
    if !languages
        .iter()
        .any(|f| p.msi.url == asset_url(&version, f))
    {
        return Err("MSI route must point to a release MSI for en-US or zh-CN.".into());
    }

    // Resolve through the real client logic, not just staging schema checks.
    let resolve = |kind| {
        evaluate_manifest_update(json, current, "windows", "x86_64", Some(kind))?
            .ok_or_else(|| "Candidate must be newer than the installed version.".to_string())
    };
    let msi_route = resolve(BundleKind::Msi)?;
    let mut artifacts = vec![
        Artifact {
            kind: BundleKind::Nsis,
            filename: nsis,
            route: Some(resolve(BundleKind::Nsis)?),
        },
        Artifact {
            kind: BundleKind::Portable,
            filename: portable,
            route: Some(resolve(BundleKind::Portable)?),
        },
    ];
    for filename in languages {
        let route = (msi_route.url == asset_url(&version, &filename)).then(|| msi_route.clone());
        artifacts.push(Artifact {
            kind: BundleKind::Msi,
            filename,
            route,
        });
    }
    Ok((version, artifacts))
}

fn ordinary(path: &Path, dir: bool) -> Check<()> {
    let md = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(windows)]
    let reparse = std::os::windows::fs::MetadataExt::file_attributes(&md) & 0x400 != 0;
    #[cfg(not(windows))]
    let reparse = false;
    if reparse || md.file_type().is_symlink() || (if dir { !md.is_dir() } else { !md.is_file() }) {
        return Err(format!(
            "Expected ordinary {}: {}",
            if dir { "directory" } else { "file" },
            path.display()
        ));
    }
    Ok(())
}

fn bounded_text(path: &Path, limit: u64) -> Check<String> {
    ordinary(path, false)?;
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_string(&mut text))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if text.len() as u64 > limit {
        return Err(format!("{} exceeds size limit.", path.display()));
    }
    Ok(text)
}

fn inventory(dir: &Path, artifacts: &[Artifact]) -> Check<()> {
    let mut expected = BTreeSet::from(["latest.json".to_string()]);
    for a in artifacts {
        expected.insert(a.filename.clone());
        expected.insert(format!("{}.sig", a.filename));
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid staging filename.")?;
        if !expected.remove(&name) {
            return Err(format!("Unexpected staging entry: {name}"));
        }
        ordinary(&entry.path(), false)?;
    }
    if !expected.is_empty() {
        return Err(format!(
            "Missing staging entries: {}",
            expected.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(())
}

fn run(current: &str, dir: &Path) -> Check<Vec<String>> {
    ordinary(dir, true)?;
    let (version, artifacts) = plan(&bounded_text(&dir.join("latest.json"), 1_048_576)?, current)?;
    inventory(dir, &artifacts)?;
    let mut receipts = Vec::new();
    for a in artifacts {
        let sig = bounded_text(&dir.join(format!("{}.sig", a.filename)), 8192)?;
        let signature = sig.trim();
        let route = a
            .route
            .as_ref()
            .map_or("sidecar only; not routed by this feed", |u| {
                u.target.as_str()
            });
        if a.route
            .as_ref()
            .is_some_and(|u| u.signature.trim() != signature)
        {
            return Err(format!("Manifest and .sig differ for {}", a.filename));
        }
        let update = AvailableUpdate {
            version: version.clone(),
            target: route.to_string(),
            url: asset_url(&version, &a.filename),
            signature: signature.to_string(),
            notes: None,
            pub_date: None,
        };
        let file = fs::File::open(dir.join(&a.filename)).map_err(|e| e.to_string())?;
        let verified = verify_local_update(file, &update, a.kind)
            .map_err(|e| format!("{}: {e}", a.filename))?;
        if verified.signed_filename() != a.filename {
            return Err(format!("Signed filename mismatch: {}", a.filename));
        }
        receipts.push(format!(
            "{:x}  {}  [{route}]",
            Sha256::digest(verified.as_bytes()),
            a.filename
        ));
    }
    Ok(receipts)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [current, path] = args.as_slice() else {
        eprintln!("Usage: verify_staged_release <installed-version> <stage-dir>");
        return ExitCode::FAILURE;
    };
    match current
        .to_str()
        .ok_or_else(|| "Invalid current version.".to_string())
        .and_then(|s| run(s, &PathBuf::from(path)))
    {
        Ok(rows) => {
            for row in rows {
                println!("{row}");
            }
            println!("Local signatures and SHA-256 only. No download, installation, or release.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Preflight failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    const VERSION: &str = "0.5.0";
    fn entry(suffix: &str) -> Value {
        json!({"url":format!("https://github.com/sizwinz/FolderPainter/releases/download/v{VERSION}/FolderPainter_{VERSION}_x64{suffix}"),"signature":"not-a-production-signature"})
    }
    fn manifest() -> Value {
        json!({"version":VERSION,"platforms":{
            "windows-x86_64":entry("-setup.exe"),"windows-x86_64-msi":entry("_en-US.msi"),
            "windows-x86_64-portable":entry("-portable.zip")}})
    }
    fn layout(value: &Value) -> Check<Vec<Artifact>> {
        plan(&value.to_string(), "0.4.1").map(|(_, a)| a)
    }
    fn stage(dir: &Path) {
        let manifest = manifest();
        fs::write(dir.join("latest.json"), manifest.to_string()).unwrap();
        for row in layout(&manifest).unwrap() {
            fs::write(dir.join(&row.filename), b"fixture payload").unwrap();
            fs::write(
                dir.join(format!("{}.sig", row.filename)),
                b"not-a-production-signature\r\n",
            )
            .unwrap();
        }
    }
    #[test]
    fn keeps_stock_nsis_generic_and_classifies_the_second_msi_honestly() {
        for (chosen, other) in [("_en-US.msi", "_zh-CN.msi"), ("_zh-CN.msi", "_en-US.msi")] {
            let mut m = manifest();
            m["platforms"]["windows-x86_64-msi"] = entry(chosen);
            let rows = layout(&m).unwrap();
            assert_eq!(rows.len(), 4);
            assert!(rows.iter().any(|a| a.filename.ends_with(chosen)
                && a.route.as_ref().unwrap().target == "windows-x86_64-msi"));
            assert!(
                rows.iter()
                    .any(|a| a.filename.ends_with(other) && a.route.is_none())
            );
            assert!(rows.iter().any(|a| {
                a.route
                    .as_ref()
                    .is_some_and(|u| u.target == "windows-x86_64")
                    && a.kind == BundleKind::Nsis
            }));
        }
    }
    #[test]
    fn an_nsis_alias_must_match_in_both_url_and_signature() {
        let mut m = manifest();
        m["platforms"]["windows-x86_64-nsis"] = entry("-setup.exe");
        assert!(layout(&m).is_ok());
        m["platforms"]["windows-x86_64-nsis"]["signature"] = json!("different");
        assert!(layout(&m).is_err());
        m["platforms"]["windows-x86_64"] = entry("_en-US.msi");
        assert!(layout(&m).is_err());
    }
    #[test]
    fn rejects_unknown_or_duplicate_targets_and_missing_portable_or_msi() {
        let mut m = manifest();
        m["platforms"]["windows-x86_64-msi-zh-CN"] = entry("_zh-CN.msi");
        assert!(layout(&m).is_err());
        let duplicate = format!(r#""platforms":{{"windows-x86_64":{},"#, entry("-setup.exe"));
        let dup = manifest()
            .to_string()
            .replace(r#""platforms":{"#, &duplicate);
        assert!(
            plan(&dup, "0.4.1")
                .err()
                .expect("duplicate field")
                .contains("duplicate field")
        );
        for k in [
            "windows-x86_64-msi",
            "windows-x86_64-portable",
            "windows-x86_64",
        ] {
            let mut m = manifest();
            m["platforms"].as_object_mut().unwrap().remove(k);
            assert!(layout(&m).is_err());
        }
    }
    #[test]
    fn rejects_wrong_tag_host_filename_and_non_upgrades() {
        let mut m = manifest();
        let orig = m["platforms"]["windows-x86_64-msi"]["url"]
            .as_str()
            .unwrap()
            .to_owned();
        for url in [
            orig.replace("github.com", "example.com"),
            orig.replace("/v0.5.0/", "/v0.4.9/"),
            orig.replace("en-US", "xx-XX"),
            format!("{orig}?redirect=x"),
        ] {
            m["platforms"]["windows-x86_64-msi"]["url"] = json!(url);
            assert!(layout(&m).is_err());
        }
        for current in [VERSION, "1.0.0"] {
            assert!(plan(&manifest().to_string(), current).is_err());
        }
    }
    #[test]
    fn rejects_missing_or_extra_entries_before_opening_payloads() {
        let tmp = tempfile::tempdir().unwrap();
        stage(tmp.path());
        fs::write(tmp.path().join("unknown.exe"), b"").unwrap();
        assert!(
            run("0.4.1", tmp.path())
                .unwrap_err()
                .contains("Unexpected staging entry")
        );
        fs::remove_file(tmp.path().join("unknown.exe")).unwrap();
        fs::remove_file(tmp.path().join("FolderPainter_0.5.0_x64_zh-CN.msi.sig")).unwrap();
        assert!(
            run("0.4.1", tmp.path())
                .unwrap_err()
                .contains("Missing staging entries")
        );
    }
    #[test]
    fn requires_equal_sidecars_and_real_production_signatures() {
        let tmp = tempfile::tempdir().unwrap();
        stage(tmp.path());
        assert!(run("0.4.1", tmp.path()).unwrap_err().contains("signature"));
        fs::write(
            tmp.path().join("FolderPainter_0.5.0_x64-setup.exe.sig"),
            b"other",
        )
        .unwrap();
        assert!(
            run("0.4.1", tmp.path())
                .unwrap_err()
                .contains("Manifest and .sig differ")
        );
    }
    #[cfg(unix)]
    #[test]
    fn refuses_to_follow_staged_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        stage(tmp.path());
        let name = tmp.path().join("FolderPainter_0.5.0_x64-setup.exe");
        fs::remove_file(&name).unwrap();
        std::os::unix::fs::symlink(tmp.path().join("latest.json"), name).unwrap();
        assert!(
            run("0.4.1", tmp.path())
                .unwrap_err()
                .contains("Expected ordinary")
        );
    }
}
