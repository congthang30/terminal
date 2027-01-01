use crate::theme::ui_px as px;
use ct_core::views::git::GitOverview;
use ct_core::views::git_parse::{GitBranchItem, GitCommitItem, GitFileChange};
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*,
};

use crate::theme::{
    FONT_SIZE_SMALL, GIT_SIDEBAR_WIDTH, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::views::git_view::{GitView, SelectedGitTarget};

pub(crate) fn render_git_sidebar(
    view: &GitView,
    overview: Option<&GitOverview>,
    cx: &mut Context<GitView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let mut sidebar = div()
        .id("git-sidebar-scroll")
        .flex()
        .flex_col()
        .w(px(GIT_SIDEBAR_WIDTH))
        .flex_shrink_0()
        .h_full()
        .overflow_y_scroll()
        .border_r_1()
        .border_color(theme.border_subtle)
        .p(px(SPACE_SM))
        .gap(px(SPACE_MD));

    if let Some(ov) = overview
        && ov.is_repo
    {
        sidebar = sidebar
            .child(section_box(
                "Staged Changes",
                ov.staged.len(),
                theme,
                render_file_rows(view, &ov.staged, false, cx),
            ))
            .child(section_box(
                "Changes",
                ov.unstaged.len(),
                theme,
                render_file_rows(view, &ov.unstaged, true, cx),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .child(div().flex_1().child(view.commit_input.clone()))
                    .child(git_small_btn(
                        "git-commit-btn".into(),
                        "Commit",
                        theme,
                        cx.listener(|t, _, _, cx| t.do_commit(cx)),
                    )),
            )
            .child(section_box(
                "Branches",
                ov.branches.len(),
                theme,
                render_branches(theme, &ov.branches, cx),
            ))
            .child(section_box(
                "Commit History",
                ov.commits.len(),
                theme,
                render_commits(view, &ov.commits, cx),
            ));
    }
    sidebar
}

fn render_file_rows(
    view: &GitView,
    items: &[GitFileChange],
    stage: bool,
    cx: &mut Context<GitView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let mut col = div().flex().flex_col().gap(px(2.0));
    for (i, item) in items.iter().enumerate() {
        let is_sel = matches!(
            &view.selected,
            Some(SelectedGitTarget::File { path, is_staged })
                if *path == item.path && *is_staged == item.is_staged
        );
        let sel_item = item.clone();
        let toggle_path = item.path.clone();
        let prefix = if stage { "u" } else { "s" };
        col = col.child(
            div()
                .id(SharedString::from(format!("git-{prefix}-{i}")))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(SPACE_XS))
                .px(px(SPACE_SM))
                .py(px(3.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(if is_sel {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .hover(|s| s.bg(theme.bg_hover))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.select_file(sel_item.clone(), cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_XS))
                        .min_w_0()
                        .text_size(px(FONT_SIZE_SMALL))
                        .child(div().text_color(theme.accent_cyan).child(item.code.clone()))
                        .child(
                            div()
                                .text_color(theme.text_primary)
                                .overflow_hidden()
                                .child(item.path.clone()),
                        ),
                )
                .child(git_small_btn(
                    SharedString::from(format!("git-act-{prefix}-{i}")),
                    if stage { "+" } else { "−" },
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_stage(toggle_path.clone(), stage, cx);
                    }),
                )),
        );
    }
    col
}

fn render_branches(
    theme: &ThemeTokens,
    branches: &[GitBranchItem],
    cx: &mut Context<GitView>,
) -> impl IntoElement {
    let mut col = div().flex().flex_col().gap(px(2.0));
    for (i, br) in branches.iter().enumerate() {
        let name = br.name.clone();
        col = col.child(
            div()
                .id(SharedString::from(format!("git-br-{i}")))
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_SM))
                .py(px(3.0))
                .rounded(px(RADIUS_CONTROL))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(if br.is_current {
                    theme.accent_cyan_bright
                } else {
                    theme.text_muted
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.do_checkout(name.clone(), cx)),
                )
                .child(format!(
                    "{} {}",
                    if br.is_current { "●" } else { "○" },
                    br.name
                ))
                .child(
                    div()
                        .text_color(theme.text_dim)
                        .child(br.short_hash.clone()),
                ),
        );
    }
    col
}

fn render_commits(
    view: &GitView,
    commits: &[GitCommitItem],
    cx: &mut Context<GitView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let mut col = div().flex().flex_col().gap(px(2.0));
    for (i, cm) in commits.iter().enumerate() {
        let is_sel =
            matches!(&view.selected, Some(SelectedGitTarget::Commit { hash }) if *hash == cm.hash);
        let cloned = cm.clone();
        col = col.child(
            div()
                .id(SharedString::from(format!("git-cm-{i}")))
                .flex()
                .flex_col()
                .px(px(SPACE_SM))
                .py(px(4.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(if is_sel {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .hover(|s| s.bg(theme.bg_hover))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.select_commit(cloned.clone(), cx)),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(FONT_SIZE_SMALL))
                        .child(
                            div()
                                .text_color(theme.accent_cyan)
                                .child(cm.short_hash.clone()),
                        )
                        .child(
                            div()
                                .text_color(theme.text_dim)
                                .child(cm.relative_date.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_primary)
                        .child(cm.subject.clone()),
                ),
        );
    }
    col
}

fn section_box(
    title: &'static str,
    count: usize,
    theme: &ThemeTokens,
    body: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.accent_cyan)
                .child(title)
                .child(div().text_color(theme.text_dim).child(count.to_string())),
        )
        .child(body)
}

pub(crate) fn git_small_btn(
    id: SharedString,
    label: &'static str,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(SPACE_SM))
        .py(px(2.0))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_subtle)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_primary)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover).border_color(theme.border_focused))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
