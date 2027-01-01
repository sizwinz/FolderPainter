use super::*;

pub(super) fn paint_disabled_reason(
    interrupted: bool,
    browse_ready: bool,
    showing_before: bool,
    organizing: bool,
    pack_review: bool,
    preview_ready: bool,
    busy: bool,
) -> Option<&'static str> {
    if interrupted {
        Some("Review interrupted changes in History before painting.")
    } else if !browse_ready {
        Some("Select an icon first to paint.")
    } else if showing_before {
        Some("Switch back to Preview to paint.")
    } else if organizing {
        Some("Click Done organizing to paint folders.")
    } else if pack_review {
        Some("Finish or cancel the pack review to paint folders.")
    } else if !preview_ready {
        Some("Finish loading the preview or exit placement editing to paint.")
    } else if busy {
        Some("Wait for the current operation to finish.")
    } else {
        None
    }
}

impl Studio {
    pub(super) fn has_interrupted_ops(&self) -> bool {
        self.history
            .as_ref()
            .is_some_and(|h| !h.interrupted_operations.is_empty())
    }

    pub(super) fn paint_disabled_tip(&self) -> Option<&'static str> {
        paint_disabled_reason(
            self.has_interrupted_ops(),
            self.browse_selection_ready(),
            self.showing_before,
            self.page == Page::Library && self.library_admin.management_active(),
            self.page == Page::Packs && !self.pack_hub.overview(),
            self.preview_ready(),
            self.busy.is_some(),
        )
    }

    pub(super) fn rail(&self, width: f32, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let nav_item =
            |id: &'static str, title: &'static str, page: Page, icon: Glyph, on: bool| {
                let target_page = if page == Page::Packs {
                    Page::Community
                } else {
                    page
                };
                self.action(
                    cx,
                    id,
                    self.tr(title),
                    Cmd::Go(target_page),
                    self.bridge.is_some() || matches!(page, Page::Colors | Page::Create),
                )
                .w_full()
                .h(px(38.))
                .px(px(11.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(10.))
                .when(on, |e| e.bg(rgb(t.soft)).border_color(rgb(t.edge)))
                .aria_selected(on)
                .child(glyph(icon, if on { t.accent } else { t.dim }, 18.))
                .child(
                    label(self.tr(title))
                        .text_size(px(13.5))
                        .font_weight(if on {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if on { t.ink } else { t.dim }))
                        .truncate(),
                )
            };
        column()
            .w(px(width))
            .h_full()
            .flex_none()
            .p(px(12.))
            .gap(px(4.))
            .bg(rgb(t.panel))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(t.edge))
            .child(
                row()
                    .px(px(6.))
                    .py(px(6.))
                    .gap(px(10.))
                    .child(img(self.logo.clone()).size(px(28.)).flex_none())
                    .child(
                        label("FolderPainter")
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate(),
                    ),
            )
            .child(self.divider().my(px(6.)))
            .child(nav_item(
                "nav-colors",
                Page::Colors.name(),
                Page::Colors,
                Glyph::Paint,
                self.page == Page::Colors,
            ))
            .child(nav_item(
                "nav-create",
                Page::Create.name(),
                Page::Create,
                Glyph::Create,
                self.page == Page::Create,
            ))
            .child(nav_item(
                "nav-library",
                Page::Library.name(),
                Page::Library,
                Glyph::Library,
                self.page == Page::Library,
            ))
            .child(nav_item(
                "nav-packs",
                Page::Packs.name(),
                Page::Packs,
                Glyph::Packs,
                matches!(self.page, Page::Packs | Page::Community | Page::Gallery),
            ))
            .child(div().flex_1())
            .child(self.divider().my(px(6.)))
            .child(nav_item(
                "nav-history",
                Page::History.name(),
                Page::History,
                Glyph::History,
                self.page == Page::History,
            ))
            .child(nav_item(
                "nav-settings",
                Page::Settings.name(),
                Page::Settings,
                Glyph::Settings,
                self.page == Page::Settings,
            ))
    }

    fn target_name(&self) -> String {
        self.target
            .as_ref()
            .map_or_else(|| self.tr("No folder selected").to_owned(), Target::name)
    }

    fn tabs(&self, cx: &Context<Self>, compact: bool) -> Div {
        let t = self.theme;
        let pages = [
            (Page::Colors, Glyph::Paint),
            (Page::Create, Glyph::Create),
            (Page::Library, Glyph::Library),
            (Page::Packs, Glyph::Packs),
        ];
        self.segmented()
            .when(compact, |el| el.flex_wrap())
            .when(!compact, |el| el.flex_none())
            .children(pages.map(|(page, icon)| {
                let selected = page == self.page
                    || (page == Page::Packs
                        && matches!(self.page, Page::Community | Page::Gallery));
                self.action(
                    cx,
                    page.name(),
                    self.tr(page.name()),
                    Cmd::Go(if page == Page::Packs {
                        Page::Community
                    } else {
                        page
                    }),
                    self.bridge.is_some() || matches!(page, Page::Colors | Page::Create),
                )
                .role(Role::Tab)
                .aria_selected(selected)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .flex_none()
                .px(px(if compact { 8. } else { 10. }))
                .h(px(33.))
                .rounded(px(8.))
                .when(selected, |el| {
                    el.bg(rgb(if t.dark { 0x353b3a } else { 0xffffff }))
                })
                .when(!compact, |el| {
                    el.child(glyph(icon, if selected { t.ink } else { t.dim }, 16.))
                })
                .text_color(rgb(if selected { t.ink } else { t.dim }))
                .text_size(px(13.))
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .child(self.tr(page.name()))
            }))
    }

    fn primary_action(&self, cx: &Context<Self>) -> Stateful<Div> {
        if self.page == Page::Packs && !self.pack_hub.overview() {
            return self.button(
                cx,
                "cancel-pack-toolbar",
                self.tr("Back to Packs"),
                Cmd::BackPacks,
                Style::Normal,
                true,
            );
        }
        if matches!(self.page, Page::Settings | Page::History) {
            return self.button(
                cx,
                "open-studio",
                self.tr("Back to Colors"),
                Cmd::Go(Page::Colors),
                Style::Normal,
                true,
            );
        }
        if let Some(target) = &self.target {
            let name = if target.folders > 1 {
                i18n::format_translation(
                    self.language(),
                    "Folders to review: {count}",
                    &[("count", &target.folders.to_string())],
                )
            } else {
                self.tr("Review & paint").into()
            };
            let enabled = self.can_change() && self.preview_ready() && !self.showing_before;
            let disabled_tip = self.paint_disabled_tip();
            self.button(cx, "paint", name, Cmd::Paint, Style::Primary, enabled)
                .when_some(disabled_tip, |b, tip| {
                    b.tooltip(super::symbols_grid::caption(tip.into(), self.theme))
                })
                .aria_keyshortcuts("Control+Enter")
        } else {
            self.button(
                cx,
                "choose",
                self.tr("Choose Folder"),
                Cmd::Pick(Pick::Destination),
                Style::Primary,
                self.bridge.is_some(),
            )
            .aria_keyshortcuts("Control+O")
        }
    }

    pub(super) fn toolbar(&self, cx: &Context<Self>, width: f32, compact: bool) -> Div {
        let t = self.theme;
        if compact {
            return row()
                .flex_none()
                .justify_between()
                .px(px(9.))
                .py(px(8.))
                .child(self.tabs(cx, true))
                .child(
                    row()
                        .gap(px(4.))
                        .child(
                            self.icon_button(
                                cx,
                                "history",
                                self.tr("History"),
                                Glyph::History,
                                Cmd::Go(Page::History),
                                self.bridge.is_some(),
                            )
                            .when(self.page == Page::History, |e| e.bg(rgb(t.soft))),
                        )
                        .child(
                            self.icon_button(
                                cx,
                                "settings",
                                self.tr("Settings"),
                                Glyph::Settings,
                                Cmd::Go(Page::Settings),
                                self.bridge.is_some(),
                            )
                            .when(self.page == Page::Settings, |e| e.bg(rgb(t.soft))),
                        ),
                );
        }
        let target_status = self
            .target
            .as_ref()
            .map_or_else(|| self.tr("Preview only").to_owned(), |t| t.scope());
        let destination = self
            .action(
                cx,
                "target",
                self.tr("Change Folder"),
                Cmd::Pick(Pick::Destination),
                self.bridge.is_some(),
            )
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(5.))
            .min_w_0()
            .h(px(45.))
            .child(
                column()
                    .gap(px(0.))
                    .min_w_0()
                    .child(
                        label(self.target_name())
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(if self.target.is_some() {
                                t.accent
                            } else {
                                t.dim
                            }))
                            .child(self.hint(target_status).text_size(px(12.)).truncate()),
                    ),
            )
            .child(glyph(Glyph::Chevron, t.dim, 15.));
        row()
            .flex_none()
            .px(px(16.))
            .py(px(13.))
            .justify_between()
            .child(row().flex_1().child(destination))
            .child(self.tabs(cx, width < 1030.))
            .child(row().flex_1().justify_end().child(self.primary_action(cx)))
    }

    fn comparison(&self, cx: &Context<Self>) -> Div {
        self.segmented()
            .flex_none()
            .children(
                [(true, "Before"), (false, "Preview")].map(|(before, label)| {
                    let selected = before == self.showing_before;
                    self.button(
                        cx,
                        label,
                        self.tr(label),
                        Cmd::Compare(before),
                        if selected {
                            Style::Active
                        } else {
                            Style::Ghost
                        },
                        true,
                    )
                    .aria_selected(selected)
                    .h(px(28.))
                    .px(px(13.))
                }),
            )
    }

    fn hero_image(&self, side: f32, cx: &Context<Self>, controls: bool) -> Div {
        let image = if !self.browse_selection_ready() {
            None
        } else if self.showing_before {
            Some(self.before_image().clone())
        } else {
            self.preview.clone()
        };
        let dark = self.theme.dark;
        let show_checker = controls && self.page == Page::Create && !self.design.show_base;
        div()
            .relative()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .when(show_checker, |e| {
                e.bg(rgb(if dark { 0x0d1116 } else { 0xf6f8fc }))
                    .border_1()
                    .border_color(rgb(self.theme.edge))
                    .rounded(px(14.))
            })
            .when(show_checker, |e| {
                e.child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, w, _| {
                            let step = 10_f32;
                            let a = if dark { 0x1a2120 } else { 0xe9eeec };
                            let c = if dark { 0x111616 } else { 0xfafcfb };
                            let cols = (f32::from(b.size.width) / step).ceil() as usize;
                            let rows = (f32::from(b.size.height) / step).ceil() as usize;
                            for r in 0..rows {
                                for col in 0..cols {
                                    let shade = if (r + col) % 2 == 0 { a } else { c };
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(
                                                b.origin.x + px(col as f32 * step),
                                                b.origin.y + px(r as f32 * step),
                                            ),
                                            size(px(step), px(step)),
                                        ),
                                        rgb(shade),
                                    ));
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .when_some(image.clone(), |el, p| el.child(img(p).size_full()))
            .when(
                controls
                    && self.guidable_canvas()
                    && (self.active_guide(cx).is_some() || !self.stickers().is_empty()),
                |el| el.child(self.placement_overlay(cx, side)),
            )
            .when(image.is_none(), |el| {
                el.child(self.hint(self.tr(if !self.browse_selection_ready() {
                    "Choose a folder icon"
                } else if self.preview_job.is_some() {
                    "Updating…"
                } else {
                    "Preview unavailable"
                })))
            })
    }

    fn sample_tools(&self, cx: &Context<Self>) -> Div {
        let active = self.sample.current().is_some();
        let applied = self.preview_ready()
            && self
                .preview
                .as_ref()
                .is_some_and(|p| self.sample.matches(p));
        row()
            .justify_center()
            .flex_wrap()
            .when(active, |e| {
                e.child(self.button(
                    cx,
                    "undo-sample",
                    self.tr("Undo sample"),
                    Cmd::UndoSample,
                    Style::Normal,
                    true,
                ))
            })
            .when(!applied, |e| {
                e.child(self.button(
                    cx,
                    "try-sample",
                    self.tr("Try on sample"),
                    Cmd::TrySample,
                    Style::Normal,
                    self.preview_ready() && !self.showing_before,
                ))
            })
    }

    pub(super) fn scope_switch(&self, cx: &Context<Self>, target: &Target) -> Div {
        let single = !target.recursive;
        self.segmented().children(
            [
                (
                    true,
                    if target.multiple() {
                        "Selected only"
                    } else {
                        "Just this folder"
                    },
                ),
                (false, "Include subfolders"),
            ]
            .map(|(one, name)| {
                self.button(
                    cx,
                    name,
                    self.tr(name),
                    Cmd::SetRecursive(!one),
                    if one == single {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .aria_selected(one == single)
                .flex_1()
                .h(px(29.))
                .px(px(4.))
            }),
        )
    }

    fn scope_controls(&self, cx: &Context<Self>, target: &Target) -> Div {
        let t = self.theme;
        let undo = self
            .history
            .as_ref()
            .and_then(|h| h.last_undo.as_ref())
            .filter(|e| !e.is_legacy_unrecoverable);
        column()
            .gap(px(8.))
            .flex_none()
            .when(!target.multiple(), |el| {
                el.child(
                    row()
                        .justify_between()
                        .gap(px(5.))
                        .child(
                            self.hint(target.first().display().to_string())
                                .truncate()
                                .flex_1(),
                        )
                        .child(self.button(
                            cx,
                            "manage-targets",
                            "Manage",
                            Cmd::Manage(0),
                            Style::Normal,
                            true,
                        ))
                        .child(self.icon_button(
                            cx,
                            "clear",
                            self.tr("Clear selection"),
                            Glyph::Close,
                            Cmd::ClearTarget,
                            true,
                        )),
                )
            })
            .child(self.scope_switch(cx, target))
            .child(
                row().justify_between().flex_wrap().child(
                    div()
                        .id("portable")
                        .role(Role::CheckBox)
                        .aria_label(self.tr("Copy icon into folder (permanent)"))
                        .aria_toggled(self.portable.into())
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .h(px(30.))
                        .pl(px(5.))
                        .pr(px(8.))
                        .rounded(px(6.))
                        .when(self.busy.is_none(), |el| {
                            el.focusable()
                                .tab_index(0)
                                .cursor_pointer()
                                .hover(move |style| style.bg(rgb(t.surface)))
                                .focus_visible(move |style| {
                                    style
                                        .bg(rgb(t.surface))
                                        .shadow(vec![review::modal_focus_ring(t)])
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.command(Cmd::TogglePortable, window, cx)
                                }))
                                .on_key_down(cx.listener(
                                    |this, event: &KeyDownEvent, window, cx| {
                                        if !event.is_held
                                            && !event.keystroke.modifiers.modified()
                                            && matches!(
                                                event.keystroke.key.as_str(),
                                                "enter" | "space"
                                            )
                                        {
                                            this.command(Cmd::TogglePortable, window, cx);
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                        })
                        .when(self.busy.is_some(), |el| el.opacity(0.55))
                        .child(
                            div()
                                .size(px(16.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(t.hover))
                                .when(self.portable, |e| {
                                    e.bg(rgb(t.primary)).child(glyph(
                                        Glyph::Check,
                                        t.primary_text,
                                        14.,
                                    ))
                                }),
                        )
                        .child(self.hint(self.tr("Copy icon into folder (permanent)"))),
                ),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(4.))
                    .when(target.design_json.is_some(), |e| {
                        e.child(self.button(
                            cx,
                            "edit-current",
                            "Edit current",
                            Cmd::EditCurrent,
                            Style::Normal,
                            true,
                        ))
                    })
                    .when(
                        target.current_png.is_some() || target.recursive || target.multiple(),
                        |e| {
                            e.child(self.button(
                                cx,
                                "restore",
                                self.tr("Restore Default Icon"),
                                Cmd::Restore,
                                Style::Ghost,
                                self.can_change(),
                            ))
                        },
                    )
                    .when_some(undo, |e, last| {
                        e.child(
                            self.button(
                                cx,
                                "undo",
                                self.tr("Undo"),
                                Cmd::Undo(last.id.clone()),
                                Style::Ghost,
                                self.can_change(),
                            )
                            .aria_description(last.folder_path.clone()),
                        )
                    }),
            )
            .when(!cfg!(windows), |e| {
                e.child(
                    self.hint("Painting folders requires Windows.")
                        .text_color(rgb(t.warning)),
                )
            })
    }

    pub(super) fn create_canvas_pane(&self, cx: &Context<Self>, center_w: f32, height: f32) -> Div {
        let t = self.theme;
        let canvas_side = ((height - 300.).min(center_w - 84.)).clamp(240., 400.);
        let top_bar = row()
            .flex_none()
            .w_full()
            .justify_between()
            .gap(px(10.))
            .px(px(18.))
            .py(px(12.))
            .border_b_1()
            .border_color(rgb(t.edge))
            .child(
                self.action(
                    cx,
                    "create-replace-target",
                    if self.target.is_some() {
                        "Replace folder selection"
                    } else {
                        "Choose folder"
                    },
                    Cmd::Pick(Pick::Destination),
                    self.bridge.is_some(),
                )
                .flex_1()
                .min_w_0()
                .border_0()
                .px(px(6.))
                .py(px(4.))
                .rounded(px(8.))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.))
                        .child(glyph(
                            Glyph::Folder,
                            if self.target.is_some() {
                                t.accent
                            } else {
                                t.dim
                            },
                            17.,
                        ))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(px(0.))
                                .child(label(self.target_name()).text_size(px(13.)).truncate())
                                .child(
                                    self.hint(match self.target.as_ref() {
                                        None => "Preview only · Drop folders here".to_owned(),
                                        Some(target) if target.multiple() => {
                                            "Click to replace folders".to_owned()
                                        }
                                        Some(target) => target.scope(),
                                    })
                                    .text_size(px(11.5))
                                    .truncate(),
                                ),
                        ),
                ),
            )
            .child(
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(self.icon_button(
                        cx,
                        "create-undo",
                        "Undo design edit (Ctrl+Z)",
                        Glyph::Undo,
                        Cmd::UndoDesign,
                        self.design_history.can_undo(),
                    ))
                    .child(self.icon_button(
                        cx,
                        "create-redo",
                        "Redo design edit (Ctrl+Y)",
                        Glyph::Redo,
                        Cmd::RedoDesign,
                        self.design_history.can_redo(),
                    ))
                    .child(self.comparison(cx)),
            );
        let footer = column()
            .flex_none()
            .w_full()
            .gap(px(10.))
            .px(px(18.))
            .py(px(14.))
            .border_t_1()
            .border_color(rgb(t.edge))
            .when_some(self.target.as_ref(), |el, target| {
                el.child(self.scope_controls(cx, target))
            })
            .when(self.has_interrupted_ops(), |el| {
                el.child(
                    row()
                        .justify_between()
                        .gap(px(8.))
                        .p(px(8.))
                        .rounded(px(9.))
                        .bg(rgb(t.surface))
                        .border_1()
                        .border_color(rgb(t.warning))
                        .child(
                            self.hint("Interrupted change paused painting.")
                                .text_size(px(12.))
                                .text_color(rgb(t.warning)),
                        )
                        .child(
                            self.button(
                                cx,
                                "create-review-history",
                                "Review in History",
                                Cmd::Go(Page::History),
                                Style::Normal,
                                true,
                            )
                            .h(px(28.)),
                        ),
                )
            })
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(10.))
                    .when(self.target.is_none(), |r| r.child(self.sample_tools(cx)))
                    .when(self.target.is_some(), |r| {
                        r.child(self.hint(self.choice.label()).truncate().flex_1())
                    })
                    .child(self.primary_action(cx)),
            );
        column()
            .flex_1()
            .size_full()
            .min_h_0()
            .gap(px(0.))
            .child(top_bar)
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .p(px(18.))
                    .child(self.hero_image(canvas_side, cx, true))
                    .when(
                        self.arrange_layer(cx).is_some() || self.can_undo_remove(cx),
                        |el| el.child(self.placement_help(cx)),
                    ),
            )
            .child(footer)
    }

    pub(super) fn stage(&self, cx: &Context<Self>, side: f32, narrow: bool) -> Div {
        let t = self.theme;
        let choose_art = !self.browse_selection_ready();
        let before = if self.target.as_ref().is_some_and(Target::multiple) {
            "Current icon · first folder"
        } else if self.target.is_some() {
            "Current icon"
        } else {
            self.sample
                .current()
                .map_or("Windows default", |(label, _)| label)
        };
        let title = self
            .target
            .as_ref()
            .map_or_else(|| "Preview".to_owned(), Target::name);
        let top_target = column()
            .flex_none()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(12.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.edge))
            .child(
                row()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        self.action(
                            cx,
                            "replace-target",
                            if self.target.is_some() {
                                "Replace folder selection"
                            } else {
                                "Choose folder"
                            },
                            Cmd::Pick(Pick::Destination),
                            self.bridge.is_some(),
                        )
                        .flex_1()
                        .min_w_0()
                        .border_0()
                        .px(px(4.))
                        .py(px(2.))
                        .rounded(px(8.))
                        .tooltip(super::symbols_grid::caption(
                            if self.target.is_some() {
                                "Click to replace folder(s)"
                            } else {
                                "Choose folder(s) to paint"
                            }
                            .into(),
                            t,
                        ))
                        .child(
                            row()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    column()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(1.))
                                        .child(
                                            label(self.target_name()).text_size(px(13.)).truncate(),
                                        )
                                        .child(
                                            self.hint(match self.target.as_ref() {
                                                None => "Click to choose folder(s)".to_owned(),
                                                Some(t) if t.multiple() => {
                                                    "Click to replace folders".to_owned()
                                                }
                                                Some(t) => t.scope(),
                                            })
                                            .text_size(px(11.5))
                                            .truncate(),
                                        ),
                                )
                                .when(self.target.is_some(), |el| {
                                    el.child(glyph(Glyph::ChevronDown, t.dim, 14.).flex_none())
                                }),
                        ),
                    )
                    .when(self.target.is_some(), |el| {
                        el.child(
                            self.icon_button(
                                cx,
                                "add-target",
                                self.tr("Add folders"),
                                Glyph::Add,
                                Cmd::Pick(Pick::AddDestinations),
                                self.bridge.is_some(),
                            )
                            .tooltip(super::symbols_grid::caption("Add folders".into(), t)),
                        )
                    }),
            );
        let mut scene = column()
            .gap(px(0.))
            .size_full()
            .items_center()
            .justify_center()
            .when(!choose_art, |scene| scene.child(self.comparison(cx)))
            .child(self.hero_image(side, cx, true))
            .when(
                self.arrange_layer(cx).is_some() || self.can_undo_remove(cx),
                |el| el.child(self.placement_help(cx)),
            )
            .child(
                heading(title)
                    .text_size(px(if narrow { 21. } else { 28. }))
                    .line_height(px(if narrow { 28. } else { 36. }))
                    .w_full()
                    .text_center()
                    .truncate(),
            )
            .child(
                self.hint(if choose_art {
                    "Preview of the selected artwork"
                } else if self.showing_before {
                    before
                } else {
                    self.choice.label()
                })
                .mt(px(4.))
                .w_full()
                .text_center()
                .truncate(),
            );
        if self.target.is_none() && !choose_art {
            scene = scene.child(div().mt(px(14.)).child(self.sample_tools(cx)));
        }
        let mut area = column()
            .gap(px(12.))
            .flex_1()
            .h_full()
            .min_h_0()
            .p(px(14.))
            .bg(rgb(t.panel))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(t.edge))
            .child(top_target)
            .child(scene.flex_1().min_h_0());
        if let Some(target) = &self.target {
            area = area.child(self.scope_controls(cx, target));
        } else {
            area = area.child(
                self.hint("Drop one or more folders here when you’re ready.")
                    .text_size(px(12.))
                    .text_center()
                    .flex_none(),
            );
        }
        if self.has_interrupted_ops() {
            area = area.child(
                row()
                    .flex_none()
                    .justify_between()
                    .gap(px(6.))
                    .p(px(8.))
                    .rounded(px(9.))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.warning))
                    .child(
                        self.hint("Interrupted change paused painting.")
                            .text_size(px(11.5))
                            .text_color(rgb(t.warning))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(
                        self.button(
                            cx,
                            "stage-review-history",
                            "Review in History",
                            Cmd::Go(Page::History),
                            Style::Normal,
                            true,
                        )
                        .h(px(28.)),
                    ),
            );
        }
        area.child(self.primary_action(cx).w_full())
    }

    fn compact_gallery_stage(&self, cx: &Context<Self>) -> Div {
        let selected = self.browse_selection_ready().then(|| self.choice.label());
        row()
            .flex_none()
            .justify_between()
            .py(px(4.))
            .px(px(17.))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .when_some(selected.and(self.preview.as_ref()), |el, image| {
                        el.child(img(image.clone()).size(px(51.)))
                    })
                    .child(
                        column()
                            .gap(px(1.))
                            .flex_1()
                            .min_w_0()
                            .child(label(self.target_name()).truncate())
                            .child(
                                self.hint(selected.unwrap_or("Choose artwork to preview"))
                                    .truncate(),
                            ),
                    ),
            )
            .child(self.primary_action(cx))
    }
    // Leave room for real results at our 540×430 minimum. The full target
    // scope and sample controls remain available without displacing the grid.
    pub(super) fn short_grid_preview(&self, cx: &Context<Self>) -> Div {
        let mut header = row().flex_none().px(px(14.)).gap(px(8.));
        if let Some(pic) = &self.preview {
            header = header.child(img(pic.clone()).size(px(36.)).flex_none());
        }
        let details = self.compact_grid_details;
        let t = self.theme;
        column()
            .flex_none()
            .gap(px(4.))
            .child(
                header
                    .child(label(self.target_name()).flex_1().min_w_0().truncate())
                    .child(
                        self.button(
                            cx,
                            "grid-preview-details",
                            self.tr("Details"),
                            Cmd::ToggleGridDetails,
                            if details { Style::Active } else { Style::Ghost },
                            true,
                        )
                        .aria_selected(details)
                        .child(glyph(Glyph::Chevron, t.dim, 12.)),
                    )
                    .child(self.primary_action(cx)),
            )
            .when(details, |el| {
                let controls = if let Some(target) = &self.target {
                    self.scope_controls(cx, target)
                } else {
                    self.sample_tools(cx)
                };
                el.child(grid_scrollbar::capped_viewport(
                    div()
                        .id("short-grid-preview-details")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.ui_scrolls.short_details)
                        .pl(px(14.))
                        .child(controls),
                    self.ui_scrolls.short_details.clone(),
                    "short-details-scrollbar",
                    px(74.).into(),
                    t,
                ))
            })
    }

    pub(super) fn compact_stage(&self, cx: &Context<Self>) -> Div {
        if matches!(self.page, Page::Gallery | Page::Community) {
            return self.compact_gallery_stage(cx);
        }
        let t = self.theme;
        let mut banner = column()
            .flex_none()
            .gap(px(3.))
            .px(px(16.))
            .pb(px(10.))
            .child(
                row()
                    .gap(px(12.))
                    .child(img(self.before_image().clone()).size(px(38.)).flex_none())
                    .child(glyph(Glyph::Arrow, t.dim, 15.))
                    .child(self.hero_image(78., cx, false))
                    .child(
                        column()
                            .flex_1()
                            .gap(px(1.))
                            .child(label(self.target_name()).truncate())
                            .child(self.hint(self.choice.label()).truncate()),
                    )
                    .child(self.primary_action(cx)),
            );
        if self.page == Page::Create
            && (self.arrange_layer(cx).is_some()
                || !self.stickers().is_empty()
                || self.can_undo_remove(cx))
        {
            banner = banner.child(
                row().justify_end().child(
                    self.button(
                        cx,
                        "large-canvas",
                        if self.large_canvas {
                            "Close large preview"
                        } else {
                            "Arrange on preview"
                        },
                        Cmd::ToggleLargeCanvas,
                        Style::Normal,
                        true,
                    )
                    .aria_selected(self.large_canvas),
                ),
            );
            if self.large_canvas {
                banner = banner.child(
                    column()
                        .gap(px(8.))
                        .items_center()
                        .child(self.hero_image(204., cx, true))
                        .child(self.placement_help(cx)),
                );
            }
        }
        if let Some(target) = &self.target {
            banner = banner.child(self.scope_controls(cx, target));
        } else {
            banner = banner.child(
                row()
                    .justify_between()
                    .child(self.hint(self.tr("Preview only")))
                    .child(self.sample_tools(cx)),
            );
        }
        banner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_disabled_reason_prioritizes_interrupted_ops_and_missing_selection() {
        assert_eq!(
            paint_disabled_reason(true, false, true, true, true, false, true),
            Some("Review interrupted changes in History before painting.")
        );
        assert_eq!(
            paint_disabled_reason(false, false, false, false, false, true, false),
            Some("Select an icon first to paint.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, true, false, false, true, false),
            Some("Switch back to Preview to paint.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, false, true, false, true, false),
            Some("Click Done organizing to paint folders.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, false, false, true, true, false),
            Some("Finish or cancel the pack review to paint folders.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, false, false, false, false, false),
            Some("Finish loading the preview or exit placement editing to paint.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, false, false, false, true, true),
            Some("Wait for the current operation to finish.")
        );
        assert_eq!(
            paint_disabled_reason(false, true, false, false, false, true, false),
            None
        );
    }
}
