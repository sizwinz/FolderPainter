//! Native workspace. Shared sizing, control states and spacing live here;
//! the inspector and browser screens use the same actions and focus system.
use super::*;
use crate::glyph::{Glyph, glyph};
use gpui::{
    Div, ElementId, ExternalPaths, Focusable, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Role, Stateful, WindowAppearance, canvas, div, fill,
    hsla, img, point, rgb,
};
use std::{cell::Cell, rc::Rc};

pub(super) mod about;
mod browse;
mod community_gallery;
pub(super) mod folder_list;
mod gallery_grid;
mod grid_scrollbar;
pub(crate) mod history_conflict;
mod history_icons;
mod inspector;
mod label_color;
mod legacy_review;
mod library_admin;
mod menu_editor;
mod packs_local;
#[cfg(feature = "personal-community-testing")]
pub(super) mod personal_community;
mod placement_hold;
mod placement_overlay;
mod review;
mod scene;
mod stage;
mod symbols_grid;

#[derive(Clone, Copy)]
pub struct Theme {
    dark: bool,
    canvas: u32,
    panel: u32,
    surface: u32,
    soft: u32,
    pub(super) ink: u32,
    dim: u32,
    edge: u32,
    hover: u32,
    focus: u32,
    primary: u32,
    primary_text: u32,
    tint: u32,
    accent: u32,
    warning: u32,
}

impl Theme {
    pub(super) fn emoji_palette(self) -> crate::emoji_picker::PickerPalette {
        crate::emoji_picker::PickerPalette {
            dark: self.dark,
            panel: self.panel,
            surface: self.surface,
            ink: self.ink,
            dim: self.dim,
            edge: self.edge,
            focus: self.focus,
            tint: self.tint,
        }
    }

