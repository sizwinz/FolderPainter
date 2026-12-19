//! Read-only details for a blocked history operation. Capture the engine's
//! outcome, not a later query of a journal that can change beneath the user.
use super::*;
use folderpainter_core::storage::db::ConflictDetail;
use gpui::{ListAlignment, ListOffset, ListState, list};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HistoryConflict {
    title: &'static str,
    summary: String,
    guidance: &'static str,
    rows: Arc<[ConflictDetail]>,
}

impl HistoryConflict {
    pub(crate) fn from_outcome(
        outcome: &UndoActionOutcome,
        action: &str,
        root: &str,
    ) -> Option<Self> {
        // In particular, an empty stack or a hard error is not a conflict.
        let legacy = match outcome.status.as_str() {
            "conflict" => false,
            "legacy_unrecoverable" => true,
            _ => return None,
        };
        let title = if action == "Redone" {
            "Redo blocked"
        } else {
            "Undo blocked"
        };
        // The shared engine message also advertises force/dismiss operations
        // from the old shell. This UI cannot perform them and never suggests them.
        let (summary, guidance) = if legacy {
            (
                "Older history entry".into(),
                "This entry lacks individual subfolder icons. FolderPainter can’t safely restore the original changes.",
            )
        } else if outcome.conflicts.is_empty() {
            (
                "Review the original folder".into(),
                "FolderPainter couldn’t verify this change. Review the folder in Explorer before trying again.",
            )
        } else {
            let n = outcome.conflicts.len();
            let guidance = if outcome
                .conflicts
                .iter()
                .all(|row| row.conflicting_operation_id.is_some())
            {
                "Review newer changes in History first. Undo only the ones you want to reverse."
            } else {
                "No icons were changed. Check the listed folders in Explorer before trying again."
            };
            (
                format!("{n} conflict{}", if n == 1 { "" } else { "s" }),
                guidance,
            )
        };
        let rows = if outcome.conflicts.is_empty() {
            // Legacy entries have no per-child data. Show only the recorded
            // root; don't imply it is a verified list of descendants.
            Arc::from([ConflictDetail {
                folder_path: root.to_owned(),
                reason: "Recorded folder".to_string(),
                conflicting_operation_id: None,
            }])
        } else {
            Arc::from(outcome.conflicts.as_slice())
        };
        Some(Self {
            title,
            summary: format!("{title} · {summary}"),
            guidance,
            rows,
        })
    }

    pub(crate) fn summary(&self) -> &str {
        &self.summary
    }

    pub(crate) fn append_warning(&mut self, warning: &str) {
        self.summary.push_str(" · ");
        self.summary.push_str(warning);
    }
}

/// GPUI list state belongs only to the UI thread, never in a worker's Notice.
pub(crate) struct ConflictDialog {
    review: HistoryConflict,
    list: ListState,
}

impl ConflictDialog {
    pub(crate) fn new(review: HistoryConflict) -> Self {
        // The first row is the summary and safe next step. All remaining rows
        // use measured, wrapped heights, including long UNC and Unicode paths.
        let list = ListState::new(1 + review.rows.len(), ListAlignment::Top, px(400.));
        Self { review, list }
    }
}

fn conflict_row(t: Theme, index: usize, detail: &ConflictDetail) -> Stateful<Div> {
    let path = if detail.folder_path.is_empty() {
        "Folder path unavailable"
    } else {
        &detail.folder_path
    };
    let reason = match detail.reason.as_str() {
        "Folder desktop.ini was modified or removed externally" => {
            "The folder’s desktop.ini file changed or was removed outside FolderPainter."
        }
        "Folder icon was set externally after restore" => {
            "Another icon was set after the folder was restored."
        }
        "" => "The recorded folder state no longer matches.",
        reason => reason,
    };
    column()
        .id(("history-conflict-row", index))
        .role(Role::ListItem)
        .aria_label(format!("{path}. {reason}"))
        .w_full()
        .min_w_0()
        .py(px(10.))
        .gap(px(5.))
        .border_t_1()
        .border_color(rgb(t.edge))
        // Offer soft line breaks at Windows path separators. Keep raw paths
        // intact in both the snapshot and the accessibility label above.
        .child(
            label(path.replace('\\', "\\\u{200b}"))
                .whitespace_normal()
                .w_full(),
        )
        .child(
            label(reason)
                .text_size(px(13.))
                .text_color(rgb(t.dim))
                .whitespace_normal()
                .w_full(),
        )
}

