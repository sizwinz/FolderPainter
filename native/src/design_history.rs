//! Bounded, content-deduplicated in-memory undo/redo stack for the layered
//! icon designer. Embedded image strings are interned into shared immutable
//! `Arc<str>` buffers and capped by both entry count and unique retained bytes.
use crate::Layer;
use crate::layer_assets::LayerAssets;
use folderpainter_core::commands::icon_designer::{GradientOptions, StickerLayer};
use folderpainter_core::native_bridge::{DesignOptions, SavedDesignRevision};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Weak};

pub(crate) const DEFAULT_HISTORY_LIMIT: usize = 50;
pub(crate) const DEFAULT_HISTORY_MEMORY_BUDGET_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
struct ImagePool {
    buckets: HashMap<u64, Vec<Weak<str>>>,
}

impl ImagePool {
    fn hash_str(value: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    fn intern(&mut self, value: &str) -> Arc<str> {
        let key = Self::hash_str(value);
        let bucket = self.buckets.entry(key).or_default();
        let mut existing = None;
        bucket.retain(|weak| {
            let Some(arc) = weak.upgrade() else {
                return false;
            };
            if existing.is_none() && arc.as_ref() == value {
                existing = Some(Arc::clone(&arc));
            }
            true
        });
        if let Some(arc) = existing {
            return arc;
        }
        let arc: Arc<str> = Arc::from(value);
        bucket.push(Arc::downgrade(&arc));
        arc
    }

    fn intern_opt(&mut self, value: Option<&str>) -> Option<Arc<str>> {
        value.map(|s| self.intern(s))
    }

    fn prune(&mut self) {
        self.buckets.retain(|_, bucket| {
            bucket.retain(|weak| weak.strong_count() > 0);
            !bucket.is_empty()
        });
    }
}

#[derive(Clone)]
struct SharedStickerLayer {
    name: String,
    data_url: Arc<str>,
    selected_emoji: Option<String>,
    scale: f32,
    offset_x: f32,
    offset_y: f32,
    opacity: f32,
    rotation_deg: Option<f32>,
    tint_hex: Option<String>,
}

impl SharedStickerLayer {
    fn from_layer(layer: &StickerLayer, pool: &mut ImagePool) -> Self {
        Self {
            name: layer.name.clone(),
            data_url: pool.intern(&layer.data_url),
            selected_emoji: layer.selected_emoji.clone(),
            scale: layer.scale,
            offset_x: layer.offset_x,
            offset_y: layer.offset_y,
            opacity: layer.opacity,
            rotation_deg: layer.rotation_deg,
            tint_hex: layer.tint_hex.clone(),
        }
    }

    fn into_layer(self) -> StickerLayer {
        StickerLayer {
            name: self.name,
            data_url: self.data_url.as_ref().to_owned(),
            selected_emoji: self.selected_emoji,
            scale: self.scale,
            offset_x: self.offset_x,
            offset_y: self.offset_y,
            opacity: self.opacity,
            rotation_deg: self.rotation_deg,
            tint_hex: self.tint_hex,
        }
    }

