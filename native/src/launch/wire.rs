//! One bounded, versioned Windows pipe message = exactly one GUI action.
//! No parsing argv, JSON, or CLI commands on the receiving side.

use super::{Intent, validate_path_syntax};
use std::path::{Path, PathBuf};

const HEADER: &[u8; 4] = b"FPL1";
pub(super) const MAX_FRAME: usize = 5 + 3 * 32_767;

pub(super) fn encode(intent: &Intent) -> Result<Vec<u8>, String> {
    let (kind, path): (u8, Option<&Path>) = match intent {
        Intent::Focus => (0, None),
        Intent::SelectFolder(p) => (1, Some(p)),
        Intent::ReviewDirectory(None) => (2, None),
        Intent::ReviewDirectory(Some(p)) => (3, Some(p)),
        Intent::ReviewIcon(p) => (4, Some(p)),
    };
    let mut bytes = HEADER.to_vec();
    bytes.push(kind);
    if let Some(path) = path {
        validate_path_syntax(path)?;
        bytes.extend_from_slice(path.to_str().ok_or("Invalid launch path.")?.as_bytes());
    }
    Ok(bytes)
}

pub(super) fn decode(frame: &[u8]) -> Result<Intent, String> {
    if frame.len() > MAX_FRAME {
        return Err("Oversized launch request.".into());
    }
    let (&kind, payload) = frame
        .strip_prefix(HEADER)
        .and_then(|b| b.split_first())
        .ok_or("Invalid launch request header.")?;
    let path = || -> Result<PathBuf, String> {
        let p = PathBuf::from(std::str::from_utf8(payload).map_err(|_| "Invalid launch path.")?);
        validate_path_syntax(&p)?;
        Ok(p)
    };
    match kind {
        0 if payload.is_empty() => Ok(Intent::Focus),
        1 => Ok(Intent::SelectFolder(path()?)),
        2 if payload.is_empty() => Ok(Intent::ReviewDirectory(None)),
        3 => Ok(Intent::ReviewDirectory(Some(path()?))),
        4 => Ok(Intent::ReviewIcon(path()?)),
        _ => Err("Unsupported launch request.".into()),
    }
}

pub(super) fn profile_hash(identity: &str, root: &Path) -> Result<String, String> {
    use folderpainter_core::storage::{db::canonical_folder_key, library::sha256_hex};
    if !root.is_absolute() {
        return Err("Expected an absolute profile directory.".into());
    }
    let key = canonical_folder_key(root.to_str().ok_or("Invalid profile directory.")?);
    Ok(sha256_hex(format!("{identity}\0{key}").as_bytes()))
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct Owner {
    pub(super) sid: String,
    pub(super) session: u32,
    pub(super) elevation: u32,
    pub(super) image: Vec<u16>,
}

impl Owner {
    pub(super) fn accepts(&self, peer: &Self) -> bool {
        !self.sid.is_empty() && !self.image.is_empty() && self == peer
    }
}

/// Reject malformed, oversized and unsupported frames before queueing.
/// A full or disconnected queue cannot produce a successful acknowledgement.
pub(super) fn enqueue(bytes: &[u8], out: &std::sync::mpsc::SyncSender<Intent>) -> bool {
    decode(bytes).is_ok_and(|intent| out.try_send(intent).is_ok())
}
