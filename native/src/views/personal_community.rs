use super::*;
use folderpainter_lib::native_bridge::community_gallery::personal::{
    PersonalAccess, PersonalCatalog, PersonalPreview, Provider,
};
use std::sync::Arc;

const PAGE_SIZE: usize = 16;

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Open(Provider),
    OptIn(bool),
    Load,
    Page(usize),
    Preview(usize),
    Keep,
}

#[derive(Default)]
pub(crate) struct State {
    provider: Option<Provider>,
    access: Option<PersonalAccess>,
    catalog: Option<PersonalCatalog>,
    offset: usize,
    preview: Option<(Arc<PersonalPreview>, Picture)>,
}

impl Studio {
    pub(crate) fn command_personal_community(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.page != Page::Community {
            return;
        }
        if let Action::Open(provider) = action {
            self.personal_community = State {
                provider: Some(provider),
                ..State::default()
            };
            self.run(
                "Checking source settings…",
                false,
                cx,
                move |bridge| bridge.personal_community_access(provider),
                |this, access, _| this.personal_community.access = Some(access),
            );
            return;
        }
        let state = &mut self.personal_community;
        let Some(provider) = state.provider else {
            return;
        };
        let permitted = state.access.as_ref().is_some_and(|access| access.opted_in);
        match action {
            Action::Open(_) => {}
            Action::OptIn(enabled) => {
                state.preview = None;
                self.run(
                    "Updating this source…",
                    false,
                    cx,
                    move |bridge| bridge.set_personal_community_enabled(provider, enabled),
                    move |this, access, _| {
                        this.personal_community.access = Some(access);
                        if !enabled {
                            this.personal_community.catalog = None;
                        }
                    },
                );
            }
            Action::Load if permitted => {
                state.preview = None;
                self.run(
                    "Loading source index…",
                    false,
                    cx,
                    move |bridge| bridge.load_personal_catalog(provider),
                    |this, catalog, _| {
                        this.personal_community.catalog = Some(catalog);
                        this.personal_community.offset = 0;
                    },
                );
            }
            Action::Page(offset) => {
                if state
                    .catalog
                    .as_ref()
                    .is_some_and(|catalog| offset < catalog.items.len())
                {
                    state.offset = offset;
                    state.preview = None;
                    cx.notify();
                }
            }
            Action::Preview(index) if permitted => {
                let Some(item) = state
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.items.get(index))
                    .cloned()
                else {
                    return;
                };
                state.preview = None;
                self.run(
                    "Downloading one icon…",
                    false,
                    cx,
                    move |bridge| {
                        let preview = bridge.prepare_personal_icon(&item)?;
                        let picture = Picture::rgba(preview.pixels().clone());
                        Ok((Arc::new(preview), picture))
                    },
                    |this, preview, _| this.personal_community.preview = Some(preview),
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

    pub(super) fn personal_community_view(&self, cx: &Context<Self>) -> Div {
        let state = &self.personal_community;
        let button = |id: ElementId, text: String, action, enabled| {
            self.button(
                cx,
                id,
                text,
                Cmd::PersonalCommunity(action),
                Style::Normal,
                enabled && self.busy.is_none(),
            )
        };
        let mut views = row().flex_wrap();
        for (i, provider) in Provider::ALL.into_iter().enumerate() {
            views = views.child(button(
                ("personal-source", i).into(),
                provider.label().into(),
                Action::Open(provider),
                true,
            ));
        }
        let mut panel = column()
            .p(px(12.))
            .bg(rgb(self.theme.tint))
            .child(label("Personal test sources"))
            .child(
                self.hint("Separate from Sameera’s source. No assets are bundled or exportable."),
            )
            .child(views);
        let Some(provider) = state.provider else {
            return panel;
        };
        panel = panel
            .child(label(provider.label()))
            .child(self.hint(provider.notice()));
        let Some(access) = &state.access else {
            return panel;
        };
        let permitted = access.opted_in;
        if !permitted {
            panel = panel
                .child(self.hint("Review the source notice and enable it before downloading."));
        }
        panel = panel.child(
            row()
                .flex_wrap()
                .child(button(
                    "personal-consent".into(),
                    if access.opted_in {
                        "Disable this source"
                    } else {
                        "I understand · enable this source"
                    }
                    .into(),
                    Action::OptIn(!access.opted_in),
                    true,
                ))
                .child(button(
                    "personal-load".into(),
                    "Load catalog index".into(),
                    Action::Load,
                    permitted,
                )),
        );
        if let Some((preview, picture)) = &state.preview {
            panel = panel.child(
                row()
                    .flex_wrap()
                    .child(img(picture.clone()).size(px(80.)))
                    .child(label(preview.item().name()))
                    .child(self.hint(preview.item().author()))
                    .child(button(
                        "personal-keep".into(),
                        "Keep in My Icons".into(),
                        Action::Keep,
                        permitted,
                    )),
            );
        }
        if let Some(catalog) = &state.catalog {
            let end = (state.offset + PAGE_SIZE).min(catalog.items.len());
            panel = panel.child(self.hint(format!(
                "{} icons · {} shown",
                catalog.items.len(),
                end - state.offset
            )));
            for (i, item) in catalog
                .items
                .iter()
                .enumerate()
                .skip(state.offset)
                .take(PAGE_SIZE)
            {
                panel = panel.child(button(
                    ("personal-icon", i).into(),
                    format!("{} · {}", item.name(), item.category()),
                    Action::Preview(i),
                    permitted,
                ));
            }
            panel = panel.child(
                row()
                    .child(button(
                        "personal-prev".into(),
                        "Previous".into(),
                        Action::Page(state.offset.saturating_sub(PAGE_SIZE)),
                        state.offset > 0,
                    ))
                    .child(button(
                        "personal-next".into(),
                        "Next".into(),
                        Action::Page(end),
                        end < catalog.items.len(),
                    )),
            );
        }
        panel
    }
}
