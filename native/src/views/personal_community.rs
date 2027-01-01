use super::*;
#[cfg(test)]
use crate::community_gallery::preview_window;
use crate::community_gallery::thumb_queue::ThumbQueue;
use folderpainter_core::native_bridge::community_gallery::{
    ThumbnailFailure,
    personal::{PersonalAccess, PersonalCatalog, PersonalPreview, PreviewRegion, Provider},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Instant,
};

#[derive(Clone)]
pub(crate) enum Action {
    Open(Provider),
    Sameera,
    SelectCategory(Option<String>),
    Notice,
    Original(usize),
    OptIn(bool, bool),
    Retry,
    Preview(usize),
    Keep,
}

fn count_categories<'a>(categories: impl IntoIterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for category in categories {
        *counts.entry(category.to_owned()).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}

fn matches_category_and_query(
    selected_category: Option<&str>,
    name: &str,
    category: &str,
    tags: &[String],
    filter: &str,
) -> bool {
    if selected_category.is_some_and(|selected| category != selected) {
        return false;
    }
    filter.is_empty()
        || name.to_lowercase().contains(filter)
        || category.to_lowercase().contains(filter)
        || tags.iter().any(|tag| tag.to_lowercase().contains(filter))
}

#[derive(Default)]
struct SourceState {
    access: Option<PersonalAccess>,
    catalog: Option<Arc<PersonalCatalog>>,
    loading: bool,
    revision: u64,
    error: Option<String>,
}

type TileId = (Provider, usize);

#[derive(Default)]
pub(crate) struct State {
    pub(super) provider: Option<Provider>,
    pub(super) query: Option<Entity<TextInput>>,
    category: Option<String>,
    categories_scroll: gpui::ScrollHandle,
    notice: bool,
    sources: HashMap<Provider, SourceState>,
    scroll: gpui::ScrollHandle,
    pub(crate) window: std::ops::Range<usize>,
    preview: Option<(Arc<PersonalPreview>, Picture)>,
    revision: u64,
    thumbs: ThumbQueue<TileId>,
    permits: HashMap<TileId, Arc<AtomicU8>>,
    images: HashMap<TileId, Picture>,
    timer: Option<Task<()>>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.update_visibility(vec![], vec![]);
    }
}

impl State {
    fn source(&self) -> Option<&SourceState> {
        self.sources.get(&self.provider?)
    }

    fn permitted(&self) -> bool {
        self.source()
            .and_then(|s| s.access)
            .is_some_and(|a| a.opted_in)
    }

    pub(crate) fn view_empty(&self) -> bool {
        self.thumbs.visible.is_empty() && self.timer.is_none()
    }

    pub(crate) fn has_preview(&self) -> bool {
        self.preview.is_some()
    }

    fn update_visibility(&mut self, visible: Vec<TileId>, ahead: Vec<TileId>) {
        for (key, permit) in &self.permits {
            let tag = if visible.contains(key) {
                1
            } else if ahead.contains(key) {
                2
            } else {
                0
            };
            // Once revoked, an old task stays revoked even if the user rapidly returns.
            // Only the UI thread writes these permits. Workers only read.
            if permit.load(Ordering::Relaxed) != 0 {
                permit.store(tag, Ordering::Release);
            }
        }
        // Keep decoded thumbnails for fast reverse scrolling on this page.
        // Keys are restricted to the bounded page; every exit, page, source,
        // search or permission change explicitly clears this in-memory set.
        if visible.is_empty() && ahead.is_empty() {
            self.images.clear();
        }
        self.thumbs.visible = visible;
        self.thumbs.ahead = ahead;
    }
}

impl Studio {
    pub(crate) fn current_personal_selection(&self, selected: &Arc<PersonalPreview>) -> bool {
        self.page == Page::Community
            && self.personal_community.provider == Some(selected.item().provider())
            && self.personal_community.permitted()
            && self
                .personal_community
                .preview
                .as_ref()
                .is_some_and(|(p, _)| Arc::ptr_eq(selected, p))
    }

    pub(crate) fn close_personal_thumbnails(&mut self) {
        let state = &mut self.personal_community;
        state.revision = state.revision.wrapping_add(1);
        state.update_visibility(vec![], vec![]);
        state.timer = None;
    }

