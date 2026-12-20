//! Optional, offline-only symbol browser. The embedded vector catalog stays
//! unparsed until Symbols is opened. The UI never builds the entire grid.
use super::*;

use crate::layout::{SYMBOL_GAP, SYMBOL_HEIGHT, SymbolGrid};
use std::{collections::BTreeMap, ops::Range};

/// Render only enough rows for the scroll pane. Raster work stays in bounded
/// chunks (the catalog API limits each request to 128 entries).
const CHUNK: usize = 48;
pub(super) const ROW_PITCH: f32 = SYMBOL_HEIGHT + SYMBOL_GAP;

pub(super) fn visible_symbols(top: f32, bottom: f32, columns: usize, total: usize) -> Range<usize> {
    let height = total.div_ceil(columns) as f32 * ROW_PITCH;
    if bottom <= 0. || top >= height || bottom <= top {
        return 0..0;
    }
    // Keep two spare rows on either side so small wheel deltas remain smooth.
    let first = ((top.max(0.) / ROW_PITCH).floor() as usize).saturating_sub(2);
    let end = (bottom.min(height) / ROW_PITCH).ceil() as usize + 2;
    first.saturating_mul(columns).min(total)..end.saturating_mul(columns).min(total)
}

fn required_chunks(window: &Range<usize>) -> Range<usize> {
    if window.is_empty() {
        return 0..0;
    }
    window.start / CHUNK..window.end.div_ceil(CHUNK)
}

pub(super) const LIGHT_INK: u32 = 0xffffff;
pub(super) const DARK_INK: u32 = 0x16222d;

#[derive(Clone, Copy, Default, Eq, PartialEq, Debug)]
pub(super) enum Section {
    #[default]
    Symbols,
    Packs,
    Notices,
}

#[derive(Default)]
pub(super) struct Symbols {
    pub section: Section,
    pub revision: u64,
    pub scroll: gpui::ScrollHandle,
    pub window: Range<usize>,
    pub grid: SymbolGrid,
    pub total: usize,
    pub category: Option<String>,
    pub categories: Vec<String>,
    pub expanded: bool,
    chunks: BTreeMap<usize, Vec<(catalog::Icon, Picture)>>,
    pub task: Option<Task<()>>,
    pub error: Option<String>,
    query: Option<Query>,
    counted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Query {
    text: String,
    category: Option<String>,
    ink: u32,
}

impl Symbols {
    pub(super) fn for_grid(grid: SymbolGrid) -> Self {
        Self {
            grid,
            ..Default::default()
        }
    }

    pub(super) fn tile(&self, index: usize) -> Option<&(catalog::Icon, Picture)> {
        self.chunks.get(&(index / CHUNK))?.get(index % CHUNK)
    }

    fn next_chunk(&self) -> Option<usize> {
        if !self.counted {
            return Some(0);
        }
        required_chunks(&self.window).find(|i| !self.chunks.contains_key(i))
    }

    fn change_window(&mut self, range: Range<usize>) {
        let keep = required_chunks(&range);
        self.chunks.retain(|index, _| keep.contains(index));
        self.window = range;
    }
}

struct ResultsPage {
    total: usize,
    categories: Vec<String>,
    tiles: Vec<(catalog::Icon, Picture)>,
}

impl ResultsPage {
    fn fetch(
        query: &str,
        category: Option<&str>,
        offset: usize,
        limit: usize,
        ink: u32,
    ) -> Result<Self, String> {
        offset
            .checked_add(limit)
            .ok_or("This range is unavailable.")?;
        let (total, items) = catalog::search_category(query, category, offset, limit)?;
        let tiles = items
            .into_iter()
            .map(|icon| {
                let png = catalog::render(&icon.id, ink, 60)?;
                let rgba = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
                    .map_err(|err| format!("Could not read this symbol: {err}"))?
                    .into_rgba8();
                Ok((icon, Picture::rgba(rgba)))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self {
            total,
            categories: catalog::categories()?.to_vec(),
            tiles,
        })
    }
}

impl Studio {
    pub(super) fn show_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.page = Page::Packs;
        self.pack_hub.screen = pack_hub::Screen::Overview;
        self.symbols.section = section;
        self.symbols.task = None;
        match section {
            Section::Symbols => self.search_symbols(false, cx),
            Section::Packs => self.run(
                "Loading offline packs…",
                false,
                cx,
                |b| {
                    Ok((
                        b.builtin_packs()?,
                        b.offline_gallery()?,
                        b.installed_packs()?,
                        b.collections()?,
                    ))
                },
                |this, (items, offline, installed, collections), _| {
                    this.packs = Packs { items, offline };
                    this.pack_hub.installed = installed;
                    this.pack_hub.collections = collections;
                },
            ),
            Section::Notices => {}
        }
    }

    pub(super) fn resize_symbols(&mut self, width: f32, height: f32, cx: &mut Context<Self>) {
        let grid = SymbolGrid::for_viewport(width, height);
        if grid == self.symbols.grid {
            return;
        }
        self.symbols.grid = grid;
        // The full-height scroll surface will measure the actual visible rows in
        // the new column layout. No new catalog query is needed on resize.
        cx.notify();
    }

    pub(super) fn search_symbols(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let query = Query {
            text: self.symbol_query.read(cx).value().trim().to_string(),
            category: self.symbols.category.clone(),
            ink: self.theme.ink,
        };
        let s = &mut self.symbols;
        if s.query.as_ref() != Some(&query) {
            s.task = None;
            s.revision = s.revision.wrapping_add(1);
            let new_filter = s
                .query
                .as_ref()
                .is_none_or(|q| q.text != query.text || q.category != query.category);
            if new_filter {
                s.scroll.set_offset(gpui::Point::default());
                s.window = 0..s.grid.capacity;
                s.total = 0;
                s.counted = false;
            }
            s.chunks.clear();
            s.query = Some(query);
        }
        s.error = None;
        self.pump_symbols(debounce, cx);
        cx.notify();
    }

