use crate::commands::icon_library::{DownloadPolicy, download_remote_bytes};
#[cfg(feature = "tauri-shell")]
use crate::commands::icon_library::{OfflinePackCancelState, OfflinePackProgressPayload};
#[cfg(feature = "tauri-shell")]
use crate::commands::undo::UndoManagerState;
use crate::storage::db::StorageStore;
use crate::storage::library::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
#[cfg(feature = "tauri-shell")]
use tauri::{AppHandle, Emitter, State};

pub const ICONIFY_API_BASE: &str = "https://api.iconify.design";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineIconSetSpec {
    pub prefix: String,
    pub name: String,
    pub license: String,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeSvgShape {
    pub tag: String,
    pub attrs: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineCatalogIcon {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub set_name: String,
    pub license: String,
    pub attribution: String,
    pub width: u32,
    pub height: u32,
    pub mode: u8,
    pub shapes: Vec<SafeSvgShape>,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineIconifySetBundle {
    pub prefix: String,
    pub name: String,
    pub license: String,
    pub author: String,
    pub downloaded_at: i64,
    pub icon_count: usize,
    pub categories: Vec<String>,
    pub items: Vec<OnlineCatalogIcon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineIconSearchResponse {
    pub query: String,
    pub total: usize,
    pub from_cache: bool,
    pub sets: Vec<OnlineIconSetSpec>,
    pub items: Vec<OnlineCatalogIcon>,
}

struct VerifiedSetMeta {
    prefix: &'static str,
    name: &'static str,
    license: &'static str,
    author: &'static str,
    default_mode: u8,
}

const VERIFIED_ICON_SETS: &[VerifiedSetMeta] = &[
    VerifiedSetMeta {
        prefix: "mdi",
        name: "Material Design Icons",
        license: "Apache-2.0",
        author: "Pictogrammers & Austin Andrews",
        default_mode: 1,
    },
    VerifiedSetMeta {
        prefix: "fluent",
        name: "Fluent UI System Icons",
        license: "MIT",
        author: "Microsoft Corporation",
        default_mode: 1,
    },
    VerifiedSetMeta {
        prefix: "ph",
        name: "Phosphor Icons",
        license: "MIT",
        author: "Phosphor Icons",
        default_mode: 1,
    },
    VerifiedSetMeta {
        prefix: "ri",
        name: "Remix Icon",
        license: "Apache-2.0",
        author: "Remix Design",
        default_mode: 1,
    },
    VerifiedSetMeta {
        prefix: "bi",
        name: "Bootstrap Icons",
        license: "MIT",
        author: "The Bootstrap Authors",
        default_mode: 1,
    },
    VerifiedSetMeta {
        prefix: "tabler",
        name: "Tabler Icons",
        license: "MIT",
        author: "Pawel Kuna & Tabler Contributors",
        default_mode: 0,
    },
    VerifiedSetMeta {
        prefix: "lucide",
        name: "Lucide Icons",
        license: "ISC",
        author: "Lucide Contributors",
        default_mode: 0,
    },
];

pub fn list_verified_online_sets() -> Vec<OnlineIconSetSpec> {
    VERIFIED_ICON_SETS
        .iter()
        .map(|s| OnlineIconSetSpec {
            prefix: s.prefix.to_string(),
            name: s.name.to_string(),
            license: s.license.to_string(),
            author: s.author.to_string(),
        })
        .collect()
}

pub fn iconify_strict_policy() -> DownloadPolicy {
    DownloadPolicy {
        require_https: true,
        block_private_ips: true,
        allowed_hosts: vec!["api.iconify.design".to_string()],
        max_redirects: 2,
        max_bytes: 2 * 1024 * 1024,
        timeout: Duration::from_secs(6),
    }
}

fn find_verified_set(prefix: &str) -> Option<&'static VerifiedSetMeta> {
    VERIFIED_ICON_SETS
        .iter()
        .find(|s| s.prefix.eq_ignore_ascii_case(prefix.trim()))
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

fn is_safe_hex_color(val: &str) -> bool {
    let trimmed = val.trim();
    if !trimmed.starts_with('#') {
        return false;
    }
    let hex = &trimmed[1..];
    matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_safe_paint_value(val: &str) -> bool {
    let t = val.trim();
    t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("currentColor") || is_safe_hex_color(t)
}

fn parse_xml_attributes(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
        {
            i += 1;
        }
        if name_start == i {
            i += 1;
            continue;
        }
        let key = raw[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let val = raw[val_start..i].to_string();
        if i < bytes.len() {
            i += 1;
        }
        out.insert(key, val);
    }
    out
}

pub fn parse_safe_svg_shapes(
    body: &str,
    default_mode: u8,
) -> Result<(u8, Vec<SafeSvgShape>), String> {
    // Drop non-geometric blocks like <script>, <style>, <defs> before scanning tags.
    let mut clean = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(lt) = rest.find('<') {
        clean.push_str(&rest[..lt]);
        let after = &rest[lt + 1..];
        let lower = after.to_ascii_lowercase();
        let skip_block = if lower.starts_with("script") {
            Some("</script>")
        } else if lower.starts_with("style") {
            Some("</style>")
        } else if lower.starts_with("defs") {
            Some("</defs>")
        } else if lower.starts_with("foreignobject") {
            Some("</foreignobject>")
        } else {
            None
        };
        if let Some(end_tag) = skip_block {
            if let Some(pos) = lower.find(end_tag) {
                rest = &after[pos + end_tag.len()..];
                continue;
            } else {
                break;
            }
        }
        if let Some(gt) = after.find('>') {
            clean.push('<');
            clean.push_str(&after[..=gt]);
            rest = &after[gt + 1..];
        } else {
            break;
        }
    }

    #[derive(Clone, Default)]
    struct GroupAttrs {
        fill: Option<String>,
        stroke: Option<String>,
        stroke_width: Option<f64>,
    }

    let mut group_stack: Vec<GroupAttrs> = Vec::new();
    let mut shapes = Vec::new();
    let mut mode = default_mode;

    let mut scan = clean.as_str();
    while let Some(lt) = scan.find('<') {
        let after = &scan[lt + 1..];
        let Some(gt) = after.find('>') else {
            break;
        };
        let tag_content = after[..gt].trim();
        scan = &after[gt + 1..];

        if let Some(after_slash) = tag_content.strip_prefix('/') {
            let closing_tag = after_slash
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if closing_tag == "g" {
                group_stack.pop();
            }
            continue;
        }
        if tag_content.starts_with('!') || tag_content.starts_with('?') {
            continue;
        }
        let is_self_closing = tag_content.ends_with('/');
        let content_no_slash = tag_content.trim_end_matches('/').trim();
        let mut split_idx = content_no_slash.len();
        for (idx, ch) in content_no_slash.char_indices() {
            if ch.is_whitespace() {
                split_idx = idx;
                break;
            }
        }
        let tag = content_no_slash[..split_idx].to_ascii_lowercase();
        let raw_attrs = &content_no_slash[split_idx..];
        let parsed_attrs = parse_xml_attributes(raw_attrs);

        if tag == "g" {
            if !is_self_closing {
                let mut next = group_stack.last().cloned().unwrap_or_default();
                if let Some(f) = parsed_attrs.get("fill").filter(|v| is_safe_paint_value(v)) {
                    next.fill = Some(f.clone());
                    if f.eq_ignore_ascii_case("currentColor") {
                        mode = 1;
                    }
                }
                if let Some(s) = parsed_attrs
                    .get("stroke")
                    .filter(|v| is_safe_paint_value(v))
                {
                    next.stroke = Some(s.clone());
                    if s.eq_ignore_ascii_case("currentColor") {
                        mode = 0;
                    }
                }
                if let Some(sw) = parsed_attrs
                    .get("stroke-width")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .filter(|n| n.is_finite())
                {
                    next.stroke_width = Some(sw);
                }
                group_stack.push(next);
            }
            continue;
        }

        if !matches!(
            tag.as_str(),
            "path" | "circle" | "rect" | "ellipse" | "line" | "polyline" | "polygon"
        ) {
            continue;
        }

        let mut attrs: HashMap<String, serde_json::Value> = HashMap::new();
        for (k, v) in &parsed_attrs {
            let low_v = v.to_ascii_lowercase();
            if low_v.contains("javascript:")
                || low_v.contains("url(")
                || v.contains('<')
                || v.contains('>')
            {
                continue;
            }
            match k.as_str() {
                "d" | "points" => {
                    if v.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '.' | '-' | '+')
                    }) {
                        attrs.insert(k.clone(), serde_json::Value::String(v.clone()));
                    }
                }
                "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "x1" | "y1" | "x2" | "y2"
                | "width" | "height" | "opacity" => {
                    if let Ok(num) = v.trim().parse::<f64>()
                        && num.is_finite()
                        && let Some(jn) = serde_json::Number::from_f64(num)
                    {
                        attrs.insert(k.clone(), serde_json::Value::Number(jn));
                    }
                }
                "stroke-width" => {
                    if let Ok(num) = v.trim().parse::<f64>()
                        && num.is_finite()
                        && let Some(jn) = serde_json::Number::from_f64(num)
                    {
                        attrs.insert("sw".to_string(), serde_json::Value::Number(jn));
                    }
                }
                "fill" => {
                    if is_safe_paint_value(v) {
                        if v.eq_ignore_ascii_case("currentColor") && mode == 1 {
                            // Redundant under filled mode
                        } else if v.eq_ignore_ascii_case("none") && mode == 0 {
                            // Redundant under outline mode
                        } else {
                            if v.eq_ignore_ascii_case("currentColor")
                                && shapes.is_empty()
                                && group_stack.last().and_then(|g| g.stroke.as_ref()).is_none()
                            {
                                mode = 1;
                            } else {
                                attrs.insert(
                                    "fill".to_string(),
                                    serde_json::Value::String(v.clone()),
                                );
                            }
                        }
                    }
                }
                "stroke" => {
                    if is_safe_paint_value(v) {
                        if v.eq_ignore_ascii_case("currentColor") && mode == 0 {
                            // Redundant under outline mode
                        } else if v.eq_ignore_ascii_case("none") && mode == 1 {
                            // Redundant under filled mode
                        } else {
                            if v.eq_ignore_ascii_case("currentColor") {
                                mode = 0;
                            }
                            attrs
                                .insert("stroke".to_string(), serde_json::Value::String(v.clone()));
                        }
                    }
                }
                "fill-rule" => {
                    if matches!(v.as_str(), "nonzero" | "evenodd") {
                        attrs.insert("fillRule".to_string(), serde_json::Value::String(v.clone()));
                    }
                }
                "clip-rule" => {
                    if matches!(v.as_str(), "nonzero" | "evenodd") {
                        attrs.insert("clipRule".to_string(), serde_json::Value::String(v.clone()));
                    }
                }
                _ => {}
            }
        }

        let active_group = group_stack.last();
        if let Some(group) = active_group {
            if let Some(ref gf) = group.fill
                && !parsed_attrs.contains_key("fill")
                && is_safe_paint_value(gf)
                && !(gf.eq_ignore_ascii_case("none") && mode == 0)
                && !(gf.eq_ignore_ascii_case("currentColor") && mode == 1)
            {
                attrs.insert("fill".to_string(), serde_json::Value::String(gf.clone()));
            }
            if let Some(ref gs) = group.stroke
                && !parsed_attrs.contains_key("stroke")
                && is_safe_paint_value(gs)
                && !(gs.eq_ignore_ascii_case("none") && mode == 1)
                && !(gs.eq_ignore_ascii_case("currentColor") && mode == 0)
            {
                attrs.insert("stroke".to_string(), serde_json::Value::String(gs.clone()));
            }
            if let Some(gsw) = group.stroke_width
                && !attrs.contains_key("sw")
                && let Some(jn) = serde_json::Number::from_f64(gsw)
            {
                attrs.insert("sw".to_string(), serde_json::Value::Number(jn));
            }
        }

        shapes.push(SafeSvgShape { tag, attrs });
    }

    if shapes.is_empty() {
        return Err("No valid geometric SVG shapes found".to_string());
    }

    Ok((mode, shapes))
}

#[derive(Debug, Deserialize)]
struct IconifySearchApiResponse {
    icons: Vec<String>,
    total: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct IconifySetApiResponse {
    width: Option<u32>,
    height: Option<u32>,
    icons: HashMap<String, IconifyRawIcon>,
}

#[derive(Debug, Deserialize)]
struct IconifyRawIcon {
    body: String,
    width: Option<u32>,
    height: Option<u32>,
}

fn humanize_icon_slug(slug: &str) -> String {
    slug.split('-')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn search_online_icons_with_store(
    store: &StorageStore,
    base_url: &str,
    policy: &DownloadPolicy,
    query: &str,
    prefix: Option<&str>,
    limit: u32,
) -> Result<OnlineIconSearchResponse, String> {
    let settings = store.get_library_settings()?;
    if settings.disable_all_online_providers {
        return Err(
            "Online open-source icon search is paused while Offline Lock is enabled.".to_string(),
        );
    }
    if settings.hide_online_collections {
        return Err("Online icon collections are hidden in settings.".to_string());
    }

    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return Ok(OnlineIconSearchResponse {
            query: String::new(),
            total: 0,
            from_cache: false,
            sets: list_verified_online_sets(),
            items: Vec::new(),
        });
    }

    let clamped_limit = limit.clamp(1, 60);
    let prefix_param = if let Some(p) = prefix
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "all")
    {
        let verified = find_verified_set(p)
            .ok_or_else(|| format!("Unsupported or unverified online icon set '{p}'"))?;
        verified.prefix.to_string()
    } else {
        "mdi,fluent,ph,ri,bi".to_string()
    };

    let _ = store.ensure_provider_registered(
        "iconify-open",
        "Open-Source Online Catalog (Iconify)",
        "online",
        true,
        true,
        "MIT / Apache-2.0 / ISC",
        Some("https://iconify.design"),
    );

    fs::create_dir_all(store.paths.cache_dir())
        .map_err(|e| format!("Failed creating cache directory: {e}"))?;
    let cache_sig = sha256_hex(
        format!(
            "v1|{}|{}|{}|{}",
            base_url.trim_end_matches('/'),
            trimmed_query.to_ascii_lowercase(),
            prefix_param,
            clamped_limit
        )
        .as_bytes(),
    );
    let cache_path = store
        .paths
        .cache_dir()
        .join(format!("iconify_search_{}.json", &cache_sig[..16]));
    if cache_path.exists()
        && let Ok(raw) = fs::read_to_string(&cache_path)
        && let Ok(mut cached) = serde_json::from_str::<OnlineIconSearchResponse>(&raw)
    {
        cached.from_cache = true;
        return Ok(cached);
    }

    let search_url = format!(
        "{}/search?query={}&prefixes={}&limit={}",
        base_url.trim_end_matches('/'),
        url_encode_component(trimmed_query),
        url_encode_component(&prefix_param),
        clamped_limit
    );
    let search_bytes = download_remote_bytes(&search_url, policy)?;
    let parsed_search: IconifySearchApiResponse = serde_json::from_slice(&search_bytes)
        .map_err(|e| format!("Invalid Iconify search JSON: {e}"))?;

    let mut by_prefix: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut ordered_refs: Vec<(String, String)> = Vec::new();

    for full_id in &parsed_search.icons {
        let Some((p, name)) = full_id.split_once(':') else {
            continue;
        };
        if find_verified_set(p).is_none() || name.trim().is_empty() {
            continue;
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        by_prefix
            .entry(p.to_string())
            .or_default()
            .push(name.to_string());
        ordered_refs.push((p.to_string(), name.to_string()));
    }

    let mut resolved_bodies: HashMap<String, (u32, u32, u8, Vec<SafeSvgShape>)> = HashMap::new();
    for (pfx, names) in by_prefix {
        let Some(meta) = find_verified_set(&pfx) else {
            continue;
        };
        for chunk in names.chunks(40) {
            let batch_url = format!(
                "{}/{}.json?icons={}",
                base_url.trim_end_matches('/'),
                pfx,
                chunk.join(",")
            );
            let Ok(raw_batch) = download_remote_bytes(&batch_url, policy) else {
                continue;
            };
            let Ok(parsed_set) = serde_json::from_slice::<IconifySetApiResponse>(&raw_batch) else {
                continue;
            };
            let default_w = parsed_set.width.unwrap_or(24).clamp(8, 512);
            let default_h = parsed_set.height.unwrap_or(24).clamp(8, 512);

            for (icon_name, raw_icon) in parsed_set.icons {
                if let Ok((mode, shapes)) = parse_safe_svg_shapes(&raw_icon.body, meta.default_mode)
                {
                    let w = raw_icon.width.unwrap_or(default_w).clamp(8, 512);
                    let h = raw_icon.height.unwrap_or(default_h).clamp(8, 512);
                    resolved_bodies.insert(format!("{pfx}:{icon_name}"), (w, h, mode, shapes));
                }
            }
        }
    }

    let had_refs = !ordered_refs.is_empty();
    let mut items = Vec::new();
    for (pfx, name) in ordered_refs {
        let full_id = format!("{pfx}:{name}");
        let Some((w, h, mode, shapes)) = resolved_bodies.remove(&full_id) else {
            continue;
        };
        let Some(meta) = find_verified_set(&pfx) else {
            continue;
        };
        items.push(OnlineCatalogIcon {
            id: full_id,
            name: humanize_icon_slug(&name),
            prefix: meta.prefix.to_string(),
            set_name: meta.name.to_string(),
            license: meta.license.to_string(),
            attribution: format!("{} ({}, {})", meta.name, meta.author, meta.license),
            width: w,
            height: h,
            mode,
            shapes,
            category: None,
        });
    }

    let response = OnlineIconSearchResponse {
        query: trimmed_query.to_string(),
        total: parsed_search.total.unwrap_or(items.len()),
        from_cache: false,
        sets: list_verified_online_sets(),
        items,
    };

    if (!had_refs || !response.items.is_empty())
        && let Ok(serialized) = serde_json::to_string(&response)
    {
        let _ = fs::write(&cache_path, serialized);
    }

    Ok(response)
}

#[derive(Debug, Deserialize)]
struct IconifyCollectionApiResponse {
    #[serde(default)]
    categories: HashMap<String, Vec<String>>,
    #[serde(default)]
    uncategorized: Vec<String>,
}

pub fn download_iconify_set_offline_with_store<P>(
    store: &StorageStore,
    base_url: &str,
    policy: &DownloadPolicy,
    prefix: &str,
    cancel: &AtomicBool,
    mut on_progress: P,
) -> Result<OfflineIconifySetBundle, String>
where
    P: FnMut(usize, usize),
{
    let settings = store.get_library_settings()?;
    if settings.disable_all_online_providers {
        return Err(
            "Online icon sets cannot be downloaded while Offline Lock is enabled.".to_string(),
        );
    }

    let meta = find_verified_set(prefix)
        .ok_or_else(|| format!("Unsupported or unverified icon set '{prefix}'"))?;

    let col_url = format!(
        "{}/collection?prefix={}",
        base_url.trim_end_matches('/'),
        url_encode_component(meta.prefix)
    );
    let col_bytes = download_remote_bytes(&col_url, policy)?;
    let parsed_col: IconifyCollectionApiResponse = serde_json::from_slice(&col_bytes)
        .map_err(|e| format!("Invalid Iconify collection JSON: {e}"))?;

    let mut ordered_names: Vec<(String, Option<String>)> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut category_names: Vec<String> = parsed_col.categories.keys().cloned().collect();
    category_names.sort();

    for cat in &category_names {
        if let Some(list) = parsed_col.categories.get(cat) {
            for name in list {
                if name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    && seen_names.insert(name.clone())
                {
                    ordered_names.push((name.clone(), Some(cat.clone())));
                }
            }
        }
    }
    for name in &parsed_col.uncategorized {
        if name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && seen_names.insert(name.clone())
        {
            ordered_names.push((name.clone(), None));
        }
    }

    if ordered_names.is_empty() {
        return Err(format!("Iconify set '{}' returned no icons", meta.name));
    }

    let total = ordered_names.len();
    let mut resolved: HashMap<String, (u32, u32, u8, Vec<SafeSvgShape>)> = HashMap::new();
    let mut processed = 0usize;

    for chunk in ordered_names.chunks(80) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".to_string());
        }
        let joined: String = chunk
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let batch_url = format!(
            "{}/{}.json?icons={}",
            base_url.trim_end_matches('/'),
            meta.prefix,
            joined
        );
        if let Ok(raw_batch) = download_remote_bytes(&batch_url, policy)
            && let Ok(parsed_set) = serde_json::from_slice::<IconifySetApiResponse>(&raw_batch)
        {
            let default_w = parsed_set.width.unwrap_or(24).clamp(8, 512);
            let default_h = parsed_set.height.unwrap_or(24).clamp(8, 512);
            for (icon_name, raw_icon) in parsed_set.icons {
                if let Ok((mode, shapes)) = parse_safe_svg_shapes(&raw_icon.body, meta.default_mode)
                {
                    let w = raw_icon.width.unwrap_or(default_w).clamp(8, 512);
                    let h = raw_icon.height.unwrap_or(default_h).clamp(8, 512);
                    resolved.insert(icon_name, (w, h, mode, shapes));
                }
            }
        }
        processed += chunk.len();
        on_progress(processed.min(total), total);
    }

    let mut items = Vec::with_capacity(resolved.len());
    for (name, category) in ordered_names {
        let Some((w, h, mode, shapes)) = resolved.remove(&name) else {
            continue;
        };
        items.push(OnlineCatalogIcon {
            id: format!("{}:{name}", meta.prefix),
            name: humanize_icon_slug(&name),
            prefix: meta.prefix.to_string(),
            set_name: meta.name.to_string(),
            license: meta.license.to_string(),
            attribution: format!("{} ({}, {})", meta.name, meta.author, meta.license),
            width: w,
            height: h,
            mode,
            shapes,
            category,
        });
    }

    let bundle = OfflineIconifySetBundle {
        prefix: meta.prefix.to_string(),
        name: meta.name.to_string(),
        license: meta.license.to_string(),
        author: meta.author.to_string(),
        downloaded_at: crate::storage::db::now_unix_secs(),
        icon_count: items.len(),
        categories: category_names,
        items,
    };

    let dir = store.paths.offline_sets_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating offline_sets dir: {e}"))?;
    let dest = dir.join(format!("{}.json", meta.prefix));
    let json = serde_json::to_string(&bundle)
        .map_err(|e| format!("Failed serializing offline set bundle: {e}"))?;
    fs::write(&dest, json).map_err(|e| format!("Failed writing offline set bundle: {e}"))?;

    Ok(bundle)
}

pub fn list_offline_iconify_sets_with_store(
    store: &StorageStore,
) -> Result<Vec<OfflineIconifySetBundle>, String> {
    let dir = store.paths.offline_sets_dir();
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut bundles = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed reading offline_sets: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(bundle) = serde_json::from_str::<OfflineIconifySetBundle>(&raw)
        {
            bundles.push(bundle);
        }
    }
    bundles.sort_by_key(|b| b.name.to_lowercase());
    Ok(bundles)
}