    pub fn new(dark: bool, contrast: bool) -> Self {
        if dark {
            Self {
                dark,
                canvas: 0x090c0c,
                panel: 0x101414,
                surface: 0x171b1b,
                soft: 0x242928,
                ink: 0xf5f8f7,
                dim: 0xacb8b5,
                edge: 0x303634,
                hover: 0x42514c,
                focus: if contrast { 0xffdc76 } else { 0x9adbc4 },
                primary: 0x85e1be,
                primary_text: 0x0d251d,
                tint: 0x243c34,
                accent: 0x9ee2ca,
                warning: 0xffc68d,
            }
        } else {
            Self {
                dark,
                canvas: 0xe7eeea,
                panel: 0xfafcfb,
                surface: 0xf0f4f2,
                soft: 0xe2eae6,
                ink: 0x182520,
                dim: 0x506459,
                edge: 0xd5dfda,
                hover: 0xaac0b5,
                focus: if contrast { 0x071914 } else { 0x146649 },
                primary: 0x12664e,
                primary_text: 0xffffff,
                tint: 0xdcf3e9,
                accent: 0x12664e,
                warning: 0x8d440c,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Normal,
    Ghost,
    Active,
    Primary,
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap(px(8.)).min_w_0()
}
fn column() -> Div {
    div().flex().flex_col().gap(px(12.)).min_w_0()
}
fn label(s: impl Into<String>) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(s.into())
}
fn heading(s: impl Into<String>) -> Div {
    div()
        .text_size(px(22.))
        .line_height(px(29.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s.into())
}
fn dot(color: u32) -> Div {
    div().size(px(7.)).flex_none().rounded_full().bg(rgb(color))
}

impl Studio {
    pub(super) fn language(&self) -> i18n::AppLanguage {
        i18n::normalize_language(Some(&self.settings.language))
    }

    /// Only call for UI copy. File names, provider credits and saved user
    /// labels must remain unchanged even if they happen to be dictionary keys.
    pub(super) fn tr(&self, key: &'static str) -> &'static str {
        i18n::translate(self.language(), key)
    }

    fn hint(&self, s: impl Into<String>) -> Div {
        div()
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(rgb(self.theme.dim))
            .child(s.into())
    }
    fn group(&self) -> Div {
        column()
            .gap(px(0.))
            .flex_none()
            .bg(rgb(self.theme.panel))
            .border_1()
            .border_color(rgb(self.theme.edge))
            .rounded(px(16.))
    }
    fn divider(&self) -> Div {
        div()
            .flex_none()
            .h(px(1.))
            .w_full()
            .bg(rgb(self.theme.edge))
    }
    fn thumb_size_selector(&self, cx: &Context<Self>, id_prefix: &'static str) -> Stateful<Div> {
        let t = self.theme;
        let current = self.thumb_size();
        self.segmented()
            .id(id_prefix)
            .role(Role::Group)
            .aria_label("Thumbnail size")
            .children(saved_grid::ThumbSize::ALL.map(|sz| {
                let active = current == sz;
                self.button(
                    cx,
                    format!("{id_prefix}-{}", sz.code()),
                    sz.label(),
                    Cmd::ThumbSize(sz.code()),
                    if active { Style::Active } else { Style::Ghost },
                    true,
                )
                .aria_selected(active)
                .aria_label(sz.tooltip())
                .tooltip(symbols_grid::caption(sz.tooltip().into(), t))
                .h(px(27.))
                .px(px(8.))
            }))
    }

    fn segmented(&self) -> Div {
        row()
            .gap(px(2.))
            .p(px(3.))
            .bg(rgb(self.theme.surface))
            .rounded(px(11.))
            .border_1()
            .border_color(rgb(self.theme.edge))
    }
    fn action(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        name: impl Into<String>,
        cmd: Cmd,
        enabled: bool,
    ) -> Stateful<Div> {
        let t = self.theme;
        let enabled = enabled && (self.busy.is_none() || matches!(cmd, Cmd::Cancel));
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.into())
            .rounded(px(9.))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(enabled, |el| {
                el.focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(rgb(t.hover)))
                    // Transparent controls keep a reserved focus border.
                    // A spread shadow beneath them fills the whole button.
                    .focus_visible(move |s| s.border_color(rgb(t.focus)))
                    .active(move |s| s.border_color(rgb(t.focus)))
                    .on_click(cx.listener(move |this, _, w, cx| this.command(cmd.clone(), w, cx)))
            })
            .when(!enabled, |el| el.opacity(0.53))
    }
    fn button(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        name: impl Into<String>,
        cmd: Cmd,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let text = name.into();
        let t = self.theme;
        let (bg, fg) = match style {
            Style::Normal => (t.soft, t.ink),
            Style::Ghost => (t.surface, t.dim),
            Style::Active => (if t.dark { 0x333938 } else { 0xffffff }, t.ink),
            Style::Primary => (t.primary, t.primary_text),
        };
        let icon = match &cmd {
            Cmd::Pick(Pick::Destination) => Some(Glyph::Folder),
            Cmd::Save => Some(Glyph::Save),
            Cmd::Undo(_) | Cmd::UndoSample => Some(Glyph::Undo),
            Cmd::Redo => Some(Glyph::Redo),
            Cmd::Paint => Some(Glyph::Paint),
            _ => None,
        };
        self.action(cx, id, text.clone(), cmd, enabled)
            .flex_none()
            .min_w_0()
            .h(px(if style == Style::Primary { 38. } else { 34. }))
            .px(px(if style == Style::Ghost { 8. } else { 11. }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .when(style != Style::Ghost, |el| el.bg(rgb(bg)))
            .when(style == Style::Normal, |el| el.border_color(rgb(t.edge)))
            .when(style == Style::Active, |el| el.border_color(rgb(t.hover)))
            .text_color(rgb(fg))
            .whitespace_nowrap()
            .text_size(px(13.))
            .line_height(px(18.))
            .font_weight(if style == Style::Primary {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .when_some(icon, |el, g| el.child(glyph(g, fg, 16.)))
            .child(text)
    }

    fn icon_button(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        label: &'static str,
        icon: Glyph,
        cmd: Cmd,
        enabled: bool,
    ) -> Stateful<Div> {
        self.action(cx, id, label, cmd, enabled)
            .size(px(33.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, self.theme.dim, 17.))
    }

    fn notice_bar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let problem = matches!(self.notice, Notice::Warn(_) | Notice::Conflict(_));
        let ink = if self.busy.is_some() {
            t.dim
        } else if problem {
            t.warning
        } else {
            t.ink
        };
        let text = match self.download_progress {
            Some((done, total)) if total > 0 => {
                format!("Saving offline: {done} of {total} icons…")
            }
            _ => self.busy.unwrap_or_else(|| self.notice.text()).to_owned(),
        };
        let visible = self.busy.is_some() || !matches!(self.notice, Notice::Quiet);
        if !visible {
            return div().h(px(0.)).flex_none();
        }
        row()
            .flex_none()
            .flex_wrap()
            .gap(px(6.))
            .py(px(7.))
            .px(px(12.))
            .bg(rgb(t.surface))
            .border_t_1()
            .border_color(rgb(t.edge))
            .child(dot(if problem { t.warning } else { t.accent }))
            .child(
                self.hint(text.clone())
                    .text_color(rgb(ink))
                    .flex_1()
                    .min_w(px(120.))
                    .line_clamp(2),
            )
            .when_some(
                self.reported
                    .as_ref()
                    .filter(|(n, _)| self.busy.is_none() && *n == self.notice),
                |el, (_, id)| {
                    el.child(self.button(
                        cx,
                        "folder-results",
                        "Folders",
                        Cmd::ShowResults(id.clone()),
                        Style::Normal,
                        true,
                    ))
                },
            )
            .when(self.can_cancel, |el| {
                el.child(self.button(cx, "stop", "Cancel", Cmd::Cancel, Style::Normal, true))
            })
            .when(
                self.busy.is_none()
                    && self.design_history.can_undo()
                    && self.notice.text() == "Cleared design.",
                |el| {
                    el.child(self.button(
                        cx,
                        "undo-clear-design",
                        "Undo",
                        Cmd::UndoDesign,
                        Style::Normal,
                        true,
                    ))
                },
            )
            .when(
                self.busy.is_none()
                    && self.last_saved_icon_id.is_some()
                    && matches!(&self.notice, Notice::Good(s) if s.starts_with("Saved ") || s.starts_with("Color saved")),
                |el| {
                    el.child(self.button(
                        cx,
                        "view-last-saved",
                        "View in My Icons",
                        Cmd::ViewLastSaved,
                        Style::Normal,
                        true,
                    ))
                },
            )
            .when(self.busy.is_none() && self.bridge.is_none(), |el| {
                el.child(self.button(cx, "retry", "Retry", Cmd::Reopen, Style::Normal, true))
            })
            .when(self.busy.is_none() && (problem || text.len() > 76), |el| {
                el.child(self.button(
                    cx,
                    "details",
                    if matches!(self.notice, Notice::Conflict(_)) {
                        "Review"
                    } else {
                        "Details"
                    },
                    Cmd::ShowNotice,
                    Style::Ghost,
                    true,
                ))
            })
            .when(self.busy.is_none() && self.bridge.is_some(), |el| {
                el.child(self.icon_button(
                    cx,
                    "dismiss-notice",
                    "Dismiss message",
                    Glyph::Close,
                    Cmd::DismissNotice,
                    true,
                ))
            })
    }

    fn text_has_focus(&self, w: &Window, cx: &Context<Self>) -> bool {
        #[cfg(feature = "personal-community-testing")]
        if self
            .personal_community
            .query
            .as_ref()
            .is_some_and(|field| field.focus_handle(cx).is_focused(w))
        {
            return true;
        }
        self.emoji_picker.is_some()
            || self.pack_hub.has_focus(w, cx)
            || self.community.has_focus(w, cx)
            || self.library_admin.has_focus(w, cx)
            || self.menu_editor.has_focus(w, cx)
            || self.placement_edit.is_some()
            || [
                &self.hex,
                &self.gradient_hex,
                &self.badge,
                &self.badge_hex,
                &self.search,
                &self.symbol_query,
                &self.gallery_query,
            ]
            .iter()
            .any(|f| f.focus_handle(cx).is_focused(w))
    }

    fn undo_shortcut(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.text_has_focus(w, cx)
            || self.selection_page.is_some()
            || self.results.is_some()
            || !self.pack_hub.overview()
            || self.library_admin.management_active()
        {
            return;
        }
        // Local art edits must never fall through to undoing an Explorer write.
        if self.page == Page::Create {
            if self.design_history.can_undo() {
                self.command(Cmd::UndoDesign, w, cx);
            } else if self.can_undo_placement() {
                self.command(Cmd::UndoPlacement, w, cx);
            } else if self.can_undo_remove(cx) {
                self.command(Cmd::UndoRemove, w, cx);
            }
            return;
        }
        if self.target.is_none() && self.sample.current().is_some() {
            self.command(Cmd::UndoSample, w, cx);
        } else if (self.target.is_some() || self.page == Page::History)
            && let Some(entry) = self
                .history
                .as_ref()
                .and_then(|h| h.last_undo.as_ref())
                .filter(|e| !e.is_legacy_unrecoverable)
        {
            self.command(Cmd::Undo(entry.id.clone()), w, cx);
        }
    }
}
impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Some navigation routes restore a saved design without calling go().
        if self.page != Page::Community && self.community.has_preview_work() {
            self.close_community_thumbnails();
        }
        #[cfg(feature = "personal-community-testing")]
        if self.page != Page::Community && !self.personal_community.view_empty() {
            self.close_personal_thumbnails();
        }
        let os_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = preferences::dark_mode(&self.settings.theme, os_dark);
        let new_ink = dark != self.theme.dark;
        self.theme = Theme::new(dark, self.settings.high_contrast_focus);
        let chrome = (dark, os_dark, self.theme.canvas, self.theme.ink);
        if self.window_chrome != Some(chrome) {
            let os_changed = self
                .window_chrome
                .is_some_and(|(_, prev_os_dark, _, _)| prev_os_dark != os_dark);
            self.window_chrome = Some(chrome);
            window_chrome::apply(window, dark, chrome.2, chrome.3);
            if os_changed {
                // Re-apply after gpui_platform_windows handles ImmersiveColorSet.
                window.on_next_frame(move |w, _| {
                    window_chrome::apply(w, dark, chrome.2, chrome.3);
                });
                let view = cx.weak_entity();
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| this.refresh_windows_accent(cx))
                        .ok();
                });
            }
        }
        if new_ink && self.page == Page::Packs && self.symbols.section == symbols::Section::Symbols
        {
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                view.update(cx, |this, cx| {
                    if this.page == Page::Packs && this.symbols.section == symbols::Section::Symbols
                    {
                        this.search_symbols(false, cx);
                    }
                })
                .ok();
            });
        }
        let t = self.theme;
        self.pack_hub.theme_fields(t.dark, cx);
        self.library_admin.theme_fields(t.dark, cx);
        self.menu_editor.theme_fields(t.dark, cx);
        self.community
            .query
            .update(cx, |field, cx| field.set_dark(t.dark, cx));
        #[cfg(feature = "personal-community-testing")]
        if let Some(query) = &self.personal_community.query {
            query.update(cx, |field, cx| field.set_dark(t.dark, cx));
        }
        self.placement_field
            .update(cx, |field, cx| field.set_dark(t.dark, cx));
        if let Some(picker) = &self.emoji_picker {
            picker.update(cx, |p, cx| p.set_palette(t.emoji_palette(), cx));
        }
        for field in [
            &self.hex,
            &self.gradient_hex,
            &self.badge,
            &self.badge_hex,
            &self.search,
            &self.symbol_query,
            &self.gallery_query,
        ] {
            field.update(cx, |input, cx| input.set_dark(t.dark, cx));
        }
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let compact = layout::compact(width, height);
        let (left_w, right_w) =
            layout::resolve_split(width - 16., self.left_pane_width, self.right_pane_width);
        let center_w = self.center_pane_width(width, height);
        if compact {
            // The comparison strip always shows both icons. Never strand
            // the user in Before mode when the standalone switch disappears.
            self.showing_before = false;
        }
        let painting = matches!(self.page, Page::Colors | Page::Create);
        let browsing = matches!(self.page, Page::Gallery | Page::Community | Page::Library)
            || (self.page == Page::Packs && self.pack_hub.overview());
        let symbol_scroll = self.page == Page::Packs
            && self.symbols.section == symbols::Section::Symbols
            && self.pack_hub.overview();
        // A virtual grid owns its scroll offset. The workspace and all controls
        // above it stay still, including at the ends of a wheel gesture.
        let pinned_grid =
            symbol_scroll || self.page == Page::Community || self.page == Page::Library;
        let panel_key = if self.page == Page::Packs {
            format!("packs-{:?}", self.symbols.section)
        } else {
            format!("{:?}", self.page)
        };
        let panel = |page: Page| match page {
            Page::Colors | Page::Create => self.inspector(cx, compact),
            Page::Library => self.library_view(center_w, height, cx),
            Page::Community | Page::Gallery | Page::Packs => {
                self.collections_view(compact && height < 600., cx)
            }
            Page::History => self.history_view(cx),
            Page::Settings => self.settings_view(cx),
        };
        let create_desktop = !compact && self.page == Page::Create;
        let side =
            ((height - if self.target.is_some() { 456. } else { 378. }) * 0.72).clamp(98., 224.);
        let mut center_col = column()
            .relative()
            .flex_1()
            .h_full()
            .gap(px(0.))
            .min_w(if compact {
                px(0.)
            } else {
                px(layout::MIN_CENTER)
            })
            .overflow_hidden()
            .bg(rgb(t.panel))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(t.edge));
        if scene::should_render_backdrop(
            compact,
            painting,
            browsing,
            self.settings.show_preview_backdrop,
        ) {
            center_col = center_col.child(scene::landscape(self.design.hue, t.dark));
        }
        if compact {
            center_col = center_col.child(self.toolbar(cx, width, true));
        }
        let content_body = if compact {
            let body = column()
                .id(format!("compact-{panel_key}"))
                .flex_1()
                .min_w_0()
                .h_full()
                .when(pinned_grid, |el| el.overflow_hidden())
                .when(!pinned_grid, |el| {
                    el.overflow_y_scroll()
                        .track_scroll(&self.ui_scrolls.main_pane)
                })
                .pb(px(12.))
                .when(painting || browsing, |el| {
                    if pinned_grid && height < 600. {
                        el.child(self.short_grid_preview(cx))
                    } else {
                        el.child(self.compact_stage(cx))
                    }
                })
                .child(panel(self.page));
            if pinned_grid {
                body.into_any_element()
            } else {
                grid_scrollbar::viewport(
                    body,
                    self.ui_scrolls.main_pane.clone(),
                    "main-pane-scrollbar",
                    t,
                )
                .into_any_element()
            }
        } else if create_desktop {
            column()
                .id("create-canvas-stage")
                .flex_1()
                .h_full()
                .w_full()
                .overflow_hidden()
                .child(self.create_canvas_pane(cx, center_w, height))
                .into_any_element()
        } else if painting || browsing {
            let body = column()
                .id(format!("list-{panel_key}"))
                .flex_1()
                .min_w_0()
                .h_full()
                .when(pinned_grid, |el| el.overflow_hidden())
                .when(!pinned_grid, |el| {
                    el.overflow_y_scroll()
                        .track_scroll(&self.ui_scrolls.main_pane)
                })
                .child(panel(self.page));
            if pinned_grid {
                body.into_any_element()
            } else {
                grid_scrollbar::viewport(
                    body,
                    self.ui_scrolls.main_pane.clone(),
                    "main-pane-scrollbar",
                    t,
                )
                .into_any_element()
            }
        } else {
            grid_scrollbar::viewport(
                column()
                    .id(format!(
                        "page-{}-{:?}",
                        self.page.name(),
                        self.results.as_ref().map(|r| r.page)
                    ))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.ui_scrolls.main_pane)
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(if self.page == Page::Settings {
                                720.
                            } else {
                                990.
                            }))
                            .flex_none()
                            .child(panel(self.page)),
                    ),
                self.ui_scrolls.main_pane.clone(),
                "main-pane-scrollbar",
                t,
            )
            .into_any_element()
        };
        if let Some(target) = &self.target
            && target.multiple()
        {
            center_col = center_col.child(self.multi_folder_bar(cx, target));
        }
        center_col = center_col
            .child(div().flex_1().min_h_0().w_full().flex().child(content_body))
            .child(self.notice_bar(cx));
        let splitter = |id: &'static str, side: SplitSide, start_width: f32| {
            let active = self.splitter_drag.is_some_and(|d| d.side == side);
            div()
                .id(id)
                .w(px(layout::SPLITTER_WIDTH))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor(gpui::CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        this.splitter_drag = Some(SplitterDrag {
                            side,
                            start_x: f32::from(e.position.x),
                            start_width,
                        });
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .w(px(if active { 3. } else { 2. }))
                        .h(px(if active { 48. } else { 28. }))
                        .rounded_full()
                        .bg(rgb(if active { t.accent } else { t.edge })),
                )
        };
        let show_right = !compact && (painting || browsing);
        div()
            .id("studio")
            .relative()
            .role(Role::Application)
            .aria_label("FolderPainter")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_row()
            .gap(px(0.))
            .p(px(8.))
            .bg(rgb(t.canvas))
            .text_color(rgb(t.ink))
            .text_size(px(14.))
            .line_height(px(20.))
            .when(cfg!(windows), |el| el.font_family("Segoe UI"))
            .on_action(cx.listener(|this, _: &Next, w, cx| this.cycle_focus(false, w, cx)))
            .on_action(cx.listener(|this, _: &Previous, w, cx| this.cycle_focus(true, w, cx)))
            .on_action(
                cx.listener(|this, _: &EscapeDialog, w, cx| this.command(Cmd::CancelReview, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ChooseFolder, w, cx| {
                this.command(Cmd::Pick(Pick::Destination), w, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, w, cx| {
                this.command(Cmd::Go(Page::History), w, cx)
            }))
            .on_action(cx.listener(|this, _: &ReviewPaint, w, cx| this.command(Cmd::Paint, w, cx)))
            .on_action(
                cx.listener(|this, _: &OpenColors, w, cx| {
                    this.command(Cmd::Go(Page::Colors), w, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &OpenCreate, w, cx| {
                    this.command(Cmd::Go(Page::Create), w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &OpenLibrary, w, cx| {
                this.command(Cmd::Go(Page::Library), w, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenCommunity, w, cx| {
                this.command(Cmd::Go(Page::Community), w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &OpenSymbols, w, cx| {
                    this.command(Cmd::Go(Page::Packs), w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &OpenSettings, w, cx| {
                this.command(Cmd::Go(Page::Settings), w, cx)
            }))
            .on_action(cx.listener(|this, _: &UndoChange, w, cx| this.undo_shortcut(w, cx)))
            .on_action(cx.listener(|this, _: &RedoChange, w, cx| {
                if !this.text_has_focus(w, cx)
                    && !this.placement_focus.is_focused(w)
                    && this.selection_page.is_none()
                    && this.results.is_none()
                    && this.pack_hub.overview()
                    && !this.library_admin.management_active()
                {
                    if this.page == Page::Create {
                        if this.design_history.can_redo() {
                            this.command(Cmd::RedoDesign, w, cx);
                        }
                    } else if this.target.is_some() || this.page == Page::History {
                        this.command(Cmd::Redo, w, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, w, cx| {
                let target_field = match this.page {
                    Page::Library => Some(&this.search),
                    Page::Gallery => Some(&this.gallery_query),
                    Page::Packs if this.symbols.section == symbols::Section::Symbols => {
                        Some(&this.symbol_query)
                    }
                    Page::Community if this.viewing_sameera() => Some(&this.community.query),
                    #[cfg(feature = "personal-community-testing")]
                    Page::Community => this.personal_community.query.as_ref(),
                    _ => None,
                };
                if let Some(field) = target_field {
                    gpui::Focusable::focus_handle(field, cx).focus(w, cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some(drag) = this.splitter_drag {
                    if event.dragging() {
                        let x = f32::from(event.position.x);
                        let delta = x - drag.start_x;
                        let (next_l, next_r) = match drag.side {
                            SplitSide::Left => layout::resolve_split(
                                this.viewport.0 - 16.,
                                drag.start_width + delta,
                                this.right_pane_width,
                            ),
                            SplitSide::Right => layout::resolve_split(
                                this.viewport.0 - 16.,
                                this.left_pane_width,
                                drag.start_width - delta,
                            ),
                        };
                        this.left_pane_width = next_l;
                        this.right_pane_width = next_r;
                        this.sync_grid_layout(cx);
                        cx.notify();
                    } else {
                        this.splitter_drag = None;
                    }
                } else if let Some(drag) = this.slider {
                    if event.dragging() {
                        this.set_channel(drag.channel, drag.value(event.position.x), cx);
                    } else {
                        this.slider = None;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.splitter_drag = None;
                    if let Some(drag) = this.slider.take() {
                        this.set_channel(drag.channel, drag.value(event.position.x), cx);
                        this.commit_design_gesture(cx);
                    }
                }),
            )
            .drag_over::<ExternalPaths>(move |s, _, _, _| {
                s.bg(rgb(t.tint)).border_2().border_color(rgb(t.focus))
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if this.busy.is_some()
                    || this.modal.is_some()
                    || this.canvas_drag.is_some()
                    || this.library_admin.review.is_some()
                    || (this.page == Page::Packs && !this.pack_hub.overview())
                {
                    return;
                }
                if let [path] = paths.paths()
                    && this.page == Page::Packs
                    && this.symbols.section == symbols::Section::Packs
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("folderpack"))
                {
                    this.review_pack_file(path.clone(), cx);
                    return;
                }
                let append = this.selection_page.is_some();
                this.accept_paths(
                    if append {
                        Pick::AddDestinations
                    } else {
                        Pick::Destination
                    },
                    paths.paths().to_vec(),
                    cx,
                );
            }))
            .when(!compact, |el| {
                el.child(self.rail(left_w, cx)).child(splitter(
                    "splitter-left",
                    SplitSide::Left,
                    left_w,
                ))
            })
            .child(center_col)
            .when(show_right, |el| {
                el.child(splitter("splitter-right", SplitSide::Right, right_w))
                    .child(
                        div()
                            .flex_none()
                            .w(px(right_w))
                            .h_full()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .child(if create_desktop {
                                self.inspector(cx, false)
                            } else {
                                self.stage(cx, side.min(207.), true)
                            }),
                    )
            })
            .when(
                self.library_menu.is_some() && self.page == Page::Library && self.modal.is_none(),
                |el| {
                    el.child(
                        div()
                            .id("library-menu-dismiss")
                            .absolute()
                            .inset_0()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, w, cx| {
                                    this.command(Cmd::CloseLibraryPopover, w, cx);
                                }),
                            ),
                    )
                },
            )
            .when(
                self.lang_menu_open
                    && self.page == Page::Settings
                    && self.settings_tab == SettingsTab::General
                    && self.modal.is_none(),
                |el| {
                    el.child(
                        div()
                            .id("language-menu-dismiss")
                            .absolute()
                            .inset_0()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, w, cx| {
                                    this.command(Cmd::CloseLanguageMenu, w, cx);
                                }),
                            ),
                    )
                },
            )
            .when_some(
                self.target.as_ref().zip(self.selection_page),
                |el, (target, page)| el.child(self.folder_drawer(cx, target, page, compact)),
            )
            .when_some(
                if self.page == Page::Library {
                    self.library_review_view(cx)
                } else {
                    None
                },
                |el, modal| el.child(modal),
            )
            .when_some(self.context_menu.clone(), |el, (pos, menu)| {
                let (vw, vh) = self.viewport;
                let left = f32::from(pos.x).clamp(8., (vw - 236.).max(8.));
                let menu_bg = if t.dark { 0x161c1b } else { 0xffffff };
                let menu_shadow = gpui::BoxShadow {
                    color: hsla(0., 0., 0., if t.dark { 0.54 } else { 0.18 }),
                    offset: point(px(0.), px(10.)),
                    blur_radius: px(28.),
                    spread_radius: px(-2.),
                    inset: false,
                };
                let mut rows: Vec<(String, Cmd, bool)> = Vec::new();
                match menu {
                    ContextMenu::MyIcon {
                        id,
                        name,
                        in_collection,
                        editable,
                        is_favorite,
                        is_pinned,
                        png_exportable,
                    } => {
                        let multi_selected = self.library_admin.selecting
                            && self.library_admin.selected.len() > 1
                            && self.library_admin.selected.contains(&id);
                        let ids: Vec<String> = if multi_selected {
                            self.library_admin.selected.iter().cloned().collect()
                        } else {
                            vec![id.clone()]
                        };
                        if !multi_selected && editable {
                            rows.push(("Edit design".into(), Cmd::EditIcon(id.clone()), true));
                        }
                        if !multi_selected {
                            rows.push((
                                "Rename…".into(),
                                Cmd::ContextLibraryEdit(
                                    id.clone(),
                                    crate::library_admin::Begin::RenameIcon,
                                ),
                                true,
                            ));
                            rows.push((
                                if is_favorite {
                                    "Unfavorite"
                                } else {
                                    "Favorite"
                                }
                                .into(),
                                Cmd::Favorite(id.clone(), !is_favorite),
                                true,
                            ));
                            rows.push((
                                if is_pinned {
                                    "Unpin from Explorer menu"
                                } else {
                                    "Pin to Explorer menu"
                                }
                                .into(),
                                Cmd::TogglePinIcon(id.clone(), !is_pinned),
                                true,
                            ));
                        }
                        rows.push((
                            if multi_selected {
                                format!("Add {} icons to collection…", ids.len())
                            } else {
                                "Add to collection…".into()
                            },
                            Cmd::ContextLibraryEdit(
                                id.clone(),
                                crate::library_admin::Begin::AddToCollection,
                            ),
                            true,
                        ));
                        let pack_scope = pack_hub::export_scope_for_ids(&self.library.icons, &ids)
                            .unwrap_or_else(|| pack_hub::ExportScope::Icon {
                                id: id.clone(),
                                name,
                            });
                        let any_png_exportable = if multi_selected {
                            ids.iter().any(|sel_id| {
                                self.library
                                    .icons
                                    .iter()
                                    .find(|icon| &icon.id == sel_id)
                                    .is_some_and(pack_hub::is_png_exportable)
                            })
                        } else {
                            png_exportable
                        };
                        rows.push((
                            if multi_selected {
                                format!("Export {} icons (.folderpack)…", ids.len())
                            } else {
                                "Export .folderpack…".into()
                            },
                            Cmd::ReviewPackExport(pack_scope),
                            true,
                        ));
                        rows.push((
                            if multi_selected {
                                format!("Export {} PNGs…", ids.len())
                            } else {
                                "Export PNG…".into()
                            },
                            Cmd::ExportPngIds(ids),
                            any_png_exportable,
                        ));
                        if in_collection {
                            rows.push((
                                "Remove from this collection…".into(),
                                Cmd::ContextLibraryEdit(
                                    id.clone(),
                                    crate::library_admin::Begin::RemoveFromCollection,
                                ),
                                true,
                            ));
                        }
                        rows.push((
                            "Remove from My Icons…".into(),
                            Cmd::ContextLibraryEdit(id, crate::library_admin::Begin::ForgetIcons),
                            true,
                        ));
                    }
                    ContextMenu::Sameera {
                        id: _,
                        ready,
                        online,
                    } => {
                        rows.push((
                            "Save to My Icons".into(),
                            Cmd::Community(crate::community_gallery::Action::SaveToLibrary),
                            ready,
                        ));
                        rows.push((
                            "Download PNG offline".into(),
                            Cmd::Community(crate::community_gallery::Action::SavePng),
                            ready || online,
                        ));
                        rows.push((
                            "View original".into(),
                            Cmd::Community(crate::community_gallery::Action::ArtworkSource),
                            true,
                        ));
                    }
                    #[cfg(feature = "personal-community-testing")]
                    ContextMenu::Personal { index } => {
                        rows.push((
                            "Save to My Icons".into(),
                            Cmd::PersonalCommunity(personal_community::Action::Keep),
                            self.personal_community.has_preview(),
                        ));
                        rows.push((
                            "View original".into(),
                            Cmd::PersonalCommunity(personal_community::Action::Original(index)),
                            true,
                        ));
                    }
                }
                let menu_height = rows.len() as f32 * 34. + 14.;
                let top = f32::from(pos.y).clamp(8., (vh - menu_height - 8.).max(8.));
                let mut popover = column()
                    .id("context-menu-popover")
                    .role(Role::Menu)
                    .aria_label("Icon actions")
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .occlude()
                    .w(px(238.))
                    .p(px(5.))
                    .gap(px(2.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(t.hover))
                    .bg(rgb(menu_bg))
                    .shadow(vec![menu_shadow])
                    .on_key_down(|event: &KeyDownEvent, w, cx| {
                        if !event.keystroke.modifiers.modified() {
                            match event.keystroke.key.as_str() {
                                "down" => {
                                    w.focus_next(cx);
                                    cx.stop_propagation();
                                }
                                "up" => {
                                    w.focus_prev(cx);
                                    cx.stop_propagation();
                                }
                                _ => {}
                            }
                        }
                    });
                for (idx, (text, cmd, enabled)) in rows.into_iter().enumerate() {
                    let hover_bg = t.soft;
                    popover = popover.child(
                        div()
                            .id(("ctx-item", idx))
                            .role(Role::MenuItem)
                            .aria_label(text.clone())
                            .when(enabled, |d| {
                                d.focusable()
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(hover_bg)))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.context_menu = None;
                                        this.command(cmd.clone(), w, cx);
                                    }))
                            })
                            .when(!enabled, |d| d.opacity(0.45))
                            .w_full()
                            .h(px(32.))
                            .px(px(10.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .text_color(rgb(t.ink))
                            .child(text),
                    );
                }
                el.child(
                    div()
                        .id("context-menu-dismiss")
                        .absolute()
                        .inset_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, w, cx| {
                                this.command(Cmd::CloseContextMenu, w, cx);
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, w, cx| {
                                this.command(Cmd::CloseContextMenu, w, cx);
                            }),
                        )
                        .child(gpui::deferred(popover).with_priority(30)),
                )
            })
            .when_some(self.modal.as_ref(), |el, modal| match modal {
                Modal::Legacy(review) => el.child(legacy_review::dialog(cx, self, review, compact)),
                Modal::Import(request) => el.child(review::dialog(
                    cx,
                    self,
                    review::Review::Import(request),
                    compact,
                    &self.review_toggle_focus,
                    &self.cancel_focus,
                    &self.confirm_focus,
                )),
                Modal::Change(change) => el.child(review::dialog(
                    cx,
                    self,
                    review::Review::Change(change),
                    compact,
                    &self.review_toggle_focus,
                    &self.cancel_focus,
                    &self.confirm_focus,
                )),
                Modal::Conflict(state) => {
                    el.child(history_conflict::dialog(cx, self, state, compact))
                }
                Modal::Notice(text) => el.child(review::notice_dialog(
                    cx,
                    self,
                    text,
                    compact,
                    &self.cancel_focus,
                    Cmd::CancelReview,
                )),
            })
    }
}
