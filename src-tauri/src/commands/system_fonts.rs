// DirectWrite system font enumeration adapted cleanly from closed PR #1 (ElectroJam-Lab).

#[cfg(windows)]
fn family_name(
    family: windows::Win32::Graphics::DirectWrite::IDWriteFontFamily,
) -> windows::core::Result<String> {
    use windows::core::{BOOL, w};
    unsafe {
        let names = family.GetFamilyNames()?;
        let mut index = 0;
        let mut found = BOOL::default();
        names.FindLocaleName(w!("en-US"), &mut index, &mut found)?;
        let index = if found.as_bool() { index } else { 0 };
        let length = names.GetStringLength(index)? as usize;
        let mut buffer = vec![0u16; length + 1];
        names.GetString(index, &mut buffer)?;
        Ok(String::from_utf16_lossy(&buffer[..length]))
    }
}

pub fn list_system_font_families() -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::DirectWrite::{
            DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
        };
        let collection = unsafe {
            let factory = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("Failed creating DirectWrite factory: {e}"))?;
            let mut collection = None;
            factory
                .GetSystemFontCollection(&mut collection, false)
                .map_err(|e| format!("Failed querying system font collection: {e}"))?;
            collection.ok_or_else(|| "System font collection was unavailable".to_string())?
        };
        let count = unsafe { collection.GetFontFamilyCount() };
        let mut families = (0..count)
            .filter_map(|index| unsafe { collection.GetFontFamily(index).ok() })
            .filter_map(|family| family_name(family).ok())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        families.sort_by_cached_key(|name| name.to_lowercase());
        families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Ok(families)
    }
    #[cfg(not(windows))]
    {
        Ok(vec!["Segoe UI".to_string(), "Arial".to_string()])
    }
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn list_system_fonts() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(list_system_font_families)
        .await
        .map_err(|e| format!("System font lookup task error: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_system_font_families_returns_sorted_unique_fonts() {
        let fonts = list_system_font_families().expect("DirectWrite font lookup should succeed");
        assert!(
            !fonts.is_empty(),
            "Windows system should expose at least one font family"
        );
        for pair in fonts.windows(2) {
            let a = pair[0].to_lowercase();
            let b = pair[1].to_lowercase();
            assert!(
                a <= b && !pair[0].eq_ignore_ascii_case(&pair[1]),
                "Fonts must be sorted & unique"
            );
        }
    }
}
