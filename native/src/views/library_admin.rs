use super::*;
use crate::library_admin::{Begin, Form};

impl Studio {
    pub(super) fn library_controls(&self, cx: &Context<Self>) -> Div {
        let a = &self.library_admin;
        let n = a.selected.len();
        let collection = match &self.library.filter {
            Filter::Collection(id) => self.library.collections.iter().position(|c| &c.id == id),
            _ => None,
        };
        let mut group = column().gap(px(7.)).flex_none().child(
            row()
                .justify_between()
                .flex_wrap()
                .child(
                    self.button(
                        cx,
                        "library-organize",
                        self.tr(if a.selecting {
                            "Done organizing"
                        } else {
                            "Organize…"
                        }),
                        Cmd::ToggleLibraryOrganize,
                        if a.selecting {
                            Style::Active
                        } else {
                            Style::Ghost
                        },
                        true,
                    )
                    .aria_selected(a.selecting),
                )
                .child(self.button(
                    cx,
                    "collection-create",
                    self.tr("New collection…"),
                    Cmd::BeginLibraryEdit(Begin::NewCollection),
                    Style::Ghost,
                    true,
                )),
        );
        if !a.selecting {
            return group;
        }
        let mut actions = row()
            .flex_wrap()
            .gap(px(5.))
            .child(self.button(
                cx,
                "icons-rename",
                self.tr("Rename…"),
                Cmd::BeginLibraryEdit(Begin::RenameIcon),
                Style::Ghost,
                n == 1,
            ))
            .child(self.button(
                cx,
                "icons-add-collection",
                self.tr("Add to collection…"),
                Cmd::BeginLibraryEdit(Begin::AddToCollection),
                Style::Ghost,
                n > 0 && !self.library.collections.is_empty(),
            ))
            .child(self.button(
                cx,
                "icons-forget",
                self.tr("Remove from My Icons…"),
                Cmd::BeginLibraryEdit(Begin::ForgetIcons),
                Style::Ghost,
                n > 0,
            ));
        if collection.is_some() {
            actions = actions
                .child(self.button(
                    cx,
                    "icons-move-collection",
                    self.tr("Move…"),
                    Cmd::BeginLibraryEdit(Begin::MoveToCollection),
                    Style::Ghost,
                    n > 0 && self.library.collections.len() > 1,
                ))
                .child(self.button(
                    cx,
                    "icons-remove-membership",
                    self.tr("Remove from this collection…"),
                    Cmd::BeginLibraryEdit(Begin::RemoveFromCollection),
                    Style::Ghost,
                    n > 0,
                ));
        }
        group = group
            .child(self.hint(if n == 0 {
                "Select icons below to organize them.".into()
            } else {
                format!("{n} selected")
            }))
            .child(actions);
        if let Some(i) = collection {
            group = group.child(self.divider()).child(
                row()
                    .flex_wrap()
                    .child(self.button(
                        cx,
                        "collection-edit",
                        self.tr("Edit this collection…"),
                        Cmd::BeginLibraryEdit(Begin::RenameCollection),
                        Style::Ghost,
                        true,
                    ))
                    .child(self.button(
                        cx,
                        "collection-raise",
                        self.tr("Earlier"),
                        Cmd::BeginLibraryEdit(Begin::Reorder(true)),
                        Style::Ghost,
                        i > 0,
                    ))
                    .child(self.button(
                        cx,
                        "collection-lower",
                        self.tr("Later"),
                        Cmd::BeginLibraryEdit(Begin::Reorder(false)),
                        Style::Ghost,
                        i + 1 < self.library.collections.len(),
                    ))
                    .child(self.button(
                        cx,
                        "collection-remove",
                        self.tr("Remove collection…"),
                        Cmd::BeginLibraryEdit(Begin::RemoveCollection),
                        Style::Ghost,
                        true,
                    )),
            );
        }
        group
    }

    pub(super) fn library_review_view(&self, cx: &Context<Self>) -> Option<Div> {
        let form = self.library_admin.review.as_ref()?;
        let mut body = column().gap(px(13.)).flex_none().p(px(22.));
        let verb;
        match form {
            Form::Name {
                title,
                name,
                description,
                ..
            } => {
                body = body
                    .child(heading(*title))
                    .child(
                        column()
                            .gap(px(5.))
                            .child(label(self.tr("Name")))
                            .child(name.clone()),
                    )
                    .when_some(description.as_ref(), |el, description| {
                        el.child(
                            column()
                                .gap(px(5.))
                                .child(label(self.tr("Description (optional)")))
                                .child(description.clone()),
                        )
                    });
                verb = self.tr("Save");
            }
            Form::Collection {
                title,
                icons,
                from,
                destination,
            } => {
                body = body
                    .child(heading(*title))
                    .child(self.hint(format!(
                        "{} selected. Folder icons and original files stay unchanged.",
                        icons.len()
                    )))
                    .child(
                        row().flex_wrap().children(
                            self.library
                                .collections
                                .iter()
                                .filter(|collection| {
                                    from.as_ref()
                                        .is_none_or(|source| source.id != collection.id)
                                })
                                .map(|collection| {
                                    let selected = destination.as_ref() == Some(&collection.id);
                                    self.button(
                                        cx,
                                        format!("library-to-{}", collection.id),
                                        &collection.name,
                                        Cmd::LibraryDestination(collection.id.clone()),
                                        if selected {
                                            Style::Active
                                        } else {
                                            Style::Ghost
                                        },
                                        true,
                                    )
                                    .aria_selected(selected)
                                }),
                        ),
                    );
                verb = self.tr(if from.is_some() {
                    "Move selected icons"
                } else {
                    "Add selected icons"
                });
            }
            Form::Confirm { title, summary, .. } => {
                body = body.child(heading(title)).child(self.hint(summary));
                verb = self.tr("Remove");
            }
        }
        Some(
            body.child(
                row()
                    .justify_end()
                    .child(self.button(
                        cx,
                        "cancel-library-review",
                        self.tr("Cancel"),
                        Cmd::CancelLibraryReview,
                        Style::Ghost,
                        true,
                    ))
                    .child(self.button(
                        cx,
                        "confirm-library-review",
                        verb,
                        Cmd::ConfirmLibraryReview,
                        Style::Primary,
                        self.reviewed_library_edit(cx).is_some(),
                    )),
            ),
        )
    }
}
