//! The actual upstream Community Gallery is separate from bundled symbol
//! stickers, built-in artwork, and local .folderpack archives.
use super::*;
use folderpainter_core::native_bridge::community_gallery as source;
use gpui::{Div, Focusable};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
pub(crate) mod thumb_queue;
use thumb_queue::ThumbQueue;

#[derive(Clone, Copy)]
pub(super) enum Action {
    SelectGroup(Option<source::Group>),
    Page(usize),
    ToggleDownloaded,
    ClearSearch,
    ReloadLocal,
    LearnMore,
    ShowOnline,
    Confirm,
    Dismiss,
    Select(&'static str),
    RetrySelected,
    SaveOffline,
    SaveToLibrary,
    Source,
    License,
    ArtworkSource,
}

#[derive(Clone, Copy)]
pub(super) enum Review {
    LearnMore,
    SaveOffline(source::Group, usize, u64),
}

pub(super) struct CommunityGallery {
    pub query: Entity<TextInput>,
    pub group: Option<source::Group>,
    pub downloaded_only: bool,
    pub page: Option<source::CatalogPage>,
    pub images: std::collections::HashMap<&'static str, Picture>,
    pub selected: Option<&'static str>,
    pub review: Option<Review>,
    pub load: Option<Task<()>>,
    pub error: Option<String>,
    pub grid: layout::CommunityGrid,
    thumbs: ThumbQueue,
    permits: HashMap<&'static str, Arc<AtomicBool>>,
    thumb_timer: Option<Task<()>>,
    revision: u64,
}

impl Drop for CommunityGallery {
    fn drop(&mut self) {
        self.revoke_all();
    }
}

impl CommunityGallery {
    fn revoke_all(&mut self) {
        for permit in self.permits.values() {
            permit.store(false, Ordering::Release);
        }
        self.thumbs.clear_window();
    }
    pub(crate) fn has_preview_work(&self) -> bool {
        !self.thumbs.visible.is_empty() || self.load.is_some() || self.thumb_timer.is_some()
    }
    pub fn new(cx: &mut Context<Studio>, grid: layout::CommunityGrid) -> Self {
        let query = cx.new(|cx| TextInput::new("Search community folder icons", "", cx));
        query.update(cx, |field, cx| {
            field.set_label("Search Community Gallery", cx)
        });
        cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
            if this.in_community() {
                this.load_community_page(0, matches!(event, InputEvent::Changed), cx);
            }
        })
        .detach();
        Self {
            query,
            grid,
            thumbs: Default::default(),
            permits: Default::default(),
            thumb_timer: None,
            group: None,
            downloaded_only: false,
            page: None,
            images: Default::default(),
            selected: None,
            review: None,
            load: None,
            error: None,
            revision: 0,
        }
    }

    pub(super) fn thumbnail_status(&self, id: &'static str) -> &'static str {
        if self.images.contains_key(id) {
            "Available offline"
        } else if self.thumbs.running.contains(id) {
            "Loading preview…"
        } else if self.thumbs.failed.contains_key(id) {
            "Preview unavailable"
        } else if self.page.as_ref().is_some_and(|p| p.access.hidden) {
            "Not cached"
        } else {
            "Online preview"
        }
    }

    pub fn has_focus(&self, window: &Window, cx: &Context<Studio>) -> bool {
        self.query.focus_handle(cx).is_focused(window)
    }

    pub fn selection(&self) -> Option<&source::Artwork> {
        let id = self.selected?;
        self.page.as_ref()?.items.iter().find(|item| item.id == id)
    }
}

impl Studio {
    fn in_community(&self) -> bool {
        self.page == Page::Community && self.viewing_sameera()
    }

    pub(crate) fn close_community_thumbnails(&mut self) {
        self.community.revision = self.community.revision.wrapping_add(1);
        self.community.revoke_all();
        self.community.thumb_timer = None;
        self.community.load = None;
    }

    pub(super) fn open_community(&mut self, cx: &mut Context<Self>) {
        #[cfg(feature = "personal-community-testing")]
        self.preload_personal_catalogs(cx);
        if !self.in_community() {
            return;
        }
        self.community.review = None;
        self.community.thumbs.reset_failures();
        self.load_community_page(0, false, cx);
    }

    pub(super) fn resize_community(&mut self, grid: layout::CommunityGrid, cx: &mut Context<Self>) {
        let previous = self.community.grid;
        if previous == grid {
            return;
        }
        self.community.grid = grid;
        #[cfg(feature = "personal-community-testing")]
        self.close_personal_thumbnails();
        if self.in_community() && previous.capacity != grid.capacity {
            let offset = self.community_offset() / grid.capacity * grid.capacity;
            self.load_community_page(offset, false, cx);
        } else if self.page == Page::Community {
            cx.notify();
        }
    }

