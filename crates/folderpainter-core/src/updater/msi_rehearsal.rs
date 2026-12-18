//! Policy for an explicit, offline MSI→MSI disposable-machine rehearsal.
//! Not linked into the shipping updater by default.
use super::{BundleKind, VerifiedUpdate};
use semver::Version;

#[derive(Debug, PartialEq, Eq)]
struct Installed {
    code: String,
    version: String,
    language: String,
}

const UPGRADE_CODE: &str = "{DFB90A72-8879-5CF7-9972-9B28E88C46CA}";

fn msi_version(value: &str) -> Result<Version, String> {
    // Windows Installer compares only the first three numeric fields.
    let v = Version::parse(value).map_err(|_| "Invalid MSI version.")?;
    if !v.pre.is_empty() || !v.build.is_empty() || v.major > 255 || v.minor > 255 || v.patch > 65535
    {
        return Err("Unsupported MSI version; expected major.minor.build.".into());
    }
    Ok(v)
}

fn candidate(
    signed: &VerifiedUpdate,
    old: &Installed,
    new: &Installed,
    upgrade: &str,
) -> Result<(), String> {
    let locale = match old.language.as_str() {
        "1033" => "en-US",
        "2052" => "zh-CN",
        _ => return Err("Unsupported installed MSI language.".into()),
    };
    let sv = signed.version();
    if signed.kind() != BundleKind::Msi
        || signed.signed_filename() != format!("FolderPainter_{sv}_x64_{locale}.msi")
        || !upgrade.eq_ignore_ascii_case(UPGRADE_CODE)
        || new.language != old.language
        || old.code.eq_ignore_ascii_case(&new.code)
        || msi_version(&new.version)? != *sv
        || msi_version(&old.version)? >= *sv
    {
        return Err("Refusing MSI family, language, product identity or version mismatch.".into());
    }
    Ok(())
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows;
#[cfg(all(windows, target_arch = "x86_64"))]
pub use windows::install_staged_msi;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::{
        AvailableUpdate, payload::verify_payload_body, tests::make_keypair_and_sig,
    };
    fn signed(kind: BundleKind, filename: &str) -> VerifiedUpdate {
        let (key, signature) =
            make_keypair_and_sig(b"fixture", &format!("file:{filename}\tversion:0.5.0"), 65);
        let proposed = AvailableUpdate {
            version: Version::new(0, 5, 0),
            signature,
            target: "windows-x86_64-msi".into(),
            url: "https://example.com/test.msi".into(),
            notes: None,
            pub_date: None,
        };
        verify_payload_body(&b"fixture"[..], &proposed, kind, &key, 40).unwrap()
    }
    fn product(code: &str, version: &str, language: &str) -> Installed {
        Installed {
            code: code.into(),
            version: version.into(),
            language: language.into(),
        }
    }
    #[test]
    fn only_newer_same_family_same_locale_major_upgrades() {
        let v = signed(BundleKind::Msi, "FolderPainter_0.5.0_x64_en-US.msi");
        let old = product("a", "0.4.1", "1033");
        let new = product("b", "0.5.0", "1033");
        assert!(candidate(&v, &old, &new, UPGRADE_CODE).is_ok());
        for bad in [
            product("a", "0.5.0", "1033"),
            product("b", "0.5.0", "2052"),
            product("b", "0.6.0", "1033"),
            product("b", "0.5.0.1", "1033"),
        ] {
            assert!(candidate(&v, &old, &bad, UPGRADE_CODE).is_err());
        }
        assert!(candidate(&v, &product("a", "0.6.0", "1033"), &new, UPGRADE_CODE).is_err());
        assert!(candidate(&v, &old, &new, "other").is_err());
        assert!(
            candidate(
                &signed(BundleKind::Portable, "FolderPainter_0.5.0_x64-portable.zip"),
                &old,
                &new,
                UPGRADE_CODE
            )
            .is_err()
        );
        assert!(
            candidate(
                &signed(BundleKind::Msi, "FolderPainter_0.5.0_x64_zh-CN.msi"),
                &old,
                &new,
                UPGRADE_CODE
            )
            .is_err()
        );
    }
    #[test]
    fn msi_upgrade_family_matches_the_legacy_wix_config() {
        let cfg: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src-tauri/tauri.conf.json")).unwrap();
        assert!(
            UPGRADE_CODE.trim_matches(['{', '}']).eq_ignore_ascii_case(
                cfg["bundle"]["windows"]["wix"]["upgradeCode"]
                    .as_str()
                    .unwrap()
            )
        );
    }
}
