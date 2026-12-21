//! Shared, logical-DPI workspace geometry. The catalog uses the same split
//! as the rendered workspace instead of assuming a fixed number of rows.
pub(super) const SCROLLBAR_WIDTH: f32 = 16.;
pub(super) const SYMBOL_GAP: f32 = 6.;
pub(super) const SYMBOL_HEIGHT: f32 = 66.;
pub(super) const SYMBOL_LIMIT: usize = 128;

pub(super) fn compact(width: f32, height: f32) -> bool {
    width < 880. || height < 540.
}

pub(super) const MIN_LEFT: f32 = 180.;
pub(super) const MAX_LEFT: f32 = 260.;
pub(super) const DEFAULT_LEFT: f32 = 216.;
pub(super) const MIN_CENTER: f32 = 360.;
pub(super) const MIN_RIGHT: f32 = 280.;
pub(super) const MAX_RIGHT: f32 = 380.;
pub(super) const DEFAULT_RIGHT: f32 = 320.;
pub(super) const SPLITTER_WIDTH: f32 = 6.;

pub(super) fn resolve_split(total_width: f32, desired_left: f32, desired_right: f32) -> (f32, f32) {
    let mut left = desired_left.clamp(MIN_LEFT, MAX_LEFT);
    let mut right = desired_right.clamp(MIN_RIGHT, MAX_RIGHT);
    let max_sides = (total_width - SPLITTER_WIDTH * 2. - MIN_CENTER).max(MIN_LEFT + MIN_RIGHT);
    let mut excess = (left + right) - max_sides;
    if excess > 0. {
        let right_trim = (right - MIN_RIGHT).min(excess);
        right -= right_trim;
        excess -= right_trim;
    }
    if excess > 0. {
        let left_trim = (left - MIN_LEFT).min(excess);
        left -= left_trim;
    }
    (left, right)
}

pub(super) fn browse_preview_width(width: f32) -> f32 {
    ((width - 88.) * 0.395).clamp(357., 475.)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SymbolGrid {
    pub columns: u16,
    pub capacity: usize,
}

impl SymbolGrid {
    pub(super) fn for_center_width(content_width: f32, height: f32, compact: bool) -> Self {
        let columns =
            (((content_width - SCROLLBAR_WIDTH + SYMBOL_GAP) / (88. + SYMBOL_GAP)).floor()
                as usize)
                .clamp(1, 16);
        // The compact comparison strip uses some of the same vertical space.
        // Both layouts retain a short scroll path for expanded search controls.
        let room = height - if compact { 278. } else { 220. };
        let rows = ((room / (SYMBOL_HEIGHT + SYMBOL_GAP)).floor() as usize)
            .clamp(2, SYMBOL_LIMIT / columns);
        Self {
            columns: columns as u16,
            capacity: rows * columns,
        }
    }

    pub(super) fn for_viewport(width: f32, height: f32) -> Self {
        let compact = compact(width, height);
        let content_width = if compact {
            width - 56.
        } else {
            // Identity rail, workspace/container padding, and the preview.
            width - 143. - browse_preview_width(width)
        };
        Self::for_center_width(content_width, height, compact)
    }
}

impl Default for SymbolGrid {
    fn default() -> Self {
        Self::for_viewport(1120., 746.)
    }
}

// Community pages reserve one extra scrollable row after the partially visible
// row. Fetching is still controlled independently by clipped tile geometry.
pub(super) const COMMUNITY_TILE_HEIGHT: f32 = 140.;
pub(super) const COMMUNITY_GAP: f32 = 8.;
const COMMUNITY_LIMIT: usize = 72;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CommunityGrid {
    pub columns: u16,
    pub capacity: usize,
}
impl Default for CommunityGrid {
    fn default() -> Self {
        Self::for_viewport(1120., 746.)
    }
}
impl CommunityGrid {
    pub(super) fn for_center_width(
        room: f32,
        height: f32,
        compact: bool,
        thumb: crate::saved_grid::ThumbSize,
    ) -> Self {
        let tile_w = thumb.community_tile_width();
        let tile_h = thumb.community_tile_height();
        let columns =
            (((room + COMMUNITY_GAP) / (tile_w + COMMUNITY_GAP)).floor() as usize).clamp(1, 16);
        let height = height - if compact { 418. } else { 300. };
        let rows = ((height / (tile_h + COMMUNITY_GAP)).ceil() as usize)
            .saturating_add(1)
            .clamp(3, COMMUNITY_LIMIT / columns);
        Self {
            columns: columns as u16,
            capacity: rows * columns,
        }
    }

    pub(super) fn for_viewport_sized(
        width: f32,
        height: f32,
        thumb: crate::saved_grid::ThumbSize,
    ) -> Self {
        let compact = compact(width, height);
        let room = if compact {
            width - 56.
        } else {
            width - 143. - browse_preview_width(width)
        };
        Self::for_center_width(room, height, compact, thumb)
    }

    pub(super) fn for_viewport(width: f32, height: f32) -> Self {
        Self::for_viewport_sized(width, height, crate::saved_grid::ThumbSize::Medium)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn community_artwork_uses_the_rest_of_the_pane() {
        let desktop = CommunityGrid::for_viewport(1919., 1032.);
        assert_eq!(desktop.columns, 10);
        assert_eq!(desktop.capacity, 60);
        for (w, h) in [(700., 520.), (900., 600.), (1120., 750.), (3840., 2160.)] {
            let grid = CommunityGrid::for_viewport(w, h);
            assert!(grid.capacity <= COMMUNITY_LIMIT);
            assert_eq!(grid.capacity % usize::from(grid.columns), 0);
        }
        assert!(CommunityGrid::for_viewport(1919., 620.).capacity < desktop.capacity);
    }

    #[test]
    fn wide_windows_use_the_available_height_with_a_bounded_full_row_count() {
        let wide = SymbolGrid::for_viewport(1920., 1032.);
        assert_eq!(wide.columns, 13);
        assert_eq!(wide.capacity, 117);
        assert!(wide.capacity > 24);
        let shorter = SymbolGrid::for_viewport(1920., 700.);
        assert_eq!(shorter.columns, wide.columns);
        assert!(shorter.capacity < wide.capacity);
        for (w, h) in [(390., 330.), (650., 450.), (1120., 746.), (3840., 2160.)] {
            let grid = SymbolGrid::for_viewport(w, h);
            assert_eq!(grid.capacity % usize::from(grid.columns), 0);
            assert!(grid.capacity <= SYMBOL_LIMIT);
            assert!(grid.capacity >= 2);
        }
    }

    #[test]
    fn three_column_split_clamps_sides_and_preserves_center_minimum() {
        assert_eq!(
            resolve_split(1400., DEFAULT_LEFT, DEFAULT_RIGHT),
            (DEFAULT_LEFT, DEFAULT_RIGHT)
        );
        // Extremes clamp to per-column min/max bounds.
        assert_eq!(resolve_split(1400., 50., 999.), (MIN_LEFT, MAX_RIGHT));
        assert_eq!(resolve_split(1400., 999., 50.), (MAX_LEFT, MIN_RIGHT));
        // Shrinking window to minimum 1024px preserves >= MIN_CENTER.
        let (left, right) = resolve_split(1024., MAX_LEFT, MAX_RIGHT);
        assert!(left >= MIN_LEFT);
        assert!(right >= MIN_RIGHT);
        assert!(1024. - left - right - SPLITTER_WIDTH * 2. >= MIN_CENTER);
    }
}
