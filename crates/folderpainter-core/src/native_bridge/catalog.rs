//! The read-only icon catalog already shipped with the desktop app. This path
//! has no provider registration, URL fetching, user-supplied SVG, or cache reads.

use super::{ApplyIcon, NativeBridge, design_document, path_text, persist_ico, validate_hsl};
use crate::commands::color_icons::{PresetColor, base64_encode};
use crate::commands::icon_designer::{DesignOptions, render_designed_icon_bytes};
use crate::commands::undo::BatchOperationResult;
use crate::storage::design::preserve_design_document_assets;
use crate::storage::library::{LibraryIconView, SaveIconInput};
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;
use std::sync::LazyLock;

const BUNDLED_JSON: &str = include_str!("../../../../public/catalog/offline-icons.json");
const TABLER_NOTICE: &str = include_str!("../../../../public/catalog/licenses/Tabler-LICENSE");
const LUCIDE_NOTICE: &str = include_str!("../../../../public/catalog/licenses/Lucide-LICENSE");
const GLYPH_SIZE: u32 = 256;
const MAX_PAGE_SIZE: usize = 128;
const SELECTION_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub id: String,
    pub name: String,
    pub category: String,
    pub source: String,
    pub author: String,
    pub license: String,
    pub url: String,
}

impl Icon {
    pub fn attribution(&self) -> String {
        format!("{} ({}, {})", self.source, self.author, self.license)
    }
}

#[derive(Deserialize)]
struct CatalogFile {
    version: u32,
    sources: Vec<Source>,
    categories: Vec<String>,
    icons: Vec<Row>,
}

#[derive(Deserialize)]
struct Source {
    id: String,
    name: String,
    author: String,
    license: String,
    url: String,
}

#[derive(Deserialize)]
struct Row(String, String, usize, usize, u8, Shapes);

#[derive(Deserialize)]
#[serde(untagged)]
enum Shapes {
    Path(String),
    Single(Shape),
    List(Vec<Shape>),
}

#[derive(Deserialize)]
struct Shape(String, BTreeMap<String, Value>);

struct Entry {
    icon: Icon,
    name_lower: String,
    searchable: String,
    filled: bool,
    shapes: Shapes,
}

struct Catalog {
    categories: Vec<String>,
    entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
}

fn feather_derived_slugs(notice: &str) -> Result<HashSet<&str>, String> {
    const HEADING: &str = "The following Lucide icons are derived from the Feather project:";
    // lines() handles both LF and CRLF without editing the bundled notice.
    let names = notice
        .lines()
        .skip_while(|line| line.trim() != HEADING)
        .skip(1)
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| "Missing Lucide/Feather license notice.".to_string())?;
    let slugs: HashSet<_> = names.split(',').map(str::trim).collect();
    if slugs.iter().any(|slug| {
        slug.is_empty()
            || !slug
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    }) {
        return Err("Malformed Lucide/Feather icon list.".into());
    }
    Ok(slugs)
}

impl Catalog {
    fn load() -> Result<Self, String> {
        let file: CatalogFile = serde_json::from_str(BUNDLED_JSON)
            .map_err(|err| format!("Can't read the built-in icon catalog: {err}"))?;
        if file.version != 1
            || file.sources.len() != 2
            || file.sources[0].id != "tabler"
            || file.sources[0].license != "MIT"
            || file.sources[1].id != "lucide"
            || file.sources[1].license != "ISC"
        {
            return Err("Unsupported built-in icon catalog.".into());
        }
        // Lucide's own notice identifies the Feather-derived MIT exceptions.
        let feather = feather_derived_slugs(LUCIDE_NOTICE)?;
        let mut entries = Vec::with_capacity(file.icons.len());
        let mut by_id = HashMap::with_capacity(file.icons.len());
        for Row(id, name, category_index, source_index, mode, shapes) in file.icons {
            let source = file
                .sources
                .get(source_index)
                .ok_or("Unknown built-in icon source.")?;
            let category = file
                .categories
                .get(category_index)
                .ok_or("Unknown built-in icon category.")?;
            let (prefix, slug) = id.split_once(':').ok_or("Unexpected built-in icon ID.")?;
            if prefix != source.id
                || slug.is_empty()
                || slug.starts_with("brand-")
                || mode > 1
                || by_id.insert(id.clone(), entries.len()).is_some()
            {
                return Err("Unexpected built-in icon metadata.".into());
            }
            let from_feather = source.id == "lucide" && feather.contains(slug);
            let name_lower = name.to_lowercase();
            let searchable = format!(
                "{name_lower} {id} {} {}",
                category.to_lowercase(),
                source.name.to_lowercase(),
            );
            entries.push(Entry {
                icon: Icon {
                    id,
                    name,
                    category: category.clone(),
                    source: source.name.clone(),
                    author: if from_feather {
                        "Cole Bemis (Feather) and Lucide Contributors".into()
                    } else {
                        source.author.clone()
                    },
                    license: if from_feather {
                        "MIT".into()
                    } else {
                        source.license.clone()
                    },
                    url: source.url.clone(),
                },
                name_lower,
                searchable,
                filled: mode == 1,
                shapes,
            });
        }
        Ok(Self {
            entries,
            by_id,
            categories: file.categories,
        })
    }
}

