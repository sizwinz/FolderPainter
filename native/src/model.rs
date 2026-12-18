//! Editor and review state. No path is a target until it passes the native validator.
use crate::views::history_conflict::HistoryConflict;
use folderpainter_lib::native_bridge::{
    BatchOperationResult, DesignOptions, LibraryIconView, NativeBridge, PresetColor, StickerLayer,
    UndoActionOutcome, UndoStateInfo, catalog, gallery,
};
use gpui::{Hsla, hsla, rgb};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Colors,
    Create,
    Library,
    Community,
    Packs,
    Gallery,
    History,
    Settings,
}

impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Self::Colors => "Colors",
            Self::Create => "Create",
            Self::Library => "My Icons",
            Self::Packs | Self::Community | Self::Gallery => "Icons & Packs",
            Self::History => "History",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    Hue,
    Saturation,
    Lightness,
    CoverSize,
    CoverX,
    CoverY,
    CoverRotation,
    StickerSize,
    StickerX,
    StickerY,
    StickerRotation,
    TextSize,
    TextX,
    TextY,
    TextRotation,
    Opacity,
}

impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Lightness => "Lightness",
            Self::CoverSize => "Zoom",
            Self::StickerSize | Self::TextSize => "Size",
            Self::CoverRotation | Self::StickerRotation | Self::TextRotation => "Rotation",
            Self::CoverX | Self::StickerX | Self::TextX => "Horizontal",
            Self::CoverY | Self::StickerY | Self::TextY => "Vertical",
            Self::Opacity => "Opacity",
        }
    }

    pub fn limits(self) -> (i32, i32) {
        match self {
            Self::Hue => (0, 359),
            Self::CoverSize => (20, 500),
            Self::StickerSize => (15, 100),
            Self::TextSize => (35, 270),
            Self::CoverRotation | Self::StickerRotation | Self::TextRotation => (-180, 180),

            Self::CoverX
            | Self::CoverY
            | Self::StickerX
            | Self::StickerY
            | Self::TextX
            | Self::TextY => (-256, 256),
            _ => (0, 100),
        }
    }

    pub fn clamp(self, v: i32) -> i32 {
        let (min, max) = self.limits();
        v.clamp(min, max)
    }

    pub fn read_exact(self, d: &DesignOptions) -> f32 {
        match self {
            Self::Hue => d.hue,
            Self::Saturation => d.saturation * 100.,
            Self::Lightness => d.lightness * 100.,
            Self::CoverSize => d.cover_scale.unwrap_or(1.) * 100.,
            Self::CoverX => d.cover_offset_x.unwrap_or(0.),
            Self::CoverY => d.cover_offset_y.unwrap_or(0.),
            Self::StickerSize => d.sticker_scale * 100.,
            Self::StickerX => d.sticker_offset_x,
            Self::StickerY => d.sticker_offset_y,
            Self::Opacity => d.sticker_opacity * 100.,
            Self::CoverRotation => d.cover_rotation_deg.unwrap_or_default(),
            Self::StickerRotation => d.sticker_rotation_deg.unwrap_or_default(),
            Self::TextSize => d.text_scale.unwrap_or(1.) * 100.,
            Self::TextX => d.text_offset_x.unwrap_or_default(),
            Self::TextY => d.text_offset_y.unwrap_or_default(),
            Self::TextRotation => d.text_rotation_deg.unwrap_or_default(),
        }
    }

    pub fn write_exact(self, d: &mut DesignOptions, value: f32) {
        let (min, max) = self.limits();
        let v = value.clamp(min as f32, max as f32);
        match self {
            Self::Hue => d.hue = v,
            Self::Saturation => d.saturation = v / 100.,
            Self::Lightness => d.lightness = v / 100.,
            Self::CoverSize => d.cover_scale = Some(v / 100.),
            Self::CoverX => d.cover_offset_x = Some(v),
            Self::CoverY => d.cover_offset_y = Some(v),
            Self::StickerSize => d.sticker_scale = v / 100.,
            Self::StickerX => d.sticker_offset_x = v,
            Self::StickerY => d.sticker_offset_y = v,
            Self::Opacity => d.sticker_opacity = v / 100.,
            Self::CoverRotation => d.cover_rotation_deg = Some(v),
            Self::StickerRotation => d.sticker_rotation_deg = Some(v),
            Self::TextSize => d.text_scale = Some(v / 100.),
            Self::TextX => d.text_offset_x = Some(v),
            Self::TextY => d.text_offset_y = Some(v),
            Self::TextRotation => d.text_rotation_deg = Some(v),
        }
    }

    pub fn is_sticker(self) -> bool {
        matches!(
            self,
            Self::StickerSize
                | Self::StickerX
                | Self::StickerY
                | Self::StickerRotation
                | Self::Opacity
        )
    }
    pub fn read_sticker(self, sticker: &StickerLayer) -> Option<f32> {
        Some(match self {
            Self::StickerSize => sticker.scale * 100.,
            Self::StickerX => sticker.offset_x,
            Self::StickerY => sticker.offset_y,
            Self::StickerRotation => sticker.rotation_deg.unwrap_or_default(),
            Self::Opacity => sticker.opacity * 100.,
            _ => return None,
        })
    }
    pub fn write_sticker(self, sticker: &mut StickerLayer, value: f32) {
        let (min, max) = self.limits();
        let value = value.clamp(min as f32, max as f32);
        match self {
            Self::StickerSize => sticker.scale = value / 100.,
            Self::StickerX => sticker.offset_x = value,
            Self::StickerY => sticker.offset_y = value,
            Self::StickerRotation => sticker.rotation_deg = Some(value),
            Self::Opacity => sticker.opacity = value / 100.,
            _ => {}
        }
    }

    pub fn is_placement(self) -> bool {
        !matches!(self, Self::Hue | Self::Saturation | Self::Lightness)
    }

    pub fn parse_exact(self, text: &str) -> Result<f32, String> {
        let (min, max) = self.limits();
        let value = text.trim();
        let value = value.strip_suffix(self.unit()).unwrap_or(value).trim();
        value
            .parse::<f32>()
            .ok()
            .filter(|v| (min as f32..=max as f32).contains(v))
            .ok_or_else(|| {
                format!(
                    "Enter {} between {min} and {max} {}.",
                    self.label().to_lowercase(),
                    self.unit()
                )
            })
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Hue | Self::CoverRotation | Self::StickerRotation | Self::TextRotation => "°",
            Self::CoverX
            | Self::CoverY
            | Self::StickerX
            | Self::StickerY
            | Self::TextX
            | Self::TextY => "px",
            _ => "%",
        }
    }
}

