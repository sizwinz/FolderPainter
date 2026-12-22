//! Read-only update manifest parsing and Minisign signature verification
//! matching `tauri-plugin-updater` v2 (`latest.json` + Ed25519 minisign).
//! Does not mutate the production update feed or install binaries.

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
pub use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read as _;
use std::time::Duration;
use url::Url;

const MAX_MANIFEST_BYTES: u64 = 1_048_576;

pub const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://github.com/sizwinz/FolderPainter/releases/latest/download/latest.json";

pub const TAURI_UPDATE_PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDIzRDVCNzYzNjZCRTUyRUEKUldUcVVyNW1ZN2ZWSTFTMmxqTUtFdGl3R1VCamJJYTd4YXR5Z21JZi96a0ZBWk04ZjFPbVJkWFcK";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleKind {
    Nsis,
    Msi,
    Portable,
}

impl BundleKind {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Nsis => "nsis",
            Self::Msi => "msi",
            Self::Portable => "portable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePlatform {
    pub url: String,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    #[serde(alias = "name")]
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub platforms: Option<HashMap<String, UpdatePlatform>>,
    pub url: Option<String>,
    pub signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: Version,
    pub target: String,
    pub url: String,
    pub signature: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
}

fn parse_version(raw: &str) -> Result<Version, String> {
    let trimmed = raw.trim();
    let normalized = trimmed.strip_prefix('v').unwrap_or(trimmed);
    Version::parse(normalized).map_err(|e| format!("Invalid update version '{raw}': {e}"))
}

fn validate_https_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|e| format!("Invalid update URL '{raw}': {e}"))?;
    if url.scheme() != "https" {
        return Err(format!("Update URL must use HTTPS: {raw}"));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(format!("Update URL is missing a host: {raw}"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!("Update URL must not contain credentials: {raw}"));
    }
    Ok(url)
}

fn decode_b64_utf8(encoded: &str, label: &str) -> Result<String, String> {
    let compact: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(compact.as_bytes())
        .map_err(|e| format!("Invalid base64 {label}: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in {label}: {e}"))
}

fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

fn verify_signed_version(
    trusted_comment: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), String> {
    let Some(signed) = signed_version(trusted_comment) else {
        return if require_signed_version {
            Err("Update signature is missing a signed version in its trusted comment.".into())
        } else {
            Ok(())
        };
    };
    let matches = match (parse_version(signed), parse_version(announced_version)) {
        (Ok(signed_v), Ok(announced_v)) => signed_v == announced_v,
        _ => signed == announced_version,
    };
    if matches {
        Ok(())
    } else {
        Err(format!(
            "Update signature version mismatch (signed '{signed}', announced '{announced_version}')."
        ))
    }
}

fn resolve_platform(
    manifest: &UpdateManifest,
    os: &str,
    arch: &str,
    bundle: Option<BundleKind>,
) -> Result<(String, String, String), String> {
    let candidates = match bundle {
        // Never fall back from Portable or MSI to the default NSIS installer URL.
        Some(BundleKind::Portable) => vec![format!("{os}-{arch}-portable")],
        Some(BundleKind::Msi) => vec![format!("{os}-{arch}-msi")],
        Some(kind) => vec![
            format!("{os}-{arch}-{}", kind.suffix()),
            format!("{os}-{arch}"),
        ],
        None => vec![format!("{os}-{arch}")],
    };
    if let Some(platforms) = &manifest.platforms {
        for key in &candidates {
            if let Some(entry) = platforms.get(key) {
                validate_https_url(&entry.url)?;
                if entry.signature.trim().is_empty() {
                    return Err(format!("Update target '{key}' is missing a signature."));
                }
                return Ok((key.clone(), entry.url.clone(), entry.signature.clone()));
            }
        }
        return Err(format!(
            "No matching update artifact found for targets: {}",
            candidates.join(", ")
        ));
    }
    if let (Some(url), Some(signature)) = (&manifest.url, &manifest.signature) {
        if matches!(bundle, Some(BundleKind::Portable)) {
            return Err("Portable updates require an explicit portable platform entry.".into());
        }
        validate_https_url(url)?;
        if signature.trim().is_empty() {
            return Err("Update manifest is missing a signature.".into());
        }
        return Ok((format!("{os}-{arch}"), url.clone(), signature.clone()));
    }
    Err("Update manifest does not contain any platform artifacts.".into())
}

pub fn parse_manifest(json: &str) -> Result<UpdateManifest, String> {
    let manifest: UpdateManifest =
        serde_json::from_str(json).map_err(|e| format!("Invalid update manifest JSON: {e}"))?;
    parse_version(&manifest.version)?;
    if let Some(platforms) = &manifest.platforms {
        for (target, entry) in platforms {
            validate_https_url(&entry.url)
                .map_err(|e| format!("Invalid platform '{target}': {e}"))?;
            if entry.signature.trim().is_empty() {
                return Err(format!("Platform '{target}' is missing a signature."));
            }
        }
    }
    if let Some(url) = &manifest.url {
        validate_https_url(url)?;
    }
    Ok(manifest)
}