    fn matches_layer(&self, other: &StickerLayer) -> bool {
        self.name == other.name
            && self.data_url.as_ref() == other.data_url
            && self.selected_emoji == other.selected_emoji
            && self.scale == other.scale
            && self.offset_x == other.offset_x
            && self.offset_y == other.offset_y
            && self.opacity == other.opacity
            && self.rotation_deg == other.rotation_deg
            && self.tint_hex == other.tint_hex
    }
}

#[derive(Clone)]
struct DesignScalars {
    hue: f32,
    saturation: f32,
    lightness: f32,
    gradient: Option<GradientOptions>,
    custom_cover_path: Option<String>,
    cover_fit_mode: Option<String>,
    cover_scale: Option<f32>,
    cover_offset_x: Option<f32>,
    cover_offset_y: Option<f32>,
    cover_rotation_deg: Option<f32>,
    sticker_path: Option<String>,
    sticker_scale: f32,
    sticker_offset_x: f32,
    sticker_offset_y: f32,
    sticker_opacity: f32,
    sticker_tint_hex: Option<String>,
    sticker_rotation_deg: Option<f32>,
    selected_emoji: Option<String>,
    text_color_hex: Option<String>,
    text_scale: Option<f32>,
    text_offset_x: Option<f32>,
    text_offset_y: Option<f32>,
    text_rotation_deg: Option<f32>,
    show_base: bool,
    show_cover: bool,
    show_sticker: bool,
    show_text: bool,
}

impl DesignScalars {
    fn from_design(d: &DesignOptions) -> Self {
        Self {
            hue: d.hue,
            saturation: d.saturation,
            lightness: d.lightness,
            gradient: d.gradient.clone(),
            custom_cover_path: d.custom_cover_path.clone(),
            cover_fit_mode: d.cover_fit_mode.clone(),
            cover_scale: d.cover_scale,
            cover_offset_x: d.cover_offset_x,
            cover_offset_y: d.cover_offset_y,
            cover_rotation_deg: d.cover_rotation_deg,
            sticker_path: d.sticker_path.clone(),
            sticker_scale: d.sticker_scale,
            sticker_offset_x: d.sticker_offset_x,
            sticker_offset_y: d.sticker_offset_y,
            sticker_opacity: d.sticker_opacity,
            sticker_tint_hex: d.sticker_tint_hex.clone(),
            sticker_rotation_deg: d.sticker_rotation_deg,
            selected_emoji: d.selected_emoji.clone(),
            text_color_hex: d.text_color_hex.clone(),
            text_scale: d.text_scale,
            text_offset_x: d.text_offset_x,
            text_offset_y: d.text_offset_y,
            text_rotation_deg: d.text_rotation_deg,
            show_base: d.show_base,
            show_cover: d.show_cover,
            show_sticker: d.show_sticker,
            show_text: d.show_text,
        }
    }
}

#[derive(Clone)]
pub(crate) struct DesignSnapshot {
    scalars: DesignScalars,
    custom_cover_data_url: Option<Arc<str>>,
    sticker_data_url: Option<Arc<str>>,
    text_overlay_data_url: Option<Arc<str>>,
    sticker_layers: Option<Vec<SharedStickerLayer>>,
    pub badge: String,
    pub active_sticker: Option<usize>,
    pub layer: Layer,
    pub layer_assets: LayerAssets,
    pub edit_origin: Option<SavedDesignRevision>,
}

impl DesignSnapshot {
    fn from_parts(
        design: &DesignOptions,
        badge: &str,
        active_sticker: Option<usize>,
        layer: Layer,
        layer_assets: LayerAssets,
        edit_origin: Option<SavedDesignRevision>,
        pool: &mut ImagePool,
    ) -> Self {
        let sticker_layers = design.sticker_layers.as_ref().map(|layers| {
            layers
                .iter()
                .map(|l| SharedStickerLayer::from_layer(l, pool))
                .collect()
        });
        Self {
            scalars: DesignScalars::from_design(design),
            custom_cover_data_url: pool.intern_opt(design.custom_cover_data_url.as_deref()),
            sticker_data_url: pool.intern_opt(design.sticker_data_url.as_deref()),
            text_overlay_data_url: pool.intern_opt(design.text_overlay_data_url.as_deref()),
            sticker_layers,
            badge: badge.to_owned(),
            active_sticker,
            layer,
            layer_assets,
            edit_origin,
        }
    }

    pub(crate) fn into_design(self) -> DesignOptions {
        let s = self.scalars;
        DesignOptions {
            hue: s.hue,
            saturation: s.saturation,
            lightness: s.lightness,
            gradient: s.gradient,
            custom_cover_path: s.custom_cover_path,
            custom_cover_data_url: self.custom_cover_data_url.map(|u| u.as_ref().to_owned()),
            cover_fit_mode: s.cover_fit_mode,
            cover_scale: s.cover_scale,
            cover_offset_x: s.cover_offset_x,
            cover_offset_y: s.cover_offset_y,
            cover_rotation_deg: s.cover_rotation_deg,
            sticker_path: s.sticker_path,
            sticker_data_url: self.sticker_data_url.map(|u| u.as_ref().to_owned()),
            sticker_scale: s.sticker_scale,
            sticker_offset_x: s.sticker_offset_x,
            sticker_offset_y: s.sticker_offset_y,
            sticker_opacity: s.sticker_opacity,
            sticker_tint_hex: s.sticker_tint_hex,
            sticker_rotation_deg: s.sticker_rotation_deg,
            selected_emoji: s.selected_emoji,
            sticker_layers: self.sticker_layers.map(|layers| {
                layers
                    .into_iter()
                    .map(SharedStickerLayer::into_layer)
                    .collect()
            }),
            text_overlay_data_url: self.text_overlay_data_url.map(|u| u.as_ref().to_owned()),
            text_color_hex: s.text_color_hex,
            text_scale: s.text_scale,
            text_offset_x: s.text_offset_x,
            text_offset_y: s.text_offset_y,
            text_rotation_deg: s.text_rotation_deg,
            show_base: s.show_base,
            show_cover: s.show_cover,
            show_sticker: s.show_sticker,
            show_text: s.show_text,
        }
    }

