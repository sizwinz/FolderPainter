//! Deliberate organization actions in My Icons, separate from any folder paint.
use super::*;
use library_edits::{CollectionStamp, Edit, IconStamp};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub(super) enum Begin {
    NewCollection,
    RenameCollection,
    RemoveCollection,
    Reorder(bool),
    RenameIcon,
    AddToCollection,
    MoveToCollection,
    RemoveFromCollection,
    ForgetIcons,
}

pub(super) enum Form {
    Name {
        title: &'static str,
        item: NameItem,
        name: Entity<TextInput>,
        description: Option<Entity<TextInput>>,
    },
    Collection {
        title: &'static str,
        icons: Vec<IconStamp>,
        from: Option<CollectionStamp>,
        destination: Option<String>,
        query: Entity<TextInput>,
        new_name: Entity<TextInput>,
    },
    Confirm {
        title: String,
        summary: String,
        edit: Box<Edit>,
    },
}

pub(super) enum NameItem {
    NewCollection,
    Collection(CollectionStamp),
    Icon(IconStamp),
}

#[derive(Default)]
pub(super) struct LibraryAdmin {
    pub selecting: bool,
    pub selected: BTreeSet<String>,
    pub selection_anchor: Option<usize>,
    pub review: Option<Form>,
}

impl LibraryAdmin {
    pub(super) fn management_active(&self) -> bool {
        self.selecting || self.review.is_some()
    }
    pub(super) fn has_focus(&self, w: &Window, cx: &Context<Studio>) -> bool {
        match &self.review {
            Some(Form::Name {
                name, description, ..
            }) => {
                gpui::Focusable::focus_handle(name, cx).is_focused(w)
                    || description
                        .as_ref()
                        .is_some_and(|x| gpui::Focusable::focus_handle(x, cx).is_focused(w))
            }
            Some(Form::Collection {
                query, new_name, ..
            }) => {
                gpui::Focusable::focus_handle(query, cx).is_focused(w)
                    || gpui::Focusable::focus_handle(new_name, cx).is_focused(w)
            }
            _ => false,
        }
    }
    pub(super) fn theme_fields(&self, dark: bool, cx: &mut Context<Studio>) {
        match &self.review {
            Some(Form::Name {
                name, description, ..
            }) => {
                name.update(cx, |f, cx| f.set_dark(dark, cx));
                if let Some(description) = description {
                    description.update(cx, |f, cx| f.set_dark(dark, cx));
                }
            }
            Some(Form::Collection {
                query, new_name, ..
            }) => {
                query.update(cx, |f, cx| f.set_dark(dark, cx));
                new_name.update(cx, |f, cx| f.set_dark(dark, cx));
            }
            _ => {}
        }
    }
}

impl Studio {
    pub(super) fn rename_saved_icon(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Library || self.library_admin.selecting {
            return;
        }
        if let Some(icon) = self.library.icons.iter().find(|icon| icon.id == id) {
            // Pin the identity and expected metadata, not the virtual row's index.
            self.name_library_item(NameItem::Icon(IconStamp::from(icon)), w, cx);
        }
    }

