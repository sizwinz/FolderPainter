//! One render at a time, plus a single replaceable pending request. A slider
//! may display progress from its own continuous edit; selecting a different
//! icon is a barrier, so an earlier result cannot overwrite that selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Selection,
    Draft,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Replace,
    Adjust,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    epoch: u64,
    pub source: Source,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Frame {
    Latest,
    Progress,
    Discard,
}

#[derive(Default)]
pub struct Latest {
    epoch: u64,
    running: bool,
    pending: Option<Request>,
}

impl Latest {
    pub fn submit(&mut self, source: Source, mode: Mode) {
        if mode == Mode::Replace {
            self.epoch = self.epoch.wrapping_add(1);
        }
        self.pending = Some(Request {
            epoch: self.epoch,
            source,
        });
    }

    pub fn next(&mut self) -> Option<Request> {
        if self.running {
            return None;
        }
        let request = self.pending.take()?;
        self.running = true;
        Some(request)
    }

    pub fn finish(&mut self, request: Request) -> Frame {
        debug_assert!(self.running);
        self.running = false;
        if request.epoch != self.epoch {
            Frame::Discard
        } else if self.pending.is_some() {
            Frame::Progress
        } else {
            Frame::Latest
        }
    }

    pub fn waiting(&self) -> bool {
        self.running || self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_drags_render_progress_then_the_exact_last_value_without_backlog() {
        let mut q = Latest::default();
        q.submit(Source::Selection, Mode::Adjust);
        let active = q.next().unwrap();
        for _ in 1..360 {
            q.submit(Source::Selection, Mode::Adjust);
            assert!(q.next().is_none());
            assert!(q.waiting());
        }
        assert_eq!(q.finish(active), Frame::Progress);
        assert!(q.waiting());
        let final_request = q.next().unwrap();
        assert_eq!(q.finish(final_request), Frame::Latest);
        assert!(q.next().is_none());
        assert!(!q.waiting());
    }

    #[test]
    fn an_earlier_tool_cannot_display_during_a_new_selection() {
        let mut q = Latest::default();
        q.submit(Source::Selection, Mode::Adjust);
        let old = q.next().unwrap();
        q.submit(Source::Draft, Mode::Replace);
        q.submit(Source::Draft, Mode::Adjust);
        assert_eq!(q.finish(old), Frame::Discard);
        let current = q.next().unwrap();
        assert_eq!(current.source, Source::Draft);
        assert_eq!(q.finish(current), Frame::Latest);
    }
}
