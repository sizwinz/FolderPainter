//! Optional, offline-only symbol browser. The embedded vector catalog stays
//! unparsed until Symbols is opened. The UI never builds the entire grid.
use super::*;

use crate::layout::SymbolGrid;
pub(super) const LIGHT_INK: u32 = 0xffffff;
pub(super) const DARK_INK: u32 = 0x16222d;

#[derive(Clone, Copy, Default, Eq, PartialEq, Debug)]
pub(super) enum Section {
    #[default]
    Symbols,
    Packs,
    Community,
    Notices,
}

#[derive(Default)]
pub(super) struct Symbols {
    pub section: Section,
    pub offset: usize,
    pub grid: SymbolGrid,
    pub total: usize,
    pub category: Option<String>,
    pub categories: Vec<String>,
    pub expanded: bool,
    pub tiles: Vec<(catalog::Icon, Picture)>,
    pub task: Option<Task<()>>,
    pub error: Option<String>,
    query: Option<Query>,
    loaded_limit: usize,
    pending_limit: usize,
    generation: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Query {
    text: String,
    category: Option<String>,
    offset: usize,
    ink: u32,
}

impl Symbols {
    pub(super) fn for_grid(grid: SymbolGrid) -> Self {
        Self {
            grid,
            ..Default::default()
        }
    }

    pub(super) fn visible_tiles(&self) -> &[(catalog::Icon, Picture)] {
        &self.tiles[..self.tiles.len().min(self.grid.capacity)]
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
            Section::Symbols => self.search_symbols(self.symbols.offset, false, cx),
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
            Section::Community => self.open_community(cx),
            Section::Notices => {}
        }
    }

    pub(super) fn resize_symbols(&mut self, width: f32, height: f32, cx: &mut Context<Self>) {
        let grid = SymbolGrid::for_viewport(width, height);
        if grid == self.symbols.grid {
            return;
        }
        self.symbols.grid = grid;
        if self.page == Page::Packs
            && self.symbols.section == Section::Symbols
            && self.pack_hub.overview()
        {
            self.search_symbols(self.symbols.offset, true, cx);
        }
        cx.notify();
    }

    pub(super) fn search_symbols(&mut self, offset: usize, debounce: bool, cx: &mut Context<Self>) {
        let query = Query {
            text: self.symbol_query.read(cx).value().trim().to_string(),
            category: self.symbols.category.clone(),
            offset,
            ink: self.theme.ink,
        };
        let s = &mut self.symbols;
        let limit = s.grid.capacity;
        let same = s.query.as_ref() == Some(&query);
        if same
            && ((s.task.is_some() && s.pending_limit >= limit)
                || (s.error.is_none() && s.loaded_limit >= limit))
        {
            return;
        }
        if !same {
            s.offset = offset;
            s.total = 0;
            s.loaded_limit = 0;
            s.tiles.clear();
        }
        // On resize the first result and the already rendered prefix remain
        // stable. Only fetch/render the additional tiles this window can show.
        let retained = s.tiles.len().min(limit);
        if retained >= limit {
            s.error = None;
            s.loaded_limit = s.loaded_limit.max(limit);
            return;
        }
        s.error = None;
        s.query = Some(query.clone());
        s.pending_limit = limit;
        s.generation = s.generation.wrapping_add(1);
        let generation = s.generation;
        s.task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(115))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    let start = query
                        .offset
                        .checked_add(retained)
                        .ok_or("This range is unavailable.")?;
                    ResultsPage::fetch(
                        &query.text,
                        query.category.as_deref(),
                        start,
                        limit - retained,
                        query.ink,
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                let s = &mut this.symbols;
                if s.generation != generation {
                    return;
                }
                s.task = None;
                s.pending_limit = 0;
                match result {
                    Ok(found) => {
                        s.total = found.total;
                        s.categories = found.categories;
                        s.tiles.truncate(retained);
                        s.tiles.extend(found.tiles);
                        s.loaded_limit = limit;
                    }
                    Err(message) => {
                        s.error = Some(message);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn choose_symbol(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((icon, _)) = self.symbols.tiles.iter().find(|(i, _)| i.id == id) else {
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
        self.symbols.offset = 0;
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
    fn only_the_visible_dense_range_is_rendered_with_a_stable_anchor() {
        let dense = SymbolGrid::for_viewport(1920., 1032.);
        let mut entries = ResultsPage::fetch("", None, 312, dense.capacity, LIGHT_INK).unwrap();
        assert_eq!(entries.total, 8088);
        assert_eq!(entries.tiles.len(), 117);
        assert!(!entries.categories.is_empty());
        let first = entries.tiles[0].0.id.clone();
        let compact = SymbolGrid::for_viewport(700., 520.);
        let mut symbols = Symbols::for_grid(dense);
        symbols.offset = 312;
        symbols.tiles.append(&mut entries.tiles);
        symbols.grid = compact;
        assert_eq!(symbols.offset, 312);
        assert_eq!(symbols.visible_tiles()[0].0.id, first);
        assert_eq!(symbols.visible_tiles().len(), compact.capacity);
        assert!(symbols.visible_tiles().iter().all(
            |(_, image)| matches!(image, Picture::Ready(render) if render.size(0).width.0 == 60)
        ));
        let next =
            ResultsPage::fetch("", None, 312 + dense.capacity, dense.capacity, LIGHT_INK).unwrap();
        assert_ne!(first, next.tiles[0].0.id);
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