    pub(crate) fn reset_personal_source(&mut self) {
        self.close_personal_thumbnails();
        let state = &mut self.personal_community;
        state.provider = None;
        state.query = None;
        state.category = None;
        state.categories_scroll.set_offset(point(px(0.), px(0.)));
        state.notice = false;
        state.window = 0..0;
        state.scroll.set_offset(point(px(0.), px(0.)));
        state.preview = None;
        state.thumbs.reset_failures();
    }

    pub(crate) fn preload_personal_catalogs(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Community {
            for provider in Provider::ALL {
                self.load_personal_source(provider, cx);
            }
        }
    }

    fn load_personal_source(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let source = self.personal_community.sources.entry(provider).or_default();
        if source.loading {
            return;
        }
        source.loading = true;
        source.error = None;
        source.revision = source.revision.wrapping_add(1);
        let revision = source.revision;
        cx.spawn(async move |this, cx| {
            let read_access = bridge.clone();
            let access = cx
                .background_spawn(async move { read_access.personal_community_access(provider) })
                .await;
            let load_index = this
                .update(cx, |this, cx| {
                    let source = this.personal_community.sources.entry(provider).or_default();
                    if source.revision != revision {
                        return false;
                    }
                    match access {
                        Ok(access) => source.access = Some(access),
                        Err(error) => {
                            source.access = None;
                            source.error = Some(error);
                        }
                    }
                    if !source.access.is_some_and(|access| access.opted_in) {
                        source.catalog = None;
                    }
                    let load_index =
                        source.access.is_some_and(|a| a.opted_in) && source.catalog.is_none();
                    source.loading = load_index;
                    cx.notify();
                    load_index
                })
                .unwrap_or(false);
            if !load_index {
                return;
            }
            let catalog = cx
                .background_spawn(async move { bridge.load_personal_catalog(provider) })
                .await;
            this.update(cx, |this, cx| {
                let source = this.personal_community.sources.entry(provider).or_default();
                if source.revision != revision {
                    return;
                }
                source.loading = false;
                match catalog {
                    Ok(catalog) => source.catalog = Some(Arc::new(catalog)),
                    Err(error) => source.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn pump_personal_thumbnails(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.personal_community;
        if self.page != Page::Community
            || self.settings.disable_all_online_providers
            || !state.permitted()
            || state.thumbs.visible.is_empty()
        {
            return;
        }
        let Some(bridge) = self.bridge.clone() else {
            return;
        };
        let (ids, delay) = state
            .thumbs
            .take(Instant::now(), |id| state.images.contains_key(&id));
        if let Some(delay) = delay {
            if state.timer.is_none() {
                state.timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    this.update(cx, |this, cx| {
                        this.personal_community.timer = None;
                        this.pump_personal_thumbnails(cx);
                    })
                    .ok();
                }));
            }
        } else {
            state.timer = None;
        }
        for id @ (provider, index) in ids {
            let Some(item) = state
                .sources
                .get(&provider)
                .and_then(|src| src.catalog.as_ref())
                .and_then(|catalog| catalog.items.get(index))
                .cloned()
            else {
                state.thumbs.running.remove(&id);
                continue;
            };
            let permit = Arc::new(AtomicU8::new(if state.thumbs.visible.contains(&id) {
                1
            } else {
                2
            }));
            state.permits.insert(id, Arc::clone(&permit));
            let revision = state.revision;
            let bridge = bridge.clone();
            let worker_permit = Arc::clone(&permit);
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        bridge
                            .personal_thumbnail(&item, || {
                                match worker_permit.load(Ordering::Acquire) {
                                    1 => Some(PreviewRegion::Visible),
                                    2 => Some(PreviewRegion::FollowingRow),
                                    _ => None,
                                }
                            })
                            .map(Picture::rgba)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    let state = &mut this.personal_community;
                    state.permits.remove(&id);
                    state.thumbs.running.remove(&id);
                    if this.page == Page::Community
                        && state.revision == revision
                        && state.provider == Some(provider)
                        && state.thumbs.contains(&id)
                        && permit.load(Ordering::Acquire) != 0
                    {
                        match result {
                            Ok(image) => {
                                state.thumbs.success(id);
                                state.images.insert(id, image);
                            }
                            Err(reason) => state.thumbs.fail(
                                id,
                                Instant::now(),
                                reason == ThumbnailFailure::Transport,
                            ),
                        }
                        cx.notify();
                    }
                    this.pump_personal_thumbnails(cx);
                })
                .ok();
            })
            .detach();
        }
    }

    pub(crate) fn command_personal_community(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.page != Page::Community {
            return;
        }
        if let Action::Sameera = action {
            if self.viewing_sameera() {
                return;
            }
            self.reset_personal_source();
            self.open_community(cx);
            return;
        }
        if let Action::Open(provider) = action {
            if self.personal_community.provider == Some(provider) {
                return;
            }
            self.close_community_thumbnails();
            self.community.selected = None;
            self.reset_personal_source();
            let query = cx.new(|cx| TextInput::new("Search this source", "", cx));
            query.update(cx, |field, cx| {
                field.set_label(format!("Search {}", provider.label()), cx);
                field.set_dark(self.theme.dark, cx);
            });
            cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Changed) {
                    this.close_personal_thumbnails();
                    this.personal_community.window = 0..0;
                    this.personal_community
                        .scroll
                        .set_offset(point(px(0.), px(0.)));
                    this.personal_community.preview = None;
                    cx.notify();
                }
            })
            .detach();
            self.personal_community.provider = Some(provider);
            self.personal_community.query = Some(query);
            self.load_personal_source(provider, cx);
            return;
        }
        if let Action::SelectCategory(category) = action {
            if self.personal_community.category == category {
                return;
            }
            self.close_personal_thumbnails();
            let state = &mut self.personal_community;
            state.category = category;
            state.window = 0..0;
            state.scroll.set_offset(point(px(0.), px(0.)));
            state.preview = None;
            cx.notify();
            return;
        }
        let state = &mut self.personal_community;
        let Some(provider) = state.provider else {
            return;
        };
        let permitted = state.permitted();
        match action {
            Action::Open(_) | Action::Sameera | Action::SelectCategory(_) => {}
            Action::Notice => {
                state.notice = !state.notice;
                cx.notify();
            }
            Action::Original(index) if permitted => {
                if let Some(item) = state
                    .source()
                    .and_then(|src| src.catalog.as_ref())
                    .and_then(|catalog| catalog.items.get(index))
                {
                    cx.open_url(&item.exact_source_url());
                }
            }
            Action::OptIn(enabled, automatic) => {
                state.preview = None;
                state.thumbs.reset_failures();
                let source = state.sources.entry(provider).or_default();
                source.revision = source.revision.wrapping_add(1);
                source.loading = false;
                let previous_access = source.access.take();
                self.close_personal_thumbnails();
                self.run(
                    "Updating this source…",
                    false,
                    cx,
                    move |bridge| {
                        Ok(bridge.set_personal_community_mode(provider, enabled, automatic))
                    },
                    move |this, result, cx| {
                        let source = this.personal_community.sources.entry(provider).or_default();
                        match result {
                            Ok(access) => {
                                source.access = Some(access);
                                source.error = None;
                                if !access.opted_in {
                                    source.catalog = None;
                                } else if source.catalog.is_none() {
                                    this.load_personal_source(provider, cx);
                                }
                            }
                            Err(error) => {
                                source.access = previous_access;
                                this.notice = Notice::Warn(error);
                            }
                        }
                    },
                );
            }
            Action::Retry => {
                state.thumbs.reset_failures();
                if state.source().is_some_and(|src| src.catalog.is_some()) {
                    self.pump_personal_thumbnails(cx);
                    cx.notify();
                } else {
                    self.load_personal_source(provider, cx);
                }
            }
            Action::Preview(index) if permitted => {
                let Some(item) = state
                    .source()
                    .and_then(|src| src.catalog.as_ref())
                    .and_then(|catalog| catalog.items.get(index))
                    .cloned()
                else {
                    return;
                };
                state.preview = None;
                let revision = state.revision;
                self.run(
                    "Preparing selected icon…",
                    false,
                    cx,
                    move |bridge| {
                        let preview = bridge.prepare_personal_icon(&item)?;
                        let picture = Picture::rgba(preview.pixels().clone());
                        Ok((Arc::new(preview), picture))
                    },
                    move |this, (preview, tile), cx| {
                        if this.page != Page::Community
                            || this.personal_community.revision != revision
                            || this.personal_community.provider != Some(preview.item().provider())
                            || !this.personal_community.permitted()
                        {
                            return;
                        }
                        this.choice = Choice::PersonalArtwork(preview.clone());
                        this.personal_community.preview = Some((preview, tile));
                        this.refresh_preview(cx);
                    },
                );
            }
            Action::Keep if permitted => {
                let Some((preview, _)) = state.preview.as_ref() else {
                    return;
                };
                let preview = Arc::clone(preview);
                self.run(
                    "Keeping this icon privately…",
                    false,
                    cx,
                    move |bridge| bridge.save_personal_icon(&preview),
                    |this, _, _| {
                        this.notice = Notice::Good("Saved to My Icons with source credit.".into())
                    },
                );
            }
            _ => {}
        }
    }

    /// All three sources share one Community workspace. Only previously
    /// enabled catalogs preload; old opt-ins still fetch visible thumbnails only.
    pub(super) fn community_sources(&self, cx: &Context<Self>) -> Div {
        let active = self.personal_community.provider;
        let mut tabs = self
            .segmented()
            .id("community-sources")
            .role(Role::TabList)
            .flex_wrap();
        for (id, name, action, selected) in [
            (
                "community-sameera",
                "Sameera",
                Action::Sameera,
                active.is_none(),
            ),
            (
                "community-folder11",
                Provider::Folder11.label(),
                Action::Open(Provider::Folder11),
                active == Some(Provider::Folder11),
            ),
            (
                "community-minecraft11",
                Provider::Minecraft11.label(),
                Action::Open(Provider::Minecraft11),
                active == Some(Provider::Minecraft11),
            ),
        ] {
            tabs = tabs.child(
                self.personal_control(
                    cx,
                    id,
                    name,
                    action,
                    if selected {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .h(px(30.))
                .role(Role::Tab)
                .aria_selected(selected)
                .on_key_down(cx.listener(|_, event: &KeyDownEvent, w, cx| {
                    if !event.is_held && !event.keystroke.modifiers.modified() {
                        match event.keystroke.key.as_str() {
                            "right" => {
                                w.focus_next(cx);
                                cx.stop_propagation();
                            }
                            "left" => {
                                w.focus_prev(cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    }
                })),
            );
        }
        row().flex_wrap().child(self.hint("Source")).child(tabs)
    }

    fn personal_control(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        title: impl Into<String>,
        action: Action,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let enabled = enabled && self.busy.is_none();
        self.button(
            cx,
            id,
            title,
            Cmd::PersonalCommunity(action.clone()),
            style,
            enabled,
        )
        .when(enabled, |el| {
            el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                if !event.is_held
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                {
                    this.command(Cmd::PersonalCommunity(action.clone()), w, cx);
                    cx.stop_propagation();
                }
            }))
        })
    }

    // The affirmative action stays a single compact primary button. Do not put
    // primary emphasis on read-only/source-only or revocation actions.
    fn enable_auto_button(
        &self,
        cx: &Context<Self>,
        id: &'static str,
        title: &'static str,
    ) -> Stateful<Div> {
        let t = self.theme;
        self.personal_control(
            cx,
            id,
            title,
            Action::OptIn(true, true),
            Style::Primary,
            true,
        )
        .when(self.busy.is_none(), |el| {
            el.focus_visible(move |s| {
                s.border_color(rgb(t.primary_text))
                    .shadow(vec![super::review::modal_focus_ring(t)])
            })
        })
    }

    pub(super) fn personal_community_view(&self, cx: &Context<Self>) -> Div {
        let state = &self.personal_community;
        let Some(provider) = state.provider else {
            return column();
        };
        let mut panel = column().flex_none().gap(px(10.));
        let source = state.source();
        let Some(access) = source.and_then(|s| s.access) else {
            if let Some(error) = source.and_then(|s| s.error.as_deref()) {
                return panel.child(self.hint(error)).child(self.personal_control(
                    cx,
                    "source-retry-preferences",
                    "Try again",
                    Action::Retry,
                    Style::Normal,
                    true,
                ));
            }
            return panel.child(self.hint("Reading source preferences…"));
        };
        let permitted = access.opted_in;
        let mut bar = row()
            .justify_between()
            .flex_wrap()
            .child(label(provider.label()).font_weight(FontWeight::SEMIBOLD));
        if permitted {
            bar = bar.child(
                row()
                    .flex_wrap()
                    .when(access.nearby_previews, |el| {
                        el.child(
                            self.hint("Auto-previews on")
                                .text_color(rgb(self.theme.accent)),
                        )
                    })
                    .child(self.personal_control(
                        cx,
                        "source-notice",
                        "Learn more",
                        Action::Notice,
                        Style::Ghost,
                        true,
                    )),
            );
        }
        panel = panel.child(bar);
        if !permitted || state.notice {
            panel = panel.child(self.hint(provider.notice()));
        }
        if self.settings.disable_all_online_providers {
            panel = panel.child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(rgb(self.theme.surface))
                    .border_1()
                    .border_color(rgb(self.theme.edge))
                    .child(
                        self.hint(self.tr(
                            "Offline mode is on. Cached icons still work; turn it off to load new previews.",
                        ))
                        .text_size(px(12.5))
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(
                        self.button(
                            cx,
                            "personal-disable-offline",
                            self.tr("Turn off Offline mode"),
                            Cmd::ToggleOfflineLock,
                            Style::Normal,
                            self.busy.is_none(),
                        )
                        .h(px(30.)),
                    ),
            );
        }
        const PREVIEW_SCOPE: &str = "Auto-previews load icons on screen and up to one row ahead from GitHub. Downloaded icons are cached on this device.";
        if !permitted {
            return panel
                .child(self.hint(format!(
                    "Both choices load the catalog from GitHub. {PREVIEW_SCOPE}"
                )))
                .child(
                    row()
                        .flex_wrap()
                        .child(self.enable_auto_button(
                            cx,
                            "source-enable-auto",
                            "Enable source & previews",
                        ))
                        .child(self.personal_control(
                            cx,
                            "source-enable-manual",
                            "Enable source only",
                            Action::OptIn(true, false),
                            Style::Ghost,
                            true,
                        )),
                );
        }
        if !access.nearby_previews {
            let (description, action) = if access.automatic_previews {
                (
                    "Auto-previews are on for visible icons. You can also load up to one row ahead from GitHub as you scroll.",
                    "Enable next-row previews",
                )
            } else {
                (PREVIEW_SCOPE, "Enable auto-previews")
            };
            panel = panel.child(self.hint(description)).child(
                row().flex_wrap().child(self.enable_auto_button(
                    cx,
                    "source-preview-consent",
                    action,
                )),
            );
        }
        if state.notice {
            panel = panel.child(
                row()
                    .flex_wrap()
                    .when(access.automatic_previews, |el| {
                        el.child(self.personal_control(
                            cx,
                            "source-disable-previews",
                            "Turn off auto-previews",
                            Action::OptIn(true, false),
                            Style::Ghost,
                            true,
                        ))
                    })
                    .child(self.personal_control(
                        cx,
                        "source-disable",
                        "Disable this source",
                        Action::OptIn(false, false),
                        Style::Ghost,
                        true,
                    )),
            );
        }
        let Some(catalog) = source.and_then(|src| src.catalog.as_ref()) else {
            if let Some(error) = source.and_then(|s| s.error.as_deref()) {
                return panel
                    .child(self.hint(format!("Couldn’t open the catalog. {error}")))
                    .child(self.personal_control(
                        cx,
                        "source-retry-catalog",
                        "Try again",
                        Action::Retry,
                        Style::Ghost,
                        true,
                    ));
            }
            return panel.child(self.hint("Opening the catalog…"));
        };
        let categories = count_categories(catalog.items.iter().map(|item| item.category()));
        let t = self.theme;
        if categories.len() > 1 {
            let max_cat_h = if self.viewport.1 < 640. { 65. } else { 100. };
            let mut chips = row().w_full().flex_wrap().gap(px(5.)).child(
                self.personal_control(
                    cx,
                    "personal-category-all",
                    format!("All categories ({})", categories.len()),
                    Action::SelectCategory(None),
                    if state.category.is_none() {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .h(px(30.))
                .aria_selected(state.category.is_none()),
            );
            for (idx, (name, count)) in categories.iter().enumerate() {
                let active = state.category.as_deref() == Some(name.as_str());
                let label = format!("{name} · {count}");
                chips = chips.child(
                    self.personal_control(
                        cx,
                        ("personal-category", idx),
                        label.clone(),
                        Action::SelectCategory(Some(name.clone())),
                        if active { Style::Active } else { Style::Ghost },
                        true,
                    )
                    .h(px(30.))
                    .max_w(px(205.))
                    .overflow_hidden()
                    .tooltip(super::symbols_grid::caption(label, t))
                    .aria_selected(active),
                );
            }
            panel = panel.child(grid_scrollbar::capped_viewport(
                div()
                    .id("personal-categories-scroll")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&state.categories_scroll)
                    .child(chips),
                state.categories_scroll.clone(),
                "personal-categories-scrollbar",
                px(max_cat_h).into(),
                t,
            ));
        }
        if let Some(field) = &state.query {
            panel = panel.child(field.clone());
        }
        let filter = state
            .query
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let items = catalog
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                matches_category_and_query(
                    state.category.as_deref(),
                    item.name(),
                    item.category(),
                    item.tags(),
                    &filter,
                )
            })
            .collect::<Vec<_>>();
        if items.is_empty() {
            return panel
                .child(self.hint(if state.category.is_some() {
                    "No matching icons. Try another name or category."
                } else {
                    "No matching icons. Try another name."
                }))
                .when(state.category.is_some(), |el| {
                    el.child(self.personal_control(
                        cx,
                        "personal-category-reset",
                        "Show all categories",
                        Action::SelectCategory(None),
                        Style::Normal,
                        true,
                    ))
                });
        }
        let grid = self.community.grid;
        let total = items.len();
        let columns = usize::from(grid.columns).max(1);
        let thumb = self.thumb_size();
        let row_pitch = thumb.community_row_pitch();
        let render_range = if state.window.is_empty() {
            0..(columns * 4).min(total)
        } else {
            state.window.start.min(total)..state.window.end.min(total)
        };
        let start_row = render_range.start / columns;
        panel = panel.child(self.hint(format!("{total} icons")));
        let all_ids: Vec<TileId> = items.iter().map(|&(index, _)| (provider, index)).collect();
        let lookahead = access.nearby_previews;
        let revision = state.revision;
        let tiles = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(start_row as f32 * row_pitch))
            .grid()
            .grid_cols(grid.columns)
            .gap(px(layout::COMMUNITY_GAP))
            .w_full()
            .children(items[render_range].iter().map(|&(index, item)| {
                let key = (provider, index);
                let selection = state
                    .preview
                    .as_ref()
                    .filter(|(p, _)| p.item().id() == item.id())
                    .map(|(_, image)| image);
                let selected = selection.is_some();
                let image = selection.or_else(|| state.images.get(&key));
                let caption = format!("{} · {} · {}", item.name(), item.category(), item.author());
                let mut tile = column()
                    .min_w_0()
                    .w_full()
                    .h(px(self.thumb_size().community_tile_height()))
                    .items_center()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if selected {
                        gpui::Hsla::from(rgb(t.accent))
                    } else {
                        gpui::transparent_black()
                    })
                    .bg(rgb(if selected { t.tint } else { t.surface }))
                    .gap(px(0.))
                    .pb(px(4.))
                    .child(
                        self.action(
                            cx,
                            ("personal-preview", index),
                            format!("Preview {caption}"),
                            Cmd::PersonalCommunity(Action::Preview(index)),
                            true,
                        )
                        .when(self.busy.is_none(), |el| {
                            el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                if !event.is_held
                                    && !event.keystroke.modifiers.modified()
                                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                                {
                                    this.command_personal_community(Action::Preview(index), cx);
                                    cx.stop_propagation();
                                }
                            }))
                        })
                        .tooltip(super::symbols_grid::caption(caption, t))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                                this.command(
                                    Cmd::OpenContextMenu(
                                        e.position,
                                        ContextMenu::Personal { index },
                                    ),
                                    w,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
                        .aria_selected(selected)
                        .w_full()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(3.))
                        .px(px(4.))
                        .child(
                            div()
                                .size(px(self.thumb_size().community_icon_size()))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when_some(image, |e, i| e.child(img(i.clone()).size_full()))
                                .when(image.is_none(), |e| {
                                    e.child(glyph(Glyph::Folder, t.dim, 29.))
                                }),
                        )
                        .child(
                            label(item.name())
                                .text_size(px(13.))
                                .line_height(px(15.))
                                .text_center()
                                .line_clamp(2),
                        ),
                    );
                if selected {
                    let compact_actions = self.thumb_size() == saved_grid::ThumbSize::Small;
                    let save_label = format!("Save {} to My Icons", item.name());
                    let orig_label = format!("View original {}", item.name());
                    let save_btn = if compact_actions {
                        self.action(
                            cx,
                            ("personal-keep", index),
                            save_label.clone(),
                            Cmd::PersonalCommunity(Action::Keep),
                            self.busy.is_none(),
                        )
                        .size(px(26.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .tooltip(super::symbols_grid::caption(save_label, t))
                        .when(self.busy.is_none(), |el| {
                            el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                if !event.is_held
                                    && !event.keystroke.modifiers.modified()
                                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                                {
                                    this.command_personal_community(Action::Keep, cx);
                                    cx.stop_propagation();
                                }
                            }))
                        })
                        .child(glyph(Glyph::Save, t.ink, 14.))
                    } else {
                        self.personal_control(
                            cx,
                            ("personal-keep", index),
                            "Save",
                            Action::Keep,
                            Style::Ghost,
                            true,
                        )
                        .h(px(28.))
                        .aria_label(save_label)
                    };
                    let orig_btn = if compact_actions {
                        self.action(
                            cx,
                            ("personal-original", index),
                            orig_label.clone(),
                            Cmd::PersonalCommunity(Action::Original(index)),
                            self.busy.is_none(),
                        )
                        .size(px(26.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .tooltip(super::symbols_grid::caption(orig_label, t))
                        .when(self.busy.is_none(), |el| {
                            el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                if !event.is_held
                                    && !event.keystroke.modifiers.modified()
                                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                                {
                                    this.command_personal_community(Action::Original(index), cx);
                                    cx.stop_propagation();
                                }
                            }))
                        })
                        .child(glyph(Glyph::External, t.ink, 14.))
                    } else {
                        self.personal_control(
                            cx,
                            ("personal-original", index),
                            "Original",
                            Action::Original(index),
                            Style::Ghost,
                            true,
                        )
                        .h(px(28.))
                        .aria_label(orig_label)
                    };
                    tile = tile.child(
                        row()
                            .justify_center()
                            .gap(px(if compact_actions { 4. } else { 2. }))
                            .child(save_btn)
                            .child(orig_btn),
                    );
                } else if image.is_none() {
                    tile = tile.child(
                        self.hint(if state.thumbs.failed.contains_key(&key) {
                            "Select to retry"
                        } else if access.automatic_previews {
                            "Loading preview…"
                        } else {
                            "Select to preview"
                        })
                        .text_size(px(10.)),
                    );
                }
                tile
            }));
        let view = cx.weak_entity();
        let scroll = state.scroll.clone();
        let spacer_h = (total.div_ceil(columns) as f32 * row_pitch - layout::COMMUNITY_GAP).max(0.);
        let spacer = div().relative().w_full().h(px(spacer_h)).child(tiles);
        let measured_grid = div()
            .flex_none()
            .w_full()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(grid) = bounds.first() else {
                    return;
                };
                let clip = window.content_mask().bounds;
                let (vis, ahead) = crate::community_gallery::virtual_window(
                    f32::from(clip.top() - grid.top()),
                    f32::from(clip.size.height),
                    row_pitch,
                    columns,
                    total,
                    lookahead,
                );
                let next_render = vis.start..ahead.end.max(vis.end);
                let keep_start = vis.start.saturating_sub(columns * 2);
                let keep_end = next_render.end.saturating_add(columns * 2).min(total);
                let vis_ids: Vec<TileId> = all_ids[vis].to_vec();
                let ahead_ids: Vec<TileId> = all_ids[ahead].to_vec();
                let keep_ids: Vec<TileId> = all_ids[keep_start..keep_end].to_vec();
                if !view
                    .read_with(cx, |this, _| {
                        let state = &this.personal_community;
                        this.page == Page::Community
                            && state.provider == Some(provider)
                            && state.revision == revision
                            && (state.window != next_render
                                || state.thumbs.visible != vis_ids
                                || state.thumbs.ahead != ahead_ids)
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        let state = &mut this.personal_community;
                        if this.page != Page::Community
                            || state.provider != Some(provider)
                            || state.revision != revision
                        {
                            return;
                        }
                        state.window = next_render;
                        state.images.retain(|k, _| keep_ids.contains(k));
                        state.update_visibility(vis_ids, ahead_ids);
                        this.pump_personal_thumbnails(cx);
                        cx.notify();
                    })
                    .ok();
                });
            })
            .child(spacer);
        let rows = total.div_ceil(columns);
        let key_scroll = scroll.clone();
        let grid_el = div()
            .id("personal-icon-grid")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .role(Role::List)
            .focusable()
            .tab_index(0)
            .aria_label(provider.label())
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let Some(target_row) = saved_grid::key_target_stride(
                    event.keystroke.key.as_str(),
                    -f32::from(key_scroll.offset().y),
                    f32::from(key_scroll.bounds().size.height),
                    rows,
                    row_pitch,
                ) else {
                    return;
                };
                let limit = f32::from(key_scroll.max_offset().y).max(0.);
                let y = (target_row as f32 * row_pitch).clamp(0., limit);
                key_scroll.set_offset(point(key_scroll.offset().x, px(-y)));
                window.refresh();
                cx.stop_propagation();
            }))
            .child(measured_grid);
        column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap(px(10.))
            .child(panel)
            .child(self.divider())
            .child(grid_scrollbar::viewport(
                grid_el,
                state.scroll.clone(),
                "personal-icons-scrollbar",
                t,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_tiles_only_and_switch_revokes_previous_permits() {
        let ids = [
            (Provider::Folder11, 17),
            (Provider::Folder11, 18),
            (Provider::Folder11, 19),
            (Provider::Folder11, 20),
        ];
        let rect = |y| Bounds::new(gpui::point(px(0.), px(y)), size(px(40.), px(40.)));
        let mut state = State::default();
        let (visible, ahead) = preview_window(
            &ids,
            &[rect(-30.), rect(20.), rect(55.), rect(120.)],
            &rect(50.),
            false,
        );
        state.update_visibility(visible, ahead);
        let (running, _) = state.thumbs.take(Instant::now(), |_| false);
        assert_eq!(running, [ids[1], ids[2]]);
        let first = Arc::new(AtomicU8::new(1));
        let second = Arc::new(AtomicU8::new(1));
        state.permits.insert(ids[1], Arc::clone(&first));
        state.permits.insert(ids[2], Arc::clone(&second));
        state.update_visibility(vec![ids[2]], vec![]);
        assert_eq!(first.load(Ordering::Acquire), 0);
        assert_eq!(second.load(Ordering::Acquire), 1);
        state.update_visibility(vec![(Provider::Minecraft11, 0)], vec![]);
        assert_eq!(second.load(Ordering::Acquire), 0);
        assert_eq!(
            state.thumbs.take(Instant::now(), |_| false).0,
            [(Provider::Minecraft11, 0)]
        );
    }
    #[test]
    fn next_row_permits_change_scope_on_scroll_and_stay_cancelled_after_exit() {
        let id = (Provider::Folder11, 9);
        let mut state = State::default();
        let permit = Arc::new(AtomicU8::new(2));
        state.permits.insert(id, permit.clone());
        state.update_visibility(vec![id], vec![]);
        assert_eq!(permit.load(Ordering::Acquire), 1);
        state.update_visibility(vec![], vec![id]);
        assert_eq!(permit.load(Ordering::Acquire), 2);
        state.update_visibility(vec![], vec![]);
        state.update_visibility(vec![id], vec![]);
        assert_eq!(permit.load(Ordering::Acquire), 0);
    }

    #[test]
    fn folder11_category_counts_sort_alphabetically_and_filter_exact_category() {
        let cats = ["Work", "Design", "Work", "Audio"];
        let counts = count_categories(cats);
        assert_eq!(
            counts,
            vec![
                ("Audio".to_owned(), 1),
                ("Design".to_owned(), 1),
                ("Work".to_owned(), 2),
            ]
        );
        assert!(matches_category_and_query(
            Some("Design"),
            "Figma",
            "Design",
            &["ui".to_owned()],
            "fig"
        ));
        assert!(!matches_category_and_query(
            Some("Work"),
            "Figma",
            "Design",
            &["ui".to_owned()],
            ""
        ));
    }
}
