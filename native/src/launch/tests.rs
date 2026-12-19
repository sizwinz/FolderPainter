use super::*;
use tempfile::tempdir;

fn route(installed: bool, cwd: &Path, argv: &[&str]) -> Result<Request, String> {
    let argv = std::iter::once("folderpainter.exe")
        .chain(argv.iter().copied())
        .map(OsString::from)
        .collect();
    parse(argv, cwd, installed)
}

#[test]
fn stable_folder_alias_and_import_routes_preserve_sender_cwd() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let name = "Icons & art 界 🖼";
    let folder = root.join(name);
    std::fs::create_dir(&folder).unwrap();
    for build in [true, false] {
        for args in [
            &["--folder", name][..],
            &["--open-folder", name],
            &[name],
            &["--portable", "--folder", name],
        ] {
            assert_eq!(
                route(build, root, args),
                Ok(Request::Window(Intent::SelectFolder(folder.clone())))
            );
        }
        assert_eq!(
            route(build, root, &["--import-folder", name]),
            Ok(Request::Window(Intent::ReviewDirectory(Some(
                folder.clone()
            ))))
        );
        assert_eq!(
            route(build, root, &["--import-folder"]),
            Ok(Request::Window(Intent::ReviewDirectory(None)))
        );
        assert_eq!(route(build, root, &[]), Ok(Request::Window(Intent::Focus)));
        assert_eq!(
            route(build, root, &["--portable"]),
            Ok(Request::Window(Intent::Focus))
        );
        assert_eq!(route(build, root, &["--smoke-test"]), Ok(Request::Smoke));
    }
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
}

#[test]
fn import_is_review_only_and_never_a_command_line() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let ico = "image --restore.ICO";
    let file = root.join(ico);
    let original = b"this is not a valid icon";
    std::fs::write(&file, original).unwrap();
    for args in [&[ico][..], &["--import-file", ico]] {
        let result = route(false, root, args);
        assert_eq!(
            result,
            Ok(Request::Window(Intent::ReviewIcon(file.clone())))
        );
    }
    assert!(route(false, root, &["--folder", ico]).is_err());
    assert!(route(false, root, &["--import-folder", ico]).is_err());
    std::fs::write(root.join("image.exe"), b"not executable").unwrap();
    assert!(route(true, root, &["--import-file", "image.exe"]).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn stable_headless_actions_are_local_only_and_blocked_in_preview() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for args in [
        &["--apply-file", "logo.ico", "C:\\A", "--json"][..],
        &["--restore", "C:\\A"],
        &["--context-apply", "blue", "C:\\A"],
        &["--context-restore", "C:\\A"],
        &["--context-register-classic"],
        &["--uninstall-cleanup"],
        &["--list-favorites", "--json"],
        &["--list-icons"],
        &["--list-collections"],
        &["--import-pack", "sample.folderpack"],
    ] {
        let parsed =
            cli::parse_cli_args(std::iter::once("folderpainter.exe").chain(args.iter().copied()));
        assert!(!informational(&parsed));
        assert_eq!(route(true, root, args), Ok(Request::Headless(parsed)));
        assert!(route(false, root, args).is_err());
    }
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn launch_flags_cannot_promote_preview_or_mix_a_smoke_test_and_an_edit() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for args in [
        &["--folder"][..],
        &["--import-folder", "x", "y"],
        &["--import-file"],
        &["--folder", "one", "two"],
        &["--folder", "--import-folder", "oops"],
        &["--smoke-test", "--context-register-classic"],
        &["--folder", "--restore", "target"],
        &["--production"],
        &["--installed-shell"],
        &["--portable", "--uninstall-cleanup"],
        &["--import-folder", "C:a"],
        &["--folder", "bad\u{0}dir"],
        &["--import-file", "../x.ico"],
    ] {
        let r = route(false, root, args);
        assert!(
            r.is_err() || matches!(r, Ok(Request::Headless(CliAction::Invalid { .. }))),
            "{args:?} -> {r:?}"
        );
    }
    assert_eq!(
        route(true, root, &["-V", "--json"]),
        Ok(Request::Headless(CliAction::Version { json: true }))
    );
    assert_eq!(
        route(false, root, &["--help"]),
        Ok(Request::Headless(CliAction::Help))
    );
}

#[test]
fn forwarded_frames_revalidate_and_preserve_exact_gui_intent() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("Проекты 招待");
    std::fs::create_dir(&path).unwrap();
    let file = path.join("example.ico");
    std::fs::write(&file, b"fixture").unwrap();
    for request in [
        Intent::Focus,
        Intent::SelectFolder(path.clone()),
        Intent::ReviewDirectory(None),
        Intent::ReviewDirectory(Some(path)),
        Intent::ReviewIcon(file.clone()),
    ] {
        let frame = wire::encode(&request).unwrap();
        let decoded = wire::decode(&frame).unwrap();
        assert_eq!(decoded, request);
        decoded.validate().unwrap();
    }
    let stale = Intent::ReviewIcon(file.clone());
    std::fs::rename(file, tmp.path().join("renamed.ico")).unwrap();
    assert!(stale.validate().is_err());
}