    fn chosen_library_icons(&self) -> Vec<IconStamp> {
        self.library
            .icons
            .iter()
            .filter(|icon| self.library_admin.selected.contains(&icon.id))
            .map(IconStamp::from)
            .collect()
    }
    fn chosen_collection(&self) -> Option<CollectionStamp> {
        let Filter::Collection(id) = &self.library.filter else {
            return None;
        };
        self.library
            .collections
            .iter()
            .find(|c| &c.id == id)
            .map(CollectionStamp::from)
    }
    pub(super) fn select_library_click(
        &mut self,
        index: usize,
        ctrl: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(icon) = self.library.icons.get(index) else {
            return;
        };
        if ctrl {
            if !self.library_admin.selecting
                && let Choice::Saved { id: active_id, .. } = &self.choice
            {
                self.library_admin.selected.insert(active_id.clone());
            }
            self.library_admin.selecting = true;
            let id = icon.id.clone();
            if !self.library_admin.selected.remove(&id) {
                if self.library_admin.selected.len() >= 250 {
                    self.notice = Notice::Hint("Organize up to 250 icons at a time.".into());
                } else {
                    self.library_admin.selected.insert(id);
                }
            }
            self.library_admin.selection_anchor = Some(index);
            cx.notify();
            return;
        }
        if shift && let Some(anchor) = self.library_admin.selection_anchor {
            if !self.library_admin.selecting
                && let Choice::Saved { id: active_id, .. } = &self.choice
            {
                self.library_admin.selected.insert(active_id.clone());
            }
            self.library_admin.selecting = true;
            let query = self.search.read(cx).value().trim().to_lowercase();
            let visible: Vec<usize> = self
                .library
                .icons
                .iter()
                .enumerate()
                .filter(|(_, i)| query.is_empty() || i.display_name.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect();
            if let (Some(a), Some(b)) = (
                visible.iter().position(|&i| i == anchor),
                visible.iter().position(|&i| i == index),
            ) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                let ids: Vec<String> = visible[lo..=hi]
                    .iter()
                    .filter_map(|&idx| self.library.icons.get(idx).map(|i| i.id.clone()))
                    .collect();
                self.select_library_ids(ids, cx);
                return;
            }
        }
        if self.library_admin.selecting {
            self.library_admin.selection_anchor = Some(index);
            self.mark_library_icon(index, cx);
            return;
        }
        self.library_admin.selection_anchor = Some(index);
        match Choice::saved(icon) {
            Ok(choice) => {
                self.choice = choice;
                self.refresh_preview(cx);
            }
            Err(e) => self.notice = Notice::Warn(e),
        }
    }
    pub(super) fn mark_library_icon(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(icon) = self.library.icons.get(index) else {
            return;
        };
        if !self.library_admin.selected.remove(&icon.id) {
            if self.library_admin.selected.len() >= 250 {
                self.notice = Notice::Hint("Organize up to 250 icons at a time.".into());
            } else {
                self.library_admin.selected.insert(icon.id.clone());
            }
        }
        cx.notify();
    }
    pub(super) fn select_library_ids(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let mut truncated = false;
        for id in ids {
            if self.library_admin.selected.contains(&id) {
                continue;
            }
            if self.library_admin.selected.len() >= 250 {
                truncated = true;
                break;
            }
            self.library_admin.selected.insert(id);
        }
        if truncated {
            self.notice = Notice::Hint("Organize up to 250 icons at a time.".into());
        }
        cx.notify();
    }
    pub(super) fn clear_library_selection(&mut self, cx: &mut Context<Self>) {
        self.library_admin.selected.clear();
        cx.notify();
    }
    fn name_library_item(&mut self, item: NameItem, w: &mut Window, cx: &mut Context<Self>) {
        let (title, cur, detail) = match &item {
            NameItem::NewCollection => ("New collection", "", Some("")),
            NameItem::Collection(c) => (
                "Edit collection",
                c.name.as_str(),
                Some(c.description.as_deref().unwrap_or_default()),
            ),
            NameItem::Icon(icon) => ("Rename", icon.name.as_str(), None),
        };
        let name = cx.new(|cx| {
            let mut f = TextInput::new("Name", cur, cx);
            f.set_label("Name", cx);
            f
        });
        let description = detail.map(|value| {
            cx.new(|cx| {
                let mut f = TextInput::new("Description (optional)", value, cx);
                f.set_label("Description", cx);
                f
            })
        });
        for input in std::iter::once(&name).chain(description.iter()) {
            cx.subscribe(input, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Changed => cx.notify(),
                InputEvent::Submitted if this.busy.is_none() => {
                    if let Some(edit) = this.reviewed_library_edit(cx) {
                        this.commit_library_edit(edit, cx);
                    }
                }
                _ => {}
            })
            .detach();
        }
        let focus = name.clone();
        self.library_admin.review = Some(Form::Name {
            title,
            item,
            name,
            description,
        });
        w.on_next_frame(move |w, cx| gpui::Focusable::focus_handle(&focus, cx).focus(w, cx));
    }
    pub(super) fn begin_library_edit_for(
        &mut self,
        target_id: String,
        begin: Begin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.library_admin.selecting && self.library_admin.selected.contains(&target_id) {
            self.begin_library_edit(begin, w, cx);
            return;
        }
        let saved_sel = self.library_admin.selected.clone();
        self.library_admin.selected.clear();
        self.library_admin.selected.insert(target_id);
        self.begin_library_edit(begin, w, cx);
        self.library_admin.selected = saved_sel;
    }

    pub(super) fn begin_library_edit(
        &mut self,
        begin: Begin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Library {
            return;
        }
        let mut icons = self.chosen_library_icons();
        let current = self.chosen_collection();
        match begin {
            Begin::NewCollection => self.name_library_item(NameItem::NewCollection, w, cx),
            Begin::RenameCollection => {
                if let Some(collection) = current {
                    self.name_library_item(NameItem::Collection(collection), w, cx)
                }
            }
            Begin::RenameIcon if icons.len() == 1 => {
                self.name_library_item(
                    NameItem::Icon(icons.pop().expect("the only selected icon")),
                    w,
                    cx,
                );
            }
            Begin::RemoveCollection => {
                if let Some(collection) = current {
                    self.library_admin.review = Some(Form::Confirm {
                        title: format!("Remove the {} collection?", collection.name),
                        summary: "Only the collection is removed. Its icons and their files remain available in My Icons.".into(),
                        edit: Box::new(Edit::DeleteCollection(collection)),
                    });
                    let focus = self.library_modal_focus.clone();
                    w.on_next_frame(move |w, cx| focus.focus(w, cx));
                }
            }
            Begin::AddToCollection | Begin::MoveToCollection if !icons.is_empty() => {
                let moving = matches!(begin, Begin::MoveToCollection);
                if moving && current.is_none() {
                    return;
                }
                let query = cx.new(|cx| {
                    let mut f = TextInput::new("Filter collections", "", cx);
                    f.set_label("Filter collections", cx);
                    f
                });
                let new_name = cx.new(|cx| {
                    let mut f = TextInput::new("New collection name", "", cx);
                    f.set_label("New collection", cx);
                    f
                });
                cx.subscribe(&query, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Changed) {
                        cx.notify();
                    }
                })
                .detach();
                cx.subscribe(&new_name, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => cx.notify(),
                    InputEvent::Submitted if this.busy.is_none() => {
                        this.quick_create_collection_in_modal(cx);
                    }
                    _ => {}
                })
                .detach();
                let focus = if self.library.collections.is_empty() {
                    new_name.clone()
                } else {
                    query.clone()
                };
                self.library_admin.review = Some(Form::Collection {
                    title: if moving {
                        "Move icons to a collection"
                    } else {
                        "Add icons to a collection"
                    },
                    icons,
                    from: if moving { current } else { None },
                    destination: None,
                    query,
                    new_name,
                });
                w.on_next_frame(move |w, cx| {
                    gpui::Focusable::focus_handle(&focus, cx).focus(w, cx)
                });
            }
            Begin::RemoveFromCollection if !icons.is_empty() => {
                if let Some(from) = current {
                    self.library_admin.review = Some(Form::Confirm {
                        title: format!("Remove icons from {}?", from.name),
                        summary: format!(
                            "{} selected. The icons remain available in My Icons.",
                            icons.len()
                        ),
                        edit: Box::new(Edit::Remove { icons, from }),
                    });
                    let focus = self.library_modal_focus.clone();
                    w.on_next_frame(move |w, cx| focus.focus(w, cx));
                }
            }
            Begin::ForgetIcons if !icons.is_empty() => {
                self.library_admin.review = Some(Form::Confirm {
                    title: "Remove selected icons from My Icons?".into(),
                    summary: format!(
                        "{} selected. Their icon files stay, so folders you already painted and History are unchanged.",
                        icons.len()
                    ),
                    edit: Box::new(Edit::Forget(icons)),
                });
                let focus = self.library_modal_focus.clone();
                w.on_next_frame(move |w, cx| focus.focus(w, cx));
            }
            Begin::Reorder(raise) => {
                if let Some(collection) = current {
                    let mut current_list = self
                        .library
                        .collections
                        .iter()
                        .map(CollectionStamp::from)
                        .collect::<Vec<_>>();
                    let Some(index) = current_list
                        .iter()
                        .position(|entry| entry.id == collection.id)
                    else {
                        return;
                    };
                    let adjacent = if raise {
                        index.checked_sub(1)
                    } else {
                        index.checked_add(1)
                    };
                    if let Some(adjacent) = adjacent.filter(|i| *i < current_list.len()) {
                        current_list.swap(index, adjacent);
                        self.commit_library_edit(Edit::ReorderCollections(current_list), cx);
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn quick_create_collection_in_modal(&mut self, cx: &mut Context<Self>) {
        let Some(Form::Collection { new_name, .. }) = &self.library_admin.review else {
            return;
        };
        let name = new_name.read(cx).value().trim().to_owned();
        if name.is_empty() || name.chars().count() > 120 {
            self.notice = Notice::Warn("Enter a short collection name first.".into());
            cx.notify();
            return;
        }
        self.run(
            "Creating collection…",
            false,
            cx,
            move |b| b.organize_library(Edit::CreateCollection(name, String::new())),
            |this, outcome, cx| {
                let created_id = outcome.highlight.clone();
                if let Some(Form::Collection {
                    destination,
                    new_name,
                    ..
                }) = &mut this.library_admin.review
                {
                    if let Some(id) = created_id.clone() {
                        *destination = Some(id);
                    }
                    new_name.update(cx, |f, cx| f.set_value("", cx));
                }
                let filter = this.library.filter.clone();
                this.load_library(filter, cx);
            },
        );
    }

    pub(super) fn reviewed_library_edit(&self, cx: &Context<Self>) -> Option<Edit> {
        match self.library_admin.review.as_ref()? {
            Form::Name {
                name,
                description,
                item,
                ..
            } => {
                let name = name.read(cx).value().trim().to_owned();
                let description = description
                    .as_ref()
                    .map(|d| d.read(cx).value().to_owned())
                    .unwrap_or_default();
                if name.is_empty()
                    || name.chars().count() > 120
                    || description.chars().count() > 600
                {
                    return None;
                }
                Some(match item {
                    NameItem::NewCollection => Edit::CreateCollection(name, description),
                    NameItem::Icon(ico) => Edit::RenameIcon(ico.clone(), name),
                    NameItem::Collection(c) => Edit::RenameCollection(c.clone(), name, description),
                })
            }
            Form::Collection {
                icons,
                from,
                destination,
                ..
            } => {
                if icons.is_empty() {
                    return None;
                }
                let to = self
                    .library
                    .collections
                    .iter()
                    .find(|c| Some(c.id.as_str()) == destination.as_deref())
                    .map(CollectionStamp::from)?;
                Some(match from {
                    Some(from) => Edit::Move {
                        icons: icons.clone(),
                        from: Box::new(from.clone()),
                        to: Box::new(to),
                    },
                    None => Edit::Add {
                        icons: icons.clone(),
                        to,
                    },
                })
            }
            Form::Confirm { edit, .. } => Some((**edit).clone()),
        }
    }
    pub(super) fn commit_library_edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let renamed = match &edit {
            Edit::RenameIcon(icon, name) => Some((icon.id.clone(), name.clone())),
            _ => None,
        };
        let deleting = if let Edit::Forget(items) = &edit {
            items
                .iter()
                .any(|item| matches!(&self.choice,Choice::Saved{id,..} if id==&item.id))
        } else {
            false
        };
        let current = if matches!(edit, Edit::DeleteCollection(_)) {
            Filter::All
        } else {
            self.library.filter.clone()
        };
        self.run(
            "Organizing My Icons…",
            false,
            cx,
            move |b| b.organize_library(edit),
            move |this, outcome, cx| {
                this.library_admin.review = None;
                this.library_admin.selected.clear();
                if let (
                    Some((id, updated)),
                    Choice::Saved {
                        id: active, name, ..
                    },
                ) = (renamed, &mut this.choice)
                    && &id == active
                {
                    *name = updated;
                }
                if deleting {
                    this.choice = Choice::Color(this.committed_color());
                    this.refresh_preview(cx);
                }
                this.notice = Notice::Good(outcome.text);
                this.load_library(outcome.highlight.map_or(current, Filter::Collection), cx);
            },
        );
    }
}