static CATALOG: LazyLock<Result<Catalog, String>> = LazyLock::new(Catalog::load);

fn catalog() -> Result<&'static Catalog, String> {
    CATALOG.as_ref().map_err(String::clone)
}

fn find(id: &str) -> Result<&'static Entry, String> {
    let catalog = catalog()?;
    catalog
        .by_id
        .get(id)
        .map(|&index| &catalog.entries[index])
        .ok_or_else(|| "That icon is not in the built-in catalog.".into())
}

/// Verbatim notices to display or include beside the preview executable.
pub fn license_notices() -> [(&'static str, &'static str); 2] {
    [
        ("Tabler Icons", TABLER_NOTICE),
        ("Lucide and Feather", LUCIDE_NOTICE),
    ]
}

pub fn categories() -> Result<&'static [String], String> {
    Ok(&catalog()?.categories)
}

/// Browse or search the offline-only catalog. The returned count is the full
/// result count; only the requested page (at most 128 items) is copied.
pub fn search(query: &str, offset: usize, limit: usize) -> Result<(usize, Vec<Icon>), String> {
    search_category(query, None, offset, limit)
}

pub fn search_category(
    query: &str,
    category: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<(usize, Vec<Icon>), String> {
    let query = query.to_lowercase();
    let terms: Vec<&str> = query.split_whitespace().collect();
    let mut matches: Vec<&Entry> = catalog()?
        .entries
        .iter()
        .filter(|entry| {
            category.is_none_or(|category| entry.icon.category == category)
                && terms.iter().all(|term| entry.searchable.contains(term))
        })
        .collect();

    if let Some(first) = terms.first() {
        matches.sort_unstable_by(|a, b| {
            b.name_lower
                .starts_with(first)
                .cmp(&a.name_lower.starts_with(first))
                .then(a.name_lower.cmp(&b.name_lower))
                .then(a.icon.id.cmp(&b.icon.id))
        });
    }
    let total = matches.len();
    let page = matches
        .into_iter()
        .skip(offset)
        .take(limit.min(MAX_PAGE_SIZE))
        .map(|entry| entry.icon.clone())
        .collect();
    Ok((total, page))
}

fn valid_geometry(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 4096
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b',' | b'.' | b'+' | b'-')
        })
}

fn append_shape(svg: &mut String, shape: &Shape, ink: &str) -> Result<(), String> {
    let Shape(tag, attrs) = shape;
    if !matches!(
        tag.as_str(),
        "path" | "circle" | "rect" | "ellipse" | "line" | "polyline" | "polygon"
    ) {
        return Err("Unexpected shape in the built-in catalog.".into());
    }
    write!(svg, "<{tag}").expect("write to String");
    for (name, value) in attrs {
        let (key, value) = match (name.as_str(), value) {
            ("d" | "points", Value::String(raw)) if valid_geometry(raw) => {
                (name.as_str(), raw.clone())
            }
            ("fill" | "stroke", Value::String(raw)) if raw == "currentColor" => {
                (name.as_str(), ink.to_owned())
            }
            ("fill" | "stroke", Value::String(raw)) if raw == "none" => {
                (name.as_str(), raw.clone())
            }
            ("fillRule" | "clipRule", Value::String(raw))
                if matches!(raw.as_str(), "evenodd" | "nonzero") =>
            {
                (
                    if name == "fillRule" {
                        "fill-rule"
                    } else {
                        "clip-rule"
                    },
                    raw.clone(),
                )
            }
            (
                "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "x1" | "x2" | "y1" | "y2" | "width"
                | "height" | "sw",
                Value::Number(raw),
            ) => (
                if name == "sw" {
                    "stroke-width"
                } else {
                    name.as_str()
                },
                raw.to_string(),
            ),
            _ => return Err("Unexpected shape attribute in the built-in catalog.".into()),
        };
        write!(svg, " {key}=\"{value}\"").expect("write to String");
    }
    svg.push_str("/>");
    Ok(())
}

