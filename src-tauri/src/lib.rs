pub mod cli;
pub mod commands;
pub mod native_bridge;
pub mod shell;
pub mod storage;

// Tauri exports its generated command macros at the crate root.
#[cfg(feature = "tauri-shell")]
include!("tauri_shell.rs");
