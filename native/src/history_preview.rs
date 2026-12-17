//! Decode and cache only the visible history page on the background executor.
use super::*;
use folderpainter_lib::native_bridge::history_preview::{
    FolderDiff, FolderDiffPage, HISTORY_CARDS_PER_PAGE, IconDiff, SnapshotIcon, Transition,
};
use std::collections::HashMap;

pub(super) enum IconView {
    DefaultFolder,
    Recorded(Picture),
    Unavailable,
}

impl From<SnapshotIcon> for IconView {
    fn from(icon: SnapshotIcon) -> Self {
        match icon {
            SnapshotIcon::DefaultFolder => Self::DefaultFolder,
            SnapshotIcon::Recorded(pixels) => {
                Self::Recorded(Picture::rgba(std::sync::Arc::unwrap_or_clone(pixels)))
            }
            SnapshotIcon::Unavailable => Self::Unavailable,
        }
    }
}

pub(super) struct DiffView {
    pub before: IconView,
    pub after: IconView,
    pub transition: Transition,
}

impl From<IconDiff> for DiffView {
    fn from(diff: IconDiff) -> Self {
        Self {
            before: diff.before.into(),
            after: diff.after.into(),
            transition: diff.transition,
        }
    }
}

pub(super) struct ResultRow {
    pub path: String,
    pub status: String,
    pub error: Option<String>,
    pub icons: DiffView,
}

impl From<FolderDiff> for ResultRow {
    fn from(row: FolderDiff) -> Self {
        Self {
            path: row.folder_path,
            status: row.state,
            error: row.error,
            icons: row.icons.into(),
        }
    }
}

pub(super) struct Results {
    pub id: String,
    pub total: usize,
    pub page: usize,
    pub rows: Vec<ResultRow>,
}

impl From<FolderDiffPage> for Results {
    fn from(page: FolderDiffPage) -> Self {
        Self {
            id: page.operation_id,
            total: page.folder_count,
            page: page.page,
            rows: page.rows.into_iter().map(ResultRow::from).collect(),
        }
    }
}

#[derive(Default)]
pub(super) struct Cards {
    pub page: usize,
    pub rows: HashMap<String, ResultRow>,
    pub task: Option<Task<()>>,
    generation: u64,
}

impl Cards {
    pub(super) fn pages(count: usize) -> usize {
        count.div_ceil(HISTORY_CARDS_PER_PAGE).max(1)
    }
}

impl Studio {
    pub(super) fn load_history_cards(&mut self, requested: usize, cx: &mut Context<Self>) {
        let generation = self.history_cards.generation.wrapping_add(1);
        self.history_cards = Cards {
            generation,
            ..Default::default()
        };
        let (Some(bridge), Some(history)) = (self.bridge.clone(), &self.history) else {
            return;
        };
        let page = requested.min(Cards::pages(history.undo_stack.len()) - 1);
        self.history_cards.page = page;
        let ids = history
            .last_redo
            .as_ref()
            .into_iter()
            .chain(
                history
                    .undo_stack
                    .iter()
                    .rev()
                    .skip(page * HISTORY_CARDS_PER_PAGE)
                    .take(HISTORY_CARDS_PER_PAGE),
            )
            .map(|entry| entry.id.clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return;
        }
        let job = cx.background_spawn(async move {
            bridge.history_icon_summaries(&ids).map(|result| {
                result
                    .into_iter()
                    .map(|(id, value)| (id, ResultRow::from(value)))
                    .collect::<HashMap<_, _>>()
            })
        });
        self.history_cards.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, move |this, cx| {
                if this.history_cards.generation != generation || this.page != Page::History {
                    return;
                }
                this.history_cards.task = None;
                if let Ok(rows) = result {
                    this.history_cards.rows = rows;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
