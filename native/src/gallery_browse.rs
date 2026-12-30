//! Finished folder artwork. This browser never queries community providers or
//! downloads a symbol and never saves/installs anything on selection.
use super::*;
use std::sync::Arc;

const PER_PAGE: usize = 48;

#[derive(Default)]
pub(super) struct Gallery {
    pub source: Option<String>,
    pub local_source: Option<(String, String)>,
    pub page: usize,
    pub total: usize,
    pub sources: Vec<gallery::GalleryCollection>,
    pub tiles: Vec<(Arc<gallery::GalleryItem>, Picture)>,
    pub task: Option<Task<()>>,
    pub error: Option<String>,
    revision: u64,
}

struct ArtworkPage {
    count: usize,
    sources: Option<Vec<gallery::GalleryCollection>>,
    tiles: Vec<(Arc<gallery::GalleryItem>, Picture)>,
}

impl ArtworkPage {
    fn fetch(
        bridge: &NativeBridge,
        source: Option<&str>,
        query: &str,
        page: usize,
        load_sources: bool,
    ) -> Result<Self, String> {
        let offset = page
            .checked_mul(PER_PAGE)
            .ok_or("This page is unavailable.")?;
        let sources = if load_sources {
            Some(bridge.gallery_collections()?)
        } else {
            None
        };
        let (count, items) = bridge.gallery_items(source, query, offset, PER_PAGE)?;
        let tiles = items
            .into_iter()
            .map(|item| {
                let preview = from_url(&item.preview_data_url)
                    .ok_or_else(|| format!("{} couldn’t be previewed.", item.name))?;
                Ok((Arc::new(item), preview))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self {
            count,
            sources,
            tiles,
        })
    }
}

impl Studio {
    pub(super) fn search_gallery(&mut self, page: usize, debounce: bool, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        self.gallery.task = None;
        let revision = self.gallery.revision.wrapping_add(1);
        self.gallery.revision = revision;
        self.gallery.page = page;
        self.gallery.error = None;
        self.gallery.tiles.clear();
        let query = self.gallery_query.read(cx).value().trim().to_owned();
        let source = self.gallery.source.clone();
        let load_sources = self.gallery.sources.is_empty();
        self.gallery.task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(110))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    ArtworkPage::fetch(&bridge, source.as_deref(), &query, page, load_sources)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.page != Page::Gallery || this.gallery.revision != revision {
                    return;
                }
                this.gallery.task = None;
                match result {
                    Ok(found) => {
                        this.gallery.total = found.count;
                        if let Some(sources) = found.sources {
                            this.gallery.sources = sources;
                        }
                        this.gallery.tiles = found.tiles;
                    }
                    Err(error) => {
                        this.gallery.total = 0;
                        this.gallery.error = Some(error);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn choose_gallery_item(&mut self, source: &str, id: &str, cx: &mut Context<Self>) {
        let Some((item, _)) = self
            .gallery
            .tiles
            .iter()
            .find(|(item, _)| item.source_id == source && item.id == id)
        else {
            return;
        };
        self.choice = Choice::Artwork(item.clone());
        self.refresh_preview(cx);
    }

    pub(super) fn show_gallery_item(&mut self, item: gallery::GalleryItem, cx: &mut Context<Self>) {
        use folderpainter_core::native_bridge::community_gallery as community;
        if item.source_id == community::SAMEERA_PROVIDER_ID {
            let Ok(id) = community::reviewed_icon_id(&item.id) else {
                return;
            };
            #[cfg(feature = "personal-community-testing")]
            {
                self.reset_personal_source();
            }
            self.page = Page::Community;
            self.community.selected = Some(id);
            self.community.group = None;
            self.community
                .query
                .update(cx, |field, cx| field.set_value(&item.name, cx));
            self.choice = Choice::Artwork(Arc::new(item));
            self.open_community(cx);
            self.refresh_preview(cx);
            return;
        }
        self.gallery.source = item
            .source_id
            .starts_with("local:")
            .then(|| item.source_id.clone());
        self.gallery.local_source = self
            .gallery
            .source
            .clone()
            .map(|source| (source, item.collection_name.clone()));
        self.gallery_query
            .update(cx, |field, cx| field.set_value(&item.name, cx));
        self.choice = Choice::Artwork(Arc::new(item));
        self.page = Page::Gallery;
        self.search_gallery(0, false, cx);
        self.refresh_preview(cx);
    }
}

pub(super) fn next_available(page: usize, total: usize) -> bool {
    page.saturating_add(1).saturating_mul(PER_PAGE) < total
}

pub(super) fn range(page: usize, total: usize) -> String {
    match total {
        0 => "No matching folder artwork".into(),
        1 => "1 finished folder icon · Offline".into(),
        total if total <= PER_PAGE => format!("{total} finished folder icons · Offline"),
        total => {
            let start = page.saturating_mul(PER_PAGE);
            format!(
                "{}–{} of {total} finished folder icons · Offline",
                start + 1,
                start.saturating_add(PER_PAGE).min(total)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artwork_paging_handles_one_result_and_exact_boundary() {
        assert!(!next_available(0, 28));
        assert_eq!(range(0, 28), "28 finished folder icons · Offline");
        assert!(!next_available(0, 48));
        assert!(next_available(0, 49));
        assert!(!next_available(1, 49));
        assert_eq!(range(0, 1), "1 finished folder icon · Offline");
        assert!(range(1, 49).starts_with("49–49 of 49"));
    }
}