pub fn delete_offline_iconify_set_with_store(
    store: &StorageStore,
    prefix: &str,
) -> Result<(), String> {
    let meta = find_verified_set(prefix)
        .ok_or_else(|| format!("Unsupported or unverified icon set '{prefix}'"))?;
    let path = store
        .paths
        .offline_sets_dir()
        .join(format!("{}.json", meta.prefix));
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Failed deleting offline set: {e}"))?;
    }
    Ok(())
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn download_iconify_set_offline(
    prefix: String,
    app: AppHandle,
    state: State<'_, UndoManagerState>,
    cancel_state: State<'_, OfflinePackCancelState>,
) -> Result<OfflineIconifySetBundle, String> {
    let svc = state.inner().clone();
    let cancel = cancel_state.reset();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = DownloadPolicy {
            max_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(12),
            ..iconify_strict_policy()
        };
        let pfx = prefix.clone();
        download_iconify_set_offline_with_store(
            &svc.store,
            ICONIFY_API_BASE,
            &policy,
            &prefix,
            &cancel,
            |processed, total| {
                let _ = app.emit(
                    "offline-pack-progress",
                    OfflinePackProgressPayload {
                        collection_id: format!("iconify:{pfx}"),
                        title: pfx.clone(),
                        processed,
                        total,
                        current_icon: format!("{processed}/{total}"),
                    },
                );
            },
        )
    })
    .await
    .map_err(|e| format!("Offline Iconify set download failed: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn list_offline_iconify_sets(
    state: State<'_, UndoManagerState>,
) -> Result<Vec<OfflineIconifySetBundle>, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list_offline_iconify_sets_with_store(&svc.store))
        .await
        .map_err(|e| format!("Failed listing offline Iconify sets: {e}"))?
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn delete_offline_iconify_set(
    prefix: String,
    state: State<'_, UndoManagerState>,
) -> Result<(), String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        delete_offline_iconify_set_with_store(&svc.store, &prefix)
    })
    .await
    .map_err(|e| format!("Failed removing offline Iconify set: {e}"))?
}

