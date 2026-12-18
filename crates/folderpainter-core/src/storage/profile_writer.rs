//! Cooperative lease for writes that span SQLite and the filesystem.
//! This is not launch IPC or production-profile admission.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

const LOCK_NAME: &str = ".folderpainter-writer.lock";

/// Keep this value alive through the complete write. The OS releases the
/// lock when the handle closes, including on process exit. Never remove or
/// replace the sentinel during normal use: everyone must lock the same file.
#[must_use]
pub(crate) struct ProfileWriter {
    _file: File,
}

impl ProfileWriter {
    /// The caller supplies the actual profile root, not the executable path
    /// or the launcher pipe's identity. Only ordinary lock contention is None.
    pub(crate) fn try_acquire(root: &Path) -> Result<Option<Self>, String> {
        fs::create_dir_all(root).map_err(lock_error)?;
        let lock_path = root.join(LOCK_NAME);
        match fs::symlink_metadata(&lock_path) {
            Ok(metadata) if !is_regular_lock_file(&metadata) => return Err(invalid_lock_file()),
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(lock_error(err)),
        }

        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
            };

            // Do not follow a reparse point or let another process delete the
            // sentinel while a writer has it open.
            options
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
                .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
        }
        let file = options.open(&lock_path).map_err(lock_error)?;
        let opened = file.metadata().map_err(lock_error)?;
        if !is_regular_lock_file(&opened) {
            return Err(invalid_lock_file());
        }

        match file.try_lock() {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let current = fs::symlink_metadata(&lock_path).map_err(lock_error)?;
                    if !is_regular_lock_file(&current)
                        || (opened.dev(), opened.ino()) != (current.dev(), current.ino())
                    {
                        return Err(invalid_lock_file());
                    }
                }
                Ok(Some(Self { _file: file }))
            }
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(lock_error(err)),
        }
    }
}

fn is_regular_lock_file(metadata: &fs::Metadata) -> bool {
    if !metadata.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return false;
        }
    }
    true
}

fn invalid_lock_file() -> String {
    "The FolderPainter profile writer lock is not a stable, regular file.".into()
}

fn lock_error(err: io::Error) -> String {
    format!("Cannot lock the FolderPainter profile: {err}")
}