    /// The grid's immediate children must correspond 1:1 to page.items.
    /// GPUI reports layout bounds after ancestor scroll offsets; content_mask
    /// clips to the actual scrollable area (not merely the window size).
    pub(super) fn observe_community_tiles(&self, grid: Div, cx: &Context<Self>) -> Div {
        let s = &self.community;
        let Some(page) = s.page.as_ref() else {
            return grid;
        };
        if s.downloaded_only || page.access.hidden {
            return grid;
        }
        let ids: Vec<_> = page.items.iter().map(|a| a.id).collect();
        let revision = s.revision;
        let view = cx.weak_entity();
        grid.on_children_prepainted(move |bounds, window, cx| {
            let clip = window.content_mask().bounds;
            let (visible, ahead) = preview_window(&ids, &bounds, &clip, true);
            if !view
                .read_with(cx, |this, _| {
                    this.community.revision == revision
                        && (this.community.thumbs.visible != visible
                            || this.community.thumbs.ahead != ahead)
                })
                .unwrap_or(false)
            {
                return;
            }
            let view = view.clone();
            cx.defer(move |cx| {
                view.update(cx, |this, cx| {
                    if !this.in_community() || this.community.revision != revision {
                        return;
                    }
                    this.community.thumbs.visible = visible;
                    this.community.thumbs.ahead = ahead;
                    for (id, permit) in &this.community.permits {
                        if !this.community.thumbs.contains(id) {
                            permit.store(false, Ordering::Release);
                        }
                    }
                    this.pump_community_thumbnails(cx);
                })
                .ok();
            });
        })
    }

