use std::sync::atomic::{AtomicU64, Ordering};

static THEME_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

pub fn parse_theme(input: &str) -> Result<ThemeMode, String> {
    match input.trim().to_lowercase().as_str() {
        "dark" => Ok(ThemeMode::Dark),
        "light" => Ok(ThemeMode::Light),
        "system" => Ok(ThemeMode::System),
        other => Err(format!("Unsupported theme: {}", other)),
    }
}

#[cfg(target_os = "windows")]
pub fn sync_native_window_frame(window: &tauri::Window, is_dark: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = HWND(raw_hwnd.0 as _);
        let dark_flag: i32 = if is_dark { 1 } else { 0 };

        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_flag as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: i32 = 19;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(DWMWA_USE_IMMERSIVE_DARK_MODE_OLD),
                &dark_flag as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            // Force non-client frame repaint so Win10/11 caption buttons update immediately.
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn sync_native_window_frame(_window: &tauri::Window, _is_dark: bool) {}

fn apply_mode_on_current_thread(window: &tauri::Window, mode: ThemeMode) {
    let tauri_theme = match mode {
        ThemeMode::Dark => Some(tauri::Theme::Dark),
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::System => None,
    };
    let _ = window.set_theme(tauri_theme);

    let is_dark = match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => matches!(window.theme(), Ok(tauri::Theme::Dark)),
    };
    sync_native_window_frame(window, is_dark);
}

pub fn apply_window_theme(window: &tauri::Window, mode: ThemeMode) {
    let generation = THEME_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let window_clone = window.clone();
    let _ = window.run_on_main_thread(move || {
        if THEME_GENERATION.load(Ordering::Acquire) != generation {
            return;
        }
        apply_mode_on_current_thread(&window_clone, mode);
    });
}

#[tauri::command]
pub async fn set_window_theme(window: tauri::Window, theme: String) -> Result<(), String> {
    let mode = parse_theme(&theme)?;
    apply_window_theme(&window, mode);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_theme_valid() {
        assert_eq!(parse_theme("dark").unwrap(), ThemeMode::Dark);
        assert_eq!(parse_theme("light").unwrap(), ThemeMode::Light);
        assert_eq!(parse_theme("  SYSTEM ").unwrap(), ThemeMode::System);
        assert!(parse_theme("invalid").is_err());
    }
}
