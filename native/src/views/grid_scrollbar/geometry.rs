//! Thumb geometry in logical pixels, independent of platform DPI.
const MIN_THUMB: f32 = 24.;

#[derive(Clone, Copy)]
pub(super) struct Rail {
    /// All values in logical pixels; scroll is positive downward.
    limit: f32,
    viewport: f32,
    travel: f32,
    pub(super) thumb: f32,
    pub(super) start: f32,
}

impl Rail {
    pub(super) fn new(length: f32, viewport: f32, limit: f32, scroll: f32) -> Option<Self> {
        if length <= 1. || viewport <= 0. || limit <= 0. {
            return None;
        }
        // Even a very short rail needs some thumb travel.
        let thumb =
            (length * viewport / (viewport + limit)).clamp(MIN_THUMB.min(length / 2.), length);
        let travel = length - thumb;
        Some(Self {
            limit,
            viewport,
            travel,
            thumb,
            start: travel * (scroll / limit).clamp(0., 1.),
        })
    }

    pub(super) fn drag_to(self, pointer: f32, grab: f32) -> f32 {
        ((pointer - grab) / self.travel).clamp(0., 1.) * self.limit
    }

    pub(super) fn page_to(self, pointer: f32, scroll: f32) -> f32 {
        (scroll
            + if pointer < self.start {
                -self.viewport
            } else {
                self.viewport
            })
        .clamp(0., self.limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rail_matches_scrolled_viewport_and_ignores_nonoverflow() {
        assert!(Rail::new(200., 200., 0., 0.).is_none());
        assert!(Rail::new(0., 200., 8., 0.).is_none());
        let rail = Rail::new(200., 200., 600., 300.).unwrap();
        assert_eq!((rail.thumb, rail.start), (50., 75.));
        assert_eq!(rail.drag_to(rail.start + 20., 20.), 300.);
        assert_eq!(rail.page_to(0., 300.), 100.);
        assert_eq!(rail.page_to(199., 550.), 600.);
    }
    #[test]
    fn small_thumb_and_resize_still_reach_both_ends() {
        for length in [12., 50., 340., 780.] {
            let rail = Rail::new(length, length, 38_000., 38_000.).unwrap();
            let grab = rail.thumb / 2.;
            assert_eq!(rail.drag_to(-50., grab), 0.);
            assert_eq!(rail.drag_to(length + 50., grab), 38_000.);
            assert_eq!(rail.start + rail.thumb, length);
            assert!(rail.thumb >= MIN_THUMB.min(length / 2.));
        }
    }
}