#[cfg_attr(feature = "tauri-shell", tauri::command)]
pub fn online_list_icon_sets() -> Vec<OnlineIconSetSpec> {
    list_verified_online_sets()
}

#[cfg(feature = "tauri-shell")]
#[tauri::command(async)]
pub async fn online_search_icons(
    state: State<'_, UndoManagerState>,
    query: String,
    prefix: Option<String>,
    limit: Option<u32>,
) -> Result<OnlineIconSearchResponse, String> {
    let svc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = iconify_strict_policy();
        search_online_icons_with_store(
            &svc.store,
            ICONIFY_API_BASE,
            &policy,
            &query,
            prefix.as_deref(),
            limit.unwrap_or(48),
        )
    })
    .await
    .map_err(|e| format!("Online catalog search failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::paths::AppPaths;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tempfile::tempdir;

    #[test]
    fn test_iconify_online_search_mock_sanitizes_svg_and_enforces_offline_policy() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();

        let server = std::thread::spawn(move || {
            let search_body = serde_json::json!({
                "icons": ["mdi:music", "mdi:unsafe-test"],
                "total": 2,
                "limit": 48,
                "start": 0
            })
            .to_string();
            let icons_body = serde_json::json!({
                "prefix": "mdi",
                "width": 24,
                "height": 24,
                "icons": {
                    "music": {
                        "body": "<path fill=\"currentColor\" d=\"M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3h-6z\"/>"
                    },
                    "unsafe-test": {
                        "body": "<script>alert(1)</script><path d=\"M0 0h24v24H0z\" fill=\"javascript:evil()\"/><circle cx=\"12\" cy=\"12\" r=\"6\" fill=\"#FF0000\"/>"
                    }
                }
            })
            .to_string();

            for stream in listener.incoming() {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("GET /search") {
                    &search_body
                } else {
                    &icons_body
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let policy = DownloadPolicy {
            require_https: false,
            block_private_ips: false,
            allowed_hosts: vec!["127.0.0.1".to_string()],
            max_redirects: 2,
            max_bytes: 2 * 1024 * 1024,
            timeout: std::time::Duration::from_secs(5),
        };
        let base_url = format!("http://127.0.0.1:{port}");

        // 1. Default offline lock must reject online catalog requests
        assert!(
            search_online_icons_with_store(&store, &base_url, &policy, "music", None, 24).is_err()
        );

        // 2. Enable online providers and reject disallowed prefix
        let mut settings = store.get_library_settings().unwrap();
        settings.disable_all_online_providers = false;
        settings.hide_online_collections = false;
        store.save_library_settings(&settings).unwrap();
        assert!(
            search_online_icons_with_store(
                &store,
                &base_url,
                &policy,
                "music",
                Some("proprietary-unknown"),
                24
            )
            .is_err()
        );

        // 3. Valid search returns sanitized shapes without scripts or unsafe attributes, then hits cache
        let res =
            search_online_icons_with_store(&store, &base_url, &policy, "music", Some("mdi"), 24)
                .unwrap();
        assert!(!res.from_cache);
        assert_eq!(res.items.len(), 2);
        assert_eq!(res.items[0].id, "mdi:music");
        assert_eq!(res.items[0].license, "Apache-2.0");
        assert!(!res.items[0].shapes.is_empty());

        let unsafe_item = &res.items[1];
        assert!(unsafe_item.shapes.iter().all(|s| s.tag != "script"));
        assert!(!unsafe_item.shapes[0].attrs.contains_key("fill"));

        let cached_res =
            search_online_icons_with_store(&store, &base_url, &policy, "music", Some("mdi"), 24)
                .unwrap();
        assert!(cached_res.from_cache);
        assert_eq!(cached_res.items.len(), 2);

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = server.join();
    }

    #[test]
    fn test_iconify_svg_group_scope_and_empty_batch_not_cached() {
        let (_mode, shapes) = parse_safe_svg_shapes(
            r##"<g fill="#FF0000" stroke="#00FF00" stroke-width="2"><path d="M0 0h10v10z"/></g><circle cx="5" cy="5" r="3"/>"##,
            0,
        )
        .unwrap();
        assert_eq!(shapes.len(), 2);
        assert_eq!(
            shapes[0].attrs.get("fill").and_then(|v| v.as_str()),
            Some("#FF0000")
        );
        assert_eq!(
            shapes[0].attrs.get("stroke").and_then(|v| v.as_str()),
            Some("#00FF00")
        );
        assert_eq!(
            shapes[0].attrs.get("sw").and_then(|v| v.as_f64()),
            Some(2.0)
        );
        assert!(
            !shapes[1].attrs.contains_key("fill"),
            "fill from closed <g> must not leak to sibling outside </g>: {:?}",
            shapes[1].attrs
        );
        assert!(
            !shapes[1].attrs.contains_key("stroke"),
            "stroke from closed <g> must not leak to sibling outside </g>"
        );

        let tmp = tempfile::tempdir().unwrap();
        let store = StorageStore::open(crate::storage::paths::AppPaths::with_roots(
            tmp.path().join("data"),
            tmp.path().join("legacy"),
        ))
        .unwrap();
        let mut settings = store.get_library_settings().unwrap();
        settings.disable_all_online_providers = false;
        settings.hide_online_collections = false;
        store.save_library_settings(&settings).unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_flag = stop.clone();

        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut batch_calls = 0usize;
            for stream in listener.incoming() {
                if stop_flag.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("GET /search") {
                    let body =
                        serde_json::json!({ "icons": ["mdi:music"], "total": 1 }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    batch_calls += 1;
                    if batch_calls == 1 {
                        let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(resp.as_bytes());
                    } else {
                        let body = serde_json::json!({
                            "prefix": "mdi",
                            "width": 24,
                            "height": 24,
                            "icons": { "music": { "body": "<path d=\"M0 0h24v24H0z\"/>" } }
                        })
                        .to_string();
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                }
            }
        });

        let policy = DownloadPolicy {
            require_https: false,
            block_private_ips: false,
            allowed_hosts: vec!["127.0.0.1".to_string()],
            max_redirects: 0,
            max_bytes: 2 * 1024 * 1024,
            timeout: std::time::Duration::from_secs(5),
        };
        let base_url = format!("http://127.0.0.1:{port}");

        let first = search_online_icons_with_store(
            &store,
            &base_url,
            &policy,
            "retry-test",
            Some("mdi"),
            10,
        )
        .unwrap();
        assert!(first.items.is_empty());

        let second = search_online_icons_with_store(
            &store,
            &base_url,
            &policy,
            "retry-test",
            Some("mdi"),
            10,
        )
        .unwrap();
        assert!(
            !second.from_cache && second.items.len() == 1,
            "Failed batch response must not poison cache for subsequent retries: {second:?}"
        );

        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = server.join();
    }

    #[test]
    fn test_download_iconify_set_offline_caches_and_loads_when_offline_locked() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::with_roots(tmp.path().join("data"), tmp.path().join("legacy"));
        let store = StorageStore::open(paths).unwrap();
        let mut settings = store.get_library_settings().unwrap();
        settings.disable_all_online_providers = false;
        store.save_library_settings(&settings).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();

        let server = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("GET /collection") {
                    let body = serde_json::json!({
                        "prefix": "fluent",
                        "total": 2,
                        "categories": {
                            "Media": ["music-note", "camera"]
                        },
                        "uncategorized": []
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else if req.contains("GET /fluent.json") {
                    let body = serde_json::json!({
                        "prefix": "fluent",
                        "width": 24,
                        "height": 24,
                        "icons": {
                            "music-note": { "body": "<path d=\"M0 0h24v24H0z\"/>" },
                            "camera": { "body": "<circle cx=\"12\" cy=\"12\" r=\"8\"/>" }
                        }
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let policy = DownloadPolicy {
            require_https: false,
            block_private_ips: false,
            allowed_hosts: vec!["127.0.0.1".to_string()],
            max_redirects: 0,
            max_bytes: 2 * 1024 * 1024,
            timeout: std::time::Duration::from_secs(5),
        };
        let base_url = format!("http://127.0.0.1:{port}");

        let downloaded = download_iconify_set_offline_with_store(
            &store,
            &base_url,
            &policy,
            "fluent",
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(downloaded.prefix, "fluent");
        assert_eq!(downloaded.icon_count, 2);

        stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        let _ = server.join();

        // Turn Offline Lock ON and verify downloaded Iconify set remains loadable offline
        settings.disable_all_online_providers = true;
        store.save_library_settings(&settings).unwrap();

        let sets = list_offline_iconify_sets_with_store(&store).unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].prefix, "fluent");
        assert_eq!(sets[0].items.len(), 2);
        assert_eq!(sets[0].items[0].category.as_deref(), Some("Media"));
    }
}