fn svg_for(entry: &Entry, rgb: u32, size: u32) -> Result<String, String> {
    if rgb > 0xff_ffff || !(1..=GLYPH_SIZE).contains(&size) {
        return Err("Choose an RGB color and a preview size between 1 and 256 px.".into());
    }
    let ink = format!("#{rgb:06x}");
    let paint = if entry.filled {
        format!("fill=\"{ink}\" stroke=\"none\"")
    } else {
        format!(
            "fill=\"none\" stroke=\"{ink}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\""
        )
    };
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 24 24\" {paint}>"
    );
    match &entry.shapes {
        Shapes::Path(path) => {
            if !valid_geometry(path) {
                return Err("Invalid path in the built-in catalog.".into());
            }
            write!(svg, "<path d=\"{path}\"/>").expect("write to String");
        }
        Shapes::Single(shape) => append_shape(&mut svg, shape, &ink)?,
        Shapes::List(shapes) => {
            if shapes.is_empty() {
                return Err("Empty icon in the built-in catalog.".into());
            }
            for shape in shapes {
                append_shape(&mut svg, shape, &ink)?;
            }
        }
    }
    svg.push_str("</svg>");
    Ok(svg)
}

/// Produce a transparent PNG of the licensed vector itself, suitable for a
/// tile, sticker, or composed folder preview. No paths or URLs are accepted.
pub fn render(id: &str, rgb: u32, size: u32) -> Result<Vec<u8>, String> {
    let svg = svg_for(find(id)?, rgb, size)?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
        .map_err(|err| format!("Can't render the built-in icon: {err}"))?;
    let mut pixmap =
        tiny_skia::Pixmap::new(size, size).ok_or("Can't allocate the icon preview.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|err| format!("Can't encode the icon preview: {err}"))
}

fn validate_color(color: &PresetColor) -> Result<(), String> {
    validate_hsl(color.hue, color.saturation, color.lightness)?;
    if color.name.trim().is_empty()
        || color.name.len() > 128
        || color.name.chars().any(char::is_control)
        || !color
            .hex
            .strip_prefix('#')
            .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err("The catalog folder color requires a name and a six-digit RGB color.".into());
    }
    Ok(())
}

/// Restore only a native bundled-catalog choice. Generic local designs are
/// handled by the designer. Older catalog documents still load there or in
/// the original editor, but cannot be reinterpreted here as a vector choice.
/// The returned artist and license always come from the embedded catalog,
/// never from the saved document. No paths or image bytes are opened.
pub fn saved_selection(raw: &str) -> Result<Option<(Icon, PresetColor, u32)>, String> {
    let doc: Value = serde_json::from_str(raw)
        .map_err(|err| format!("This saved design could not be read: {err}"))?;
    if !doc.is_object() {
        return Err("This saved design is not a supported document.".into());
    }
    let Some(source) = doc.get("catalogSource") else {
        return Ok(None);
    };
    if doc["version"].as_u64() != Some(1)
        || doc["nativeBundledCatalogVersion"].as_u64() != Some(SELECTION_VERSION)
    {
        return Err(
            "This catalog design cannot be reopened as a native catalog choice. Select the icon again in Offline Icons, or open it in the original editor.".into(),
        );
    }
    let field_error = || "This saved catalog design is missing a valid icon or color.".to_string();
    let text = |key: &str| {
        source
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(field_error)
    };
    let number = |key: &str| {
        doc.get(key)
            .and_then(Value::as_f64)
            .map(|value| value as f32)
            .ok_or_else(field_error)
    };
    let icon = find(text("id")?)?;
    let color = PresetColor {
        name: text("folderColorName")?.to_owned(),
        hex: text("folderColorHex")?.to_owned(),
        hue: number("hue")?,
        saturation: number("saturation")?,
        lightness: number("lightness")?,
    };
    validate_color(&color)?;
    let ink = source
        .get("inkRgb")
        .and_then(Value::as_u64)
        .filter(|&rgb| rgb <= 0xff_ffff)
        .ok_or_else(field_error)? as u32;
    Ok(Some((icon.icon.clone(), color, ink)))
}