pub fn from_hex(value: &str) -> Result<Hsla, String> {
    let raw = value.trim();
    let v = raw.strip_prefix('#').unwrap_or(raw);
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use six digits, like #1E88E5.".into());
    }
    Ok(rgb(u32::from_str_radix(v, 16).map_err(|e| e.to_string())?).into())
}

pub fn color_for(d: &DesignOptions) -> PresetColor {
    let color = hsla(d.hue / 360., d.saturation, d.lightness, 1.).to_rgb();
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        (color.r * 255.).round() as u8,
        (color.g * 255.).round() as u8,
        (color.b * 255.).round() as u8
    );
    PresetColor {
        name: format!("Custom {hex}"),
        hex,
        hue: d.hue,
        saturation: d.saturation,
        lightness: d.lightness,
    }
}

pub fn tint(d: &mut DesignOptions, p: &PresetColor) {
    d.hue = p.hue;
    d.saturation = p.saturation;
    d.lightness = p.lightness;
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub icon: catalog::Icon,
    pub color: PresetColor,
    pub ink: u32,
}

#[derive(Clone, Debug)]
pub enum Choice {
    Symbol(Box<Symbol>),
    Artwork(Arc<gallery::GalleryItem>),
    #[cfg(feature = "personal-community-testing")]
    PersonalArtwork(
        Arc<folderpainter_lib::native_bridge::community_gallery::personal::PersonalPreview>,
    ),
    Color(PresetColor),
    Design(Box<DesignOptions>, String),
    Saved {
        id: String,
        name: String,
        preview: Option<String>,
    },
}

