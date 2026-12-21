//! GPUI consumes only typed launch intents. No forwarded operation is applied
//! directly; file and directory imports must pass a user-owned review sheet.
use super::*;
use folderpainter_core::storage::paths::AppPaths;
use launch::{Inbox, Intent, Startup};

#[cfg(feature = "installed-shell")]
pub(super) const TITLE: &str = "FolderPainter";
#[cfg(all(
    not(feature = "installed-shell"),
    feature = "personal-community-testing"
))]
pub(super) const TITLE: &str = "FolderPainter · Personal Community Lab";
#[cfg(all(
    not(feature = "installed-shell"),
    not(feature = "personal-community-testing")
))]
pub(super) const TITLE: &str = "FolderPainter · Native Preview";

#[derive(Clone)]
pub(super) struct Profile {
    #[cfg(feature = "installed-shell")]
    paths: AppPaths,
    restore_workspace: bool,
}

impl Profile {
    // Do not query registry state at all for preview, portable or smoke.
    // The installed profile is constructed only after launch's separate gate.
    #[allow(dead_code)] // consumed by the GPUI Explorer settings panel
    pub(super) fn explorer_available(&self) -> bool {
        #[cfg(feature = "installed-shell")]
        {
            cfg!(windows) && self.paths.portable_ini_path.is_none()
        }
        #[cfg(not(feature = "installed-shell"))]
        {
            false
        }
    }

    pub(super) fn restores_workspace(&self) -> bool {
        self.restore_workspace
    }

    pub(super) fn is_portable(&self) -> bool {
        #[cfg(feature = "installed-shell")]
        {
            self.paths.portable_ini_path.is_some()
        }
        #[cfg(not(feature = "installed-shell"))]
        {
            false
        }
    }

    pub(super) fn open(self) -> Result<NativeBridge, String> {
        #[cfg(feature = "installed-shell")]
        {
            #[cfg_attr(not(feature = "personal-community-testing"), allow(unused_mut))]
            let mut bridge = NativeBridge::open_with_paths(self.paths)?;
            #[cfg(feature = "personal-community-testing")]
            bridge.enable_personal_community();
            Ok(bridge)
        }
        #[cfg(not(feature = "installed-shell"))]
        {
            NativeBridge::open_preview()
        }
    }
}

// Local v0.5.0 candidate cutover: admit only the real profile resolved by
// AppPaths::default_local() (never synthetic/test paths). Preview builds without
// `installed-shell` remain isolated.
fn authorize_installed_profile(paths: &AppPaths) -> Result<(), String> {
    #[cfg(feature = "installed-shell")]
    {
        if !cfg!(windows) {
            return Err("The installed shell is Windows-only.".into());
        }
        let default = AppPaths::default_local()?;
        if paths.data_root != default.data_root
            || paths.legacy_root != default.legacy_root
            || paths.portable_ini_path != default.portable_ini_path
        {
            return Err("Installed admission refused a non-default profile path.".into());
        }
        Ok(())
    }
    #[cfg(not(feature = "installed-shell"))]
    {
        let _ = paths;
        Err(
            "Installed startup is disabled until the upgrade and recovery checks are approved."
                .into(),
        )
    }
}

pub(super) struct Session {
    initial: Intent,
    inbox: Inbox,
}

pub(super) fn prepare() -> Result<Option<(Profile, Session)>, String> {
    match launch::start(authorize_installed_profile)? {
        Startup::Exit(code) => std::process::exit(code),
        Startup::Smoke => Ok(None),
        Startup::Primary {
            initial,
            inbox,
            #[cfg(feature = "installed-shell")]
            paths,
        } => Ok(Some((
            Profile {
                // An explicit Explorer target/import keeps its own flow.
                restore_workspace: matches!(initial, Intent::Focus),
                #[cfg(feature = "installed-shell")]
                paths,
            },
            Session { initial, inbox },
        ))),
    }
}

// Treat validation as a disposable result, not permission to interrupt the
// window. Returning the original intent preserves its place in the queue.
fn finish_checked_launch(
    idle: bool,
    intent: Intent,
    checked: Result<(), String>,
    deliver: impl FnOnce(Result<Intent, String>),
) -> Option<Intent> {
    if !idle {
        return Some(intent);
    }
    deliver(checked.map(|()| intent));
    None
}