fn design(id: &str, color: &PresetColor, rgb: u32) -> Result<(DesignOptions, String), String> {
    validate_color(color)?;
    let png = render(id, rgb, GLYPH_SIZE)?;
    let options = DesignOptions {
        hue: color.hue,
        saturation: color.saturation,
        lightness: color.lightness,
        sticker_data_url: Some(format!("data:image/png;base64,{}", base64_encode(&png))),
        sticker_scale: 0.42,
        sticker_opacity: 0.94,
        show_cover: false,
        show_text: false,
        ..DesignOptions::default()
    };
    let icon = &find(id)?.icon;
    // Shape pixels and source metadata both come from the selected bundled id.
    // Keep the old desktop designer's editable layer + catalogSource format.
    let mut doc: Value = serde_json::from_str(&design_document(&options, "")?)
        .map_err(|err| format!("Can't prepare the icon's editable design: {err}"))?;
    doc["nativeBundledCatalogVersion"] = json!(SELECTION_VERSION);
    doc["catalogSource"] = json!({
        "id": icon.id,
        "folderColorName": color.name,
        "folderColorHex": color.hex,
        "inkRgb": rgb,
        "license": icon.license,
        "attribution": icon.attribution(),
        "source": icon.source,
        "author": icon.author,
        "url": icon.url,
    });
    Ok((options, doc.to_string()))
}

impl NativeBridge {
    pub fn preview_bundled_icon_canvas(
        id: &str,
        color: &PresetColor,
        rgb: u32,
    ) -> Result<image::RgbaImage, String> {
        let (options, _) = design(id, color, rgb)?;
        crate::commands::icon_designer::render_designed_icon_canvas(&options)
    }

    pub fn preview_bundled_icon(
        id: &str,
        color: &PresetColor,
        rgb: u32,
    ) -> Result<Vec<u8>, String> {
        let (options, _) = design(id, color, rgb)?;
        let (_, preview) = render_designed_icon_bytes(&options)?;
        Self::decode_preview(&preview)
    }

    pub fn apply_bundled_icon(
        &self,
        folder: &Path,
        id: &str,
        color: &PresetColor,
        rgb: u32,
        recursive: bool,
        portable: bool,
    ) -> Result<BatchOperationResult, String> {
        self.mutate(folder, recursive, portable, || {
            let (options, document) = design(id, color, rgb)?;
            let (ico, _) = render_designed_icon_bytes(&options)?;
            let icon = persist_ico(&self.store().paths.designed_icons_dir(), &ico)?;
            Ok(Some(ApplyIcon {
                path: path_text(&icon)?.to_owned(),
                document: Some(document),
                library_id: None,
            }))
        })
    }

