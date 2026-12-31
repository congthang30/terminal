use ct_core::context::EntryKind;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_threads_sidebar(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut list = div()
        .id("ctx-threads-scroll")
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll();
    for thr in &view.threads {
        let tid = thr.id.clone();
        let is_selected = view.selected_thread_id.as_ref() == Some(&thr.id);
        let is_default = view.default_thread_id.as_ref() == Some(&thr.id);
        let mut label = thr.title.clone();
        if is_default {
            label.push_str(" *");
        }
        if thr.archived {
            label.push_str(" [archived]");
        }
        list = list.child(
            div()
                .id(SharedString::from(format!("ctx-thr-{}", thr.id.as_str())))
                .px(px(SPACE_SM))
                .py(px(6.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if is_selected {
                    theme.border_focused
                } else {
                    theme.border_subtle
                })
                .bg(if is_selected {
                    theme.bg_hover
                } else {
                    theme.bg_overlay
                })
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_primary)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_thread_id = Some(tid.clone());
                        this.selected_entry = None;
                        this.next_cursor = None;
                        this.refresh_workspace_async(cx);
                    }),
                )
                .child(label),
        );
    }

    div()
        .flex()
        .flex_col()
        .w(px(235.0))
        .min_w(px(190.0))
        .min_h_0()
        .gap(px(SPACE_SM))
        .p(px(SPACE_SM))
        .border_r_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Threads (UI view != grant)"),
        )
        .child(view.new_thread_input.clone())
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_XS))
                .child(ctx_btn(
                    "ctx-create-thread",
                    "+ Thread",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.create_thread_from_input(cx)),
                ))
                .child(ctx_btn(
                    "ctx-archive-thread",
                    "Archive/Restore",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.toggle_archive_selected_thread(cx)),
                ))
                .child(ctx_btn(
                    "ctx-show-archived",
                    if view.show_archived {
                        "Hide Archived"
                    } else {
                        "Show Archived"
                    },
                    view.show_archived,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.show_archived = !this.show_archived;
                        this.refresh_workspace_async(cx);
                    }),
                )),
        )
        .child(list)
}

pub(crate) fn render_entries_column(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut kinds = div().flex().flex_wrap().gap(px(4.0));
    kinds = kinds.child(ctx_btn(
        "ctx-kind-all",
        "All",
        view.kind_filter.is_none(),
        theme,
        cx.listener(|this, _, _, cx| {
            this.kind_filter = None;
            this.next_cursor = None;
            this.refresh_workspace_async(cx);
        }),
    ));
    for kind in EntryKind::all() {
        let k = *kind;
        kinds = kinds.child(ctx_btn(
            format!("ctx-kind-{}", k.as_str()),
            k.as_str(),
            view.kind_filter == Some(k),
            theme,
            cx.listener(move |this, _, _, cx| {
                this.kind_filter = Some(k);
                this.next_cursor = None;
                this.refresh_workspace_async(cx);
            }),
        ));
    }

    let mut rows = div()
        .id("ctx-entries-scroll")
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll();
    if view.entries.is_empty() {
        rows = rows.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No shared context entries in this thread yet."),
        );
    } else {
        for item in &view.entries {
            let eref = item.entry_ref.clone();
            let selected = view
                .selected_entry
                .as_ref()
                .is_some_and(|e| e.meta.entry_ref == item.entry_ref);
            let title = item
                .title
                .clone()
                .unwrap_or_else(|| format!("{} · {}", item.kind.as_str(), item.author));
            rows = rows.child(
                div()
                    .id(SharedString::from(format!(
                        "ctx-ent-{}",
                        item.entry_ref.id.as_str()
                    )))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(if selected {
                        theme.border_focused
                    } else {
                        theme.border_subtle
                    })
                    .bg(if selected {
                        theme.bg_hover
                    } else {
                        theme.bg_overlay
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.select_entry_ref(eref.clone(), cx)),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_dim)
                            .child(format!(
                                "{} · {} · v{} · {} · {}",
                                item.kind.as_str(),
                                item.author,
                                item.entry_ref.version,
                                item.freshness.as_str(),
                                item.verification_status.as_str()
                            )),
                    ),
            );
        }
        if view.next_cursor.is_some() {
            rows = rows.child(ctx_btn(
                "ctx-load-more",
                "Load More...",
                false,
                theme,
                cx.listener(|this, _, _, cx| this.load_more_entries_async(cx)),
            ));
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(260.0))
        .min_h_0()
        .gap(px(SPACE_SM))
        .p(px(SPACE_SM))
        .border_r_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_XS))
                .child(div().flex_1().child(view.search_input.clone()))
                .child(ctx_btn(
                    "ctx-search-go",
                    "Search",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.next_cursor = None;
                        this.refresh_workspace_async(cx);
                    }),
                ))
                .child(ctx_btn(
                    "ctx-search-clear",
                    "Clear",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.search_input.update(cx, |f, cx| f.clear(cx));
                        this.kind_filter = None;
                        this.next_cursor = None;
                        this.refresh_workspace_async(cx);
                    }),
                )),
        )
        .child(kinds)
        .child(rows)
}
