//! Wheel-scrollable My Icons grid. Geometry is measured in GPUI logical pixels.
use std::ops::Range;

pub(super) const CARD_WIDTH: f32 = 138.;
pub(super) const CARD_HEIGHT: f32 = 158.;
pub(super) const GAP: f32 = 10.;
#[cfg(test)]
pub(super) const ROW_STRIDE: f32 = CARD_HEIGHT + GAP;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum ThumbSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl ThumbSize {
    pub(super) const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub(super) fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sm" | "s" | "small" => Self::Small,
            "lg" | "l" | "large" => Self::Large,
            _ => Self::Medium,
        }
    }

    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Small => "sm",
            Self::Medium => "md",
            Self::Large => "lg",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
        }
    }

    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Small => "Small thumbnails (96px)",
            Self::Medium => "Medium thumbnails (default)",
            Self::Large => "Large thumbnails (175px)",
        }
    }

    pub(super) fn card_width(self) -> f32 {
        match self {
            Self::Small => 96.,
            Self::Medium => CARD_WIDTH,
            Self::Large => 175.,
        }
    }

    pub(super) fn card_height(self) -> f32 {
        match self {
            Self::Small => 128.,
            Self::Medium => CARD_HEIGHT,
            Self::Large => 196.,
        }
    }

    pub(super) fn icon_size(self) -> f32 {
        match self {
            Self::Small => 52.,
            Self::Medium => 72.,
            Self::Large => 108.,
        }
    }

    pub(super) fn row_stride(self) -> f32 {
        self.card_height() + GAP
    }

    pub(super) fn community_tile_width(self) -> f32 {
        match self {
            Self::Small => 96.,
            Self::Medium => 119.,
            Self::Large => 175.,
        }
    }

    pub(super) fn community_tile_height(self) -> f32 {
        match self {
            Self::Small => 128.,
            Self::Medium => crate::layout::COMMUNITY_TILE_HEIGHT,
            Self::Large => 192.,
        }
    }

    pub(super) fn community_icon_size(self) -> f32 {
        match self {
            Self::Small => 48.,
            Self::Medium => 60.,
            Self::Large => 96.,
        }
    }

    pub(super) fn community_row_pitch(self) -> f32 {
        self.community_tile_height() + crate::layout::COMMUNITY_GAP
    }
}

pub(super) fn columns_for_pane(pane: f32, thumb: ThumbSize) -> usize {
    let card_width = thumb.card_width();
    (((pane - crate::layout::SCROLLBAR_WIDTH + GAP) / (card_width + GAP)).floor() as usize).max(1)
}

#[cfg(test)]
pub(super) fn columns_for(width: f32, height: f32, thumb: ThumbSize) -> usize {
    let pane = if crate::layout::compact(width, height) {
        // outer 8px margins, workspace border, panel padding
        width - 60.
    } else {
        // 72px rail + trailing 8px, workspace borders, panel margin,
        // panel borders/padding, and the right-hand preview.
        width - 141. - crate::layout::browse_preview_width(width)
    };
    columns_for_pane(pane, thumb)
}

#[cfg(test)]
pub(super) fn columns(width: f32, height: f32) -> usize {
    columns_for(width, height, ThumbSize::Medium)
}

pub(super) fn row_span(row: usize, columns: usize, count: usize) -> Range<usize> {
    let start = row.saturating_mul(columns).min(count);
    start..start.saturating_add(columns).min(count)
}

/// Resolve this when Select visible is clicked, not when its button renders:
/// the list scrolls internally and can have moved since that render.
pub(super) fn visible_span_for(
    top: f32,
    height: f32,
    columns: usize,
    count: usize,
    thumb: ThumbSize,
) -> Range<usize> {
    let stride = thumb.row_stride();
    let top = top.max(0.);
    let first = (top / stride).floor() as usize;
    let end = ((top + height.max(0.)) / stride).ceil() as usize;
    first.saturating_mul(columns).min(count)..end.saturating_mul(columns).min(count)
}

