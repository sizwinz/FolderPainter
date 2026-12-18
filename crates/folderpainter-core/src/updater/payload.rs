//! Non-executing acquisition for future native releases. The installer boundary
//! receives immutable verified bytes, not a mutable path from the release feed.
use super::{
    AvailableUpdate, BundleKind, TAURI_UPDATE_PUBKEY_B64, validate_https_url, verified_comment,
};
use semver::Version;
use std::io::Read;
use std::time::Duration;

// v0.4.1 Windows artifacts were under 10 MiB. Reject rather than bypass the
// limit if future releases become materially larger, including chunked bodies.
const MAX_PAYLOAD: u64 = 96 * 1024 * 1024;

pub struct VerifiedUpdate {
    version: Version,
    kind: BundleKind,
    filename: String,
    bytes: Vec<u8>,
}

impl std::fmt::Debug for VerifiedUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VerifiedUpdate")
            .field("version", &self.version)
            .field("length", &self.bytes.len())
            .finish()
    }
}

impl VerifiedUpdate {
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn kind(&self) -> BundleKind {
        self.kind
    }
    pub fn signed_filename(&self) -> &str {
        &self.filename
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub(super) fn expected_filename(name: &str, version: &Version, kind: BundleKind) -> bool {
    let prefix = format!("FolderPainter_{version}_x64");
    let Some(rest) = name.strip_prefix(&prefix) else {
        return false;
    };
    match kind {
        BundleKind::Nsis => rest == "-setup.exe",
        BundleKind::Portable => rest == "-portable.zip",
        // These are the two published WiX locales in tauri.conf.json.
        BundleKind::Msi => matches!(rest, "_en-US.msi" | "_zh-CN.msi"),
    }
}

fn one_field<'a>(comment: &'a str, prefix: &str) -> Result<&'a str, String> {
    let mut found = comment
        .split('\t')
        .filter_map(|field| field.strip_prefix(prefix));
    match (found.next(), found.next()) {
        (Some(value), None) if !value.is_empty() => Ok(value),
        _ => Err(format!(
            "Update signature must contain exactly one {prefix} field."
        )),
    }
}

pub(super) fn verify_payload_body(
    reader: impl Read,
    update: &AvailableUpdate,
    kind: BundleKind,
    key: &str,
    limit: u64,
) -> Result<VerifiedUpdate, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed reading update artifact: {e}"))?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err("Empty or oversized update artifact.".into());
    }
    let comment = verified_comment(&bytes, &update.signature, key)?;
    let ver = super::parse_version(one_field(&comment, "version:")?)?;
    if ver != update.version {
        return Err("Signed artifact version does not match the announced update.".into());
    }
    let filename = one_field(&comment, "file:")?;
    if !expected_filename(filename, &ver, kind) {
        return Err("Signed artifact filename does not match the expected Windows bundle.".into());
    }
    Ok(VerifiedUpdate {
        version: ver,
        kind,
        filename: filename.to_owned(),
        bytes,
    })
}

/// Validate a staged release with the embedded public key, without trusting a
/// path, installing anything, or sharing a mutable file after verification.
pub fn verify_local_update(
    reader: impl Read,
    update: &AvailableUpdate,
    kind: BundleKind,
) -> Result<VerifiedUpdate, String> {
    verify_payload_body(reader, update, kind, TAURI_UPDATE_PUBKEY_B64, MAX_PAYLOAD)
}

/// Explicit caller action. No polling or installation, no caller-supplied key.
/// Use on a background worker, never the GPUI foreground thread.
pub fn download_verified_update(
    update: &AvailableUpdate,
    kind: BundleKind,
    offline_locked: bool,
) -> Result<VerifiedUpdate, String> {
    if offline_locked {
        return Err("Offline lock is enabled; refusing to download an update.".into());
    }
    let url = validate_https_url(&update.url)?;
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let response = agent
        .get(url.as_str())
        .call()
        .map_err(|e| format!("Unable to download update: {e}"))?;
    verify_local_update(response.into_body().into_reader(), update, kind)
}
