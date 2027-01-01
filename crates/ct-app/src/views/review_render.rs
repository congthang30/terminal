use crate::theme::ui_px as px;
use ct_core::views::review::is_file_reviewed;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG, SPACE_MD, SPACE_SM,
    SPACE_XS, ThemeTokens,
};
use crate::views::review_diff::{pill_btn, render_diff_pane};
use crate::views::review_view::{ReviewFilter, ReviewView};

pub(crate) fn render_review_view(
    view: &ReviewView,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let header = render_header(view, theme, cx);
    let sidebar = render_file_sidebar(view, theme, cx);
    let diff_pane = render_diff_pane(view, theme, cx);

    let mut root = div()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w_0()
        .min_h_0()
        .rounded(px(RADIUS_PANEL))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_window)
        .overflow_hidden()
        .child(header);

    if let Some(msg) = view.error_message.as_deref().or(view.notice.as_deref()) {
        let is_err = view.error_message.is_some();
        root = root.child(
            div()
                .px(px(SPACE_LG))
                .py(px(5.0))
                .border_b_1()
                .border_color(if is_err {
                    theme.status_error
                } else {
                    theme.border_subtle
                })
                .bg(theme.bg_overlay)
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(if is_err {
                    theme.status_error
                } else {
                    theme.status_ready
                })
                .child(msg.to_string()),
        );
    }

    root.child(
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(sidebar)
            .child(diff_pane),
    )
}

fn render_header(
    view: &ReviewView,
    theme: &ThemeTokens,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement + use<> {
    let total = view.snapshot.files.len();
    let reviewed = view
        .snapshot
        .files
        .iter()
        .filter(|f| is_file_reviewed(f, &view.marks))
        .count();
    let branch_label = if view.snapshot.is_repo {
        format!("{} · {reviewed}/{total} reviewed", view.snapshot.branch)
    } else {
        "Not a git repository".to_string()
    };

    let mut ws_pills = div().flex().items_center().gap(px(4.0));
    for (idx, ws) in view.workspaces.iter().take(4).enumerate() {
        let active = ws.root_path == view.workspace_root;
        let name = ws.name.clone();
        let root = ws.root_path.clone();
        ws_pills = ws_pills.child(pill_btn(
            SharedString::from(format!("rev-ws-{idx}")),
            ws.name.clone(),
            active,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.set_workspace(name.clone(), root.clone(), None, cx);
            }),
        ));
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_MD))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Review"),
                )
                .child(
                    div()
                        .px(px(SPACE_SM))
                        .py(px(2.0))
                        .rounded(px(RADIUS_CONTROL))
                        .bg(theme.bg_overlay)
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.accent_cyan)
                        .child(branch_label),
                )
                .child(ws_pills),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(pill_btn(
                    "rev-filter-all",
                    "All",
                    view.filter == ReviewFilter::All,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.filter = ReviewFilter::All;
                        cx.notify();
                    }),
                ))
                .child(pill_btn(
                    "rev-filter-unrev",
                    "Unreviewed",
                    view.filter == ReviewFilter::Unreviewed,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.filter = ReviewFilter::Unreviewed;
                        cx.notify();
                    }),
                ))
                .child(pill_btn(
                    "rev-copy-summary",
                    "Copy Summary",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.copy_summary(cx)),
                ))
                .child(pill_btn(
                    "rev-refresh",
                    "Refresh",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.refresh(cx)),
                )),
        )
}

fn render_file_sidebar(
    view: &ReviewView,
    theme: &ThemeTokens,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement + use<> {
    let files = view.visible_files();
    let mut list = div().flex().flex_col().gap(px(SPACE_XS)).p(px(SPACE_SM));
    if files.is_empty() {
        list = list.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(if view.is_loading {
                    "Scanning uncommitted changes…"
                } else {
                    "No matching uncommitted files."
                }),
        );
    }
    for (idx, file) in files.into_iter().enumerate() {
        let selected = view.selected_path.as_deref() == Some(file.path.as_str());
        let done = is_file_reviewed(file, &view.marks);
        let path = file.path.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("rev-file-{idx}")))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(SPACE_SM))
                .px(px(SPACE_SM))
                .py(px(6.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if selected {
                    theme.border_focused
                } else {
                    theme.border_subtle
                })
                .bg(if selected {
                    theme.bg_active_surface
                } else {
                    theme.bg_overlay
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_path = Some(path.clone());
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if done {
                                    theme.status_ready
                                } else {
                                    theme.status_busy
                                })
                                .child(if done { "✓" } else { "•" }),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .text_color(theme.text_primary)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(file.path.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_muted)
                        .child(file.status_code.clone()),
                ),
        );
    }

    div()
        .id("review-files-scroll")
        .w(px(300.0))
        .min_w(px(240.0))
        .h_full()
        .border_r_1()
        .border_color(theme.border_subtle)
        .overflow_y_scroll()
        .child(list)
}
