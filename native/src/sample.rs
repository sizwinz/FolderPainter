//! Practice on a virtual folder. This state is never a filesystem destination,
//! has no bridge handle, and doesn't create a library item or a journal entry.
use super::Picture;
use std::collections::VecDeque;

const UNDO_LIMIT: usize = 12;

#[derive(Default)]
pub struct Sample {
    looks: VecDeque<(String, Picture)>,
}

impl Sample {
    pub fn current(&self) -> Option<(&str, &Picture)> {
        self.looks
            .back()
            .map(|(label, image)| (label.as_str(), image))
    }

    pub fn matches(&self, image: &Picture) -> bool {
        self.current().is_some_and(|(_, current)| current == image)
    }

    pub fn try_on(&mut self, label: &str, image: &Picture) -> bool {
        if self.matches(image) {
            return false;
        }
        if self.looks.len() == UNDO_LIMIT {
            self.looks.pop_front();
        }
        self.looks.push_back((label.to_owned(), image.clone()));
        true
    }

    pub fn undo(&mut self) -> bool {
        self.looks.pop_back().is_some()
    }

    pub fn reset(&mut self) {
        self.looks.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;

    #[test]
    fn trying_an_icon_and_undoing_use_only_in_memory_images() {
        let mut s = Sample::default();
        let a = picture(vec![1]);
        let b = picture(vec![2]);
        assert!(s.current().is_none());
        assert!(!s.undo());
        assert!(s.try_on("Sky", &a));
        assert!(!s.try_on("Same pixels", &picture(vec![1])));
        assert!(s.try_on("Violet", &b));
        assert!(s.matches(&b));
        assert_eq!(s.current(), Some(("Violet", &b)));
        assert!(s.undo());
        assert_eq!(s.current(), Some(("Sky", &a)));
        assert!(s.undo());
        assert!(s.current().is_none());
    }

    #[test]
    fn sample_history_is_bounded_and_reset_is_complete() {
        let mut s = Sample::default();
        for i in 0..(3 * UNDO_LIMIT) {
            assert!(s.try_on("Preview", &picture(vec![i as u8])));
        }
        assert_eq!(s.looks.len(), UNDO_LIMIT);
        s.reset();
        assert!(s.current().is_none());
        assert!(!s.undo());
    }
}
