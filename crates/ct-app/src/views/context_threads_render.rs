use crate::theme::ui_px as px;
use ct_core::context::EntryKind;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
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
                    cx.listener(move |this, _, _, cx| this.select_thread(tid.clone(), cx)),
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
                    "ctx-rename-thread",
                    "Rename",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rename_selected_thread_from_input(cx)),
                ))
                .child(ctx_btn(
                    "ctx-default-thread",
                    "Set Default",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.set_selected_thread_default(cx)),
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

pub(crate) fn render_manual_share_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut kinds = div().flex().flex_wrap().gap(px(SPACE_XS));
    for kind in EntryKind::all() {
        let k = *kind;
        kinds = kinds.child(ctx_btn(
            format!("ctx-share-kind-{}", k.as_str()),
            k.as_str(),
            view.share_kind == k,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.share_kind = k;
                cx.notify();
            }),
        ));
    }

    div()
        .id("ctx-manual-share-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(format!(
                    "Share with thread · {}",
                    view.selected_thread_title()
                        .unwrap_or_else(|| "None selected".into())
                )),
        )
        .child(kinds)
        .child(view.share_title_input.clone())
        .child(view.share_body_input.clone())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ctx_btn(
                    "ctx-share-pull",
                    "Use selected terminal text",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.pull_selection_into_share(cx)),
                ))
                .child(ctx_btn(
                    "ctx-share-confirm",
                    "Share with thread",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.submit_manual_share(cx)),
                )),
        )
}