#[test]
fn malformed_frames_and_cross_profile_routes_are_rejected() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for frame in [
        b"".as_slice(),
        b"FPL1",
        b"FPL1\0--restore",
        b"FPL1\x01relative",
        b"FPL1\x02data",
        b"FPL1\x03bad\0dir",
        b"FPL1\x04\xff",
        b"FPL1\x05",
        b"FPL1\x01//server/share",
        b"FPL1\x01C:abc",
        b"FPL1\x01C:\\folder:alternate",
        b"FPL1\x01\\\\.\\pipe\\device",
        b"FPL1\x03../other",
        b"FPL2\0",
    ] {
        assert!(wire::decode(frame).is_err(), "{frame:?}");
    }
    assert!(wire::decode(&vec![0; wire::MAX_FRAME + 1]).is_err());
    assert_ne!(
        wire::profile_hash("installed", root).unwrap(),
        wire::profile_hash("preview", root).unwrap()
    );
    assert_ne!(
        wire::profile_hash("installed", root).unwrap(),
        wire::profile_hash("installed", &root.join("other")).unwrap()
    );
    assert!(wire::profile_hash("installed", Path::new("relative")).is_err());
}

#[cfg(unix)]
#[test]
fn malformed_os_strings_and_symlink_targets_are_never_lossily_redirected() {
    use std::os::unix::{ffi::OsStringExt, fs::symlink};
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    assert!(
        parse(
            vec![OsString::from("fp"), OsString::from_vec(vec![0xff])],
            root,
            true
        )
        .is_err()
    );
    std::fs::create_dir(root.join("target")).unwrap();
    symlink(root.join("target"), root.join("alias")).unwrap();
    assert!(route(true, root, &["--folder", "alias"]).is_err());
    assert!(route(true, root, &["--import-folder", "alias"]).is_err());
}

#[test]
fn identity_must_match_current_user_session_elevation_and_image() {
    let expected = wire::Owner {
        sid: "S-1-5-21-1-1-1-1001".into(),
        session: 1,
        elevation: 0,
        image: r"C:\Fixture\folderpainter.exe".encode_utf16().collect(),
    };
    assert!(expected.accepts(&expected));
    for mismatch in [
        wire::Owner {
            sid: "S-1-5-21-1-1-1-1002".into(),
            ..expected.clone()
        },
        wire::Owner {
            session: 2,
            ..expected.clone()
        },
        wire::Owner {
            elevation: 1,
            ..expected.clone()
        },
        wire::Owner {
            image: r"D:\Other\folderpainter.exe".encode_utf16().collect(),
            ..expected.clone()
        },
    ] {
        assert!(!expected.accepts(&mismatch));
    }
    let missing = wire::Owner {
        image: Vec::new(),
        ..expected
    };
    assert!(!missing.accepts(&missing));
}

#[test]
fn invalid_oversized_full_and_closed_requests_are_not_acknowledged() {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let focus = wire::encode(&Intent::Focus).unwrap();
    let import = wire::encode(&Intent::ReviewDirectory(None)).unwrap();
    assert!(!wire::enqueue(b"FPL1\x09--uninstall-cleanup", &tx));
    assert!(!wire::enqueue(&vec![0; wire::MAX_FRAME + 1], &tx));
    assert!(rx.try_recv().is_err());
    assert!(wire::enqueue(&focus, &tx));
    assert!(!wire::enqueue(&import, &tx));
    assert_eq!(rx.try_recv().unwrap(), Intent::Focus);
    assert!(rx.try_recv().is_err());
    drop(rx);
    assert!(!wire::enqueue(&import, &tx));
}

#[test]
fn windows_drive_syntax_and_installer_hooks_are_not_ambiguous() {
    for path in [
        r"C:\My Projects",
        r"D:\Local\手紙.ico",
        r"\\?\C:\Long Name\Logo.ico",
    ] {
        assert!(validate_windows_path(path).is_ok(), "{path}");
    }
    for path in [
        r"\\?\UNC\server\share",
        r"\\.\pipe\app",
        r"C:partial",
        r"\absolute",
        r"C:\icons\AUX.ico",
        r"C:\NUL\photo.png",
        r"C:\CONOUT$",
        r"C:\icons\COM1",
        r"C:\LPT¹.png",
        r"C:\bad.\file.ico",
        r"C:\dir\*.png",
        r"C:\dir\file.ico:stream",
    ] {
        assert!(validate_windows_path(path).is_err(), "{path}");
    }
    let tmp = tempdir().unwrap();
    for extra in ["--help", "--portable", "target"] {
        assert!(route(true, tmp.path(), &["--uninstall-cleanup", extra]).is_err());
        assert!(route(true, tmp.path(), &["--context-register-classic", extra]).is_err());
    }
}

