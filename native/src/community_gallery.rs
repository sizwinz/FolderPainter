//! The actual upstream Community Gallery is separate from bundled symbol
//! stickers, built-in artwork, and local .folderpack archives.
use super::*;
use folderpainter_lib::native_bridge::community_gallery as source;
use gpui::Focusable;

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
    revision: u64,
}

impl CommunityGallery {
    pub fn new(cx: &mut Context<Studio>) -> Self {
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
        self.page == Page::Community
    }

    pub(super) fn open_community(&mut self, cx: &mut Context<Self>) {
        self.community.review = None;
        self.load_community_page(0, false, cx);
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
                    let mut page =
                        bridge.community_gallery_page(group, &q, offset, downloaded_only)?;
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
        match self.page {
            Page::Gallery => {
                matches!(&self.choice, Choice::Artwork(item) if item.source_id != source::SAMEERA_PROVIDER_ID)
            }
            Page::Community => matches!(&self.choice, Choice::Artwork(item)
                if item.source_id == source::SAMEERA_PROVIDER_ID
                    && self.community.selected == Some(item.id.as_str())),
            _ => true,
        }
    }

    fn choose_community(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.run(
            "Preparing community icon…",
            false,
            cx,
            move |bridge| bridge.select_community_artwork(id),
            move |this, item, cx| {
                if !this.in_community() || this.community.selected != Some(id) {
                    return;
                }
                this.choice = Choice::Artwork(std::sync::Arc::new(item));
                this.refresh_preview(cx);
                this.notice = Notice::Quiet;
                this.load_community_page(this.community_offset(), false, cx);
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
            Action::ReloadLocal => self.load_community_page(self.community_offset(), false, cx),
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
                        |this, icon, cx| this.imported(icon, cx),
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
