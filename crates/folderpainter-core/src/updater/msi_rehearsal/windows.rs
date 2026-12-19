//! Dedicated Windows x64 rehearsal process only. No registry edits, no shell,
//! no package supplied on a command line is ever executed directly.
use super::{Installed, UPGRADE_CODE, candidate};
use crate::updater::{BundleKind, VerifiedUpdate, evaluate_manifest_update, verify_local_update};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
};
use std::path::{Component, Path, Prefix};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
};
use windows::Win32::System::ApplicationInstallationAndServicing::*;
use windows::core::{PCWSTR, PWSTR, w};

type R<T> = Result<T, String>;
fn io(e: std::io::Error) -> String {
    format!("Local MSI rehearsal I/O: {e}")
}
fn ok(code: u32, op: &str) -> R<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{op} failed (Windows Installer {code})."))
    }
}
fn wide(s: &OsStr) -> R<Vec<u16>> {
    let mut v: Vec<_> = s.encode_wide().collect();
    if v.contains(&0) {
        return Err("NUL in Windows path or property.".into());
    }
    v.push(0);
    Ok(v)
}
struct Handle(MSIHANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: unique valid Windows Installer handle opened on this thread.
        unsafe {
            MsiCloseHandle(self.0);
        }
    }
}
fn handle(op: &str, f: impl FnOnce(*mut MSIHANDLE) -> u32) -> R<Handle> {
    let mut value = MSIHANDLE::default();
    ok(f(&mut value), op)?;
    if value.is_invalid() {
        return Err(format!("{op} returned an invalid handle."));
    }
    Ok(Handle(value))
}
fn string(op: &str, f: impl FnOnce(PWSTR, *mut u32) -> u32) -> R<String> {
    let mut buf = [0u16; 512];
    let mut n = buf.len() as u32;
    ok(f(PWSTR(buf.as_mut_ptr()), &mut n), op)?;
    if n as usize >= buf.len() {
        return Err(format!("Oversize {op}."));
    }
    String::from_utf16(&buf[..n as usize]).map_err(|_| format!("Invalid UTF-16 in {op}."))
}
fn installed() -> R<Installed> {
    let code = wide(OsStr::new(UPGRADE_CODE))?;
    let mut product = [0u16; 39];
    // SAFETY: documented 39-WCHAR buffer and NUL-terminated UpgradeCode.
    ok(
        unsafe {
            MsiEnumRelatedProductsW(PCWSTR(code.as_ptr()), None, 0, PWSTR(product.as_mut_ptr()))
        },
        "Find existing FolderPainter MSI (a fresh install is not allowed)",
    )?;
    let mut more = [0u16; 39];
    if unsafe { MsiEnumRelatedProductsW(PCWSTR(code.as_ptr()), None, 1, PWSTR(more.as_mut_ptr())) }
        != 259
    {
        return Err("Expected exactly one related FolderPainter MSI registration.".into());
    }
    let id = PCWSTR(product.as_ptr());
    if unsafe { MsiQueryProductStateW(id) } != INSTALLSTATE_DEFAULT {
        return Err("Related MSI must be installed, not merely advertised.".into());
    }
    let b = product
        .iter()
        .position(|&x| x == 0)
        .ok_or("Invalid product code.")?;
    let info = |key: PCWSTR| {
        string("Read installed product property", |buf, n| unsafe {
            MsiGetProductInfoW(id, key, Some(buf), Some(n))
        })
    };
    Ok(Installed {
        code: String::from_utf16(&product[..b]).map_err(|_| "Invalid product code.")?,
        version: info(w!("VersionString"))?,
        language: info(w!("Language"))?,
    })
}
fn rows(db: &Handle, query: &str, cap: usize) -> R<Vec<String>> {
    let query = wide(OsStr::new(query))?;
    // SAFETY: db/view/record are unique handles on one thread; SQL is static
    // and only reads metadata (never opens an install session or runs actions).
    let view = handle("Open MSI metadata view", |out| unsafe {
        MsiDatabaseOpenViewW(db.0, PCWSTR(query.as_ptr()), out)
    })?;
    ok(
        unsafe { MsiViewExecute(view.0, MSIHANDLE::default()) },
        "Read MSI metadata",
    )?;
    let mut values = Vec::new();
    loop {
        let mut rec = MSIHANDLE::default();
        let code = unsafe { MsiViewFetch(view.0, &mut rec) };
        if code == 259 {
            return Ok(values);
        }
        ok(code, "Fetch MSI metadata")?;
        let rec = Handle(rec);
        if values.len() >= cap {
            return Err("Unexpected number of MSI metadata records.".into());
        }
        values.push(string("MSI record", |buf, n| unsafe {
            MsiRecordGetStringW(rec.0, 1, Some(buf), Some(n))
        })?);
    }
}
fn package(path: PCWSTR) -> R<(Installed, String)> {
    // MSIDBOPEN_READONLY is the null pointer, not a filename.
    let db = handle("Open MSI read-only", |out| unsafe {
        MsiOpenDatabaseW(path, PCWSTR::null(), out)
    })?;
    let property = |key: &str| -> R<String> {
        rows(
            &db,
            &format!("SELECT `Value` FROM `Property` WHERE `Property`='{key}'"),
            1,
        )?
        .pop()
        .ok_or(format!("Missing MSI property {key}."))
    };
    let info = handle("Open summary", |out| unsafe {
        MsiGetSummaryInformationW(db.0, PCWSTR::null(), 0, out)
    })?;
    let mut typ = 0;
    let mut number = 0;
    let template = string("Read package platform", |buf, n| unsafe {
        MsiSummaryInfoGetPropertyW(info.0, 7, &mut typ, &mut number, None, Some(buf), Some(n))
    })?;
    if typ != 30
        || template.split(';').next() != Some("x64")
        || property("ProductName")? != "FolderPainter"
    {
        return Err("Expected a FolderPainter x64 Windows Installer package.".into());
    }
    ok(
        unsafe { MsiSummaryInfoGetPropertyW(info.0, 15, &mut typ, &mut number, None, None, None) },
        "Read MSI source flags",
    )?;
    let media = rows(&db, "SELECT `Cabinet` FROM `Media`", 128)?;
    if typ != 3
        || number & 2 == 0
        || media.is_empty()
        || media.iter().any(|c| !c.starts_with('#') || c.len() == 1)
    {
        return Err("Only self-contained MSI packages with embedded cabinets are accepted.".into());
    }
    for field in rows(&db, "SELECT `Attributes` FROM `File`", 65535)? {
        if !field.is_empty()
            && field
                .parse::<u32>()
                .map_err(|_| "Invalid MSI file flags.")?
                & 8192
                != 0
        {
            return Err("MSI contains external uncompressed source files.".into());
        }
    }
    if !rows(&db, "SELECT `UpgradeCode` FROM `Upgrade`", 64)?
        .iter()
        .any(|c| c.eq_ignore_ascii_case(UPGRADE_CODE))
        || rows(
            &db,
            "SELECT `Action` FROM `InstallExecuteSequence` WHERE `Action`='RemoveExistingProducts'",
            1,
        )?
        .is_empty()
    {
        return Err("MSI does not declare the expected major upgrade.".into());
    }
    let code = property("ProductCode")?;
    let id = uuid::Uuid::parse_str(&code).map_err(|_| "Invalid package product code.")?;
    if !code.eq_ignore_ascii_case(&id.braced().to_string()) {
        return Err("Invalid MSI product GUID format.".into());
    }
    Ok((
        Installed {
            code,
            version: property("ProductVersion")?,
            language: property("ProductLanguage")?,
        },
        property("UpgradeCode")?,
    ))
}
fn pin_directory(path: &Path) -> R<File> {
    let f = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(io)?;
    let m = f.metadata().map_err(io)?;
    if !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err("Staging requires non-reparse local directories.".into());
    }
    Ok(f)
}
fn lock_staged_bytes(path: &Path, expected: &[u8]) -> R<File> {
    // Re-read and compare bytes AFTER reopening without write/delete sharing;
    // hold that same handle and pinned parents through the install and postcheck.
    let mut locked = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(io)?;
    let m = locked.metadata().map_err(io)?;
    if !m.is_file()
        || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || m.len() != expected.len() as u64
    {
        return Err("Staged MSI changed.".into());
    }
    let mut h = Sha256::new();
    std::io::copy(&mut locked, &mut h).map_err(io)?;
    if h.finalize() != Sha256::digest(expected) {
        return Err("Staged MSI integrity mismatch.".into());
    }
    Ok(locked)
}

