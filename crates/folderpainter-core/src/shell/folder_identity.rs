//! Target identity for an in-flight batch and durable crash-recovery evidence.
//! Never authorize post-crash replay from identity alone: combine it with
//! before/after desktop.ini bytes and attributes, icon files, and ownership.
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "platform", rename_all = "snake_case")]
pub(crate) enum DurableFolderIdentity {
    Unix {
        device: u64,
        inode: u64,
        created_unix_nanos: Option<(i64, u32)>,
    },
    Windows {
        volume_serial: u64,
        file_id: [u8; 16],
        created_filetime: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderIdentity {
    #[cfg(unix)]
    device_inode: (u64, u64),
    #[cfg(unix)]
    created: Option<std::time::SystemTime>,
    #[cfg(windows)]
    volume_file_id: (u64, [u8; 16]),
    #[cfg(windows)]
    created: u64,
}

impl FolderIdentity {
    pub(crate) fn capture(dir: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = std::fs::symlink_metadata(dir)?;
            if !meta.is_dir() || meta.ino() == 0 {
                return Err(io::Error::other("not an identifiable ordinary directory"));
            }
            Ok(Self {
                device_inode: (meta.dev(), meta.ino()),
                created: meta.created().ok(),
            })
        }
        #[cfg(windows)]
        {
            use std::os::windows::{
                fs::{MetadataExt, OpenOptionsExt},
                io::AsRawHandle,
            };
            use windows::Win32::{
                Foundation::HANDLE,
                Storage::FileSystem::{
                    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
                    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FileIdInfo,
                    GetFileInformationByHandleEx,
                },
            };
            // Query the leaf itself with metadata-only access. Default share
            // flags allow Explorer to rename it; do not hold one handle per
            // folder for the lifespan of a recursive batch.
            let file = std::fs::OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES.0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(dir)?;
            let meta = file.metadata()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return Err(io::Error::other("not an ordinary directory"));
            }
            let mut id = FILE_ID_INFO::default();
            // SAFETY: file owns a valid handle throughout; the writable
            // buffer and byte count match FileIdInfo's native FILE_ID_INFO.
            unsafe {
                GetFileInformationByHandleEx(
                    HANDLE(file.as_raw_handle()),
                    FileIdInfo,
                    (&raw mut id).cast(),
                    size_of::<FILE_ID_INFO>() as u32,
                )
                .map_err(io::Error::other)?;
            }
            if id.FileId.Identifier == [0; 16] {
                return Err(io::Error::other(
                    "filesystem returned no directory identifier",
                ));
            }
            Ok(Self {
                volume_file_id: (id.VolumeSerialNumber, id.FileId.Identifier),
                created: meta.creation_time(),
            })
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = dir;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "directory identity is unavailable",
            ))
        }
    }

    pub(crate) fn verify(&self, dir: &Path) -> Result<(), String> {
        let current = Self::capture(dir)
            .map_err(|err| format!("Cannot recheck the folder at {}: {err}", dir.display()))?;
        if *self != current {
            return Err(format!(
                "The selected folder was replaced at {}. Nothing will be written to its replacement.",
                dir.display()
            ));
        }
        Ok(())
    }

    pub(crate) fn to_durable(&self) -> DurableFolderIdentity {
        #[cfg(unix)]
        {
            let created_unix_nanos =
                self.created
                    .and_then(|time| match time.duration_since(std::time::UNIX_EPOCH) {
                        Ok(dur) => Some((dur.as_secs() as i64, dur.subsec_nanos())),
                        Err(err) => {
                            let dur = err.duration();
                            let secs = -(dur.as_secs() as i64);
                            let nanos = dur.subsec_nanos();
                            if nanos == 0 {
                                Some((secs, 0))
                            } else {
                                Some((secs - 1, 1_000_000_000 - nanos))
                            }
                        }
                    });
            DurableFolderIdentity::Unix {
                device: self.device_inode.0,
                inode: self.device_inode.1,
                created_unix_nanos,
            }
        }
        #[cfg(windows)]
        {
            DurableFolderIdentity::Windows {
                volume_serial: self.volume_file_id.0,
                file_id: self.volume_file_id.1,
                created_filetime: self.created,
            }
        }
    }

    pub(crate) fn verify_durable(
        expected: &DurableFolderIdentity,
        dir: &Path,
    ) -> Result<Self, String> {
        let current = Self::capture(dir)
            .map_err(|err| format!("Cannot verify folder identity at {}: {err}", dir.display()))?;
        if current.to_durable() != *expected {
            return Err(format!(
                "Folder identity at {} does not match the recorded directory (folder may have been replaced or moved).",
                dir.display()
            ));
        }
        Ok(current)
    }
}
