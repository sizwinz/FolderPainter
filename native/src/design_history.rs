//! Bounded in-memory undo/redo stack for the layered icon designer.
//! Discrete edits push snapshots immediately; continuous slider or canvas drags
//! coalesce into one undo entry per gesture.
use crate::Layer;
use crate::layer_assets::LayerAssets;
use folderpainter_core::native_bridge::{DesignOptions, SavedDesignRevision};
use std::collections::VecDeque;

pub(crate) const DEFAULT_HISTORY_LIMIT: usize = 50;

#[derive(Clone)]
pub(crate) struct DesignSnapshot {
    pub design: DesignOptions,
    pub badge: String,
    pub active_sticker: Option<usize>,
    pub layer: Layer,
    pub layer_assets: LayerAssets,
    pub edit_origin: Option<SavedDesignRevision>,
}

impl DesignSnapshot {
    fn same_state(&self, other: &Self) -> bool {
        self.design.hue == other.design.hue
            && self.design.saturation == other.design.saturation
            && self.design.lightness == other.design.lightness
            && self.design.show_base == other.design.show_base
            && self.design.show_cover == other.design.show_cover
            && self.design.show_sticker == other.design.show_sticker
            && self.design.show_text == other.design.show_text
            && self.design.cover_fit_mode == other.design.cover_fit_mode
            && self.design.cover_scale == other.design.cover_scale
            && self.design.cover_offset_x == other.design.cover_offset_x
            && self.design.cover_offset_y == other.design.cover_offset_y
            && self.design.cover_rotation_deg == other.design.cover_rotation_deg
            && self.design.custom_cover_data_url == other.design.custom_cover_data_url
            && self.design.text_color_hex == other.design.text_color_hex
            && self.design.text_scale == other.design.text_scale
            && self.design.text_offset_x == other.design.text_offset_x
            && self.design.text_offset_y == other.design.text_offset_y
            && self.design.text_rotation_deg == other.design.text_rotation_deg
            && self.design.text_overlay_data_url == other.design.text_overlay_data_url
            && self.design.gradient == other.design.gradient
            && self.design.sticker_layers == other.design.sticker_layers
            && self.badge == other.badge
            && self.active_sticker == other.active_sticker
            && self.layer == other.layer
            && self.edit_origin.as_ref().map(|r| (&r.id, &r.name))
                == other.edit_origin.as_ref().map(|r| (&r.id, &r.name))
    }
}

pub(crate) struct DesignHistory {
    limit: usize,
    undo_stack: VecDeque<DesignSnapshot>,
    redo_stack: Vec<DesignSnapshot>,
    pending_gesture: Option<DesignSnapshot>,
}

impl Default for DesignHistory {
    fn default() -> Self {
        Self::with_limit(DEFAULT_HISTORY_LIMIT)
    }
}

impl DesignHistory {
    pub(crate) fn with_limit(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            pending_gesture: None,
        }
    }

    pub(crate) fn push(&mut self, snapshot: DesignSnapshot) {
        self.pending_gesture = None;
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.limit {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(snapshot);
    }

    pub(crate) fn begin_gesture(&mut self, snapshot: DesignSnapshot) {
        if self.pending_gesture.is_none() {
            self.pending_gesture = Some(snapshot);
        }
    }

    pub(crate) fn commit_gesture(&mut self, current: &DesignSnapshot) {
        if let Some(before) = self.pending_gesture.take()
            && !before.same_state(current)
        {
            self.push(before);
        }
    }

    #[cfg(test)]
    pub(crate) fn cancel_gesture(&mut self) {
        self.pending_gesture = None;
    }

    pub(crate) fn undo(&mut self, current: DesignSnapshot) -> Option<DesignSnapshot> {
        self.pending_gesture = None;
        let prev = self.undo_stack.pop_back()?;
        if self.redo_stack.len() >= self.limit {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(current);
        Some(prev)
    }

    pub(crate) fn redo(&mut self, current: DesignSnapshot) -> Option<DesignSnapshot> {
        self.pending_gesture = None;
        let next = self.redo_stack.pop()?;
        if self.undo_stack.len() >= self.limit {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(current);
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

    pub(crate) fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_gesture = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(hue: f32, badge: &str) -> DesignSnapshot {
        let design = DesignOptions {
            hue,
            ..Default::default()
        };
        DesignSnapshot {
            design,
            badge: badge.to_owned(),
            active_sticker: None,
            layer: Layer::Color,
            layer_assets: LayerAssets::default(),
            edit_origin: None,
        }
    }

    #[test]
    fn design_history_supports_mixed_undo_redo_coalescing_and_cap() {
        let mut history = DesignHistory::with_limit(50);
        let initial = snap(10., "");
        let step1 = snap(20., "A");
        history.push(initial);
        history.push(step1);

        // Gesture coalesces intermediate drag values into one undo entry.
        history.begin_gesture(snap(30., "A"));
        history.begin_gesture(snap(40., "A"));
        let committed = snap(50., "A");
        history.commit_gesture(&committed);
        assert!(history.can_undo());
        assert!(!history.can_redo());

        let u1 = history.undo(committed).unwrap();
        assert_eq!(u1.design.hue, 30.);
        assert!(history.can_redo());

        let r1 = history.redo(u1).unwrap();
        assert_eq!(r1.design.hue, 50.);

        // New edit after undo clears redo stack.
        let _ = history.undo(r1);
        history.push(snap(90., "B"));
        assert!(!history.can_redo());

        // Cancel gesture drops pending entry cleanly.
        history.begin_gesture(snap(110., "C"));
        history.cancel_gesture();
        assert_eq!(history.undo_len(), 3);

        // Bounded eviction keeps the newest 50 snapshots.
        for i in 0..65 {
            history.push(snap(i as f32, ""));
        }
        assert_eq!(history.undo_len(), 50);
    }
}