fn run_verified(verified: &VerifiedUpdate, before: &Installed) -> R<String> {
    // Never stage into the download source or use a name/extension from a URL.
    let base = dirs::data_local_dir().ok_or("Cannot find per-user LocalAppData.")?;
    if !base.is_absolute()
        || !matches!(base.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
    {
        return Err("Staging requires a local absolute drive path.".into());
    }
    let mut parents: Vec<_> = base.ancestors().collect();
    parents.reverse();
    let root = wide(parents[0].as_os_str())?;
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != 3 {
        return Err("Staging requires a fixed local drive.".into());
    }
    let _pins: Vec<_> = parents.iter().map(|p| pin_directory(p)).collect::<R<_>>()?;
    let dir = tempfile::Builder::new()
        .prefix("FolderPainter-msi-")
        .tempdir_in(base)
        .map_err(io)?;
    let _dir_pin = pin_directory(dir.path())?;
    let path = dir.path().join(verified.signed_filename());
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&path)
        .map_err(io)?;
    out.write_all(verified.as_bytes()).map_err(io)?;
    out.sync_all().map_err(io)?;
    drop(out);
    let _verified_lock = lock_staged_bytes(&path, verified.as_bytes())?;
    let path = wide(path.as_os_str())?;
    let ptr = PCWSTR(path.as_ptr());
    let (new, upgrade) = package(ptr)?;
    candidate(verified, before, &new, &upgrade)?;
    if &installed()? != before {
        return Err("Install registration changed during preflight.".into());
    }
    // Windows Installer may use the original media for maintenance/repair.
    // Once an actual installation is attempted, retain the verified source
    // inside this disposable VM, even on cancellation/reboot/failure.
    let retained = dir.keep();
    eprintln!(
        "Verified source retained for VM maintenance: {}",
        retained.display()
    );
    // Full native installer UI. No shell, manifest-supplied arguments,
    // silent install, forced reboot or cross-family fallback.
    let previous = unsafe { MsiSetInternalUI(INSTALLUILEVEL_FULL, None) };
    let code = unsafe { MsiInstallProductW(ptr, w!("REBOOT=ReallySuppress")) };
    unsafe { MsiSetInternalUI(previous, None) };
    if code == 3010 || code == 1641 {
        return Err(format!(
            "Installer requested a reboot (code {code}); do not retry. Verify the VM after restart. No pass recorded."
        ));
    }
    ok(code, "MSI installation (inspect VM before retrying)")?;
    let after = installed()?;
    if !after.code.eq_ignore_ascii_case(&new.code)
        || after.version != new.version
        || after.language != new.language
    {
        return Err("Installer returned success, but sole registered product does not match the signed candidate. Inspect the VM before retrying.".into());
    }
    Ok(format!(
        "Registered MSI {} → {} (language {}). Relaunch and verify profile/Explorer separately; rollback not tested.",
        before.version, after.version, after.language
    ))
}