impl Choice {
    pub fn saved(icon: &LibraryIconView) -> Result<Self, String> {
        if !icon.file_exists {
            return Err("Icon file missing. Import it again to continue.".into());
        }
        Ok(Self::Saved {
            id: icon.id.clone(),
            name: icon.display_name.clone(),
            preview: icon.preview_data_url.clone(),
        })
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Color(p) => &p.name,
            Self::Symbol(s) => &s.icon.name,
            Self::Artwork(item) => &item.name,
            #[cfg(feature = "personal-community-testing")]
            Self::PersonalArtwork(item) => item.item().name(),
            Self::Design(..) => "Custom design",
            Self::Saved { name, .. } => name,
        }
    }

    pub fn pixels(&self) -> Result<image::RgbaImage, String> {
        match self {
            Self::Symbol(s) => {
                NativeBridge::preview_bundled_icon_canvas(&s.icon.id, &s.color, s.ink)
            }
            Self::Color(p) => NativeBridge::preview_canvas(p),
            Self::Design(options, _) => NativeBridge::preview_design_canvas(options),
            #[cfg(feature = "personal-community-testing")]
            Self::PersonalArtwork(item) => Ok(item.pixels().clone()),
            Self::Artwork(item) => {
                let png = NativeBridge::decode_preview(&item.preview_data_url)?;
                image::load_from_memory_with_format(&png, image::ImageFormat::Png)
                    .map(image::DynamicImage::into_rgba8)
                    .map_err(|err| format!("Could not load the folder artwork: {err}"))
            }
            Self::Saved { preview, .. } => {
                let png = NativeBridge::decode_preview(
                    preview
                        .as_deref()
                        .ok_or("This icon has no preview. Re-import it before painting.")?,
                )?;
                image::load_from_memory_with_format(&png, image::ImageFormat::Png)
                    .map(image::DynamicImage::into_rgba8)
                    .map_err(|e| format!("Could not load this icon's preview: {e}"))
            }
        }
    }
}

/// Only a checked, concrete selection can be turned into a reviewed write.
/// Keep root order stable: the first item's icon supplies the Before view.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    roots: Vec<PathBuf>,
    pub recursive: bool,
    pub folders: usize,
    pub skipped: usize,
    pub fingerprint: String,
    pub current_png: Option<Vec<u8>>,
    pub design_json: Option<String>,
    pub saved_source: Option<TrackedDesign>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackedDesign {
    pub id: String,
    pub ico_sha256: String,
}

