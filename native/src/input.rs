//! Single-line native GPUI edit field shared by search, hex, emoji and text controls.
//!
//! The GPUI interface follows the public GPUI 0.3.0 input example:
//! https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/examples/input.rs
//! GPUI is licensed Apache-2.0. The edit model and UI are FolderPainter's own.

use std::{collections::VecDeque, ops::Range};

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Role, ShapedLine, SharedString, Style, TextAlign, TextRun, UTF16Selection,
    UnderlineStyle, Window, WindowAppearance, actions, div, fill, point, prelude::*, px, relative,
    rgb, rgba, size,
};
use unicode_segmentation::UnicodeSegmentation;

const KEY_CONTEXT: &str = "FolderPainterTextInput";
const HISTORY_LIMIT: usize = 64;
const PASTE_BYTE_LIMIT: usize = 4 * 1024;
const HISTORY_BYTE_LIMIT: usize = HISTORY_LIMIT * PASTE_BYTE_LIMIT;

actions!(
    folderpainter_input,
    [
        Left,
        Right,
        ExtendLeft,
        ExtendRight,
        WordLeft,
        WordRight,
        ExtendWordLeft,
        ExtendWordRight,
        Home,
        End,
        ExtendHome,
        ExtendEnd,
        SelectAll,
        Backspace,
        Delete,
        Copy,
        Cut,
        Paste,
        UndoEdit,
        RedoEdit,
        Submit,
        CancelComposition,
    ]
);

