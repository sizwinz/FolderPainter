//! Offline emoji sticker picker for the Create inspector.
//!
//! A pick is an original grapheme, not a change to the text badge. The
//! caller installs the raster as a Sticker layer after render succeeds.
use std::{collections::HashSet, sync::LazyLock};

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    Render, Role, Stateful, Toggled, Window, div, prelude::*, px, rgb,
};
use icu_properties::props::{
    BasicEmoji, BinaryProperty, Emoji, EmojiModifier, EmojiModifierBase, EmojiSet,
};
use resvg::{tiny_skia, usvg};
use unicode_segmentation::UnicodeSegmentation;

use crate::input::{InputEvent, TextInput};

const COLS: usize = 6;
const PAGE_SIZE: usize = COLS * 4;
const MAX_SEARCH: usize = 96;
const SIZE: u32 = 256;
const EMOJI_DATA: &str = include_str!("emoji_catalog.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    All,
    Smileys,
    People,
    Nature,
    Food,
    Games,
    Objects,
    Symbols,
    Travel,
}

impl Category {
    const ORDER: [Self; 9] = [
        Self::All,
        Self::Smileys,
        Self::People,
        Self::Nature,
        Self::Food,
        Self::Games,
        Self::Objects,
        Self::Symbols,
        Self::Travel,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Smileys => "Smileys",
            Self::People => "People",
            Self::Nature => "Nature",
            Self::Food => "Food",
            Self::Games => "Games",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
            Self::Travel => "Travel & flags",
        }
    }

    fn parse(id: &str) -> Option<Self> {
        match id {
            "smileys" => Some(Self::Smileys),
            "people" => Some(Self::People),
            "animals" => Some(Self::Nature),
            "food" => Some(Self::Food),
            "activities" => Some(Self::Games),
            "objects" => Some(Self::Objects),
            "symbols" => Some(Self::Symbols),
            "travel" => Some(Self::Travel),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Entry {
    glyph: &'static str,
    name: &'static str,
    group: Category,
    search: String,
    name_lower: String,
}

const QUICK_PICKS: [&str; 9] = ["🐱", "👍", "❤️", "⭐", "🚀", "🔥", "🎉", "💼", "📁"];

static EMOJIS: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut seen = HashSet::new();
    let mut entries: Vec<_> = EMOJI_DATA
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '\t');
            let group = Category::parse(fields.next()?)?;
            let glyph = fields.next()?;
            let name = fields.next()?;
            let aliases = fields.next()?;
            if !seen.insert(glyph) {
                return None;
            }
            let name_lower = name.to_lowercase();
            Some(Entry {
                glyph,
                name,
                group,
                search: format!(
                    "{} {} {}",
                    name_lower,
                    aliases,
                    group.title().to_lowercase()
                ),
                name_lower,
            })
        })
        .collect();
    // Preserve the original quick choices and the original order after them.
    entries.sort_by_key(|entry| {
        QUICK_PICKS
            .iter()
            .position(|glyph| entry.glyph == *glyph)
            .unwrap_or(QUICK_PICKS.len())
    });
    entries
});