impl Target {
    pub fn load(
        b: &NativeBridge,
        mut roots: Vec<PathBuf>,
        recursive: bool,
    ) -> Result<Self, String> {
        let mut seen = std::collections::HashSet::new();
        roots.retain(|p| seen.insert(p.clone()));
        let first = roots.first().ok_or("Choose at least one folder.")?;
        let (folders, skipped, fingerprint) = NativeBridge::scope_snapshot_many(&roots, recursive)?;
        if folders == 0 {
            return Err("No eligible folders here. Choose another folder.".into());
        }
        if !recursive && folders < roots.len() {
            return Err("Two selected paths refer to the same folder. Choose it only once.".into());
        }
        let current_png = b.current_icon_preview(first)?;
        let details = if current_png.is_some() && roots.len() == 1 {
            b.current_design(first).ok()
        } else {
            None
        };
        let saved_source = details
            .as_ref()
            .filter(|info| info.is_library_icon_current)
            .and_then(|info| {
                Some(TrackedDesign {
                    id: info.source_icon_id.clone()?,
                    ico_sha256: info.ico_sha256.clone()?,
                })
            });
        let design_json = details.and_then(|info| info.design_json);
        Ok(Self {
            roots,
            recursive,
            folders,
            skipped,
            fingerprint,
            current_png,
            design_json,
            saved_source,
        })
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
    pub fn first(&self) -> &Path {
        &self.roots[0]
    }
    pub fn multiple(&self) -> bool {
        self.roots.len() > 1
    }

    pub fn name(&self) -> String {
        if self.multiple() {
            format!("{} + {} more", basename(self.first()), self.roots.len() - 1)
        } else {
            basename(self.first())
        }
    }

    pub fn scope(&self) -> String {
        if self.recursive {
            let skipped = if self.skipped > 0 {
                format!(" · {} links skipped", self.skipped)
            } else {
                String::new()
            };
            format!(
                "{} total, including subfolders{skipped}",
                count(self.folders)
            )
        } else if self.multiple() {
            format!("{} · selected only", count(self.folders))
        } else {
            "This folder only".into()
        }
    }

    /// Keep the desktop confirmation dialog usable even for large drops.
    /// The preceding destination manager lists every selected root.
    pub fn review_paths(&self) -> String {
        let mut lines: Vec<_> = self
            .roots
            .iter()
            .take(5)
            .map(|p| p.display().to_string())
            .collect();
        if self.roots.len() > lines.len() {
            lines.push(format!(
                "+ {} more selected folders. See Manage for all paths.",
                self.roots.len() - lines.len()
            ));
        }
        lines.join("\n")
    }

    fn recheck(&self, b: &NativeBridge) -> Result<(), String> {
        if Self::load(b, self.roots.clone(), self.recursive)? != *self {
            return Err(
                "A destination changed. Select the folders again to review the new scope.".into(),
            );
        }
        Ok(())
    }
}

pub fn basename(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub fn count(n: usize) -> String {
    format!("{n} folder{}", if n == 1 { "" } else { "s" })
}

#[derive(Clone)]
pub enum Change {
    Paint {
        target: Box<Target>,
        choice: Choice,
        portable: bool,
    },
    Restore(Box<Target>),
    Undo {
        id: String,
        path: String,
        affected: u32,
    },
    Redo {
        id: String,
        path: String,
        affected: u32,
    },
    Recover {
        id: String,
        path: String,
        applied: usize,
        total: usize,
    },
}

/// The recovery list may also contain the exact saved Redo entry named by a
/// durable marker. A regular unfinished operation lives on the journal stack.
pub(super) fn is_quarantined_redo(history: &UndoStateInfo, id: &str) -> bool {
    history.interrupted_operations.iter().any(|op| op.id == id)
        && history.redo_stack.iter().any(|op| op.id == id)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Quiet,
    Hint(String),
    Good(String),
    Warn(String),
    Conflict(HistoryConflict),
}

impl Notice {
    pub fn text(&self) -> &str {
        match self {
            Self::Quiet => "",
            Self::Conflict(c) => c.summary(),
            Self::Good(s) | Self::Hint(s) | Self::Warn(s) => s,
        }
    }
    pub fn batch(r: &BatchOperationResult, action: &str, root: &str) -> Self {
        if r.status == "completed"
            && !r.cancelled
            && r.failed == 0
            && r.skipped == 0
            && r.rolled_back == 0
            && r.succeeded > 0
        {
            return Self::Good(format!(
                "{action} · {root} · {}",
                count(r.succeeded as usize)
            ));
        }
        let reason = r
            .error_summary
            .as_deref()
            .or_else(|| r.errors.first().map(String::as_str))
            .unwrap_or("Check the folder and History before retrying.");
        Self::Warn(format!(
            "{root} · {} · {} succeeded, {} failed, {} skipped, {} rolled back. {reason}",
            r.status.replace('_', " "),
            r.succeeded,
            r.failed,
            r.skipped,
            r.rolled_back
        ))
    }
    pub fn append_warning(&mut self, warning: String) {
        match self {
            Self::Conflict(c) => c.append_warning(&warning),
            _ => *self = Self::Warn(format!("{} · {warning}", self.text())),
        }
    }
    pub fn history(r: &UndoActionOutcome, action: &str, root: &str) -> Self {
        if let Some(c) = HistoryConflict::from_outcome(r, action, root) {
            return Self::Conflict(c);
        }
        if r.status == "completed" && r.conflicts.is_empty() {
            return Self::Good(format!("{action} · {root}"));
        }
        Self::Warn(format!(
            "{root} · {} ({} conflicts). {}",
            r.status.replace('_', " "),
            r.conflicts.len(),
            r.message
                .as_deref()
                .unwrap_or("Check History before retrying.")
        ))
    }
}

impl Change {
    pub fn title(&self) -> String {
        match self {
            Self::Paint { target, .. } => format!("Paint {}?", count(target.folders)),
            Self::Restore(target) => {
                format!("Restore the default icon on {}?", count(target.folders))
            }
            Self::Undo { affected, .. } => {
                format!("Undo the change to {}?", count(*affected as usize))
            }
            Self::Redo { affected, .. } => {
                format!("Redo the change to {}?", count(*affected as usize))
            }
            Self::Recover { .. } => "Keep recorded changes?".into(),
        }
    }
    #[cfg(test)]
    pub fn details(&self) -> String {
        match self {
            Self::Paint {
                target,
                choice,
                portable,
            } => format!(
                "{}\n{}\nNew icon: {}\n{}\n\nThis changes real Windows folder icons.",
                target.review_paths(),
                target.scope(),
                choice.label(),
                if *portable {
                    "Copy the icon into each destination."
                } else {
                    "Use the icon from the preview library."
                }
            ),
            Self::Restore(t) => format!(
                "{}\n{}\nThis removes the custom icon. Undo is separate.",
                t.review_paths(),
                t.scope()
            ),
            Self::Undo { path, .. } | Self::Redo { path, .. } => {
                format!(
                    "{path}\nThis affects the recorded folders, not the current selection. Review individual paths in History → Details."
                )
            }
            Self::Recover {
                path,
                applied,
                total,
                ..
            } => format!(
                "{path}\n{applied} of {total} changes were recorded. Keep them and skip unfinished items. Unrecorded changes may remain; check the folders in Explorer."
            ),
        }
    }
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Paint { .. } => "Paint",
            Self::Restore(_) => "Restore default",
            Self::Undo { .. } => "Undo",
            Self::Redo { .. } => "Redo",
            Self::Recover { .. } => "Keep changes",
        }
    }
    pub fn reviewed_job(&self, bridge: &NativeBridge) -> Option<NativeBridge> {
        match self {
            Self::Paint { target: t, .. } | Self::Restore(t) => {
                Some(bridge.for_targets(t.roots(), &t.fingerprint))
            }
            _ => None,
        }
    }
    pub fn can_cancel(&self) -> bool {
        matches!(self, Self::Paint { .. } | Self::Restore(_))
    }
    pub fn run(self, b: &NativeBridge) -> Result<(Notice, Option<String>), String> {
        match self {
            Self::Paint {
                target: t,
                choice,
                portable,
            } => {
                t.recheck(b)?;
                let result = match choice {
                    Choice::Color(c) => b.apply_color(t.first(), &c, t.recursive, portable),
                    Choice::Symbol(s) => b.apply_bundled_icon(
                        t.first(),
                        &s.icon.id,
                        &s.color,
                        s.ink,
                        t.recursive,
                        portable,
                    ),
                    #[cfg(feature = "personal-community-testing")]
                    Choice::PersonalArtwork(item) => {
                        b.apply_personal_icon(t.first(), &item, t.recursive, portable)
                    }
                    Choice::Artwork(item) => {
                        b.apply_gallery_item(t.first(), &item, t.recursive, portable)
                    }
                    Choice::Design(d, badge) => {
                        b.apply_design_with_badge(t.first(), &d, &badge, t.recursive, portable)
                    }
                    Choice::Saved { id, .. } => {
                        b.apply_library(t.first(), &id, t.recursive, portable)
                    }
                }?;
                Ok((
                    Notice::batch(&result, "Painted", &t.name()),
                    Some(result.operation_id),
                ))
            }
            Self::Restore(t) => {
                t.recheck(b)?;
                let result = b.restore(t.first(), t.recursive)?;
                Ok((
                    Notice::batch(&result, "Restored default", &t.name()),
                    Some(result.operation_id),
                ))
            }
            Self::Undo { id, path, .. } => Ok((
                Notice::history(&b.undo(Some(&id))?, "Undone", &path),
                Some(id),
            )),
            Self::Redo { id, path, .. } => {
                if b.history()?.last_redo.as_ref().map(|x| &x.id) != Some(&id) {
                    return Err(
                        "History changed. Reopen History and review the latest change.".into(),
                    );
                }
                Ok((Notice::history(&b.redo()?, "Redone", &path), Some(id)))
            }
            Self::Recover { id, path, .. } => {
                let result = b.recover_interrupted(&id, "keep")?;
                Ok((
                    Notice::Warn(format!(
                        "{path} · Kept {} recorded changes. Check the folders in Explorer.",
                        result.succeeded
                    )),
                    Some(id),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderpainter_lib::commands::undo::{InterruptedOperationInfo, UndoEntry};

    #[test]
    fn a_redo_is_quarantined_only_when_also_reported_as_interrupted() {
        let redo_entry = |id: &str| UndoEntry {
            id: id.into(),
            folder_path: String::new(),
            folder_name: String::new(),
            previous_icon: None,
            new_icon: None,
            action_type: "apply".into(),
            recursive: false,
            timestamp: 0,
            preview_data_url: None,
            affected_count: 1,
            is_legacy_unrecoverable: false,
            status: "completed".into(),
        };
        let interrupted = |id: &str| InterruptedOperationInfo {
            id: id.into(),
            action_type: "apply".into(),
            root_folder_path: String::new(),
            root_folder_name: String::new(),
            recursive: false,
            created_at: 0,
            total_items: 1,
            applied_items: 0,
        };
        let history = UndoStateInfo {
            can_undo: false,
            can_redo: true,
            undo_count: 0,
            redo_count: 2,
            last_undo: None,
            last_redo: Some(redo_entry("clean-redo")),
            undo_stack: Vec::new(),
            redo_stack: vec![redo_entry("quarantined-redo"), redo_entry("clean-redo")],
            interrupted_operations: vec![
                interrupted("unfinished-apply"),
                interrupted("quarantined-redo"),
            ],
            storage_warning: None,
        };

        assert!(is_quarantined_redo(&history, "quarantined-redo"));
        assert!(!is_quarantined_redo(&history, "unfinished-apply"));
        assert!(!is_quarantined_redo(&history, "clean-redo"));
        assert!(!is_quarantined_redo(&history, "missing"));
    }

    #[test]
    fn color_values_stay_in_bounds() {
        let mut d = DesignOptions::default();
        Channel::Hue.write_exact(&mut d, 900.);
        Channel::Opacity.write_exact(&mut d, -4.);
        assert_eq!(d.hue, 359.);
        assert_eq!(d.sticker_opacity, 0.);
        assert!(from_hex("12").is_err());
        assert!(from_hex("€€").is_err());
        let h = from_hex("#9173E8").unwrap();
        d.hue = h.h * 360.;
        d.saturation = h.s;
        d.lightness = h.l;
        assert_eq!(color_for(&d).hex, "#9173E8");
    }
    #[test]
    fn live_frame_pixels_match_the_same_previews_used_when_saving() {
        for hue in [0.0, 44.0, 126.0, 221.0, 359.0] {
            let d = DesignOptions {
                hue,
                saturation: 0.88,
                lightness: 0.51,
                ..DesignOptions::default()
            };
            let c = color_for(&d);
            let live = Choice::Color(c.clone()).pixels().unwrap();
            let stored = image::load_from_memory(&NativeBridge::preview(&c).unwrap())
                .unwrap()
                .into_rgba8();
            assert_eq!(live, stored);
        }
        let d = DesignOptions {
            hue: 273.0,
            saturation: 0.83,
            lightness: 0.46,
            ..DesignOptions::default()
        };
        let stored = image::load_from_memory(&NativeBridge::preview_design(&d).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(
            Choice::Design(Box::new(d), String::new()).pixels().unwrap(),
            stored
        );
    }
    #[test]
    fn manual_placement_retains_fractional_values_and_rejects_invalid_input() {
        let mut d = DesignOptions::default();
        let v = Channel::TextX.parse_exact("12.25 px").unwrap();
        Channel::TextX.write_exact(&mut d, v);
        let v = Channel::CoverRotation.parse_exact("-45°").unwrap();
        Channel::CoverRotation.write_exact(&mut d, v);
        assert_eq!(d.text_offset_x, Some(12.25));
        assert_eq!(d.cover_rotation_deg, Some(-45.));
        assert!(Channel::CoverRotation.parse_exact("NaN").is_err());
        assert!(Channel::CoverRotation.parse_exact("181").is_err());
        assert!(Channel::TextY.parse_exact("-257").is_err());
    }

    #[test]
    fn recursive_review_names_root_and_scope() {
        let t = Target {
            roots: vec!["Projects/Fonts".into()],
            recursive: true,
            folders: 9,
            skipped: 2,
            fingerprint: "test".into(),
            current_png: None,
            design_json: None,
            saved_source: None,
        };
        let r = Change::Restore(Box::new(t));
        assert!(r.title().contains("9 folders"));
        assert!(r.details().contains("Fonts"));
        assert!(r.details().contains("2 links skipped"));
        assert!(r.details().contains("including subfolders"));
    }
    #[test]
    fn review_separates_selected_roots_from_unique_recursive_members() {
        let mut t = Target {
            roots: vec!["Projects/Fonts".into(), "Projects".into()],
            recursive: false,
            folders: 2,
            skipped: 0,
            fingerprint: "two".into(),
            current_png: None,
            design_json: None,
            saved_source: None,
        };
        assert_eq!(t.scope(), "2 folders · selected only");
        assert_eq!(t.name(), "Fonts + 1 more");
        assert_eq!(t.review_paths(), "Projects/Fonts\nProjects");
        t.recursive = true;
        t.folders = 11;
        assert_eq!(t.scope(), "11 folders total, including subfolders");
        t.roots
            .extend((0..8).map(|n| PathBuf::from(format!("Folder {n}"))));
        assert!(
            t.review_paths()
                .ends_with("+ 5 more selected folders. See Manage for all paths.")
        );
        assert_eq!(t.roots().len(), 10);
    }
    #[test]
    fn rollback_is_not_presented_as_success() {
        let mut r = BatchOperationResult {
            operation_id: "op".into(),
            status: "partial_failed".into(),
            succeeded: 5,
            failed: 2,
            skipped: 1,
            rolled_back: 5,
            cancelled: false,
            is_atomic: true,
            errors: vec!["Access denied".into()],
            error_summary: None,
        };
        let n = Notice::batch(&r, "Applied", "Photos");
        assert!(matches!(n, Notice::Warn(_)));
        assert!(n.text().contains("5 rolled back"));
        assert!(n.text().contains("Access denied"));
        r.status = "completed".into();
        r.failed = 0;
        r.skipped = 0;
        r.rolled_back = 0;
        assert!(matches!(
            Notice::batch(&r, "Applied", "Photos"),
            Notice::Good(_)
        ));
    }
}