pub(super) fn dialog(
    cx: &Context<Studio>,
    studio: &Studio,
    state: &ConflictDialog,
    compact: bool,
) -> impl IntoElement {
    let t = studio.theme;
    let review = state.review.clone();
    let scroll = state.list.clone();
    let list = list(scroll.clone(), move |index, _, _| {
        if index == 0 {
            // The sheet already identifies the blocked action.
            let caption = review
                .summary
                .split_once(" · ")
                .map_or(review.summary(), |(_, rest)| rest);
            return column()
                .id("history-conflict-summary")
                .role(Role::Label)
                .aria_label(format!("{}. {}", caption, review.guidance))
                .w_full()
                .gap(px(5.))
                .pb(px(10.))
                .child(
                    label(caption)
                        .whitespace_normal()
                        .text_color(rgb(t.warning)),
                )
                .child(label(review.guidance).whitespace_normal())
                .into_any();
        }
        conflict_row(t, index, &review.rows[index - 1]).into_any()
    })
    .w_full()
    .h(px(if compact || state.review.rows.len() == 1 {
        214.
    } else {
        290.
    }));
    let body = column().child(
        div()
            .id("history-conflicts")
            .role(Role::List)
            .aria_label("Blocked folder changes")
            .w_full()
            .flex_none()
            .child(list),
    );
    let buttons = row()
        .justify_between()
        .child(studio.hint("Use ↑ and ↓ or scroll to review").min_w_0().whitespace_normal())
        .child(
            studio
                .button(cx, "conflict-close", studio.tr("Close"), Cmd::CancelReview, Style::Normal, true)
                .track_focus(&studio.cancel_focus)
                .aria_description("Up and down scroll the folder list. Home and End jump to the first and last rows. Escape closes this dialog.")
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let page = (scroll.viewport_bounds().size.height - px(24.)).max(px(24.));
                    match event.keystroke.key.as_str() {
                        "home" => scroll.scroll_to(ListOffset::default()),
                        "end" => scroll.scroll_to_end(),
                        "up" => scroll.scroll_by(px(-32.)),
                        "down" => scroll.scroll_by(px(32.)),
                        "pageup" => scroll.scroll_by(-page),
                        "pagedown" => scroll.scroll_by(page),
                        _ => return,
                    }
                    window.refresh();
                    cx.stop_propagation();
                })
                .focus(move |style| style.shadow(vec![review::modal_focus_ring(t)]))
                .h(px(38.)).min_w(px(86.)),
        );
    review::sheet(
        studio,
        studio.tr(state.review.title).into(),
        studio.tr("Folder history"),
        Glyph::History,
        body,
        buttons,
        compact,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(status: &str, conflicts: Vec<ConflictDetail>) -> UndoActionOutcome {
        UndoActionOutcome {
            status: status.to_owned(),
            entry: None,
            conflicts,
            message: Some("Force undo to overwrite external changes.".into()),
        }
    }
    fn detail(path: &str, op: Option<&str>) -> ConflictDetail {
        ConflictDetail {
            folder_path: path.to_owned(),
            reason: "A newer action modified this folder".into(),
            conflicting_operation_id: op.map(str::to_owned),
        }
    }

    #[test]
    fn blocked_notice_keeps_every_folder_reason_and_order_without_force() {
        let mut r = outcome(
            "conflict",
            vec![
                detail(r"C:\Project A\花", Some("newer-1")),
                detail(r"C:\Project A\花", Some("newer-2")),
                detail(r"\\server\share\Archived", Some("newer-2")),
            ],
        );
        let expected = r.conflicts.clone();
        let notice = Notice::history(&r, "Undone", "unrelated-selection");
        r.conflicts.clear();
        let Notice::Conflict(c) = notice else {
            panic!("missing details")
        };
        assert_eq!(&*c.rows, expected.as_slice());
        assert!(c.summary().contains("3 conflicts"));
        assert!(c.guidance.contains("newer changes"));
        assert!(!c.summary().contains("Force"));
        assert!(!c.guidance.contains("overwrite"));
    }

    #[test]
    fn external_conflicts_preserve_full_long_path_and_refresh_failures() {
        let path = format!(r"C:\{}\final", "long-name".repeat(180));
        let mut row = detail(&path, None);
        row.reason = "Folder icon was set externally after restore".into();
        let mut notice = Notice::history(&outcome("conflict", vec![row]), "Redone", "root");
        notice.append_warning("History unavailable".to_owned());
        assert!(notice.text().contains("History unavailable"));
        let Notice::Conflict(c) = notice else {
            panic!("refresh erased conflict")
        };
        assert_eq!(c.title, "Redo blocked");
        assert_eq!(c.rows[0].folder_path, path);
        assert!(c.guidance.contains("Explorer"));
        assert!(c.summary().contains("1 conflict"));
        assert!(!c.summary().contains("1 conflicts"));
    }

    #[test]
    fn old_entries_and_missing_details_display_the_recorded_root_only() {
        for status in ["legacy_unrecoverable", "conflict"] {
            let r = outcome(status, vec![]);
            let Notice::Conflict(c) = Notice::history(&r, "Undone", r"C:\Legacy") else {
                panic!("missing safe guidance");
            };
            assert_eq!(c.rows.len(), 1);
            assert_eq!(c.rows[0].folder_path, r"C:\Legacy");
            assert_eq!(c.rows[0].reason, "Recorded folder");
            assert!(!c.guidance.to_lowercase().contains("force"));
        }
    }

    #[test]
    fn non_conflict_results_never_become_a_conflict_modal() {
        assert!(matches!(
            Notice::history(&outcome("completed", vec![]), "Undone", "A"),
            Notice::Good(_)
        ));
        for status in ["failed", "empty", "partial"] {
            let mut r = outcome(status, vec![]);
            r.message = Some("History unavailable".into());
            assert!(matches!(
                Notice::history(&r, "Undone", "A"),
                Notice::Warn(_)
            ));
        }
    }
}
