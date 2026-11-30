use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFontFamily,
};
use windows::core::{BOOL, w};

fn family_name(family: IDWriteFontFamily) -> windows::core::Result<String> {
    unsafe {
        let names = family.GetFamilyNames()?;
        let mut index = 0;
        let mut found = BOOL::default();
        names.FindLocaleName(w!("en-US"), &mut index, &mut found)?;
        let index = if found.as_bool() { index } else { 0 };
        let length = names.GetStringLength(index)? as usize;
        let mut buffer = vec![0; length + 1];
        names.GetString(index, &mut buffer)?;
        Ok(String::from_utf16_lossy(&buffer[..length]))
    }
}

fn system_font_families() -> windows::core::Result<Vec<String>> {
    let collection = unsafe {
        let factory = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut collection = None;
        factory.GetSystemFontCollection(&mut collection, false)?;
        collection.ok_or_else(windows::core::Error::empty)?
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

#[tauri::command]
pub async fn list_system_fonts() -> Result<Vec<String>, String> {
    super::run_blocking(|| system_font_families().map_err(|error| error.to_string())).await
}
