//! The actual upstream Community Gallery is separate from bundled symbol
//! stickers, built-in artwork, and local .folderpack archives.
use super::*;
use folderpainter_core::native_bridge::community_gallery as source;
use gpui::{Focusable, point};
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
    SavePng,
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
    pub offline_stats: Option<source::OfflinePngStats>,
    pub images: std::collections::HashMap<&'static str, Picture>,
    pub selected: Option<&'static str>,
    pub review: Option<Review>,
    pub load: Option<Task<()>>,
    pub error: Option<String>,
    pub grid: layout::CommunityGrid,
    pub scroll: gpui::ScrollHandle,
    pub window: std::ops::Range<usize>,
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
                this.community.scroll.set_offset(point(px(0.), px(0.)));
                this.load_community_page(matches!(event, InputEvent::Changed), cx);
            }
        })
        .detach();
        Self {
            query,
            grid,
            scroll: gpui::ScrollHandle::default(),
            window: 0..0,
            thumbs: Default::default(),
            permits: Default::default(),
            thumb_timer: None,
            group: None,
            downloaded_only: false,
            page: None,
            offline_stats: None,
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

    pub(super) fn refresh_offline_stats(&mut self, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let job = cx.background_spawn(async move { bridge.offline_png_stats() });
        cx.spawn(async move |this, cx| {
            if let Ok(stats) = job.await {
                this.update(cx, |this, cx| {
                    this.community.offline_stats = Some(stats);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn open_offline_png_folder(&mut self, cx: &mut Context<Self>) {
        self.run(
            "Opening offline PNG folder…",
            false,
            cx,
            |bridge| {
                let path = bridge.ensure_offline_png_dir()?;
                #[cfg(windows)]
                std::process::Command::new("explorer.exe")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Couldn't open folder: {e}"))?;
                #[cfg(target_os = "macos")]
                std::process::Command::new("open")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Couldn't open folder: {e}"))?;
                #[cfg(all(not(windows), not(target_os = "macos")))]
                std::process::Command::new("xdg-open")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Couldn't open folder: {e}"))?;
                Ok(path)
            },
            |this, path, cx| {
                this.notice = Notice::Hint(format!("Opened {}", path.display()));
                this.refresh_offline_stats(cx);
            },
        );
    }

    pub(super) fn open_community(&mut self, cx: &mut Context<Self>) {
        #[cfg(feature = "personal-community-testing")]
        self.preload_personal_catalogs(cx);
        self.refresh_offline_stats(cx);
        if !self.in_community() {
            return;
        }
        self.community.review = None;
        self.community.thumbs.reset_failures();
        self.community.scroll.set_offset(point(px(0.), px(0.)));
        self.load_community_page(false, cx);
    }

    pub(super) fn resize_community(&mut self, grid: layout::CommunityGrid, cx: &mut Context<Self>) {
        let previous = self.community.grid;
        if previous == grid {
            return;
        }
        self.community.grid = grid;
        self.community.window = 0..0;
        #[cfg(feature = "personal-community-testing")]
        {
            self.personal_community.window = 0..0;
            self.close_personal_thumbnails();
        }
        if self.page == Page::Community {
            cx.notify();
        }
    }

    pub(super) fn community_revision(&self) -> u64 {
        self.community.revision
    }

    pub(super) fn community_window_changed(
        &self,
        revision: u64,
        render_range: &std::ops::Range<usize>,
        visible: &[&'static str],
        ahead: &[&'static str],
        fetch: bool,
    ) -> bool {
        self.community.revision == revision
            && (&self.community.window != render_range
                || (fetch
                    && (self.community.thumbs.visible != visible
                        || self.community.thumbs.ahead != ahead)))
    }

    pub(super) fn update_community_window(
        &mut self,
        revision: u64,
        render_range: std::ops::Range<usize>,
        visible: Vec<&'static str>,
        ahead: Vec<&'static str>,
        fetch: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.in_community() || self.community.revision != revision {
            return;
        }
        self.community.window = render_range;
        if fetch {
            self.community.thumbs.visible = visible;
            self.community.thumbs.ahead = ahead;
            for (id, permit) in &self.community.permits {
                if !self.community.thumbs.contains(id) {
                    permit.store(false, Ordering::Release);
                }
            }
            self.pump_community_thumbnails(cx);
        }
        cx.notify();
    }

    fn pump_community_thumbnails(&mut self, cx: &mut Context<Self>) {
        if !self.in_community()
            || self.community.downloaded_only
            || self.settings.disable_all_online_providers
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

    fn load_community_page(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            self.community.error =
                Some("Open your local FolderPainter profile before browsing.".into());
            cx.notify();
            return;
        };
        self.community.revision = self.community.revision.wrapping_add(1);
        let revision = self.community.revision;
        self.community.window = 0..0;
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
                        0,
                        downloaded_only,
                        source::MAX_PAGE_SIZE,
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
        if self.busy.is_some() {
            return;
        }
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let done = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let worker_done = done.clone();
        let worker_total = total.clone();
        self.download_progress = Some((0, 0));
        self.busy = Some("Saving collection for offline use…");
        self.can_cancel = true;
        self.slider = None;
        self.active = Some(bridge.clone());
        let poller = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        if this.download_progress.is_none() {
                            return false;
                        }
                        let d = done.load(Ordering::Relaxed);
                        let t = total.load(Ordering::Relaxed);
                        if this.download_progress != Some((d, t)) {
                            this.download_progress = Some((d, t));
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        let job = cx.background_spawn(async move {
            bridge.cache_community_group_with_progress(group, move |current, count| {
                worker_done.store(current, Ordering::Relaxed);
                worker_total.store(count, Ordering::Relaxed);
            })
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            drop(poller);
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                this.can_cancel = false;
                this.active = None;
                this.download_progress = None;
                match result {
                    Ok(report) => {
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
                        this.load_community_page(false, cx);
                        this.refresh_offline_stats(cx);
                    }
                    Err(e) => this.notice = Notice::Warn(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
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
            .is_some_and(|p| !p.access.hidden && !self.settings.disable_all_online_providers);
        match action {
            Action::SelectGroup(group) => {
                self.community.group = group;
                self.community.selected = None;
                self.community.review = None;
                self.community.scroll.set_offset(point(px(0.), px(0.)));
                self.load_community_page(false, cx);
            }
            Action::ToggleDownloaded => {
                self.community.downloaded_only = !self.community.downloaded_only;
                self.community.scroll.set_offset(point(px(0.), px(0.)));
                self.load_community_page(false, cx);
            }
            Action::ClearSearch => {
                self.community
                    .query
                    .update(cx, |field, cx| field.set_value("", cx));
                self.community.scroll.set_offset(point(px(0.), px(0.)));
                self.load_community_page(false, cx);
            }
            Action::ReloadLocal => {
                self.community.thumbs.reset_failures();
                self.load_community_page(false, cx);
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
                    this.load_community_page(false, cx);
                    this.refresh_offline_stats(cx);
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
            Action::SavePng if !loading => {
                if let Some(item) = self.community.selection()
                    && (self.community.images.contains_key(item.id) || online)
                {
                    let id = item.id;
                    self.run(
                        "Saving offline PNG…",
                        false,
                        cx,
                        move |bridge| bridge.save_community_png(id),
                        |this, path, cx| {
                            let label = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            this.notice = Notice::Good(format!("Saved offline PNG: {label}"));
                            this.refresh_offline_stats(cx);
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

/// Return visible item indices plus (optionally) one following row for a
/// continuously scrolled virtual grid.
pub(super) fn virtual_window(
    top: f32,
    height: f32,
    row_pitch: f32,
    columns: usize,
    total: usize,
    allow_nearby: bool,
) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    if total == 0 || columns == 0 || height <= 0. || row_pitch <= 0. {
        return (0..0, 0..0);
    }
    let total_rows = total.div_ceil(columns);
    let first_row = (top.max(0.) / row_pitch).floor() as usize;
    let end_row = ((top.max(0.) + height) / row_pitch).ceil() as usize;
    let vis_start = first_row.min(total_rows);
    let vis_end = end_row.min(total_rows);
    let visible = (vis_start * columns).min(total)..(vis_end * columns).min(total);
    let ahead = if allow_nearby && vis_end < total_rows {
        (vis_end * columns).min(total)..((vis_end + 1) * columns).min(total)
    } else {
        0..0
    };
    (visible, ahead)
}

/// Return the clipped, visible tiles plus (optionally) exactly one following
/// grid row. Never start speculative work for a fully hidden grid, an empty
/// mask, another page or horizontally clipped columns.
#[cfg(test)]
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

    #[test]
    fn virtual_window_tracks_visible_rows_and_single_ahead_row_only() {
        let (vis, ahead) = virtual_window(150., 440., 148., 5, 1720, true);
        assert_eq!(vis, 5..20);
        assert_eq!(ahead, 20..25);

        let (vis_no_ahead, ahead_off) = virtual_window(150., 440., 148., 5, 1720, false);
        assert_eq!(vis_no_ahead, 5..20);
        assert_eq!(ahead_off, 0..0);

        let (vis_tail, ahead_tail) = virtual_window(148. * 13., 200., 148., 5, 70, true);
        assert_eq!(vis_tail, 65..70);
        assert_eq!(ahead_tail, 0..0);

        assert_eq!(virtual_window(0., 0., 148., 5, 70, true), (0..0, 0..0));
        assert_eq!(virtual_window(0., 400., 148., 5, 0, true), (0..0, 0..0));
    }
}
