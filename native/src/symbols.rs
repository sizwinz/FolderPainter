//! Optional, offline-only symbol browser. The embedded vector catalog stays
//! unparsed until Symbols is opened. The UI never builds the entire grid.
use super::*;

pub(super) const PER_PAGE: usize = 24;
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
    pub page: usize,
    pub total: usize,
    pub category: Option<String>,
    pub categories: Vec<String>,
    pub expanded: bool,
    pub tiles: Vec<(catalog::Icon, Picture)>,
    pub task: Option<Task<()>>,
    pub error: Option<String>,
}

struct ResultsPage {
    total: usize,
    categories: Vec<String>,
    tiles: Vec<(catalog::Icon, Picture)>,
}

impl ResultsPage {
    fn fetch(query: &str, category: Option<&str>, page: usize, ink: u32) -> Result<Self, String> {
        let offset = page
            .checked_mul(PER_PAGE)
            .ok_or("This page is unavailable.")?;
        let (total, items) = catalog::search_category(query, category, offset, PER_PAGE)?;
        let tiles = items
            .into_iter()
            .map(|icon| {
                let image = picture(catalog::render(&icon.id, ink, 60)?);
                Ok((icon, image))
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
            Section::Symbols => self.search_symbols(self.symbols.page, false, cx),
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

    pub(super) fn search_symbols(&mut self, page: usize, debounce: bool, cx: &mut Context<Self>) {
        let query = self.symbol_query.read(cx).value().trim().to_string();
        let category = self.symbols.category.clone();
        let ink = self.theme.ink;
        self.symbols.page = page;
        self.symbols.error = None;
        self.symbols.tiles.clear();
        // Dropping this task cancels stale delivery. CPU work runs outside
        // the UI thread even for first access to the lazily parsed catalog.
        self.symbols.task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(115))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    ResultsPage::fetch(&query, category.as_deref(), page, ink)
                })
                .await;
            this.update(cx, |this, cx| {
                this.symbols.task = None;
                match result {
                    Ok(found) => {
                        this.symbols.total = found.total;
                        this.symbols.categories = found.categories;
                        this.symbols.tiles = found.tiles;
                    }
                    Err(message) => {
                        this.symbols.total = 0;
                        this.symbols.error = Some(message);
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
        self.symbols.page = 0;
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
    fn only_the_requested_symbol_page_is_rendered() {
        let entries = ResultsPage::fetch("", None, 0, LIGHT_INK).unwrap();
        assert_eq!(entries.total, 8088);
        assert_eq!(entries.tiles.len(), PER_PAGE);
        assert!(!entries.categories.is_empty());
        let next = ResultsPage::fetch("", None, 1, LIGHT_INK).unwrap();
        assert_ne!(entries.tiles[0].0.id, next.tiles[0].0.id);
        assert!(entries.tiles.iter().all(
            |(_, image)| matches!(image, Picture::Encoded(png) if png.bytes.starts_with(b"\x89PNG"))
        ));
        assert!(ResultsPage::fetch("", None, usize::MAX, LIGHT_INK).is_err());
    }
    #[test]
    fn symbols_filter_by_category_and_query_without_network_access() {
        let entries = ResultsPage::fetch("folder", Some("Files & Folders"), 0, DARK_INK).unwrap();
        assert!(!entries.tiles.is_empty());
        assert!(
            entries
                .tiles
                .iter()
                .all(|(i, _)| i.category == "Files & Folders")
        );
        let none =
            ResultsPage::fetch("no-matching-built-in-icon-224126", None, 0, DARK_INK).unwrap();
        assert!(none.tiles.is_empty());
        assert_eq!(none.total, 0);
    }
}
