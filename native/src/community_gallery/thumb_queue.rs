//! Visible-first scheduler, with at most one speculative worker for the next row.
//! Changing pages never grants extra in-flight slots.
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    time::{Duration, Instant},
};

const PARALLEL: usize = 12;
const MAX_ATTEMPTS: u8 = 2;
pub(crate) struct ThumbQueue<Id = &'static str> {
    pub visible: Vec<Id>,
    pub ahead: Vec<Id>,
    pub running: HashSet<Id>,
    pub failed: HashMap<Id, u8>,
    max_parallel: usize,
    warming: Option<Id>,
    transport_streak: u8,
    resume: Option<Instant>,
}

impl<Id> Default for ThumbQueue<Id> {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            ahead: Vec::new(),
            running: HashSet::new(),
            failed: HashMap::new(),
            max_parallel: PARALLEL,
            warming: None,
            transport_streak: 0,
            resume: None,
        }
    }
}

impl<Id: Copy + Eq + Hash> ThumbQueue<Id> {
    pub fn contains(&self, id: &Id) -> bool {
        self.visible.contains(id) || self.ahead.contains(id)
    }

    pub fn clear_window(&mut self) {
        self.visible.clear();
        self.ahead.clear();
    }

    pub fn reset_failures(&mut self) {
        self.failed.clear();
        self.transport_streak = 0;
        self.resume = None;
    }

    pub fn take(
        &mut self,
        now: Instant,
        ready: impl Fn(Id) -> bool,
    ) -> (Vec<Id>, Option<Duration>) {
        // Probe one tile at a time after connectivity failures. Stop retrying
        // each visible ID after two attempts until an explicit reload/re-entry.
        let limit = if self.transport_streak == 0 {
            self.max_parallel
        } else {
            1
        };
        let slots = limit.saturating_sub(self.running.len());
        let eligible = |id: &Id| {
            !ready(*id)
                && !self.running.contains(id)
                && self.failed.get(id).copied().unwrap_or(0) < MAX_ATTEMPTS
        };
        let mut ids: Vec<_> = self
            .visible
            .iter()
            .filter(|id| eligible(id))
            .copied()
            .take(slots)
            .collect();
        // Visible work consumes all available slots first. Limit speculation to
        // one outstanding request, leaving capacity for the next scroll.
        if ids.len() < slots
            && self.transport_streak == 0
            && self.warming.is_none_or(|id| !self.running.contains(&id))
            && !self.running.iter().any(|id| self.ahead.contains(id))
            && let Some(id) = self.ahead.iter().find(|id| eligible(id))
        {
            self.warming = Some(*id);
            ids.push(*id);
        }
        if !ids.is_empty()
            && let Some(delay) = self.resume.and_then(|t| t.checked_duration_since(now))
            && !delay.is_zero()
        {
            return (Vec::new(), Some(delay));
        }
        ids.retain(|&id| self.running.insert(id));
        (ids, None)
    }

    pub fn success(&mut self, id: Id) {
        self.failed.remove(&id);
        self.transport_streak = 0;
        self.resume = None;
    }

    pub fn fail(&mut self, id: Id, now: Instant, transport: bool) {
        if !transport {
            self.failed.insert(id, MAX_ATTEMPTS);
            return;
        }
        let failures = self.failed.entry(id).or_default();
        *failures = failures.saturating_add(1);
        self.transport_streak = self.transport_streak.saturating_add(1);
        self.resume = Some(
            now + Duration::from_secs(match self.transport_streak {
                1 => 2,
                2 => 8,
                _ => 30,
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_parallel_cap_is_twelve() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: (0..20).collect(),
            ..Default::default()
        };
        assert_eq!(q.take(now, |_| false).0.len(), 12);
    }

    #[test]
    fn page_change_drops_waiting_ids_not_in_flight_slots() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: vec!["cached", "a", "b", "c", "d", "offscreen-after-scroll"],
            max_parallel: 4,
            ..Default::default()
        };
        assert_eq!(q.take(now, |id| id == "cached").0, ["a", "b", "c", "d"]);
        q.visible = vec!["now-visible", "a"];
        assert!(q.take(now, |_| false).0.is_empty());
        q.running.remove("b");
        assert_eq!(q.take(now, |_| false).0, ["now-visible"]);
    }

    #[test]
    fn visible_first_and_only_one_speculative_slot_no_speculation_on_retry() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: vec!["a", "b", "c", "d", "e"],
            ahead: vec!["near1", "near2", "near3"],
            max_parallel: 4,
            ..Default::default()
        };
        assert_eq!(q.take(now, |_| false).0, ["a", "b", "c", "d"]);
        q.running.remove("a");
        q.running.remove("b");
        assert_eq!(q.take(now, |id| id == "a" || id == "b").0, ["e", "near1"]);
        q.running.remove("c");
        assert!(q.take(now, |id| ["a", "b", "c"].contains(&id)).0.is_empty());
        q.visible = vec!["onscroll"];
        q.ahead = vec!["further"];
        assert_eq!(q.take(now, |_| false).0, ["onscroll"]);
        q.running.remove("d");
        // Even when "near1" has left the window, do not overlap it with more
        // speculative work until the worker actually returns its slot.
        assert!(q.take(now, |id| id == "onscroll").0.is_empty());
        q.running.clear();
        q.fail("onscroll", now, true);
        assert!(q.take(now, |id| id == "onscroll").0.is_empty());
    }

    #[test]
    fn offline_is_bounded_retries_only_visible_and_explicit_reload_recovers() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: vec!["a", "b"],
            ..Default::default()
        };
        assert_eq!(q.take(now, |_| false).0.len(), 2);
        for id in ["a", "b"] {
            q.running.remove(id);
            q.fail(id, now, true);
        }
        let (now_ids, timer) = q.take(now, |_| false);
        assert!(now_ids.is_empty() && timer.is_some());
        q.visible = vec!["b"];
        let later = now + Duration::from_secs(10);
        assert_eq!(q.take(later, |_| false).0, ["b"]);
        q.running.remove("b");
        q.fail("b", later, true);
        assert_eq!(
            q.take(later + Duration::from_secs(70), |_| false),
            (vec![], None)
        );
        q.reset_failures();
        assert_eq!(q.take(later, |_| false).0, ["b"]);
    }

    #[test]
    fn invalid_art_does_not_backoff_or_retry_other_tiles() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: vec!["invalid", "good"],
            ..Default::default()
        };
        q.fail("invalid", now, false);
        assert_eq!(q.take(now, |_| false).0, ["good"]);
        q.success("good");
        q.running.remove("good");
        assert!(q.take(now, |id| id == "good").0.is_empty());
    }
}