pub fn evaluate_manifest_update(
    manifest_json: &str,
    current_version: &str,
    os: &str,
    arch: &str,
    bundle: Option<BundleKind>,
) -> Result<Option<AvailableUpdate>, String> {
    let current = parse_version(current_version)?;
    let manifest = parse_manifest(manifest_json)?;
    let remote = parse_version(&manifest.version)?;
    // An unchanged release need not carry an artifact for this bundle (the
    // legacy stable feed has no portable entry). SemVer build metadata alone
    // does not make one release newer.
    if !remote.cmp_precedence(&current).is_gt() {
        return Ok(None);
    }
    let (target, url, signature) = resolve_platform(&manifest, os, arch, bundle)?;
    Ok(Some(AvailableUpdate {
        version: remote,
        target,
        url,
        signature,
        notes: manifest.notes,
        pub_date: manifest.pub_date,
    }))
}

pub fn verify_update_signature(
    data: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), String> {
    let trusted_comment = verified_comment(data, signature_b64, pubkey_b64)?;
    verify_signed_version(&trusted_comment, announced_version, require_signed_version)
}

fn verified_comment(data: &[u8], signature_b64: &str, pubkey_b64: &str) -> Result<String, String> {
    let pubkey_text = decode_b64_utf8(pubkey_b64, "update public key")?;
    let public_key =
        PublicKey::decode(&pubkey_text).map_err(|e| format!("Invalid update public key: {e}"))?;
    let signature_text = decode_b64_utf8(signature_b64, "update signature")?;
    let signature =
        Signature::decode(&signature_text).map_err(|e| format!("Invalid update signature: {e}"))?;
    // Allow legacy Ed25519 signatures for compatibility with Tauri CLI artifacts,
    // matching tauri-plugin-updater v2.
    public_key
        .verify(data, &signature, true)
        .map_err(|e| format!("Update signature verification failed: {e}"))?;
    // Only read the trusted comment after minisign global signature verification passes.
    Ok(signature.trusted_comment().to_owned())
}