impl Session {
    /// Owned by the window task; no independent service remains after close.
    pub(super) async fn run(self, window: gpui::WindowHandle<Studio>, cx: &mut gpui::AsyncApp) {
        let mut pending = Some(self.initial);
        let mut ready = false;
        let mut last_error = None;
        loop {
            // Preserve the original request across Retry after an open failure.
            // The pipe stays unready, rejecting work until the bridge is live.
            let Ok((opened, idle)) =
                window.read_with(cx, |s, _| (s.bridge.is_some(), s.launch_idle()))
            else {
                break;
            };
            if opened && !ready {
                self.inbox.ready();
                ready = true;
            }
            if idle {
                let request = match pending.take() {
                    Some(intent) => Ok(Some(intent)),
                    None => self.inbox.take_pending_if_idle(idle),
                };
                match request {
                    Ok(Some(intent)) => {
                        let (intent, checked) = cx
                            .background_executor()
                            .spawn(async move {
                                let checked = intent.validate();
                                (intent, checked)
                            })
                            .await;
                        if window
                            .update(cx, |s, w, cx| {
                                pending = finish_checked_launch(
                                    s.launch_idle(),
                                    intent,
                                    checked,
                                    |result| s.show_launch_result(result, &mut last_error, w, cx),
                                );
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(message) => {
                        if window
                            .update(cx, |s, w, cx| {
                                if s.launch_idle() {
                                    s.show_launch_result(Err(message), &mut last_error, w, cx);
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(None) => {}
                }
                // Other platforms have only the initial intent, including a
                // deferred retry if the window was busy when validation finished.
                if !cfg!(windows) && pending.is_none() {
                    break;
                }
            }
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
        }
    }
}

/// A path and frozen scope, not command text. A review that goes stale must
/// never silently import a different target or a wider selection.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ImportReview {
    Icon(PathBuf),
    Directory {
        path: PathBuf,
        recursive: bool,
        skip_duplicates: bool,
    },
}

impl ImportReview {
    fn directory(path: PathBuf, settings: &LibrarySettings) -> Self {
        Self::Directory {
            path,
            recursive: settings.default_import_recursive,
            skip_duplicates: settings.default_skip_duplicates,
        }
    }

    pub(super) fn path(&self) -> &std::path::Path {
        match self {
            Self::Icon(path) | Self::Directory { path, .. } => path,
        }
    }

    pub(super) fn scope(&self) -> &'static str {
        match self {
            Self::Icon(_) => "This image only",
            Self::Directory {
                recursive: true, ..
            } => "This folder and its subfolders",
            Self::Directory {
                recursive: false, ..
            } => "This folder only",
        }
    }

    fn validate(&self, settings: &LibrarySettings) -> Result<(), String> {
        match self {
            Self::Icon(path) => Intent::ReviewIcon(path.clone()).validate(),
            Self::Directory {
                path,
                recursive,
                skip_duplicates,
            } => {
                if *recursive != settings.default_import_recursive
                    || *skip_duplicates != settings.default_skip_duplicates
                {
                    return Err("The import settings changed. Review the folder again.".into());
                }
                Intent::ReviewDirectory(Some(path.clone())).validate()
            }
        }
    }
}

impl Studio {
    fn launch_idle(&self) -> bool {
        self.bridge.is_some()
            && self.busy.is_none()
            && self.active.is_none()
            && self.modal.is_none()
            && self.canvas_drag.is_none()
            && self.slider.is_none()
            && self.emoji_picker.is_none()
            && self.placement_edit.is_none()
            && self.selection_page.is_none()
            && self.results.is_none()
            && self.pack_hub.overview()
            && !self.library_admin.management_active()
            && !self.preview_updates.waiting()
            && self
                .history
                .as_ref()
                .is_some_and(|h| h.interrupted_operations.is_empty())
    }

    fn show_launch_result(
        &mut self,
        result: Result<Intent, String>,
        last_error: &mut Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(intent) => {
                *last_error = None;
                self.present_launch(intent, window, cx);
            }
            Err(message) if last_error.as_ref() != Some(&message) => {
                *last_error = Some(message.clone());
                window.activate_window();
                self.open_modal(Modal::Notice(message), window, cx);
            }
            Err(_) => {}
        }
    }

    // Only called after background validation and the final idle check.
    fn present_launch(&mut self, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        match intent {
            Intent::Focus => {}
            Intent::SelectFolder(path) => self.select_targets(vec![path], false, false, cx),
            Intent::ReviewIcon(path) => {
                self.open_modal(Modal::Import(ImportReview::Icon(path)), window, cx)
            }
            Intent::ReviewDirectory(Some(path)) => self.open_modal(
                Modal::Import(ImportReview::directory(path, &self.settings)),
                window,
                cx,
            ),
            Intent::ReviewDirectory(None) => self.pick_directory_to_review(window, cx),
        }
    }

    fn pick_directory_to_review(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.busy = Some("Choose a folder to review…");
        cx.notify();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Review folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = picked.await;
            this.update_in(cx, |studio, window, cx| {
                studio.busy = None;
                match result {
                    Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                        if let Some(path) = paths.pop() {
                            studio.review_directory(path, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        studio.notice =
                            Notice::Warn("Choose one available folder to import.".into())
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn review_directory(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let request = ImportReview::directory(path, &self.settings);
        match request.validate(&self.settings) {
            Ok(()) => self.open_modal(Modal::Import(request), window, cx),
            Err(message) => self.open_modal(Modal::Notice(message), window, cx),
        }
    }

    pub(super) fn confirm_import(&mut self, request: ImportReview, cx: &mut Context<Self>) {
        if !self.launch_idle() {
            self.notice =
                Notice::Warn("Finish the current action, then review the import again.".into());
        } else if let Err(message) = request.validate(&self.settings) {
            self.notice = Notice::Warn(message);
        } else {
            match request {
                ImportReview::Icon(path) => self.accept_paths(Pick::Import, vec![path], cx),
                ImportReview::Directory { path, .. } => {
                    self.accept_paths(Pick::ImportDirectory, vec![path], cx)
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_admission_is_never_granted_to_synthetic_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("installed"), tmp.path().join("legacy"));
        assert!(authorize_installed_profile(&paths).is_err());
        assert!(
            authorize_installed_profile(&AppPaths::portable(
                tmp.path(),
                tmp.path().join("portable.ini")
            ))
            .is_err()
        );
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn directory_review_freezes_scope_and_options_until_confirmed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut settings = LibrarySettings::default();
        let review = ImportReview::Directory {
            path: tmp.path().to_path_buf(),
            recursive: settings.default_import_recursive,
            skip_duplicates: settings.default_skip_duplicates,
        };
        assert_eq!(review.path(), tmp.path());
        assert!(review.validate(&settings).is_ok());
        settings.default_import_recursive = !settings.default_import_recursive;
        assert!(review.validate(&settings).is_err());
        settings.default_import_recursive = !settings.default_import_recursive;
        settings.default_skip_duplicates = !settings.default_skip_duplicates;
        assert!(review.validate(&settings).is_err());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn checked_launch_waits_for_idle_and_revalidates_a_disappeared_path() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queued.ico");
        std::fs::write(&path, b"review only; not decoded").unwrap();
        let original = Intent::ReviewIcon(path.clone());
        let first_check = original.validate();
        assert!(first_check.is_ok());

        // A modal opened while the worker was checking. Keep the original
        // request, not the worker's now-stale successful validation.
        let waiting = finish_checked_launch(false, original.clone(), first_check, |_| {
            panic!("a busy window must not present a launch")
        });
        assert_eq!(waiting.as_ref(), Some(&original));

        std::fs::rename(&path, tmp.path().join("renamed.ico")).unwrap();
        let waiting = waiting.unwrap();
        let fresh_check = waiting.validate();
        let mut result = None;
        let retry = finish_checked_launch(true, waiting, fresh_check, |checked| {
            result = Some(checked);
        });
        assert!(retry.is_none());
        assert!(result.unwrap().is_err());
    }

    #[test]
    fn checked_launch_presents_the_original_intent_once_when_idle() {
        let intent = Intent::ReviewDirectory(None);
        let mut presented = Vec::new();
        let retry = finish_checked_launch(true, intent.clone(), Ok(()), |checked| {
            presented.push(checked.unwrap());
        });
        assert_eq!(presented, [intent]);
        assert!(retry.is_none());
    }

    #[test]
    fn stale_icon_review_never_becomes_an_import() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("launch fixture.ico");
        std::fs::write(&file, b"not decoded by the review").unwrap();
        let review = ImportReview::Icon(file.clone());
        assert!(review.validate(&LibrarySettings::default()).is_ok());
        std::fs::rename(file, tmp.path().join("renamed.ico")).unwrap();
        assert!(review.validate(&LibrarySettings::default()).is_err());
    }
}