    pub(super) fn update_symbol_window(
        &mut self,
        revision: u64,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Packs
            || self.symbols.section != Section::Symbols
            || self.symbols.revision != revision
            || self.symbols.window == range
        {
            return;
        }
        self.symbols.change_window(range);
        self.pump_symbols(false, cx);
        cx.notify();
    }

    fn pump_symbols(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let s = &mut self.symbols;
        if s.task.is_some() || s.error.is_some() {
            return;
        }
        let Some(chunk) = s.next_chunk() else {
            return;
        };
        let Some(query) = s.query.clone() else {
            return;
        };
        let revision = s.revision;
        s.task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(115))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    ResultsPage::fetch(
                        &query.text,
                        query.category.as_deref(),
                        chunk * CHUNK,
                        CHUNK,
                        query.ink,
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                let s = &mut this.symbols;
                if s.revision != revision {
                    return;
                }
                s.task = None;
                match result {
                    Ok(page) => {
                        s.total = page.total;
                        s.counted = true;
                        s.window.end = s.window.end.min(s.total);
                        s.categories = page.categories;
                        if required_chunks(&s.window).contains(&chunk) {
                            s.chunks.insert(chunk, page.tiles);
                        }
                        this.pump_symbols(false, cx);
                    }
                    Err(err) => {
                        s.error = Some(err);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn choose_symbol(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((icon, _)) = self
            .symbols
            .chunks
            .values()
            .flatten()
            .find(|(i, _)| i.id == id)
        else {
            return;
        };
        let ink = match &self.choice {
            Choice::Symbol(current) => current.ink,
            _ => LIGHT_INK,
        };
        self.choice = Choice::Symbol(Box::new(Symbol {
            icon: icon.clone(),
            color: self.committed_color(),
            ink,
        }));
        self.symbols.expanded = false;
        self.refresh_preview(cx);
    }
    pub(super) fn show_symbol(&mut self, selection: Symbol, cx: &mut Context<Self>) {
        tint(&mut self.design, &selection.color);
        self.sync_hex(cx);
        self.symbol_query
            .update(cx, |f, cx| f.set_value(&selection.icon.name, cx));
        self.symbols.category = None;
        self.symbols.expanded = false;
        self.choice = Choice::Symbol(Box::new(selection));
        self.show_section(Section::Symbols, cx);
        self.refresh_preview(cx);
        self.notice = Notice::Hint(
            "Editing a copy. Change the folder or symbol color, then save or paint.".into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn virtual_window_covers_the_actual_pane_and_reaches_the_last_partial_row() {
        assert_eq!(visible_symbols(0., 1152., 16, 8088), 0..288);
        assert_eq!(
            visible_symbols(504. * ROW_PITCH, 520. * ROW_PITCH, 16, 8088),
            8032..8088
        );
        assert_eq!(visible_symbols(-200., -20., 5, 100), 0..0);
        assert_eq!(visible_symbols(10_000., 10_700., 5, 100), 0..0);
        assert_eq!(required_chunks(&(48..96)), 1..2);
        assert_eq!(required_chunks(&(47..97)), 0..3);
        assert_eq!(required_chunks(&(0..0)), 0..0);
    }
    #[test]
    fn scrolling_discards_offscreen_rasters_and_fetches_only_missing_chunks() {
        let mut s = Symbols::for_grid(SymbolGrid::default());
        s.window = 0..96;
        assert_eq!(s.next_chunk(), Some(0));
        let page = ResultsPage::fetch("", None, 0, CHUNK, LIGHT_INK).unwrap();
        s.counted = true;
        s.total = page.total;
        s.chunks.insert(0, page.tiles);
        assert_eq!(s.total, 8088);
        assert!(matches!(s.tile(0), Some((_, Picture::Ready(im))) if im.size(0).width.0 == 60));
        assert_eq!(s.next_chunk(), Some(1));
        s.change_window(8016..8088);
        assert!(s.chunks.is_empty());
        let mut reads = 0;
        while let Some(chunk) = s.next_chunk() {
            let page = ResultsPage::fetch("", None, chunk * CHUNK, CHUNK, LIGHT_INK).unwrap();
            s.chunks.insert(chunk, page.tiles);
            reads += 1;
        }
        assert_eq!(reads, 2);
        assert!(s.tile(8087).is_some());
        assert!(s.tile(8088).is_none());
        s.change_window(8064..8088);
        assert_eq!(s.chunks.len(), 1);
        assert!(s.next_chunk().is_none());
        s.change_window(0..0);
        assert!(s.chunks.is_empty());
        assert!(s.next_chunk().is_none());
        assert!(ResultsPage::fetch("", None, usize::MAX, 8, LIGHT_INK).is_err());
    }
    #[test]
    fn symbols_filter_by_category_and_query_without_network_access() {
        let entries =
            ResultsPage::fetch("folder", Some("Files & Folders"), 0, 24, DARK_INK).unwrap();
        assert!(!entries.tiles.is_empty());
        assert!(
            entries
                .tiles
                .iter()
                .all(|(i, _)| i.category == "Files & Folders")
        );
        let none =
            ResultsPage::fetch("no-matching-built-in-icon-224126", None, 0, 24, DARK_INK).unwrap();
        assert!(none.tiles.is_empty());
        assert_eq!(none.total, 0);
    }
}