pub fn fetch_update_manifest(endpoint: &str, offline_locked: bool) -> Result<String, String> {
    if offline_locked {
        return Err("Offline lock is enabled; refusing to check for updates.".into());
    }
    let url = validate_https_url(endpoint)?;
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent();
    let response = agent
        .get(url.as_str())
        .call()
        .map_err(|e| format!("Unable to reach update endpoint: {e}"))?;
    let mut body = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("Failed reading update manifest: {e}"))?;
    if body.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("Update manifest exceeds maximum allowed size.".into());
    }
    String::from_utf8(body).map_err(|e| format!("Update manifest is not valid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    pub(super) fn make_keypair_and_sig(
        data: &[u8],
        trusted_comment: &str,
        seed_byte: u8,
    ) -> (String, String) {
        let mut seed = [seed_byte; 32];
        if seed_byte == 0 {
            let _ = SystemRandom::new();
            seed[0] = 7;
        }
        let kp = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let mut key_id = [0u8; 8];
        key_id.copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, seed_byte]);

        let mut pub_bin = Vec::with_capacity(42);
        pub_bin.extend_from_slice(b"Ed");
        pub_bin.extend_from_slice(&key_id);
        pub_bin.extend_from_slice(kp.public_key().as_ref());
        let pub_text = format!(
            "untrusted comment: test minisign public key\n{}\n",
            base64::engine::general_purpose::STANDARD.encode(&pub_bin)
        );
        let pub_b64 = base64::engine::general_purpose::STANDARD.encode(pub_text.as_bytes());

        let sig = kp.sign(data);
        let mut sig_bin = Vec::with_capacity(74);
        sig_bin.extend_from_slice(b"Ed");
        sig_bin.extend_from_slice(&key_id);
        sig_bin.extend_from_slice(sig.as_ref());
        let global_msg = [sig.as_ref(), trusted_comment.as_bytes()].concat();
        let global_sig = kp.sign(&global_msg);
        let sig_text = format!(
            "untrusted comment: signature from test key\n{}\ntrusted comment: {trusted_comment}\n{}\n",
            base64::engine::general_purpose::STANDARD.encode(&sig_bin),
            base64::engine::general_purpose::STANDARD.encode(global_sig.as_ref()),
        );
        let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig_text.as_bytes());
        (pub_b64, sig_b64)
    }

    #[test]
    fn production_constants_match_tauri_conf() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../../src-tauri/tauri.conf.json")).unwrap();
        let updater = &conf["plugins"]["updater"];
        assert_eq!(updater["pubkey"].as_str(), Some(TAURI_UPDATE_PUBKEY_B64));
        assert_eq!(
            updater["endpoints"][0].as_str(),
            Some(DEFAULT_UPDATE_ENDPOINT)
        );
    }

    #[test]
    fn target_lookup_supports_legacy_fallbacks_and_blocks_portable_installer_fallback() {
        let manifest = r#"{
            "version": "v0.5.0",
            "notes": "GPUI cutover test fixture",
            "pub_date": "2026-12-20T00:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://github.com/sizwinz/FolderPainter/releases/download/v0.5.0/FolderPainter_0.5.0_x64-setup.exe",
                    "signature": "sig-default"
                },
                "windows-x86_64-msi": {
                    "url": "https://github.com/sizwinz/FolderPainter/releases/download/v0.5.0/FolderPainter_0.5.0_x64_en-US.msi",
                    "signature": "sig-msi"
                }
            }
        }"#;
        let nsis = evaluate_manifest_update(
            manifest,
            "0.4.1",
            "windows",
            "x86_64",
            Some(BundleKind::Nsis),
        )
        .unwrap()
        .unwrap();
        assert_eq!(nsis.target, "windows-x86_64");
        assert_eq!(nsis.version, Version::new(0, 5, 0));

        let msi = evaluate_manifest_update(
            manifest,
            "0.4.1",
            "windows",
            "x86_64",
            Some(BundleKind::Msi),
        )
        .unwrap()
        .unwrap();
        assert_eq!(msi.target, "windows-x86_64-msi");

        // Portable must NOT silently fall back to an installer URL.
        assert!(
            evaluate_manifest_update(
                manifest,
                "0.4.1",
                "windows",
                "x86_64",
                Some(BundleKind::Portable)
            )
            .is_err()
        );

        // MSI must NOT silently fall back to the default NSIS installer URL.
        let nsis_only = manifest.replace("windows-x86_64-msi", "windows-x86_64-other");
        assert!(
            evaluate_manifest_update(
                &nsis_only,
                "0.4.1",
                "windows",
                "x86_64",
                Some(BundleKind::Msi)
            )
            .is_err()
        );

        // Same or older remote version returns Ok(None), never a downgrade.
        assert_eq!(
            evaluate_manifest_update(
                manifest,
                "0.5.0",
                "windows",
                "x86_64",
                Some(BundleKind::Nsis)
            )
            .unwrap(),
            None
        );
        assert_eq!(
            evaluate_manifest_update(
                manifest,
                "0.6.0",
                "windows",
                "x86_64",
                Some(BundleKind::Nsis)
            )
            .unwrap(),
            None
        );

        // Non-HTTPS download URL must be rejected.
        let insecure = manifest.replace("https://", "http://");
        assert!(
            evaluate_manifest_update(
                &insecure,
                "0.4.1",
                "windows",
                "x86_64",
                Some(BundleKind::Nsis)
            )
            .is_err()
        );
    }

    #[test]
    fn verifies_minisign_signature_and_signed_version_binding() {
        let payload = b"folderpainter-synthetic-release-binary";
        let (pub_b64, sig_b64) = make_keypair_and_sig(
            payload,
            "timestamp:1700000000\tfile:FolderPainter.exe\tversion:0.5.0",
            0x42,
        );
        assert!(verify_update_signature(payload, &sig_b64, &pub_b64, "0.5.0", true).is_ok());
        assert!(verify_update_signature(payload, &sig_b64, &pub_b64, "v0.5.0", true).is_ok());

        // Tampered payload fails.
        assert!(verify_update_signature(b"tampered", &sig_b64, &pub_b64, "0.5.0", true).is_err());
        // Wrong key fails.
        let (other_pub, _) = make_keypair_and_sig(payload, "timestamp:1", 0x99);
        assert!(verify_update_signature(payload, &sig_b64, &other_pub, "0.5.0", true).is_err());
        // Announced version mismatch (rollback/version swap) fails.
        assert!(verify_update_signature(payload, &sig_b64, &pub_b64, "0.6.0", true).is_err());

        // Missing version in trusted comment rejected when require_signed_version=true.
        let (no_ver_pub, no_ver_sig) = make_keypair_and_sig(
            payload,
            "timestamp:1700000000\tfile:FolderPainter.exe",
            0x42,
        );
        assert!(verify_update_signature(payload, &no_ver_sig, &no_ver_pub, "0.5.0", true).is_err());
        assert!(verify_update_signature(payload, &no_ver_sig, &no_ver_pub, "0.5.0", false).is_ok());

        // Production pubkey in tauri.conf.json decodes cleanly.
        let raw_pub = base64::engine::general_purpose::STANDARD
            .decode(TAURI_UPDATE_PUBKEY_B64)
            .unwrap();
        let pub_text = std::str::from_utf8(&raw_pub).unwrap();
        assert!(minisign_verify::PublicKey::decode(pub_text).is_ok());
    }

    #[test]
    fn offline_lock_and_non_https_endpoints_are_refused() {
        assert!(fetch_update_manifest(DEFAULT_UPDATE_ENDPOINT, true).is_err());
        assert!(fetch_update_manifest("http://example.com/latest.json", false).is_err());
    }
}

mod install_kind;
pub use install_kind::{
    InstallChannel, MSI_UPGRADE_CODE, MsiLanguage, classify_install_channel, detect_install_channel,
};

mod payload;
pub use payload::{VerifiedUpdate, download_verified_update, verify_local_update};

#[cfg(test)]
mod payload_tests;

#[cfg(all(
    feature = "msi-rehearsal",
    any(test, all(windows, target_arch = "x86_64"))
))]
pub mod msi_rehearsal;
