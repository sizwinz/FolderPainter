use super::payload::{expected_filename, verify_payload_body};
use super::tests::make_keypair_and_sig;
use super::*;

const PAYLOAD: &[u8] = b"disposable updater fixture";
const NAME: &str = "FolderPainter_0.5.0_x64-portable.zip";

fn fixture(comment: &str) -> (String, AvailableUpdate) {
    let (key, signature) = make_keypair_and_sig(PAYLOAD, comment, 0x42);
    (
        key,
        AvailableUpdate {
            version: Version::new(0, 5, 0),
            target: "windows-x86_64-portable".into(),
            url: format!("https://example.com/{NAME}"),
            signature,
            notes: None,
            pub_date: None,
        },
    )
}

#[test]
fn native_payload_requires_signed_version_and_matching_bundle_identity() {
    let valid = format!("timestamp:0\tfile:{NAME}\tversion:0.5.0");
    let (key, update) = fixture(&valid);
    let body = verify_payload_body(PAYLOAD, &update, BundleKind::Portable, &key, 100).unwrap();
    assert_eq!(body.as_bytes(), PAYLOAD);
    assert_eq!(body.version(), &update.version);
    assert!(verify_payload_body(PAYLOAD, &update, BundleKind::Nsis, &key, 100).is_err());
    assert!(
        verify_payload_body(
            PAYLOAD,
            &update,
            BundleKind::Portable,
            TAURI_UPDATE_PUBKEY_B64,
            100
        )
        .is_err()
    );
    assert!(
        verify_payload_body(
            &b"other bytes"[..],
            &update,
            BundleKind::Portable,
            &key,
            100
        )
        .is_err()
    );
    for comment in [
        format!("file:{NAME}"),
        format!("file:{NAME}\tversion:0.6.0"),
        "file:FolderPainter_0.5.0_x64-setup.exe\tversion:0.5.0".into(),
        format!("file:../{NAME}\tversion:0.5.0"),
        format!("file:{NAME}\tversion:0.5.0\tversion:0.4.0"),
        format!("file:{NAME}\tfile:other.zip\tversion:0.5.0"),
    ] {
        let (key, u) = fixture(&comment);
        assert!(
            verify_payload_body(PAYLOAD, &u, BundleKind::Portable, &key, 100).is_err(),
            "{comment}"
        );
    }
}

#[test]
fn native_payload_is_bounded_and_offline_never_downloads() {
    let (key, update) = fixture(&format!("file:{NAME}\tversion:0.5.0"));
    assert!(
        verify_payload_body(
            PAYLOAD,
            &update,
            BundleKind::Portable,
            &key,
            PAYLOAD.len() as u64
        )
        .is_ok()
    );
    assert!(
        verify_payload_body(
            PAYLOAD,
            &update,
            BundleKind::Portable,
            &key,
            PAYLOAD.len() as u64 - 1
        )
        .is_err()
    );
    assert!(
        download_verified_update(&update, BundleKind::Portable, true)
            .unwrap_err()
            .contains("Offline")
    );
}

#[test]
fn stable_packaging_names_match_only_their_signed_bundle_and_version() {
    let ver = Version::new(0, 5, 0);
    for (kind, filename) in [
        (BundleKind::Nsis, "FolderPainter_0.5.0_x64-setup.exe"),
        (BundleKind::Msi, "FolderPainter_0.5.0_x64_en-US.msi"),
        (BundleKind::Msi, "FolderPainter_0.5.0_x64_zh-CN.msi"),
        (BundleKind::Portable, NAME),
    ] {
        assert!(expected_filename(filename, &ver, kind));
    }
    assert!(!expected_filename(
        "FolderPainter_0.4.1_x64-setup.exe",
        &ver,
        BundleKind::Nsis
    ));
    assert!(!expected_filename(
        "FolderPainter_0.5.0_x64_en-US.msi.exe",
        &ver,
        BundleKind::Msi
    ));
    assert!(!expected_filename(
        "FolderPainter_0.5.0_x64_../other.msi",
        &ver,
        BundleKind::Msi
    ));
}

#[test]
fn current_or_build_metadata_only_version_is_not_an_update_without_portable_artifacts() {
    let manifest = r#"{"version":"0.4.1+build.2","platforms":{"windows-x86_64":{"url":"https://example.com/installer.exe","signature":"fixture"}}}"#;
    for current in ["0.4.1", "0.4.1+build.1", "0.4.2"] {
        assert_eq!(
            evaluate_manifest_update(
                manifest,
                current,
                "windows",
                "x86_64",
                Some(BundleKind::Portable)
            )
            .unwrap(),
            None
        );
    }
    assert!(
        evaluate_manifest_update(
            manifest,
            "0.4.0",
            "windows",
            "x86_64",
            Some(BundleKind::Portable)
        )
        .is_err()
    );
}

#[test]
fn verified_package_keeps_signed_filename_and_family_for_handoff() {
    let (key, update) = fixture("file:FolderPainter_0.5.0_x64_en-US.msi\tversion:0.5.0");
    let pkg = verify_payload_body(PAYLOAD, &update, BundleKind::Msi, &key, 100).unwrap();
    assert_eq!(pkg.kind(), BundleKind::Msi);
    assert_eq!(pkg.signed_filename(), "FolderPainter_0.5.0_x64_en-US.msi");
}