#[cfg(unix)]
#[test]
fn symlink_ancestors_are_refused_before_target_selection() {
    use std::os::unix::fs::symlink;
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("real/child")).unwrap();
    std::fs::write(root.join("real/logo.ico"), b"fixture").unwrap();
    symlink(root.join("real"), root.join("alias")).unwrap();
    assert!(route(false, root, &["--folder", "alias/child"]).is_err());
    assert!(route(true, root, &["alias/logo.ico"]).is_err());
}

#[test]
fn disposable_windows_smoke_accepts_only_portable_and_no_other_actions() {
    let fixture = tempdir().unwrap();
    for installed in [true, false] {
        for args in [
            &["--smoke-test", "--portable"][..],
            &["--portable", "--smoke-test"],
            &["--smoke-test"],
        ] {
            assert_eq!(route(installed, fixture.path(), args), Ok(Request::Smoke));
        }
        for companion in [
            "--uninstall-cleanup",
            "--folder",
            "--apply-file",
            "another",
            "--smoke-test",
        ] {
            assert!(
                route(
                    installed,
                    fixture.path(),
                    &["--smoke-test", "--portable", companion]
                )
                .is_err()
            );
        }
    }
    assert!(!fixture.path().join("data").exists());
}

/// Opt in from a Windows test runner (not the installed program):
/// cargo test --manifest-path native/Cargo.toml --test launch_contract -- \
///   --ignored --exact launch::tests::handoff_between_two_test_processes --test-threads=1
#[cfg(windows)]
#[test]
#[ignore = "Starts one copy of this Windows test binary with a temporary, synthetic profile"]
fn handoff_between_two_test_processes() {
    use std::{
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    const CASE: &str = "launch::tests::handoff_between_two_test_processes";
    const CHILD: &str = "FOLDERPAINTER_TEST_HANDOFF_DIRECTORY";
    const PREFIX: &str = "fp-launch-ephemeral-";

    fn requests(root: &Path) -> [Intent; 5] {
        let folder = root.join("Icons & folders 東京");
        [
            Intent::Focus,
            Intent::SelectFolder(folder.clone()),
            Intent::ReviewDirectory(None),
            Intent::ReviewDirectory(Some(folder.clone())),
            Intent::ReviewIcon(folder.join("fixture --restore.ico")),
        ]
    }

    // Both branches exercise only the named pipe, never start(), the GUI,
    // SQLite, a registered shell extension, or the user's real data paths.
    if let Some(temporary) = std::env::var_os(CHILD) {
        let root = PathBuf::from(temporary);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert!(
            root.file_name()
                .and_then(|v| v.to_str())
                .is_some_and(|v| v.starts_with(PREFIX))
        );
        for request in requests(&root) {
            request.validate().unwrap();
            assert!(
                instance::claim(&root, &request).unwrap().is_none(),
                "secondary must receive an ACK, never become a new primary"
            );
        }
        return;
    }

    let tmp = tempfile::Builder::new().prefix(PREFIX).tempdir().unwrap();
    let root = tmp.path();
    let folder = root.join("Icons & folders 東京");
    std::fs::create_dir(&folder).unwrap();
    let icon = folder.join("fixture --restore.ico");
    std::fs::write(&icon, b"synthetic image; never decode or import").unwrap();
    let primary = Inbox {
        receiver: instance::claim(root, &Intent::Focus)
            .unwrap()
            .expect("first process owns its synthetic primary"),
    };
    primary.ready();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", CASE, "--test-threads=1"])
        .env(CHILD, root)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "secondary failed: {status}");
            break;
        }
        if Instant::now() >= deadline {
            // Bound the lifetime of this test's own subprocess.
            let _ = child.kill();
            let _ = child.wait();
            panic!("secondary test process did not finish in 30 seconds");
        }
        thread::sleep(Duration::from_millis(25));
    }
    for request in requests(root) {
        assert_eq!(primary.next_if_idle(false).unwrap(), None, "modal held");
        assert_eq!(primary.next_if_idle(true).unwrap(), Some(request));
    }
    assert_eq!(primary.next_if_idle(true).unwrap(), None, "no replay");
    assert_eq!(
        std::fs::read(&icon).unwrap(),
        b"synthetic image; never decode or import"
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 1);
}
