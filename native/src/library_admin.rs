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

#[derive(Clone, Copy)]
pub(super) enum CardEdit {
    Rename,
    RemoveMembership,
    Forget,
}

pub(super) enum Form {
    IconActions {
        icon: IconStamp,
        favorite: bool,
        collection: Option<CollectionStamp>,
    },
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
    pub review: Option<Form>,
}

impl LibraryAdmin {
    pub(super) fn management_active(&self) -> bool {
        self.selecting || self.review.is_some()
    }
    pub(super) fn has_focus(&self, w: &Window, cx: &Context<Studio>) -> bool {
        if let Some(Form::Name {
            name, description, ..
        }) = &self.review
        {
            return gpui::Focusable::focus_handle(name, cx).is_focused(w)
                || description
                    .as_ref()
                    .is_some_and(|x| gpui::Focusable::focus_handle(x, cx).is_focused(w));
        }
        false
    }
    pub(super) fn theme_fields(&self, dark: bool, cx: &mut Context<Studio>) {
        if let Some(Form::Name {
            name, description, ..
        }) = &self.review
        {
            name.update(cx, |f, cx| f.set_dark(dark, cx));
            if let Some(description) = description {
                description.update(cx, |f, cx| f.set_dark(dark, cx));
            }
        }
    }
}

impl Studio {
    pub(super) fn open_icon_actions(&mut self, id: &str) {
        if self.page != Page::Library || self.library_admin.selecting {
            return;
        }
        let Some(icon) = self.library.icons.iter().find(|icon| icon.id == id) else {
            return;
        };
        let collection = self
            .chosen_collection()
            .filter(|c| icon.collection_ids.contains(&c.id));
        self.library_admin.review = Some(Form::IconActions {
            icon: IconStamp::from(icon),
            favorite: icon.is_favorite,
            collection,
        });
    }

    pub(super) fn start_card_library_edit(
        &mut self,
        action: CardEdit,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Form::IconActions {
            icon, collection, ..
        }) = self.library_admin.review.as_ref()
        else {
            return;
        };
        let icon = icon.clone();
        match action {
            CardEdit::Rename => self.name_library_item(NameItem::Icon(icon), w, cx),
            CardEdit::RemoveMembership => {
                let Some(from) = collection.clone() else {
                    return;
                };
                self.library_admin.review = Some(Form::Confirm {
                    title: format!(
                        "{} · {} · {}",
                        self.tr("Remove from this collection…"),
                        from.name,
                        icon.name
                    ),
                    summary: self
                        .tr("The icon stays in My Icons and in its other collections.")
                        .into(),
                    edit: Box::new(Edit::Remove {
                        icons: vec![icon],
                        from,
                    }),
                });
            }
            CardEdit::Forget => {
                self.library_admin.review = Some(Form::Confirm {
                    title: i18n::format_translation(self.language(), "Confirm delete {name}", &[("name", &icon.name)]),
                    summary: self.tr("This deletes the saved entry from My Icons and all collections. Its icon file, painted folders, and history stay unchanged.").into(),
                    edit: Box::new(Edit::Forget(vec![icon])),
                });
            }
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
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Changed) {
                    cx.notify();
                }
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
                    self.library_admin.review=Some(Form::Confirm {
                        title:format!("Remove the {} collection?",collection.name),
                        summary:"Only the collection is removed. Its icons and their files remain available in My Icons.".into(),
                        edit:Box::new(Edit::DeleteCollection(collection)),
                    })
                }
            }
            Begin::AddToCollection | Begin::MoveToCollection if !icons.is_empty() => {
                let moving = matches!(begin, Begin::MoveToCollection);
                if moving && current.is_none() {
                    return;
                }
                self.library_admin.review = Some(Form::Collection {
                    title: if moving {
                        "Move icons to a collection"
                    } else {
                        "Add icons to a collection"
                    },
                    icons,
                    from: if moving { current } else { None },
                    destination: None,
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
                    })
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

    pub(super) fn reviewed_library_edit(&self, cx: &Context<Self>) -> Option<Edit> {
        match self.library_admin.review.as_ref()? {
            Form::IconActions { .. } => None,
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
