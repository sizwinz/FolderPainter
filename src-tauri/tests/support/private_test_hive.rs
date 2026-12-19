//! Test only: isolate the existing HKCU-based legacy Classic writer without
//! changing production code, loading a profile or launching Explorer.
use std::ffi::OsStr;
use std::process::Command;

// Per-process registry mappings must never affect a sibling libtest worker.
// Match the complete argv so running a normal filtered test also creates a
// dedicated process. Never trust just an environment flag. Require positive
// proof the child actually ran our test (libtest exits 0 for zero matches).
pub(super) fn run_for(test_name: &str, body: impl FnOnce()) {
    const RECEIPT: &str = "FOLDERPAINTER_PRIVATE_HIVE_FIXTURE_COMPLETE";
    let args = ["--exact", test_name, "--test-threads=1", "--nocapture"];
    if std::env::args_os().skip(1).eq(args.map(OsStr::new)) {
        body();
        eprintln!("{RECEIPT}");
        return;
    }
    let child = Command::new(std::env::current_exe().expect("find this test executable"))
        .args(args)
        .output()
        .expect("start isolated phase 3 fixture");
    let stderr = String::from_utf8_lossy(&child.stderr);
    assert!(
        child.status.success() && stderr.lines().any(|line| line == RECEIPT),
        "private hive fixture failed ({}):\n{}\n{stderr}",
        child.status,
        String::from_utf8_lossy(&child.stdout),
    );
}

#[cfg(windows)]
pub(super) fn with_private_hkcu(body: impl FnOnce()) {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::Storage::FileSystem::DELETE;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_PROCESS_APPKEY,
        REG_SAM_FLAGS, RegCreateKeyExW, RegLoadAppKeyW, RegOpenKeyExW, RegOverridePredefKey,
    };
    use windows::core::{HSTRING, Owned, PCWSTR};

    // The legacy writer removes its own test submenu with RegDeleteTreeW.
    // Grant DELETE only on the temporary application hive, never a live hive.
    const FIXTURE_ACCESS: REG_SAM_FLAGS = REG_SAM_FLAGS(KEY_READ.0 | KEY_WRITE.0 | DELETE.0);

    fn child_key(parent: HKEY, name: &HSTRING) -> Owned<HKEY> {
        let mut key = Owned::default();
        // SAFETY: parent is an open fixture key; name and output outlive the call.
        assert_eq!(
            unsafe {
                RegCreateKeyExW(
                    parent,
                    name,
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    FIXTURE_ACCESS,
                    None,
                    &mut *key,
                    None,
                )
            },
            ERROR_SUCCESS,
            "create key inside the application hive",
        );
        key
    }

    // A new, non-existent file in a private TempDir. No HKCU/HKLM fallback.
    let dir = tempfile::tempdir().expect("create a disposable directory");
    let file = HSTRING::from(dir.path().join("classic.hiv").as_os_str());
    {
        let mut hive: Owned<HKEY> = Owned::default();
        // SAFETY: the output is initially null, owned, and outlives the call.
        assert_eq!(
            unsafe {
                RegLoadAppKeyW(
                    &file,
                    &mut *hive,
                    FIXTURE_ACCESS.0,
                    REG_PROCESS_APPKEY,
                    None,
                )
            },
            ERROR_SUCCESS,
            "load a new process-private hive; never fall back to a user profile",
        );
        let fixture_hkcu = child_key(*hive, &HSTRING::from("FixtureCurrentUser"));
        let nonce = HSTRING::from(format!("Canary-{}", uuid::Uuid::new_v4()));
        drop(child_key(*fixture_hkcu, &nonce));

        // SAFETY: the child runs one exact test. The replacement is an open
        // fixture key (not a predefined handle) that outlives the mapping.
        assert_eq!(
            unsafe { RegOverridePredefKey(HKEY_CURRENT_USER, Some(*fixture_hkcu)) },
            ERROR_SUCCESS,
            "install the process-local mapping",
        );
        let assert_private = || {
            let mut seen: Owned<HKEY> = Owned::default();
            // Read-only canary, created via private handle before HKCU remap.
            assert_eq!(
                unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &nonce, None, KEY_READ, &mut *seen) },
                ERROR_SUCCESS,
                "refusing to use an unverified registry root",
            );
        };
        // Undo the override on normal completion and on assertion panics. No
        // follow-up writer runs in this dedicated process if reset itself fails.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_private();
            body();
            assert_private(); // The unrelated key must survive uninstall.
        }));
        assert_eq!(
            unsafe { RegOverridePredefKey(HKEY_CURRENT_USER, None) },
            ERROR_SUCCESS,
            "release the process-local mapping",
        );
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }
    dir.close()
        .expect("close and remove the private hive and its logs");
}
