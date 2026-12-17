//! Only actual visible tiles may enter the queue. No tasks are enqueued for
//! offscreen IDs and changing pages never grants extra in-flight slots.
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    time::{Duration, Instant},
};

const PARALLEL: usize = 2;
const MAX_ATTEMPTS: u8 = 2;
pub(crate) struct ThumbQueue<Id = &'static str> {
    pub visible: Vec<Id>,
    pub running: HashSet<Id>,
    pub failed: HashMap<Id, u8>,
    transport_streak: u8,
    resume: Option<Instant>,
}

impl<Id> Default for ThumbQueue<Id> {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            running: HashSet::new(),
            failed: HashMap::new(),
            transport_streak: 0,
            resume: None,
        }
    }
}

impl<Id: Copy + Eq + Hash> ThumbQueue<Id> {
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
            PARALLEL
        } else {
            1
        };
        let slots = limit.saturating_sub(self.running.len());
        let mut ids: Vec<_> = self
            .visible
            .iter()
            .copied()
            .filter(|id| {
                !ready(*id)
                    && !self.running.contains(id)
                    && self.failed.get(id).copied().unwrap_or(0) < MAX_ATTEMPTS
            })
            .take(slots)
            .collect();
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
    fn page_change_drops_waiting_ids_not_in_flight_slots() {
        let now = Instant::now();
        let mut q = ThumbQueue {
            visible: vec!["cached", "a", "b", "offscreen-after-scroll"],
            ..Default::default()
        };
        assert_eq!(q.take(now, |id| id == "cached").0, ["a", "b"]);
        q.visible = vec!["now-visible", "a"];
        assert!(q.take(now, |_| false).0.is_empty());
        q.running.remove("b");
        assert_eq!(q.take(now, |_| false).0, ["now-visible"]);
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