fn filter_entries(group: Category, query: &str) -> Vec<&'static Entry> {
    let query = query
        .trim()
        .chars()
        .take(MAX_SEARCH)
        .collect::<String>()
        .to_lowercase();
    let tokens: Vec<_> = query.split_whitespace().collect();
    let mut entries: Vec<_> = EMOJIS
        .iter()
        .filter(|e| group == Category::All || e.group == group)
        .filter(|e| e.glyph == query || tokens.iter().all(|term| e.search.contains(term)))
        .collect();
    if !query.is_empty() {
        entries.sort_by_key(|e| {
            if e.glyph == query || e.name_lower == query {
                0
            } else if e.name_lower.starts_with(&query) {
                1
            } else {
                2
            }
        });
    }
    entries
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickerPalette {
    pub dark: bool,
    pub panel: u32,
    pub surface: u32,
    pub ink: u32,
    pub dim: u32,
    pub edge: u32,
    pub focus: u32,
    pub tint: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiPickerEvent {
    Selected(&'static str),
    Cancel,
}

pub struct EmojiPicker {
    search: Entity<TextInput>,
    grid_focus: FocusHandle,
    palette: PickerPalette,
    group: Category,
    results: Vec<&'static Entry>,
    active: usize,
    selected: Option<String>,
}

impl EventEmitter<EmojiPickerEvent> for EmojiPicker {}

impl EmojiPicker {
    pub fn new(palette: PickerPalette, selected: Option<&str>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search emoji (e.g. cat, star)", "", cx));
        search.update(cx, |field, cx| {
            field.set_dark(palette.dark, cx);
            field.set_label("Search emoji stickers", cx);
        });
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Changed => this.refresh(cx),
            InputEvent::Submitted => this.select_active(cx),
        })
        .detach();

        let group = Category::All;
        let results = filter_entries(group, "");
        let active = selected
            .and_then(|s| results.iter().position(|entry| entry.glyph == s))
            .unwrap_or_default();
        Self {
            search,
            grid_focus: cx.focus_handle(),
            palette,
            group,
            results,
            active,
            selected: selected.map(str::to_owned),
        }
    }

    pub fn set_palette(&mut self, palette: PickerPalette, cx: &mut Context<Self>) {
        if self.palette != palette {
            self.palette = palette;
            self.search
                .update(cx, |field, cx| field.set_dark(palette.dark, cx));
            cx.notify();
        }
    }

    pub fn focus_search(&self, window: &mut Window, cx: &mut App) {
        let focus = self.search.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.results = filter_entries(self.group, self.search.read(cx).value());
        self.active = 0;
        cx.notify();
    }

    fn select_active(&self, cx: &mut Context<Self>) {
        if let Some(entry) = self.results.get(self.active) {
            cx.emit(EmojiPickerEvent::Selected(entry.glyph));
        }
    }

    fn clear(&mut self, reset_group: bool, window: &mut Window, cx: &mut Context<Self>) {
        if reset_group {
            self.group = Category::All;
        }
        self.search.update(cx, |field, cx| field.set_value("", cx));
        self.refresh(cx);
        self.focus_search(window, cx);
    }

    fn shift(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.active = shifted(self.active, delta, self.results.len());
        cx.notify();
    }

    fn grid_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "left" => self.shift(-1, cx),
            "right" => self.shift(1, cx),
            "up" => self.shift(-(COLS as isize), cx),
            "down" => self.shift(COLS as isize, cx),
            "pageup" => self.shift(-(PAGE_SIZE as isize), cx),
            "pagedown" => self.shift(PAGE_SIZE as isize, cx),
            "home" => {
                self.active = 0;
                cx.notify();
            }
            "end" => {
                self.active = self.results.len().saturating_sub(1);
                cx.notify();
            }
            "enter" | "space" if !e.is_held => self.select_active(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

fn shifted(current: usize, delta: isize, len: usize) -> usize {
    current
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

fn control(id: &'static str, label: &'static str, t: PickerPalette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(t.edge))
        .bg(rgb(t.surface))
        .hover(move |style| style.bg(rgb(t.tint)))
        .focus_visible(move |style| style.border_color(rgb(t.focus)))
        .px(px(9.))
        .py(px(5.))
        .text_color(rgb(t.ink))
        .text_size(px(12.))
        .line_height(px(18.))
        .child(label)
}

fn meta(text: impl Into<String>, t: PickerPalette) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(t.dim))
        .child(text.into())
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.palette;
        let n = self.results.len();
        let start = self.active / PAGE_SIZE * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(n);
        let in_grid = self.grid_focus.is_focused(window);
        let active_text = self.results.get(self.active).map(|e| e.name).unwrap_or("");
        let has_query = !self.search.read(cx).value().is_empty();

        let mut picker = div()
            .id("emoji-picker")
            .role(Role::Group)
            .aria_label("Choose a sticker emoji")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .p(px(10.))
            .w_full()
            .min_w_0()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.edge))
            .rounded(px(12.))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "escape" => cx.emit(EmojiPickerEvent::Cancel),
                    "down"
                        if !this.results.is_empty()
                            && this.search.read(cx).focus_handle(cx).is_focused(w) =>
                    {
                        w.focus(&this.grid_focus, cx);
                        cx.notify();
                    }
                    _ => return,
                };
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.ink))
                            .child("Choose an emoji"),
                    )
                    .child(
                        control("close-emoji", "Close", t)
                            .aria_label("Close emoji picker")
                            .aria_keyshortcuts("Escape")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(EmojiPickerEvent::Cancel))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .when(has_query, |row| {
                        row.child(
                            control("clear-emoji", "Clear", t)
                                .aria_label("Clear emoji search")
                                .on_click(cx.listener(|this, _, w, cx| this.clear(false, w, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(Category::ORDER.map(|group| {
                        let selected = group == self.group;
                        control(group.title(), group.title(), t)
                            .aria_toggled(if selected {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                            .when(selected, |button| {
                                button.bg(rgb(t.tint)).font_weight(FontWeight::SEMIBOLD)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.group = group;
                                this.refresh(cx);
                            }))
                    })),
            );

        if n == 0 {
            return picker.child(meta("No matching emoji.", t)).child(
                control("reset-emoji", "Clear filters", t)
                    .on_click(cx.listener(|this, _, w, cx| this.clear(true, w, cx))),
            );
        }

        let mut grid = div()
            .id("emoji-results")
            .role(Role::Grid)
            .aria_label("Emoji stickers")
            .aria_description("Use arrows to move, Enter or Space to choose, Escape to close.")
            .aria_column_count(COLS)
            .aria_row_count(n.div_ceil(COLS))
            .track_focus(&self.grid_focus)
            .tab_index(0)
            .flex()
            .flex_col()
            .gap(px(4.))
            .on_key_down(cx.listener(Self::grid_key));

        for (row_number, entries) in self.results[start..end].chunks(COLS).enumerate() {
            let mut row = div()
                .id(("emoji-row", start / COLS + row_number))
                .role(Role::Row)
                .aria_row_index(start / COLS + row_number)
                .flex()
                .gap(px(4.))
                .w_full();
            for (col, entry) in entries.iter().enumerate() {
                let index = start + row_number * COLS + col;
                let glyph = entry.glyph;
                let active = self.active == index;
                let chosen = self.selected.as_deref() == Some(glyph);
                row = row.child(
                    div()
                        .id(format!("emoji-{glyph}"))
                        .role(Role::GridCell)
                        .aria_column_index(col)
                        .aria_label(entry.name)
                        .aria_selected(chosen)
                        .when(active, |el| el.aria_active_descendant())
                        .flex_1()
                        .min_w_0()
                        .h(px(38.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(7.))
                        .border_1()
                        .border_color(rgb(if active && in_grid { t.focus } else { t.edge }))
                        .bg(rgb(if chosen || active { t.tint } else { t.surface }))
                        .hover(move |style| style.border_color(rgb(t.focus)).bg(rgb(t.tint)))
                        .text_size(px(21.))
                        .line_height(px(27.))
                        .text_color(rgb(t.ink))
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(EmojiPickerEvent::Selected(glyph));
                        }))
                        .child(glyph),
                );
            }
            for _ in entries.len()..COLS {
                row = row.child(div().flex_1().min_w_0());
            }
            grid = grid.child(row);
        }

        picker = picker
            .child(grid)
            .child(meta(format!("{} · {active_text}", self.results[self.active].glyph), t))
            .child(
                div().flex().flex_wrap().items_center().justify_between().gap(px(4.))
                    .child(meta(format!("{}–{end} of {n}", start + 1), t))
                    .child(div().flex().gap(px(4.))
                        .when(start > 0, |buttons| buttons.child(
                            control("prev-emoji", "Previous", t)
                                .aria_label("Previous page of emoji")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.active = this.active / PAGE_SIZE * PAGE_SIZE - PAGE_SIZE;
                                    w.focus(&this.grid_focus, cx);
                                    cx.notify();
                                }))
                        )).when(end < n, |buttons| buttons.child(
                            control("next-emoji", "Next", t)
                                .aria_label("Next page of emoji")
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.active = (this.active / PAGE_SIZE + 1) * PAGE_SIZE;
                                    w.focus(&this.grid_focus, cx);
                                    cx.notify();
                                }))
                        ))
                    ),
            )
            .child(meta("↓ from Search · arrows to move · Enter to choose. Some emoji need a newer system font.", t));
        picker
    }
}

