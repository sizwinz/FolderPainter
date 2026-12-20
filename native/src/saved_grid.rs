//! Wheel-scrollable My Icons grid. Geometry is measured in GPUI logical pixels.
use std::ops::Range;

pub(super) const CARD_WIDTH: f32 = 138.;
pub(super) const CARD_HEIGHT: f32 = 158.;
pub(super) const GAP: f32 = 10.;
pub(super) const ROW_STRIDE: f32 = CARD_HEIGHT + GAP;

pub(super) fn columns(width: f32, height: f32) -> usize {
    let pane = if crate::layout::compact(width, height) {
        // outer 8px margins, workspace border, panel padding
        width - 60.
    } else {
        // 72px rail + trailing 8px, workspace borders, panel margin,
        // panel borders/padding, and the right-hand preview.
        width - 141. - crate::layout::browse_preview_width(width)
    };
    (((pane - crate::layout::SCROLLBAR_WIDTH + GAP) / (CARD_WIDTH + GAP)).floor() as usize).max(1)
}

pub(super) fn row_span(row: usize, columns: usize, count: usize) -> Range<usize> {
    let start = row.saturating_mul(columns).min(count);
    start..start.saturating_add(columns).min(count)
}

/// Resolve this when Select visible is clicked, not when its button renders:
/// the list scrolls internally and can have moved since that render.
pub(super) fn visible_span(top: f32, height: f32, columns: usize, count: usize) -> Range<usize> {
    let top = top.max(0.);
    let first = (top / ROW_STRIDE).floor() as usize;
    let end = ((top + height.max(0.)) / ROW_STRIDE).ceil() as usize;
    first.saturating_mul(columns).min(count)..end.saturating_mul(columns).min(count)
}

pub(super) fn key_target(key: &str, top: f32, height: f32, rows: usize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    let current = ((top.max(0.) / ROW_STRIDE).floor() as usize).min(last);
    let step = ((height / ROW_STRIDE).floor() as usize).max(1);
    Some(match key {
        "home" => 0,
        "end" => last,
        "pageup" => current.saturating_sub(step),
        "pagedown" => current.saturating_add(step).min(last),
        _ => return None,
    })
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
}