#[cfg(test)]
pub(super) fn visible_span(top: f32, height: f32, columns: usize, count: usize) -> Range<usize> {
    visible_span_for(top, height, columns, count, ThumbSize::Medium)
}

pub(super) fn key_target_stride(
    key: &str,
    top: f32,
    height: f32,
    rows: usize,
    stride: f32,
) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    let current = ((top.max(0.) / stride).floor() as usize).min(last);
    let step = ((height / stride).floor() as usize).max(1);
    Some(match key {
        "home" => 0,
        "end" => last,
        "pageup" => current.saturating_sub(step),
        "pagedown" => current.saturating_add(step).min(last),
        _ => return None,
    })
}

pub(super) fn key_target_for(
    key: &str,
    top: f32,
    height: f32,
    rows: usize,
    thumb: ThumbSize,
) -> Option<usize> {
    key_target_stride(key, top, height, rows, thumb.row_stride())
}

#[cfg(test)]
pub(super) fn key_target(key: &str, top: f32, height: f32, rows: usize) -> Option<usize> {
    key_target_for(key, top, height, rows, ThumbSize::Medium)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_visits_every_filtered_icon_even_after_the_old_24_item_cutoff() {
        for columns in [1, 2, 6, 13] {
            for count in [0usize, 1, 23, 24, 25, 197] {
                let all: Vec<_> = (0..count.div_ceil(columns))
                    .flat_map(|row| row_span(row, columns, count))
                    .collect();
                assert_eq!(all, (0..count).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn selection_uses_the_current_viewport_not_an_old_page() {
        assert_eq!(
            visible_span(4.5 * ROW_STRIDE, 2. * ROW_STRIDE, 6, 197),
            24..42
        );
        assert_eq!(visible_span(32. * ROW_STRIDE, ROW_STRIDE, 6, 197), 192..197);
    }

    #[test]
    fn keyboard_navigation_bounds_and_tail() {
        assert_eq!(key_target("pagedown", 0., ROW_STRIDE * 3.5, 33), Some(3));
        assert_eq!(key_target("end", 0., ROW_STRIDE, 33), Some(32));
        assert_eq!(
            key_target("pageup", ROW_STRIDE, ROW_STRIDE * 5., 33),
            Some(0)
        );
        assert_eq!(
            key_target("pagedown", ROW_STRIDE * 32., ROW_STRIDE, 33),
            Some(32)
        );
        assert_eq!(key_target("home", 0., ROW_STRIDE, 0), None);
        assert_eq!(key_target("a", 0., ROW_STRIDE, 33), None);
    }

    #[test]
    fn resize_reflows_columns_in_both_layouts() {
        assert!(columns(1920., 1032.) > columns(1120., 746.));
        assert!(columns(840., 500.) > columns(390., 500.));
        assert_eq!(columns(90., 330.), 1);
    }

    #[test]
    fn thumbnail_size_scales_card_geometry_and_columns() {
        assert_eq!(ThumbSize::from_setting("sm"), ThumbSize::Small);
        assert_eq!(ThumbSize::from_setting("lg"), ThumbSize::Large);
        assert_eq!(ThumbSize::from_setting("md"), ThumbSize::Medium);
        assert_eq!(ThumbSize::from_setting(""), ThumbSize::Medium);
        assert_eq!(ThumbSize::Small.card_width(), 96.);
        assert_eq!(ThumbSize::Medium.card_width(), 138.);
        assert_eq!(ThumbSize::Large.card_width(), 175.);
        assert!(
            columns_for(1400., 900., ThumbSize::Small)
                > columns_for(1400., 900., ThumbSize::Medium)
        );
        assert!(
            columns_for(1400., 900., ThumbSize::Medium)
                > columns_for(1400., 900., ThumbSize::Large)
        );
    }
}