// Test the whole grapheme instead of testing a codepoint in isolation. ICU's
// Basic_Emoji excludes flags, keycaps, ZWJ and modifier sequences, so check
// their structure too. The rasterizer also checks that the system font
// shaped the entire grapheme, rather than quietly drawing split components.
pub fn is_single_emoji(text: &str) -> bool {
    if text.len() > 64 || text.graphemes(true).count() != 1 {
        return false;
    }
    if BasicEmoji::for_str(text) {
        return true;
    }
    let mut it = text.chars();
    let Some(first) = it.next() else { return false };
    let regional = |c: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
    if regional(first) {
        return it.next().is_some_and(regional) && it.next().is_none();
    }
    if matches!(first, '#' | '*' | '0'..='9') {
        return matches!(it.as_str(), "\u{20e3}" | "\u{fe0f}\u{20e3}");
    }
    if let Some(tags) = text
        .strip_prefix('🏴')
        .and_then(|s| s.strip_suffix('\u{e007f}'))
    {
        return (2..=8).contains(&tags.chars().count())
            && tags
                .chars()
                .all(|c| ('\u{e0061}'..='\u{e007a}').contains(&c));
    }
    text.split('\u{200d}').all(|atom| {
        let mut chars = atom.chars().peekable();
        let Some(base) = chars.next() else {
            return false;
        };
        if base.is_ascii()
            || regional(base)
            || EmojiModifier::for_char(base)
            || !Emoji::for_char(base)
        {
            return false;
        }
        chars.next_if_eq(&'\u{fe0f}');
        if let Some(modifier) = chars.next()
            && (!EmojiModifierBase::for_char(base) || !EmojiModifier::for_char(modifier))
        {
            return false;
        }
        chars.next().is_none()
    })
}

