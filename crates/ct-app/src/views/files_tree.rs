use crate::theme::ui_px as px;
use ct_core::views::files::FileEntry;
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*,
};

use crate::theme::{
    FILES_SIDEBAR_MIN, FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS,
    SPLITTER_HIT_SIZE, SPLITTER_VISIBLE_SIZE, ThemeTokens,
};
use crate::views::files_view::FilesView;

pub(crate) fn render_files_sidebar(
    view: &FilesView,
    rows: Vec<(FileEntry, usize, bool)>,
    cx: &mut Context<FilesView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let root_name = view
        .workspace_root
        .rsplit('/')
        .find(|p| !p.is_empty())
        .unwrap_or(&view.workspace_root)
        .to_ascii_uppercase();

    let mut tree_list = div()
        .id("files-tree-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(px(SPACE_XS));

    for (idx, (entry, depth, is_expanded)) in rows.into_iter().enumerate() {
        let is_selected = view.selected_path.as_deref() == Some(entry.path.as_str());
        let glyph = if entry.is_dir {
            if is_expanded { "▾ " } else { "▸ " }
        } else {
            "  "
        };
        let cloned = entry.clone();
        tree_list = tree_list.child(
            div()
                .id(SharedString::from(format!("ftree-{idx}")))
                .flex()
                .items_center()
                .pl(px(SPACE_SM + (depth as f32) * 14.0))
                .pr(px(SPACE_SM))
                .py(px(3.0))
                .cursor_pointer()
                .text_size(px(FONT_SIZE_SMALL))
                .bg(if is_selected {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .text_color(if entry.is_dir {
                    theme.accent_cyan
                } else if is_selected {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if cloned.is_dir {
                            this.toggle_dir(cloned.path.clone(), cx);
                        } else {
                            this.open_file(cloned.clone(), cx);
                        }
                    }),
                )
                .child(format!("{glyph}{}", entry.name)),
        );
    }

    div()
        .flex()
        .flex_col()
        .w(px(view.sidebar_width))
        .min_w(px(FILES_SIDEBAR_MIN))
        .h_full()
        .flex_shrink_0()
        .bg(theme.bg_pane_header)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_cyan)
                        .child(root_name),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_XS))
                        .child(files_toolbar_btn(
                            "files-hidden-btn",
                            if view.show_hidden { ".*" } else { "no .*" },
                            view.show_hidden,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.show_hidden = !this.show_hidden;
                                this.dir_cache.clear();
                                this.refresh_root(cx);
                            }),
                        ))
                        .child(files_toolbar_btn(
                            "files-collapse-btn",
                            "⊟",
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.expanded_dirs.clear();
                                cx.notify();
                            }),
                        ))
                        .child(files_toolbar_btn(
                            "files-refresh-btn",
                            "↻",
                            false,
                            theme,
                            cx.listener(|this, _, _, cx| {
                                this.dir_cache.clear();
                                this.refresh_root(cx);
                            }),
                        )),
                ),
        )
        .child(div().p(px(SPACE_SM)).child(view.search_input.clone()))
        .child(tree_list)
}

pub(crate) fn render_files_splitter(
    theme: &ThemeTokens,
    cx: &mut Context<FilesView>,
) -> impl IntoElement {
    div()
        .id("files-sidebar-splitter")
        .w(px(SPLITTER_HIT_SIZE))
        .mx(px(-(SPLITTER_HIT_SIZE - SPLITTER_VISIBLE_SIZE) / 2.0))
        .h_full()
        .flex()
        .justify_center()
        .flex_shrink_0()
        .cursor(gpui::CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, _| {
                this.drag_start_x = Some(f32::from(ev.position.x));
            }),
        )
        .child(
            div()
                .w(px(SPLITTER_VISIBLE_SIZE))
                .h_full()
                .bg(theme.border_unfocused),
        )
}

pub(crate) fn files_toolbar_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(SPACE_SM))
        .py(px(2.0))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if active {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if active {
            theme.bg_active_surface
        } else {
            gpui::transparent_black()
        })
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(if active {
            theme.accent_cyan_bright
        } else {
            theme.text_muted
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