/// Call once at app startup; edit shortcuts apply only when this field has focus.
pub fn init(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", ExtendLeft, context),
        KeyBinding::new("shift-right", ExtendRight, context),
        KeyBinding::new("ctrl-left", WordLeft, context),
        KeyBinding::new("ctrl-right", WordRight, context),
        KeyBinding::new("ctrl-shift-left", ExtendWordLeft, context),
        KeyBinding::new("ctrl-shift-right", ExtendWordRight, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("shift-home", ExtendHome, context),
        KeyBinding::new("shift-end", ExtendEnd, context),
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("ctrl-a", SelectAll, context),
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("ctrl-x", Cut, context),
        KeyBinding::new("ctrl-v", Paste, context),
        KeyBinding::new("ctrl-z", UndoEdit, context),
        KeyBinding::new("ctrl-y", RedoEdit, context),
        KeyBinding::new("ctrl-shift-z", RedoEdit, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new(
            "escape",
            CancelComposition,
            Some("FolderPainterTextInput && composing"),
        ),
    ]);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputEvent {
    /// A user edit committed. Intermediate IME composition does not emit this.
    Changed,
    /// Enter without active IME composition. The parent chooses what this means.
    Submitted,
}

#[derive(Clone, Default, Debug, Eq, PartialEq)]
struct Edit {
    text: SharedString,
    anchor: usize,
    caret: usize,
}

impl Edit {
    fn new(text: &str) -> Self {
        let text: SharedString = single_line(text).into();
        let end = text.len();
        Self {
            text,
            anchor: end,
            caret: end,
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn move_to(&mut self, index: usize, extend: bool) {
        self.caret = index;
        if !extend {
            self.anchor = index;
        }
    }

    fn replace(&mut self, range: Range<usize>, text: &str) {
        self.replace_exact(self.committed_range(range), text);
        self.snap_caret();
    }

    /// Platform offsets are UTF-16 and may land within a user-perceived character.
    /// Ordinary edits preserve whole graphemes. Active IME edits use exact ranges.
    fn committed_range(&self, range: Range<usize>) -> Range<usize> {
        let start = grapheme_floor(&self.text, range.start);
        let end = if range.is_empty() {
            start
        } else {
            grapheme_ceil(&self.text, range.end)
        };
        start..end
    }

    fn replace_exact(&mut self, range: Range<usize>, text: &str) {
        let mut next = self.text[..range.start].to_owned();
        next.push_str(text);
        next.push_str(&self.text[range.end..]);
        self.text = next.into();
        self.move_to(range.start + text.len(), false);
    }

    fn snap_caret(&mut self) {
        self.move_to(grapheme_ceil(&self.text, self.caret), false);
    }

    fn paste(&mut self, range: Range<usize>, text: &str, composing: bool) -> Result<bool, ()> {
        // Reject rather than silently truncate a user's paste. Limit before
        // sanitization, so a very large clipboard doesn't require another copy.
        if text.len() > PASTE_BYTE_LIMIT {
            return Err(());
        }
        let text = single_line(text);
        if text.is_empty() {
            return Ok(false);
        }

        let range = if composing {
            range
        } else {
            self.committed_range(range)
        };
        let retained_bytes = self.text.len() - range.len();
        // Don't truncate existing (for example, imported) values. Replacements
        // may reduce their size, but paste cannot grow an already oversized field.
        if retained_bytes + text.len() > PASTE_BYTE_LIMIT.max(self.text.len()) {
            return Err(());
        }
        self.replace_exact(range, &text);
        self.snap_caret();
        Ok(true)
    }

    fn finish_composition(
        &mut self,
        target: Range<usize>,
        text: &str,
        before: &Self,
        cancel_on_empty: bool,
    ) {
        if cancel_on_empty && text.is_empty() {
            *self = before.clone();
        } else {
            self.replace_exact(target, &single_line(text));
            self.snap_caret();
        }
    }
}

pub struct TextInput {
    focus: FocusHandle,
    edit: Edit,
    placeholder: SharedString,
    label: SharedString,
    dark: Option<bool>,
    marked: Option<Range<usize>>,
    before_composition: Option<Edit>,
    undo: VecDeque<Edit>,
    redo: VecDeque<Edit>,
    dragging: bool,
    geometry: Option<LineGeometry>,
}

impl EventEmitter<InputEvent> for TextInput {}

#[derive(Clone, Copy)]
enum Move {
    Previous,
    Next,
    PreviousWord,
    NextWord,
    Start,
    End,
}

impl TextInput {
    pub fn new(placeholder: &'static str, value: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            edit: Edit::new(value),
            placeholder: placeholder.into(),
            label: placeholder.into(),
            dark: None,
            marked: None,
            before_composition: None,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            dragging: false,
            geometry: None,
        }
    }

    /// Read the committed value. Unconfirmed IME text is visible only in this field.
    pub fn value(&self) -> &str {
        &self.before_composition.as_ref().unwrap_or(&self.edit).text
    }

    /// Replace the value from app state without feeding it back as a user edit.
    /// When updating a focused field, also notify the window that native text changed.
    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) {
        let next = Edit::new(value);
        if self.edit.text != next.text || self.before_composition.is_some() {
            self.edit = next;
            self.marked = None;
            self.before_composition = None;
            self.undo.clear();
            self.redo.clear();
            let entity = cx.entity_id();
            let focus = self.focus.clone();
            // The caller may already be updating this window. Notify after the
            // effect cycle, when the owning window can be borrowed safely.
            cx.defer(move |cx| {
                let _ = cx.with_window(entity, |window, _| {
                    window.notify_text_input_changed(&focus);
                });
            });
            cx.notify();
        }
    }

    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            cx.notify();
        }
    }

    /// Supply the human-readable field name when the placeholder is just an example.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if self.label != label {
            self.label = label;
            cx.notify();
        }
    }

    fn palette(&self, window: &Window) -> Palette {
        let dark = self.dark.unwrap_or(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark,
        ));
        Palette::new(dark)
    }

    fn move_caret(&mut self, motion: Move, extend: bool, window: &Window, cx: &mut Context<Self>) {
        if self.before_composition.is_some() {
            return;
        }
        let Edit { text, caret, .. } = &self.edit;
        let selection = self.edit.selection();
        let index = match motion {
            Move::Previous if !extend && !selection.is_empty() => {
                grapheme_floor(text, selection.start)
            }
            Move::Next if !extend && !selection.is_empty() => grapheme_ceil(text, selection.end),
            Move::Previous => previous_grapheme(text, *caret),
            Move::Next => next_grapheme(text, *caret),
            Move::PreviousWord => text
                .unicode_word_indices()
                .take_while(|(i, _)| i < caret)
                .last()
                .map_or(0, |(i, _)| i),
            Move::NextWord => text
                .unicode_word_indices()
                .find(|(i, _)| i > caret)
                .map_or(text.len(), |(i, _)| i),
            Move::Start => 0,
            Move::End => text.len(),
        };
        self.edit.move_to(index, extend);
        self.selection_changed(window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        if self.before_composition.is_none() {
            self.edit.anchor = 0;
            self.edit.caret = self.edit.text.len();
            self.selection_changed(window, cx);
        }
    }

    fn erase(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.before_composition.is_some() {
            return;
        }
        let before = self.edit.clone();
        let mut target = self.edit.selection();
        if target.is_empty() {
            if back {
                target.start = previous_grapheme(&self.edit.text, target.start);
            } else {
                target.end = next_grapheme(&self.edit.text, target.end);
            }
        }
        self.edit.replace(target, "");
        self.finish_edit(before, window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let selection = self.edit.committed_range(self.edit.selection());
        if !selection.is_empty() && self.before_composition.is_none() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.edit.text[selection].to_owned(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.edit.selection().is_empty() && self.before_composition.is_none() {
            self.copy(&Copy, window, cx);
            self.erase(true, window, cx);
        }
    }

    fn paste_key(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|clip| clip.text()) {
            self.paste_text(&text, window, cx);
        }
    }

    fn paste_text(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        let target = self.edit_range(None);
        let before = self
            .before_composition
            .as_ref()
            .unwrap_or(&self.edit)
            .clone();
        match self.edit.paste(target, text, self.marked.is_some()) {
            Ok(true) => {
                self.marked = None;
                self.before_composition = None;
                self.finish_edit(before, window, cx);
            }
            Ok(false) => {}
            Err(()) => window.play_system_bell(),
        }
    }

    fn restore_edit(&mut self, redo: bool, window: &Window, cx: &mut Context<Self>) {
        // Consume text undo/redo even when the local stack is empty. Do not touch Explorer history.
        if self.before_composition.is_some() {
            return;
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(entry) = from.pop_back() {
            save_snapshot(to, std::mem::replace(&mut self.edit, entry));
            window.notify_text_input_changed(&self.focus);
            cx.emit(InputEvent::Changed);
            cx.notify();
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        if self.before_composition.is_none() {
            cx.emit(InputEvent::Submitted);
        }
    }

    fn cancel_composition(
        &mut self,
        _: &CancelComposition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(before) = self.before_composition.take() {
            self.edit = before;
            self.marked = None;
            window.notify_text_input_changed(&self.focus);
            cx.notify();
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        window.request_virtual_keyboard();
        self.dragging = true;
        if self.before_composition.is_some() {
            self.unmark_text(window, cx);
        }
        let at = self.mouse_index(event.position);
        if !event.modifiers.shift && event.click_count >= 3 {
            self.select_all(&SelectAll, window, cx);
        } else if !event.modifiers.shift && event.click_count == 2 {
            let (start, word) = self
                .edit
                .text
                .split_word_bound_indices()
                .find(|(i, word)| *i <= at && at < *i + word.len())
                .unwrap_or((at, ""));
            self.edit.anchor = start;
            self.edit.caret = start + word.len();
            self.selection_changed(window, cx);
        } else {
            self.edit.move_to(at, event.modifiers.shift);
            self.selection_changed(window, cx);
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && event.dragging() && self.focus.is_focused(window) {
            let next = self.mouse_index(event.position);
            if self.edit.caret != next {
                self.edit.move_to(next, true);
                self.selection_changed(window, cx);
            }
        }
    }

    fn mouse_index(&self, position: Point<Pixels>) -> usize {
        let Some(geo) = &self.geometry else {
            return self.edit.caret;
        };
        if self.edit.text.is_empty() {
            return 0;
        }
        if geo.line.text != self.edit.text {
            return self.edit.caret;
        }
        let index = geo.line.closest_index_for_x(position.x - geo.origin().x);
        let low = grapheme_floor(&self.edit.text, index);
        let high = if low == index {
            index
        } else {
            next_grapheme(&self.edit.text, index)
        };
        let x = position.x - geo.origin().x;
        if (x - geo.line.x_for_index(low)).abs() <= (x - geo.line.x_for_index(high)).abs() {
            low
        } else {
            high
        }
    }

    fn edit_range(&self, native: Option<Range<usize>>) -> Range<usize> {
        native
            .map(|range| utf16_to_bytes(&self.edit.text, range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.edit.selection())
    }

    fn selection_changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn finish_edit(&mut self, before: Edit, window: &Window, cx: &mut Context<Self>) {
        if before.text != self.edit.text {
            save_snapshot(&mut self.undo, before);
            self.redo.clear();
            window.notify_text_input_changed(&self.focus);
            cx.emit(InputEvent::Changed);
            cx.notify();
        } else {
            self.selection_changed(window, cx);
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.palette(window);
        let composing = self.before_composition.is_some();
        div()
            .id(("fp-text-input", cx.entity_id()))
            .key_context(if composing {
                "FolderPainterTextInput composing"
            } else {
                KEY_CONTEXT
            })
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(self.edit.text.clone())
            .track_focus(&self.focus)
            .tab_index(0)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_w_0()
            .h(px(38.))
            .flex()
            .items_center()
            .px(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(colors.border))
            .focus(move |style| style.border_color(rgb(colors.focus)))
            .bg(rgb(colors.surface))
            .text_color(rgb(colors.ink))
            .line_height(px(20.))
            .text_size(px(14.))
            .on_action(
                cx.listener(|view, _: &Left, w, cx| view.move_caret(Move::Previous, false, w, cx)),
            )
            .on_action(
                cx.listener(|view, _: &Right, w, cx| view.move_caret(Move::Next, false, w, cx)),
            )
            .on_action(cx.listener(|view, _: &ExtendLeft, w, cx| {
                view.move_caret(Move::Previous, true, w, cx)
            }))
            .on_action(
                cx.listener(|view, _: &ExtendRight, w, cx| {
                    view.move_caret(Move::Next, true, w, cx)
                }),
            )
            .on_action(cx.listener(|view, _: &WordLeft, w, cx| {
                view.move_caret(Move::PreviousWord, false, w, cx)
            }))
            .on_action(cx.listener(|view, _: &WordRight, w, cx| {
                view.move_caret(Move::NextWord, false, w, cx)
            }))
            .on_action(cx.listener(|view, _: &ExtendWordLeft, w, cx| {
                view.move_caret(Move::PreviousWord, true, w, cx)
            }))
            .on_action(cx.listener(|view, _: &ExtendWordRight, w, cx| {
                view.move_caret(Move::NextWord, true, w, cx)
            }))
            .on_action(
                cx.listener(|view, _: &Home, w, cx| view.move_caret(Move::Start, false, w, cx)),
            )
            .on_action(cx.listener(|view, _: &End, w, cx| view.move_caret(Move::End, false, w, cx)))
            .on_action(
                cx.listener(|view, _: &ExtendHome, w, cx| {
                    view.move_caret(Move::Start, true, w, cx)
                }),
            )
            .on_action(
                cx.listener(|view, _: &ExtendEnd, w, cx| view.move_caret(Move::End, true, w, cx)),
            )
            .on_action(cx.listener(|view, _: &Backspace, w, cx| view.erase(true, w, cx)))
            .on_action(cx.listener(|view, _: &Delete, w, cx| view.erase(false, w, cx)))
            .on_action(cx.listener(|view, _: &UndoEdit, w, cx| view.restore_edit(false, w, cx)))
            .on_action(cx.listener(|view, _: &RedoEdit, w, cx| view.restore_edit(true, w, cx)))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste_key))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::cancel_composition))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.dragging = false),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
            .child(InputLine(cx.entity()))
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = &self.edit.text;
        let bytes = utf16_to_bytes(text, range);
        *adjusted = Some(bytes_to_utf16(text, bytes.clone()));
        Some(text[bytes].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: bytes_to_utf16(&self.edit.text, self.edit.selection()),
            reversed: self.edit.caret < self.edit.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bytes = utf16_to_bytes(&self.edit.text, range);
        self.edit.anchor = bytes.start;
        self.edit.caret = bytes.end;
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.edit.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .clone()
            .map(|bytes| bytes_to_utf16(&self.edit.text, bytes))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        if let Some(before) = self.before_composition.take() {
            self.finish_edit(before, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // GPUI on Windows maps a cancelled WM_IME_COMPOSITION to an
        // empty un-ranged replacement. Explicit empty edits still delete.
        let cancel_on_empty = cfg!(windows) && range.is_none();
        let target = self.edit_range(range);
        self.marked = None;
        if let Some(before) = self.before_composition.take() {
            self.edit
                .finish_composition(target, text, &before, cancel_on_empty);
            if self.edit.text == before.text {
                // The visible preedit was removed even if committed text agrees.
                window.notify_text_input_changed(&self.focus);
            }
            self.finish_edit(before, window, cx);
        } else if !cancel_on_empty || !text.is_empty() {
            let before = self.edit.clone();
            self.edit.replace(target, &single_line(text));
            self.finish_edit(before, window, cx);
        }
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.paste_text(&text, window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected_within_text: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let normalize_target = range.is_none() && self.marked.is_none();
        let target = self.edit_range(range);
        let target = if normalize_target {
            self.edit.committed_range(target)
        } else {
            target
        };
        let start = target.start;
        self.before_composition
            .get_or_insert_with(|| self.edit.clone());
        let text = single_line(text);
        self.edit.replace_exact(target, &text);
        self.marked = Some(start..start + text.len());
        if let Some(selection) = selected_within_text {
            // The IME gives UTF-16 relative to the inserted text, not the start of the field.
            let bytes = utf16_to_bytes(&text, selection);
            self.edit.anchor = start + bytes.start;
            self.edit.caret = start + bytes.end;
        }
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let geometry = self.geometry.as_ref()?;
        if geometry.line.text != self.edit.text {
            return Some(geometry.caret);
        }
        let range = utf16_to_bytes(&self.edit.text, range);
        Some(geometry.span(range))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if !self.geometry.as_ref()?.bounds.contains(&position) {
            return None;
        }
        Some(byte_to_utf16(&self.edit.text, self.mouse_index(position)))
    }
}

#[derive(Clone, Copy)]
struct Palette {
    surface: u32,
    border: u32,
    focus: u32,
    ink: u32,
    hint: u32,
    selection: u32,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                surface: 0x101414,
                border: 0x49524F,
                focus: 0x9ADBC4,
                ink: 0xF5F8F7,
                hint: 0xACB8B5,
                selection: 0x43886F80,
            }
        } else {
            Self {
                surface: 0xFFFFFF,
                border: 0xA9BAB1,
                focus: 0x12664E,
                ink: 0x182520,
                hint: 0x506459,
                selection: 0x5BBE925F,
            }
        }
    }
}

struct LineGeometry {
    line: ShapedLine,
    bounds: Bounds<Pixels>,
    scroll: Pixels,
    caret: Bounds<Pixels>,
}

impl LineGeometry {
    fn origin(&self) -> Point<Pixels> {
        point(self.bounds.left() - self.scroll, self.bounds.top())
    }

    fn span(&self, range: Range<usize>) -> Bounds<Pixels> {
        let left = self.origin().x;
        let clip = |x: Pixels| x.max(self.bounds.left()).min(self.bounds.right());
        let a = clip(left + self.line.x_for_index(range.start));
        let b = clip(left + self.line.x_for_index(range.end));
        Bounds::new(
            point(a.min(b), self.bounds.top()),
            size((a - b).abs().max(px(1.)), self.bounds.size.height),
        )
    }
}

struct InputLine(Entity<TextInput>);

impl Element for InputLine {
    type RequestLayoutState = ();
    type PrepaintState = Option<LineGeometry>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.0.read(cx);
        let style = window.text_style();
        let colors = input.palette(window);
        let is_empty = input.edit.text.is_empty();
        let text = if is_empty {
            input.placeholder.clone()
        } else {
            input.edit.text.clone()
        };
        let plain = TextRun {
            len: text.len(),
            font: style.font(),
            color: rgb(if is_empty { colors.hint } else { colors.ink }).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::with_capacity(3);
        if let Some(marked) = input.marked.as_ref().filter(|m| !m.is_empty() && !is_empty) {
            runs.extend([
                TextRun {
                    len: marked.start,
                    ..plain.clone()
                },
                TextRun {
                    len: marked.len(),
                    underline: Some(UnderlineStyle {
                        color: Some(rgb(colors.focus).into()),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..plain.clone()
                },
                TextRun {
                    len: text.len() - marked.end,
                    ..plain
                },
            ]);
            runs.retain(|run| run.len != 0);
        } else {
            runs.push(plain);
        }
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);
        let old_scroll = input.geometry.as_ref().map_or(px(0.), |geo| geo.scroll);
        let usable = (bounds.size.width - px(2.)).max(px(1.));
        let cursor_x = if is_empty {
            px(0.)
        } else {
            line.x_for_index(input.edit.caret)
        };
        let scroll = if is_empty {
            px(0.)
        } else {
            old_scroll
                .min(cursor_x)
                .max(cursor_x - usable)
                .clamp(px(0.), (line.width() - usable).max(px(0.)))
        };
        let caret = Bounds::new(
            point(bounds.left() + cursor_x - scroll, bounds.top() + px(2.)),
            size(px(2.), (bounds.size.height - px(4.)).max(px(1.))),
        );
        Some(LineGeometry {
            line,
            bounds,
            scroll,
            caret,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(geometry) = prepaint.take() else {
            return;
        };
        let input = self.0.read(cx);
        let colors = input.palette(window);
        let selected = input.edit.selection();
        let focused = input.focus.is_focused(window);
        window.handle_input(
            &input.focus,
            ElementInputHandler::new(bounds, self.0.clone()),
            cx,
        );
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused && !selected.is_empty() {
                window.paint_quad(fill(
                    geometry.span(selected.clone()),
                    rgba(colors.selection),
                ));
            }
            let _ = geometry.line.paint(
                geometry.origin(),
                window.line_height(),
                TextAlign::Left,
                None,
                window,
                cx,
            );
            if focused && selected.is_empty() {
                window.paint_quad(fill(geometry.caret, rgb(colors.focus)));
            }
        });
        self.0
            .update(cx, |input, _| input.geometry = Some(geometry));
    }
}

fn save_snapshot(history: &mut VecDeque<Edit>, state: Edit) {
    let incoming = state.text.len();
    if incoming > HISTORY_BYTE_LIMIT {
        history.clear();
        return;
    }
    let mut used: usize = history.iter().map(|entry| entry.text.len()).sum();
    while history.len() >= HISTORY_LIMIT || used > HISTORY_BYTE_LIMIT - incoming {
        let Some(oldest) = history.pop_front() else {
            break;
        };
        used -= oldest.text.len();
    }
    history.push_back(state);
}

fn single_line(value: &str) -> String {
    let mut line = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line.push(' ');
            }
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => line.push(' '),
            c if c.is_control() => {}
            c => line.push(c),
        }
    }
    line
}

fn previous_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .rev()
        .find_map(|(i, _)| (i < offset).then_some(i))
        .unwrap_or(0)
}