static SYSTEM_FONTS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
});

/// Rasterize an emoji sticker without mutating the designer or fetching
/// fonts. Sticker scale, position, rotation and tint belong to DesignOptions.
pub fn render_emoji(grapheme: &str) -> Result<Vec<u8>, String> {
    if !is_single_emoji(grapheme) {
        return Err("Select one emoji sticker.".into());
    }

    for family in [
        "Segoe UI Emoji",
        "Noto Color Emoji",
        "Apple Color Emoji",
        "Segoe UI Symbol",
        "sans-serif",
    ] {
        if family != "sans-serif"
            && !SYSTEM_FONTS
                .fontdb
                .faces()
                .any(|face| face.families.iter().any(|(name, _)| name == family))
        {
            continue;
        }

        // Emoji validation rejects XML markup characters. All remaining SVG
        // attributes are fixed; the only variable data is an emoji grapheme.
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256"><text fill="white" font-size="180" font-family="{family}">{grapheme}</text></svg>"#
        );
        let Ok(tree) = usvg::Tree::from_str(&svg, &SYSTEM_FONTS) else {
            continue;
        };
        let [usvg::Node::Text(text)] = tree.root().children() else {
            continue;
        };
        let mut glyphs = text
            .layouted()
            .iter()
            .flat_map(|span| &span.positioned_glyphs);
        if glyphs.next().is_none_or(|g| g.id.0 == 0) || glyphs.next().is_some() {
            continue;
        }
        let bounds = text.flattened().bounding_box();
        if bounds.width() <= 0. || bounds.height() <= 0. {
            continue;
        }
        let scale = 248. / bounds.width().max(bounds.height());
        let transform = tiny_skia::Transform::from_row(
            scale,
            0.,
            0.,
            scale,
            128. - scale * (bounds.x() + bounds.width() / 2.),
            128. - scale * (bounds.y() + bounds.height() / 2.),
        );
        let mut image =
            tiny_skia::Pixmap::new(SIZE, SIZE).ok_or("Couldn't allocate sticker image.")?;
        resvg::render(&tree, transform, &mut image.as_mut());
        if image.pixels().iter().all(|p| p.alpha() == 0) {
            continue;
        }
        return image
            .encode_png()
            .map_err(|error| format!("Can't encode emoji sticker: {error}"));
    }
    Err("The installed fonts couldn't draw this emoji. Choose another emoji or browse for an image.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_legacy_catalog_unique_and_supports_quick_picks() {
        assert_eq!(EMOJIS.len(), 772);
        assert_eq!(
            EMOJIS.iter().map(|e| e.glyph).collect::<HashSet<_>>().len(),
            EMOJIS.len()
        );
        assert!(EMOJIS.iter().all(|entry| is_single_emoji(entry.glyph)));
        assert_eq!(
            &filter_entries(Category::All, "")[..9]
                .iter()
                .map(|e| e.glyph)
                .collect::<Vec<_>>(),
            &QUICK_PICKS
        );
    }

    #[test]
    fn offline_searches_by_unicode_name_glyph_and_folderpainter_alias() {
        assert_eq!(filter_entries(Category::All, "  CAT ")[0].glyph, "🐱");
        assert_eq!(filter_entries(Category::All, "📁")[0].glyph, "📁");
        assert!(
            filter_entries(Category::All, "space ship")
                .iter()
                .any(|e| e.glyph == "🚀")
        );
        assert!(
            filter_entries(Category::All, "flag india")
                .iter()
                .any(|e| e.glyph == "🇮🇳")
        );
        assert!(filter_entries(Category::Symbols, "pizza").is_empty());
    }

    #[test]
    fn accepts_whole_emoji_clusters_not_text_or_split_sequences() {
        for glyph in ["⭐", "❤️", "👩🏽‍💻", "🇮🇳", "🧑‍💻", "👨‍👩‍👧‍👦", "9️⃣", "🏴‍☠️", "🐻‍❄️"]
        {
            assert!(is_single_emoji(glyph), "{glyph}");
        }
        for invalid in [
            "",
            " ",
            "abc",
            "9",
            "🐱🐱",
            "⭐️ A",
            "❤️-",
            "👩\u{200d}",
            "👩\u{fe0e}",
            "🇮",
            "\u{200d}",
        ] {
            assert!(!is_single_emoji(invalid), "{invalid}");
        }
    }

    #[test]
    fn keyboard_motion_clamps_at_page_boundaries_and_empty_results() {
        assert_eq!(shifted(0, -1, 50), 0);
        assert_eq!(shifted(4, -6, 50), 0);
        assert_eq!(shifted(23, 1, 50) / PAGE_SIZE, 1);
        assert_eq!(shifted(42, PAGE_SIZE as isize, 50), 49);
        assert_eq!(shifted(0, 1, 0), 0);
    }

    #[test]
    fn renders_a_centered_png_when_a_color_emoji_font_is_installed() {
        // No fonts are bundled. Conditionally exercise a glyph expected in
        // the stock Windows, macOS and Noto color emoji fonts.
        if !SYSTEM_FONTS.fontdb.faces().any(|face| {
            face.families.iter().any(|(name, _)| {
                matches!(
                    name.as_str(),
                    "Segoe UI Emoji" | "Apple Color Emoji" | "Noto Color Emoji"
                )
            })
        }) {
            return;
        }
        let png = render_emoji("🚀").expect("rocket sticker");
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (SIZE, SIZE));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        let mut x0 = SIZE;
        let mut y0 = SIZE;
        let mut x1 = 0;
        let mut y1 = 0;
        for (x, y, sample) in image.enumerate_pixels() {
            if sample[3] > 24 {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
        assert!(x1 - x0 > 100 && y1 - y0 > 100);
        assert!((x0 + x1).abs_diff(255) <= 12);
        assert!((y0 + y1).abs_diff(255) <= 12);
        assert!(render_emoji("🚀🚀").is_err());
    }
}