    pub fn save_bundled_icon(
        &self,
        id: &str,
        color: &PresetColor,
        rgb: u32,
        collection_id: Option<&str>,
    ) -> Result<LibraryIconView, String> {
        let _guard = self.lock()?;
        let (options, document) = design(id, color, rgb)?;
        let (ico_bytes, preview) = render_designed_icon_bytes(&options)?;
        let document = preserve_design_document_assets(&self.store().paths, &document)?;
        let icon = &find(id)?.icon;
        let saved = self.store().save_icon_to_library(SaveIconInput {
            display_name: format!("{} ({})", icon.name, color.name),
            ico_bytes,
            preview_data_url: Some(preview),
            design_json: Some(document),
            source_type: "designed".into(),
            provider_id: "local-library".into(),
            attribution: Some(icon.attribution()),
            variant_count: 4,
            max_dimension: 256,
            source_format: "ico".into(),
            collection_id: collection_id.map(str::to_owned),
            ..Default::default()
        })?;
        Ok(saved.icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::packs::inspect_export_with_store;
    use crate::shell::desktop_ini;
    use crate::storage::paths::AppPaths;
    use std::fs;

    #[test]
    fn feather_attribution_is_identical_with_windows_and_unix_line_endings() {
        let crlf = LUCIDE_NOTICE.replace("\n", "\r\n");
        let lf = feather_derived_slugs(LUCIDE_NOTICE).unwrap();
        assert_eq!(lf, feather_derived_slugs(&crlf).unwrap());
        assert!(lf.contains("airplay"));
        assert!(!lf.contains("blend"));
        assert!(feather_derived_slugs("ISC License\r\n").is_err());
        assert!(feather_derived_slugs("The following Lucide icons are derived from the Feather project:\r\n\r\nMIT License").is_err());
    }

    #[test]
    fn catalog_counts_provenance_and_all_svg_shapes_match_shipped_data() {
        let catalog = catalog().unwrap();
        assert_eq!(catalog.categories.len(), 9);
        assert_eq!(catalog.entries.len(), 8088);
        assert_eq!(
            catalog
                .entries
                .iter()
                .filter(|e| e.icon.id.starts_with("tabler:"))
                .count(),
            6560
        );
        assert_eq!(
            catalog
                .entries
                .iter()
                .filter(|e| e.icon.id.starts_with("lucide:"))
                .count(),
            1528
        );
        assert_eq!(
            catalog
                .entries
                .iter()
                .filter(|entry| entry.icon.id.starts_with("lucide:") && entry.icon.license == "MIT")
                .count(),
            20
        );
        let feather = &find("lucide:info").unwrap().icon;
        assert_eq!(feather.license, "MIT");
        assert!(feather.attribution().contains("Cole Bemis"));
        for entry in &catalog.entries {
            let svg = svg_for(entry, 0x1122cc, 24).expect(&entry.icon.id);
            let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect(&entry.icon.id);
            assert!(!tree.root().children().is_empty(), "{}", entry.icon.id);
        }
    }

    #[test]
    fn browse_search_and_filter_are_deterministic_and_bounded() {
        let (total, first) = search("", 0, usize::MAX).unwrap();
        assert_eq!(total, 8088);
        assert_eq!(first.len(), MAX_PAGE_SIZE);
        let (same_total, next) = search("", MAX_PAGE_SIZE, 4).unwrap();
        assert_eq!(same_total, total);
        assert_eq!(next.len(), 4);
        assert!(!first.iter().any(|entry| entry.id == next[0].id));
        assert!(search("folder", usize::MAX, 24).unwrap().1.is_empty());
        let (matches, page) =
            search_category(" FoLdEr FILES ", Some("Files & Folders"), 0, 24).unwrap();
        assert!(matches >= page.len() && !page.is_empty());
        assert!(page.iter().all(|item| item.category == "Files & Folders"));
        assert_eq!(search("lucide:blend", 0, 24).unwrap().1[0].license, "ISC");
    }

    #[test]
    fn render_uses_real_geometry_color_and_alpha() {
        for id in ["tabler:folder", "tabler:accessible-filled", "lucide:blend"] {
            let png = render(id, 0xb3114d, 128).unwrap();
            let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
                .unwrap()
                .into_rgba8();
            assert_eq!(image.dimensions(), (128, 128));
            assert!(image.pixels().any(|px| px.0 == [0xb3, 0x11, 0x4d, 255]));
            assert!(image.pixels().any(|px| px.0[3] == 0));
        }
        assert!(render("https://example.com/svg", 0, 24).is_err());
        assert!(render("tabler:brand-openai", 0, 24).is_err());
        assert!(render("tabler:folder", 0, 257).is_err());
        assert!(render("tabler:folder", 0x100_0000, 24).is_err());
    }

    #[test]
    fn restore_bundle_selection_only_from_versioned_catalog_metadata() {
        let color = &NativeBridge::presets()[4];
        let (_, raw) = design("lucide:info", color, 0xabc123).unwrap();
        let mut doc: Value = serde_json::from_str(&raw).unwrap();

        // Ignore stale or forged attribution and arbitrary file/URL references.
        doc["catalogSource"]["license"] = json!("CC0");
        doc["catalogSource"]["author"] = json!("Not the catalog author");
        doc["catalogSource"]["url"] = json!("https://example.invalid/art.svg");
        doc["customStickerPath"] = json!("Z:/nonexistent/art.svg");
        let (icon, restored, ink) = saved_selection(&doc.to_string()).unwrap().unwrap();
        assert_eq!(icon.id, "lucide:info");
        assert_eq!(icon.license, "MIT");
        assert!(icon.author.contains("Cole Bemis"));
        assert_eq!(ink, 0xabc123);
        assert_eq!(restored.name, color.name);
        assert_eq!(restored.hex, color.hex);
        assert_eq!(
            (restored.hue, restored.saturation, restored.lightness),
            (color.hue, color.saturation, color.lightness)
        );

        let mut legacy = doc.clone();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("nativeBundledCatalogVersion");
        assert!(
            saved_selection(&legacy.to_string())
                .unwrap_err()
                .contains("cannot be reopened")
        );
        assert!(NativeBridge::load_design(&legacy.to_string()).is_ok());

        for (key, invalid) in [
            ("id", json!("https://example.invalid/art.svg")),
            ("folderColorHex", json!("#not-acolor")),
            ("inkRgb", json!(0x100_0000)),
        ] {
            let mut bad = doc.clone();
            bad["catalogSource"][key] = invalid;
            assert!(saved_selection(&bad.to_string()).is_err(), "{key}");
        }
        doc["hue"] = json!(361);
        assert!(saved_selection(&doc.to_string()).is_err());
        assert!(
            saved_selection(r#"{"version":1,"hue":44}"#)
                .unwrap()
                .is_none()
        );
        assert!(saved_selection("not JSON").is_err());
        assert!(saved_selection("[]").is_err());
    }

    #[test]
    fn offline_save_apply_reopen_and_undo_keep_provenance() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Local folder");
        fs::create_dir_all(&folder).unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("old"));
        let bridge = NativeBridge::open_with_paths(paths.clone()).unwrap();
        assert!(
            bridge
                .store()
                .get_library_settings()
                .unwrap()
                .disable_all_online_providers
        );
        let color = &NativeBridge::presets()[4];

        assert!(
            bridge
                .apply_bundled_icon(&folder, "unknown", color, 0, false, true)
                .is_err()
        );
        assert!(!folder.join("desktop.ini").exists());

        let preview = NativeBridge::preview_bundled_icon("tabler:folder", color, 0x2244aa).unwrap();
        assert!(preview.starts_with(b"\x89PNG\r\n\x1a\n"));
        let saved = bridge
            .save_bundled_icon("tabler:folder", color, 0x2244aa, None)
            .unwrap();
        assert!(saved.attribution.as_deref().unwrap().contains("Tabler"));
        assert_eq!(saved.provider_id, "local-library");
        let doc: Value = serde_json::from_str(saved.design_json.as_deref().unwrap()).unwrap();
        assert_eq!(doc["catalogSource"]["id"], "tabler:folder");
        assert_eq!(doc["catalogSource"]["license"], "MIT");
        let (source, palette, ink) = saved_selection(saved.design_json.as_deref().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(source.id, "tabler:folder");
        assert_eq!(palette.hex, color.hex);
        assert_eq!(ink, 0x2244aa);
        assert!(
            inspect_export_with_store(bridge.store(), None, &[saved.id], false)
                .unwrap()
                .requires_license_acknowledgment
        );

        let result = bridge
            .apply_bundled_icon(&folder, "lucide:blend", color, 0xaa4422, false, true)
            .unwrap();
        assert_eq!(result.succeeded, 1);
        assert!(folder.join(".folderpainter.ico").is_file());
        drop(bridge);

        let reopened = NativeBridge::open_with_paths(paths).unwrap();
        let raw = reopened
            .current_design(&folder)
            .unwrap()
            .design_json
            .unwrap();
        let doc: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(doc["catalogSource"]["license"], "ISC");
        assert_eq!(doc["catalogSource"]["id"], "lucide:blend");
        let (source, _, ink) = saved_selection(&raw).unwrap().unwrap();
        assert_eq!(source.id, "lucide:blend");
        assert_eq!(ink, 0xaa4422);
        assert!(
            NativeBridge::load_design(&raw)
                .unwrap()
                .sticker_data_url
                .is_some()
        );
        assert!(reopened.history().unwrap().can_undo);
        assert_eq!(reopened.undo(None).unwrap().status, "completed");
        assert!(desktop_ini::read_icon_resource(&folder).unwrap().is_none());
        assert!(
            reopened
                .store()
                .get_library_settings()
                .unwrap()
                .disable_all_online_providers
        );
    }
}
