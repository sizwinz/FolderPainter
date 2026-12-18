//! One read-only projection for the History list, its thumbnail page, and review controls.
use folderpainter_core::commands::undo::{UndoEntry, UndoStateInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryMove {
    Undo,
    Redo,
}

impl HistoryMove {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Undo => "Undo",
            Self::Redo => "Redo",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct HistoryRows<'a> {
    state: &'a UndoStateInfo,
    /// The store returns an error for competing or orphaned durable markers.
    /// An unfinished Apply/Restore, unlike a marked movement, lives on neither stack.
    pub(super) paused: Option<(&'a str, HistoryMove)>,
}

impl<'a> HistoryRows<'a> {
    pub(super) fn new(state: &'a UndoStateInfo) -> Self {
        let paused = state.interrupted_operations.iter().find_map(|op| {
            let id = op.id.as_str();
            if state.undo_stack.iter().any(|row| row.id == id) {
                Some((id, HistoryMove::Undo))
            } else if state.redo_stack.iter().any(|row| row.id == id) {
                Some((id, HistoryMove::Redo))
            } else {
                None
            }
        });
        Self { state, paused }
    }

    pub(super) fn can_review(self, id: &str) -> bool {
        self.paused.is_none()
            && self
                .state
                .interrupted_operations
                .iter()
                .any(|op| op.id == id)
    }

    pub(super) fn undo_count(self) -> usize {
        self.state.undo_stack.len()
            - usize::from(matches!(self.paused, Some((_, HistoryMove::Undo))))
    }

    pub(super) fn undo_rows(self) -> impl DoubleEndedIterator<Item = &'a UndoEntry> {
        self.state
            .undo_stack
            .iter()
            .filter(move |op| self.paused != Some((op.id.as_str(), HistoryMove::Undo)))
    }

    pub(super) fn redo_row(self) -> Option<&'a UndoEntry> {
        self.state
            .last_redo
            .as_ref()
            .filter(|op| self.paused != Some((op.id.as_str(), HistoryMove::Redo)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderpainter_core::commands::undo::InterruptedOperationInfo;

    fn entry(id: &str) -> UndoEntry {
        UndoEntry {
            id: id.into(),
            folder_path: String::new(),
            folder_name: String::new(),
            previous_icon: None,
            new_icon: None,
            action_type: "apply".into(),
            recursive: false,
            timestamp: 0,
            preview_data_url: None,
            affected_count: 1,
            is_legacy_unrecoverable: false,
            status: "completed".into(),
        }
    }

    fn interrupted(id: &str) -> InterruptedOperationInfo {
        InterruptedOperationInfo {
            id: id.into(),
            action_type: "apply".into(),
            root_folder_path: String::new(),
            root_folder_name: String::new(),
            recursive: false,
            created_at: 0,
            total_items: 1,
            applied_items: 0,
            recovery_blocker: None,
        }
    }

    fn history(interrupted_ids: &[&str]) -> UndoStateInfo {
        UndoStateInfo {
            can_undo: true,
            can_redo: true,
            undo_count: 3,
            redo_count: 2,
            last_undo: Some(entry("c")),
            last_redo: Some(entry("next")),
            undo_stack: vec![entry("a"), entry("b"), entry("c")],
            redo_stack: vec![entry("previous"), entry("next")],
            interrupted_operations: interrupted_ids.iter().map(|id| interrupted(id)).collect(),
            storage_warning: None,
        }
    }

    #[test]
    fn pending_undo_is_read_only_and_does_not_take_an_ordinary_card_slot() {
        let h = history(&["unfinished", "b"]);
        let rows = HistoryRows::new(&h);
        assert_eq!(rows.paused, Some(("b", HistoryMove::Undo)));
        assert!(!rows.can_review("b"));
        assert!(!rows.can_review("unfinished"));
        assert_eq!(rows.undo_count(), 2);
        assert_eq!(
            rows.undo_rows()
                .rev()
                .map(|op| op.id.as_str())
                .collect::<Vec<_>>(),
            ["c", "a"]
        );
        assert_eq!(rows.redo_row().unwrap().id, "next");
    }

    #[test]
    fn pending_redo_is_read_only_even_when_not_the_last_redo_entry() {
        for (id, visible_last) in [("previous", Some("next")), ("next", None)] {
            let h = history(&["unfinished", id]);
            let rows = HistoryRows::new(&h);
            assert_eq!(rows.paused, Some((id, HistoryMove::Redo)));
            assert!(!rows.can_review(id));
            assert!(!rows.can_review("unfinished"));
            assert_eq!(rows.undo_rows().count(), rows.undo_count());
            assert_eq!(rows.undo_count(), 3);
            assert_eq!(rows.redo_row().map(|op| op.id.as_str()), visible_last);
        }
    }

    #[test]
    fn only_an_actual_unfinished_journal_can_be_reviewed_when_not_paused() {
        for ids in [&["unfinished"][..], &[][..]] {
            let h = history(ids);
            let rows = HistoryRows::new(&h);
            assert_eq!(rows.paused, None);
            assert_eq!(rows.can_review("unfinished"), !ids.is_empty());
            for id in ["b", "next", "unknown"] {
                assert!(!rows.can_review(id));
            }
            assert_eq!(rows.undo_count(), 3);
            assert_eq!(rows.undo_rows().count(), rows.undo_count());
            assert_eq!(rows.redo_row().unwrap().id, "next");
        }
    }
}