    pub(crate) fn take_parts(
        self,
    ) -> (
        DesignOptions,
        String,
        Option<usize>,
        Layer,
        LayerAssets,
        Option<SavedDesignRevision>,
    ) {
        let badge = self.badge;
        let active_sticker = self.active_sticker;
        let layer = self.layer;
        let layer_assets = self.layer_assets;
        let edit_origin = self.edit_origin;
        let design = DesignSnapshot {
            badge: String::new(),
            active_sticker: None,
            layer: Layer::Color,
            layer_assets: LayerAssets::default(),
            edit_origin: None,
            ..self
        }
        .into_design();
        (
            design,
            badge,
            active_sticker,
            layer,
            layer_assets,
            edit_origin,
        )
    }

    fn matches_state(
        &self,
        design: &DesignOptions,
        badge: &str,
        active_sticker: Option<usize>,
        layer: Layer,
        edit_origin: Option<&SavedDesignRevision>,
    ) -> bool {
        let s = &self.scalars;
        let opt_eq = |a: &Option<Arc<str>>, b: &Option<String>| match (a, b) {
            (Some(a), Some(b)) => a.as_ref() == b.as_str(),
            (None, None) => true,
            _ => false,
        };
        let stickers_eq = match (&self.sticker_layers, &design.sticker_layers) {
            (Some(a), Some(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(sa, sb)| sa.matches_layer(sb))
            }
            (None, None) => true,
            _ => false,
        };
        s.hue == design.hue
            && s.saturation == design.saturation
            && s.lightness == design.lightness
            && s.show_base == design.show_base
            && s.show_cover == design.show_cover
            && s.show_sticker == design.show_sticker
            && s.show_text == design.show_text
            && s.cover_fit_mode == design.cover_fit_mode
            && s.cover_scale == design.cover_scale
            && s.cover_offset_x == design.cover_offset_x
            && s.cover_offset_y == design.cover_offset_y
            && s.cover_rotation_deg == design.cover_rotation_deg
            && opt_eq(&self.custom_cover_data_url, &design.custom_cover_data_url)
            && opt_eq(&self.sticker_data_url, &design.sticker_data_url)
            && s.text_color_hex == design.text_color_hex
            && s.text_scale == design.text_scale
            && s.text_offset_x == design.text_offset_x
            && s.text_offset_y == design.text_offset_y
            && s.text_rotation_deg == design.text_rotation_deg
            && opt_eq(&self.text_overlay_data_url, &design.text_overlay_data_url)
            && s.gradient == design.gradient
            && stickers_eq
            && self.badge == badge
            && self.active_sticker == active_sticker
            && self.layer == layer
            && self.edit_origin.as_ref().map(|r| (&r.id, &r.name))
                == edit_origin.map(|r| (&r.id, &r.name))
    }