/// For the explicitly opted-in, single-threaded rehearsal executable only.
/// No private key, runtime trust override, writes to profiles, or feed access.
pub fn install_staged_msi(manifest: &Path, source: &Path) -> R<String> {
    let before = installed()?;
    let mut json = String::new();
    File::open(manifest)
        .map_err(io)?
        .take(1_048_577)
        .read_to_string(&mut json)
        .map_err(io)?;
    if json.len() > 1_048_576 {
        return Err("Manifest exceeds 1 MiB.".into());
    }
    let k = BundleKind::Msi;
    let proposed = evaluate_manifest_update(&json, &before.version, "windows", "x86_64", Some(k))?
        .ok_or("No newer MSI for this installed product.")?;
    let signed = verify_local_update(File::open(source).map_err(io)?, &proposed, k)?;
    run_verified(&signed, &before)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_bytes_cannot_be_replaced_or_written_and_tamper_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.msi");
        std::fs::write(&path, b"original").unwrap();
        let guard = lock_staged_bytes(&path, b"original").unwrap();
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        assert!(std::fs::rename(&path, dir.path().join("renamed.msi")).is_err());
        drop(guard);
        std::fs::write(&path, b"modified").unwrap();
        assert!(lock_staged_bytes(&path, b"original").is_err());
    }
    #[test]
    fn non_msi_bytes_cannot_reach_the_installer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.msi");
        std::fs::write(&path, b"not an installer").unwrap();
        let path = wide(path.as_os_str()).unwrap();
        assert!(package(PCWSTR(path.as_ptr())).is_err());
    }
}