fn next_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .find_map(|(i, _)| (i > offset).then_some(i))
        .unwrap_or(text.len())
}

fn grapheme_floor(text: &str, offset: usize) -> usize {
    if offset >= text.len() {
        text.len()
    } else {
        previous_grapheme(text, offset + 1)
    }
}

fn grapheme_ceil(text: &str, offset: usize) -> usize {
    if grapheme_floor(text, offset) == offset {
        offset
    } else {
        next_grapheme(text, offset)
    }
}

fn byte_to_utf16(text: &str, offset: usize) -> usize {
    text.char_indices()
        .take_while(|(i, _)| *i < offset)
        .map(|(_, ch)| ch.len_utf16())
        .sum()
}

fn bytes_to_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    byte_to_utf16(text, range.start)..byte_to_utf16(text, range.end)
}

fn utf16_to_bytes(text: &str, range: Range<usize>) -> Range<usize> {
    let lo = range.start.min(range.end);
    let hi = range.start.max(range.end);
    let start = byte_at_utf16(text, lo, false);
    let end = if lo == hi {
        start
    } else {
        byte_at_utf16(text, hi, true)
    };
    start..end
}

fn byte_at_utf16(text: &str, target: usize, round_up: bool) -> usize {
    let mut units = 0;
    for (i, ch) in text.char_indices() {
        if target == units {
            return i;
        }
        units += ch.len_utf16();
        if target < units {
            return i + if round_up { ch.len_utf8() } else { 0 };
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_control_codes_do_not_make_a_multiline_field() {
        assert_eq!(single_line("a\r\nb\nc\td\0🙂\u{2028}e"), "a b c d🙂 e");
    }

    #[test]
    fn ime_ranges_are_clamped_without_splitting_utf16_surrogate_pairs() {
        let value = "A🙂é漢";
        assert_eq!(&value[utf16_to_bytes(value, 1..3)], "🙂");
        assert_eq!(&value[utf16_to_bytes(value, 2..3)], "🙂");
        assert_eq!(utf16_to_bytes(value, 2..2), 1..1);
        assert_eq!(bytes_to_utf16(value, utf16_to_bytes(value, 3..5)), 3..5);
        assert_eq!(
            utf16_to_bytes(value, 99..usize::MAX),
            value.len()..value.len()
        );
    }

    #[test]
    fn navigation_keeps_zwj_emoji_combining_characters_and_flags_whole() {
        let text = "e\u{301}👩🏽‍💻🇮🇳a";
        let first = "e\u{301}".len();
        let second = first + "👩🏽‍💻".len();
        let third = second + "🇮🇳".len();
        assert_eq!(next_grapheme(text, 0), first);
        assert_eq!(next_grapheme(text, first), second);
        assert_eq!(next_grapheme(text, second), third);
        assert_eq!(previous_grapheme(text, third), second);
        assert_eq!(grapheme_floor(text, first + 2), first);
    }

    #[test]
    fn replace_selection_maintains_utf8_caret_and_leaves_neighbours_intact() {
        let mut state = Edit::new("漢👋X");
        state.caret = "漢".len();
        state.anchor = "漢👋".len();
        state.replace(state.selection(), "é🙂");
        assert_eq!(&*state.text, "漢é🙂X");
        assert_eq!(state.caret, "漢é🙂".len());
        assert_eq!(state.caret, state.anchor);
    }

    #[test]
    fn committed_replacement_does_not_split_a_grapheme_at_a_platform_selection() {
        let mut state = Edit::new("e\u{301}👩🏽‍💻x");
        let partial_e = utf16_to_bytes(&state.text, 0..1);
        state.replace(partial_e, "");
        assert_eq!(&*state.text, "👩🏽‍💻x");

        let partial_emoji = utf16_to_bytes(&state.text, 2..4);
        state.replace(partial_emoji, "漢");
        assert_eq!(&*state.text, "漢x");
        assert_eq!(state.caret, "漢".len());

        let mut state = Edit::new("e\u{301}");
        let interior_cursor = utf16_to_bytes(&state.text, 1..1);
        state.replace(interior_cursor, "x");
        assert_eq!(&*state.text, "xe\u{301}");
    }

    #[test]
    fn oversize_paste_leaves_text_selection_and_preedit_untouched() {
        let mut state = Edit::new("a".repeat(PASTE_BYTE_LIMIT - 1).as_str());
        state.anchor = 4;
        state.caret = 2;
        let original = state.clone();
        let selection = state.selection();
        assert_eq!(
            state.paste(selection.clone(), &"👩🏽‍💻".repeat(400), false),
            Err(())
        );
        assert_eq!(state, original);
        assert_eq!(state.paste(selection.clone(), "abcd", false), Err(()));
        assert_eq!(state, original);

        assert_eq!(state.paste(selection, "漢", false), Ok(true));
        assert_eq!(state.text.len(), PASTE_BYTE_LIMIT);
        assert!(state.text.contains('漢'));

        let mut draft = Edit::new("新");
        let original_draft = draft.clone();
        assert_eq!(
            draft.paste(0..3, &"🙂".repeat(PASTE_BYTE_LIMIT), true),
            Err(())
        );
        assert_eq!(draft, original_draft);
    }

    #[test]
    fn pasting_only_filtered_controls_does_not_delete_selection() {
        let mut state = Edit::new("keep");
        state.anchor = 0;
        let original = state.clone();
        assert_eq!(
            state.paste(state.selection(), "\0\u{0085}", false),
            Ok(false)
        );
        assert_eq!(state, original);
    }

    #[test]
    fn cancelled_ime_replacement_restores_text_and_reversed_selection() {
        let mut before = Edit::new("old tail");
        before.anchor = 3;
        before.caret = 0;
        let mut draft = before.clone();
        draft.replace(0..3, "日");
        draft.finish_composition(0..3, "", &before, true);
        assert_eq!(draft, before);

        // An explicit empty replacement is still an edit, not an IME cancel.
        let mut draft = before.clone();
        draft.replace(0..3, "日");
        draft.finish_composition(0..3, "", &before, false);
        assert_eq!(&*draft.text, " tail");
    }

    #[test]
    fn undo_history_caps_bytes_independent_of_snapshot_count() {
        let mut stack = VecDeque::new();
        let text = "x".repeat(HISTORY_BYTE_LIMIT / 2 + 1);
        save_snapshot(&mut stack, Edit::new(&text));
        save_snapshot(&mut stack, Edit::new(&format!("y{text}")));
        assert_eq!(stack.len(), 1);
        assert!(stack[0].text.starts_with('y'));
        save_snapshot(&mut stack, Edit::new(&"z".repeat(HISTORY_BYTE_LIMIT + 1)));
        assert!(stack.is_empty());
    }

    #[test]
    fn undo_snapshots_are_bounded() {
        let mut stack = VecDeque::new();
        for i in 0..HISTORY_LIMIT + 5 {
            save_snapshot(&mut stack, Edit::new(&i.to_string()));
        }
        assert_eq!(stack.len(), HISTORY_LIMIT);
        assert_eq!(&*stack.front().unwrap().text, "5");
    }
}
