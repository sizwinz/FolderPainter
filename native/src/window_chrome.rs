#[allow(dead_code)]
pub(super) const fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    (b << 16) | (g << 8) | r
}

#[cfg(target_os = "windows")]
pub(super) fn apply(window: &gpui::Window, dark: bool, caption_rgb: u32, text_rgb: u32) {
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::{
        Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
            DwmSetWindowAttribute,
        },
        UI::WindowsAndMessaging::{
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        },
    };

    let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
    let dark_mode: i32 = i32::from(dark);
    let caption = rgb_to_colorref(caption_rgb);
    let text = rgb_to_colorref(text_rgb);

    // SAFETY: `hwnd` comes from GPUI's live window handle and each attribute buffer matches the DWM scalar size.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_mode as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        // Supported on Windows 11+; older builds ignore these attributes harmlessly.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&caption as *const u32).cast(),
            size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR as u32,
            (&text as *const u32).cast(),
            size_of::<u32>() as u32,
        );
        let _ = SetWindowPos(
            hwnd,
            core::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn apply(_window: &gpui::Window, _dark: bool, _caption_rgb: u32, _text_rgb: u32) {}

#[cfg(test)]
mod tests {
    use super::rgb_to_colorref;

    #[test]
    fn rgb_to_colorref_swaps_red_and_blue_channels() {
        assert_eq!(rgb_to_colorref(0xe7eeea), 0x00eaeee7);
        assert_eq!(rgb_to_colorref(0x090c0c), 0x000c0c09);
        assert_eq!(rgb_to_colorref(0x182520), 0x00202518);
    }
}
