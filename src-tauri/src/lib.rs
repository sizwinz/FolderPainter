pub use folderpainter_core::{cli, native_bridge, shell, storage};
pub mod commands;

// Tauri exports its generated command macros at the crate root.
#[cfg(feature = "tauri-shell")]
pub mod tauri_commands;
#[cfg(feature = "tauri-shell")]
include!("tauri_shell.rs");