    fn visit_images(&self, mut visit: impl FnMut(&Arc<str>)) {
        if let Some(url) = &self.custom_cover_data_url {
            visit(url);
        }
        if let Some(url) = &self.sticker_data_url {
            visit(url);
        }
        if let Some(url) = &self.text_overlay_data_url {
            visit(url);
        }
        if let Some(layers) = &self.sticker_layers {
            for layer in layers {
                visit(&layer.data_url);
            }
        }
    }
}

pub(crate) struct DesignHistory {
    limit: usize,
    memory_budget: usize,
    undo_stack: VecDeque<DesignSnapshot>,
    redo_stack: Vec<DesignSnapshot>,
    pending_gesture: Option<DesignSnapshot>,
    pool: ImagePool,
}

impl Default for DesignHistory {
    fn default() -> Self {
        Self::with_limits(DEFAULT_HISTORY_LIMIT, DEFAULT_HISTORY_MEMORY_BUDGET_BYTES)
    }
}

impl DesignHistory {
    pub(crate) fn with_limits(limit: usize, memory_budget: usize) -> Self {
        Self {
            limit: limit.max(1),
            memory_budget,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            pending_gesture: None,
            pool: ImagePool::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_limit(limit: usize) -> Self {
        Self::with_limits(limit, DEFAULT_HISTORY_MEMORY_BUDGET_BYTES)
    }

    pub(crate) fn capture(
        &mut self,
        design: &DesignOptions,
        badge: &str,
        active_sticker: Option<usize>,
        layer: Layer,
        layer_assets: LayerAssets,
        edit_origin: Option<SavedDesignRevision>,
    ) -> DesignSnapshot {
        DesignSnapshot::from_parts(
            design,
            badge,
            active_sticker,
            layer,
            layer_assets,
            edit_origin,
            &mut self.pool,
        )
    }

    pub(crate) fn push(&mut self, snapshot: DesignSnapshot) {
        self.pending_gesture = None;
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.limit {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(snapshot);
        self.enforce_memory_budget();
    }

    pub(crate) fn begin_gesture(&mut self, snapshot: DesignSnapshot) {
        if self.pending_gesture.is_none() {
            self.pending_gesture = Some(snapshot);
        }
    }

    pub(crate) fn commit_gesture_state(
        &mut self,
        design: &DesignOptions,
        badge: &str,
        active_sticker: Option<usize>,
        layer: Layer,
        edit_origin: Option<&SavedDesignRevision>,
    ) {
        if let Some(before) = self.pending_gesture.take()
            && !before.matches_state(design, badge, active_sticker, layer, edit_origin)
        {
            self.push(before);
        }
    }

    #[cfg(test)]
    pub(crate) fn cancel_gesture(&mut self) {
        self.pending_gesture = None;
        self.pool.prune();
    }

    pub(crate) fn undo(&mut self, current: DesignSnapshot) -> Option<DesignSnapshot> {
        self.pending_gesture = None;
        let prev = self.undo_stack.pop_back()?;
        if self.redo_stack.len() >= self.limit {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(current);
        self.enforce_memory_budget();
        Some(prev)
    }

    pub(crate) fn redo(&mut self, current: DesignSnapshot) -> Option<DesignSnapshot> {
        self.pending_gesture = None;
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= self.limit {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(current);
        self.enforce_memory_budget();
        Some(next)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub(crate) fn unique_image_bytes(&self) -> usize {
        let mut seen = HashSet::<usize>::new();
        let mut total = 0usize;
        let mut count = |arc: &Arc<str>| {
            let ptr = arc.as_ptr() as *const () as usize;
            if seen.insert(ptr) {
                total = total.saturating_add(arc.len());
            }
        };
        for snap in self
            .undo_stack
            .iter()
            .chain(self.redo_stack.iter())
            .chain(self.pending_gesture.iter())
        {
            snap.visit_images(&mut count);
        }
        total
    }

    fn enforce_memory_budget(&mut self) {
        while self.unique_image_bytes() > self.memory_budget {
            if !self.undo_stack.is_empty() {
                self.undo_stack.pop_front();
            } else if !self.redo_stack.is_empty() {
                self.redo_stack.remove(0);
            } else {
                break;
            }
        }
        self.pool.prune();
    }

    pub(crate) fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_gesture = None;
        self.pool.prune();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(history: &mut DesignHistory, hue: f32, badge: &str) -> DesignSnapshot {
        let design = DesignOptions {
            hue,
            ..Default::default()
        };
        history.capture(
            &design,
            badge,
            None,
            Layer::Color,
            LayerAssets::default(),
            None,
        )
    }

    #[test]
    fn design_history_supports_mixed_undo_redo_coalescing_and_cap() {
        let mut history = DesignHistory::with_limit(50);
        let initial = snap(&mut history, 10., "");
        let step1 = snap(&mut history, 20., "A");
        history.push(initial);
        history.push(step1);

        // Gesture coalesces intermediate drag values into one undo entry.
        let g0 = snap(&mut history, 30., "A");
        let g1 = snap(&mut history, 40., "A");
        history.begin_gesture(g0);
        history.begin_gesture(g1);
        let committed = DesignOptions {
            hue: 50.,
            ..Default::default()
        };
        history.commit_gesture_state(&committed, "A", None, Layer::Color, None);
        assert!(history.can_undo());
        assert!(!history.can_redo());

        let cur = history.capture(
            &committed,
            "A",
            None,
            Layer::Color,
            LayerAssets::default(),
            None,
        );
        let u1 = history.undo(cur).unwrap();
        let (u1_design, u1_badge, u1_sticker, u1_layer, u1_assets, u1_origin) = u1.take_parts();
        assert_eq!(u1_design.hue, 30.);
        assert!(history.can_redo());

        let cur2 = history.capture(
            &u1_design, &u1_badge, u1_sticker, u1_layer, u1_assets, u1_origin,
        );
        let r1 = history.redo(cur2).unwrap();
        let (r1_design, r1_badge, r1_sticker, r1_layer, r1_assets, r1_origin) = r1.take_parts();
        assert_eq!(r1_design.hue, 50.);

        // New edit after undo clears redo stack.
        let cur3 = history.capture(
            &r1_design, &r1_badge, r1_sticker, r1_layer, r1_assets, r1_origin,
        );
        let _ = history.undo(cur3);
        let next = snap(&mut history, 90., "B");
        history.push(next);
        assert!(!history.can_redo());

        // Cancel gesture drops pending entry cleanly.
        let c0 = snap(&mut history, 110., "C");
        history.begin_gesture(c0);
        history.cancel_gesture();
        assert_eq!(history.undo_len(), 3);

        // Bounded eviction keeps the newest 50 snapshots.
        for i in 0..65 {
            let s = snap(&mut history, i as f32, "");
            history.push(s);
        }
        assert_eq!(history.undo_len(), 50);
    }

    #[test]
    fn design_history_deduplicates_shared_images_and_enforces_memory_budget() {
        let mut history = DesignHistory::with_limit(DEFAULT_HISTORY_LIMIT);
        let shared = "data:image/png;base64,".to_owned() + &"A".repeat(1024 * 1024);
        for i in 0..50 {
            let design = DesignOptions {
                hue: i as f32,
                sticker_layers: Some(vec![StickerLayer {
                    name: "Sticker".into(),
                    data_url: shared.clone(),
                    ..Default::default()
                }]),
                ..Default::default()
            };
            let s = history.capture(
                &design,
                "",
                None,
                Layer::Color,
                LayerAssets::default(),
                None,
            );
            history.push(s);
        }
        assert_eq!(history.undo_len(), 50);
        assert!(
            history.unique_image_bytes() <= shared.len() + 64 * 1024,
            "expected shared image bytes <= ~1 MiB, got {}",
            history.unique_image_bytes()
        );

        // Distinct large images must be evicted once unique retained bytes exceed budget.
        let mut budgeted = DesignHistory::with_limit(DEFAULT_HISTORY_LIMIT);
        for i in 0..5 {
            let distinct = format!("data:image/png;base64,{i:02}") + &"B".repeat(8 * 1024 * 1024);
            let design = DesignOptions {
                hue: i as f32,
                sticker_layers: Some(vec![StickerLayer {
                    name: "Big".into(),
                    data_url: distinct,
                    ..Default::default()
                }]),
                ..Default::default()
            };
            let s = budgeted.capture(
                &design,
                "",
                None,
                Layer::Color,
                LayerAssets::default(),
                None,
            );
            budgeted.push(s);
        }
        assert!(
            budgeted.unique_image_bytes() <= DEFAULT_HISTORY_MEMORY_BUDGET_BYTES,
            "expected retained bytes <= {}, got {}",
            DEFAULT_HISTORY_MEMORY_BUDGET_BYTES,
            budgeted.unique_image_bytes()
        );
        assert!(budgeted.undo_len() < 5);
    }
}
