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
    ReviewEnable,
    ReviewUnlock,
    ReviewShow,
    Disable,
    Lock,
    Confirm,
    Dismiss,
    RefreshPreviews,
    Select(&'static str),
    DownloadSelected,
    SaveOffline,
    SaveToLibrary,
    Source,
    License,
    ArtworkSource,
}

#[derive(Clone, Copy)]
pub(super) enum Review {
    Enable,
    Unlock,
    Show,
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
        self.page == Page::Packs && self.symbols.section == symbols::Section::Community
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

    fn change_community_source(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.run(
            if enabled {
                "Enabling this community source…"
            } else {
                "Going offline…"
            },
            false,
            cx,
            move |bridge| bridge.set_community_source_enabled(enabled),
            move |this, _, cx| {
                this.notice = Notice::Good(if enabled {
                    "Sameera’s reviewed source is enabled. No download has started.".into()
                } else {
                    "Community downloads are off. Previously downloaded icons still work.".into()
                });
                this.load_community_page(this.community_offset(), false, cx);
            },
        );
    }

    fn change_community_global(&mut self, setting: source::GlobalSetting, cx: &mut Context<Self>) {
        self.run(
            "Updating online settings…",
            false,
            cx,
            move |bridge| bridge.set_community_global_setting(setting),
            move |this, settings, cx| {
                this.settings = settings;
                if matches!(setting, source::GlobalSetting::OfflineLock(true)) {
                    this.notice =
                        Notice::Good("Offline Lock is on. Saved icons still work.".into());
                }
                this.load_community_page(this.community_offset(), false, cx);
            },
        );
    }

    fn download_community(
        &mut self,
        group: Option<source::Group>,
        ids: Vec<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.run(
            if group.is_some() {
                "Saving collection for offline use…"
            } else {
                "Downloading community icons…"
            },
            true,
            cx,
            move |bridge| match group {
                Some(group) => bridge.download_community_group(group),
                None => bridge.download_community_previews(&ids),
            },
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
            .is_some_and(|p| p.access.can_fetch());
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
            Action::ReviewEnable => self.community.review = Some(Review::Enable),
            Action::ReviewUnlock => self.community.review = Some(Review::Unlock),
            Action::ReviewShow => self.community.review = Some(Review::Show),
            Action::Disable => self.change_community_source(false, cx),
            Action::Lock => {
                self.change_community_global(source::GlobalSetting::OfflineLock(true), cx)
            }
            Action::Dismiss => self.community.review = None,
            Action::Confirm => match self.community.review.take() {
                Some(Review::Enable) => self.change_community_source(true, cx),
                Some(Review::Unlock) => {
                    self.change_community_global(source::GlobalSetting::OfflineLock(false), cx)
                }
                Some(Review::Show) => {
                    self.change_community_global(source::GlobalSetting::HideOnline(false), cx)
                }
                Some(Review::SaveOffline(group, _, _)) if online => {
                    self.download_community(Some(group), Vec::new(), cx)
                }
                _ => {}
            },
            Action::RefreshPreviews if online && !loading => {
                let missing = self
                    .community
                    .page
                    .as_ref()
                    .map(|page| {
                        page.items
                            .iter()
                            .filter(|item| !self.community.images.contains_key(item.id))
                            .map(|item| item.id)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if missing.is_empty() {
                    self.load_community_page(self.community_offset(), false, cx);
                } else {
                    self.download_community(None, missing, cx);
                }
            }
            Action::Select(id) if !loading => {
                if self
                    .community
                    .page
                    .as_ref()
                    .is_some_and(|page| page.items.iter().any(|item| item.id == id))
                {
                    self.community.selected = Some(id);
                }
            }
            Action::DownloadSelected if online && !loading => {
                if let Some(item) = self.community.selection() {
                    self.download_community(None, vec![item.id], cx);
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