    fn pump_community_thumbnails(&mut self, cx: &mut Context<Self>) {
        if !self.in_community()
            || self.community.downloaded_only
            || self.community.load.is_some()
            || self.community.page.as_ref().is_none_or(|p| p.access.hidden)
        {
            return;
        }
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let revision = self.community.revision;
        let (ids, delay) = self
            .community
            .thumbs
            .take(Instant::now(), |id| self.community.images.contains_key(id));
        if let Some(delay) = delay {
            if self.community.thumb_timer.is_none() {
                self.community.thumb_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    this.update(cx, |this, cx| {
                        this.community.thumb_timer = None;
                        this.pump_community_thumbnails(cx);
                    })
                    .ok();
                }));
            }
        } else {
            self.community.thumb_timer = None;
        }
        for id in ids {
            let permit = Arc::new(AtomicBool::new(true));
            self.community.permits.insert(id, permit.clone());
            let worker_permit = permit.clone();
            let bridge = bridge.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        bridge
                            .community_thumbnail_while(id, || worker_permit.load(Ordering::Acquire))
                            .map(Picture::rgba)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    this.community.permits.remove(id);
                    this.community.thumbs.running.remove(id);
                    if this.in_community()
                        && this.community.revision == revision
                        && this.community.thumbs.contains(&id)
                        && permit.load(Ordering::Acquire)
                    {
                        match result {
                            Ok(thumb) => {
                                this.community.thumbs.success(id);
                                this.community.images.insert(id, thumb);
                            }
                            Err(reason) => this.community.thumbs.fail(
                                id,
                                Instant::now(),
                                reason == source::ThumbnailFailure::Transport,
                            ),
                        }
                        cx.notify();
                    }
                    this.pump_community_thumbnails(cx);
                })
                .ok();
            })
            .detach();
        }
    }

    fn load_community_page(&mut self, offset: usize, debounce: bool, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            self.community.error =
                Some("Open your local FolderPainter profile before browsing.".into());
            cx.notify();
            return;
        };
        self.community.revision = self.community.revision.wrapping_add(1);
        let revision = self.community.revision;
        let page_size = self.community.grid.capacity;
        self.community.revoke_all();
        self.community.thumb_timer = None;
        let q = self.community.query.read(cx).value().to_string();
        let group = self.community.group;
        let downloaded_only = self.community.downloaded_only;
        self.community.error = None;
        self.community.load = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    let mut page = bridge.community_gallery_page_sized(
                        group,
                        &q,
                        offset,
                        downloaded_only,
                        page_size,
                    )?;
                    let mut images = std::collections::HashMap::new();
                    for item in &mut page.items {
                        if let Some(raw) = item.preview.take() {
                            images.insert(item.id, Picture::rgba(raw));
                        }
                    }
                    Ok::<_, String>((page, images))
                })
                .await;
            this.update(cx, |this, cx| {
                if !this.in_community() || this.community.revision != revision {
                    return;
                }
                this.community.load = None;
                match result {
                    Ok((page, images)) => {
                        if !page
                            .items
                            .iter()
                            .any(|item| Some(item.id) == this.community.selected)
                        {
                            this.community.selected = None;
                        }
                        this.community.page = Some(page);
                        this.community.images = images;
                    }
                    Err(error) => this.community.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn community_offset(&self) -> usize {
        self.community.page.as_ref().map_or(0, |page| page.offset)
    }

    pub(super) fn browse_selection_ready(&self) -> bool {
        #[cfg(feature = "personal-community-testing")]
        if let Choice::PersonalArtwork(item) = &self.choice {
            return self.current_personal_selection(item);
        }
        match self.page {
            Page::Gallery => {
                matches!(&self.choice, Choice::Artwork(item) if item.source_id != source::SAMEERA_PROVIDER_ID)
            }
            Page::Community => {
                self.viewing_sameera()
                    && matches!(&self.choice, Choice::Artwork(item)
                if item.source_id == source::SAMEERA_PROVIDER_ID
                    && self.community.selected == Some(item.id.as_str()))
            }
            _ => true,
        }
    }

    fn choose_community(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let already_previewed = self.community.images.contains_key(id);
        self.run(
            "Preparing community icon…",
            false,
            cx,
            move |bridge| {
                let item = bridge.select_community_artwork(id)?;
                let tile = if already_previewed {
                    None
                } else {
                    from_url(&item.preview_data_url)
                };
                Ok((item, tile))
            },
            move |this, (item, tile), cx| {
                if !this.in_community() || this.community.selected != Some(id) {
                    return;
                }
                // Keep the user's scroll position and other tiles on screen.
                // The exact selection is now cached; don't discard/redecode
                // every visible preview merely because one tile was clicked.
                this.community.thumbs.success(id);
                if let Some(tile) = tile {
                    this.community.images.entry(id).or_insert(tile);
                }
                this.choice = Choice::Artwork(std::sync::Arc::new(item));
                this.refresh_preview(cx);
                this.notice = Notice::Quiet;
                this.pump_community_thumbnails(cx);
            },
        );
    }

    fn download_community_group(&mut self, group: source::Group, cx: &mut Context<Self>) {
        self.run(
            "Saving collection for offline use…",
            true,
            cx,
            move |bridge| bridge.cache_community_group(group),
            |this, report, cx| {
                let summary = format!(
                    "{} downloaded · {} available offline · {} failed",
                    report.downloaded,
                    report.downloaded + report.already_downloaded,
                    report.failures.len()
                );
                this.notice = if let Some(error) = report.failures.first() {
                    Notice::Warn(format!("{summary}. {error}"))
                } else if report.cancelled {
                    Notice::Hint(format!("Download stopped. {summary}."))
                } else {
                    Notice::Good(summary)
                };
                this.load_community_page(this.community_offset(), false, cx);
            },
        );
    }

    pub(super) fn command_community(
        &mut self,
        action: Action,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.in_community() {
            return;
        }
        let loading = self.community.load.is_some();
        let online = self
            .community
            .page
            .as_ref()
            .is_some_and(|p| !p.access.hidden);
        match action {
            Action::SelectGroup(group) => {
                self.community.group = group;
                self.community.selected = None;
                self.community.review = None;
                self.load_community_page(0, false, cx);
            }
            Action::Page(offset) => self.load_community_page(offset, false, cx),
            Action::ToggleDownloaded => {
                self.community.downloaded_only = !self.community.downloaded_only;
                self.load_community_page(0, false, cx);
            }
            Action::ClearSearch => {
                self.community
                    .query
                    .update(cx, |field, cx| field.set_value("", cx));
                self.load_community_page(0, false, cx);
            }
            Action::ReloadLocal => {
                self.community.thumbs.reset_failures();
                self.load_community_page(self.community_offset(), false, cx);
            }
            Action::LearnMore => self.community.review = Some(Review::LearnMore),
            Action::ShowOnline if !online => self.run(
                "Showing online icons…",
                false,
                cx,
                |bridge| {
                    bridge.set_community_global_setting(source::GlobalSetting::HideOnline(false))
                },
                |this, settings, cx| {
                    this.settings = settings;
                    this.load_community_page(this.community_offset(), false, cx);
                },
            ),
            Action::Dismiss => self.community.review = None,
            Action::Confirm => {
                if let Some(Review::SaveOffline(group, _, _)) = self.community.review.take()
                    && online
                {
                    self.download_community_group(group, cx);
                }
            }
            Action::Select(id) if !loading => {
                if self
                    .community
                    .page
                    .as_ref()
                    .is_some_and(|page| page.items.iter().any(|item| item.id == id))
                {
                    let new_selection = self.community.selected != Some(id);
                    self.community.selected = Some(id);
                    if new_selection || !self.browse_selection_ready() {
                        self.choose_community(id, cx);
                    }
                }
            }
            Action::RetrySelected if online && !loading => {
                if let Some(item) = self.community.selection() {
                    self.choose_community(item.id, cx);
                }
            }
            Action::SaveOffline if online && !loading => {
                let Some(info) = self.community.page.as_ref().and_then(|page| {
                    page.groups
                        .iter()
                        .find(|info| Some(info.group) == self.community.group)
                }) else {
                    return;
                };
                self.community.review = Some(Review::SaveOffline(
                    info.group,
                    info.icons,
                    info.download_bytes,
                ));
            }
            Action::SaveToLibrary if !loading => {
                if let Some(item) = self.community.selection()
                    && self.community.images.contains_key(item.id)
                {
                    let id = item.id;
                    self.run(
                        "Saving community icon to My Icons…",
                        false,
                        cx,
                        move |bridge| bridge.save_community_icon(id),
                        |this, icon, _| {
                            this.notice =
                                Notice::Good(format!("Saved {} to My Icons.", icon.display_name));
                        },
                    );
                }
            }
            Action::Source => cx.open_url(source::SAMEERA_SOURCE),
            Action::License => cx.open_url(source::SAMEERA_LICENSE),
            Action::ArtworkSource => {
                if let Some(item) = self.community.selection() {
                    cx.open_url(&item.source_url);
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

/// Return the clipped, visible tiles plus (optionally) exactly one following
/// grid row. Never start speculative work for a fully hidden grid, an empty
/// mask, another page or horizontally clipped columns.
pub(super) fn preview_window<Id: Copy>(
    ids: &[Id],
    bounds: &[Bounds<Pixels>],
    clip: &Bounds<Pixels>,
    allow_nearby: bool,
) -> (Vec<Id>, Vec<Id>) {
    if ids.len() != bounds.len() || clip.size.width <= px(0.) || clip.size.height <= px(0.) {
        return (vec![], vec![]);
    }
    let visible: Vec<_> = ids
        .iter()
        .copied()
        .zip(bounds)
        .filter_map(|(id, b)| b.intersects(clip).then_some(id))
        .collect();
    if !allow_nearby || visible.is_empty() {
        return (visible, vec![]);
    }
    let bottom = clip.origin.y + clip.size.height;
    let right = clip.origin.x + clip.size.width;
    let mut next_top = None;
    let ahead = ids
        .iter()
        .copied()
        .zip(bounds)
        .filter_map(|(id, b)| {
            let y = b.origin.y;
            if b.size.width <= px(0.)
                || b.size.height <= px(0.)
                || b.origin.x >= right
                || b.origin.x + b.size.width <= clip.origin.x
                || y < bottom
                || y > bottom + px(layout::COMMUNITY_GAP) + b.size.height
            {
                return None;
            }
            // Grid children arrive in row-major order.
            (y == *next_top.get_or_insert(y)).then_some(id)
        })
        .collect();
    (visible, ahead)
}

#[cfg(test)]
mod thumb_geometry_tests {
    use super::*;
    #[test]
    fn only_intersecting_tiles_including_partials_are_eligible() {
        let rect = |y| Bounds::new(gpui::point(px(0.), px(y)), size(px(40.), px(30.)));
        let mask = rect(30.);
        assert_eq!(
            preview_window(
                &["above", "partial", "inside", "below"],
                &[rect(0.), rect(18.), rect(30.), rect(60.)],
                &mask,
                false
            )
            .0,
            ["partial", "inside"]
        );
        assert!(
            preview_window(&["missing-bounds"], &[], &mask, true)
                .0
                .is_empty()
        );
    }
    #[test]
    fn ahead_is_one_clipped_row_only_and_never_starts_a_hidden_grid() {
        let rect = |x, y| Bounds::new(gpui::point(px(x), px(y)), size(px(40.), px(30.)));
        let clip = Bounds::new(gpui::point(px(0.), px(0.)), size(px(90.), px(60.)));
        let ids = [1, 2, 3, 4, 5, 6, 7, 8];
        let b = [
            rect(0., -32.),
            rect(0., 20.),
            rect(42., 20.),
            rect(0., 52.),
            rect(0., 84.),
            rect(42., 84.),
            rect(95., 84.),
            rect(0., 116.),
        ];
        assert_eq!(
            preview_window(&ids, &b, &clip, true),
            (vec![2, 3, 4], vec![5, 6])
        );
        assert_eq!(
            preview_window(&ids, &b, &clip, false),
            (vec![2, 3, 4], vec![])
        );
        assert_eq!(
            preview_window(&ids[4..], &b[4..], &clip, true),
            (vec![], vec![])
        );
    }
}
