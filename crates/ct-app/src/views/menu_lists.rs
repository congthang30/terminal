use crate::theme::ui_px as px;
use ct_core::config_types::WorkspaceProfileConfig;
use gpui::{Context, FontWeight, SharedString, div, prelude::*};

use crate::theme::{FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens};
use crate::views::menu_general::{action_btn, hint_text, section_label};
use crate::views::menu_view::MenuView;

pub(crate) fn render_workspaces_section(
    view: &MenuView,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let can_remove = view.draft.workspaces.len() > 1;
    let mut list = div().flex().flex_col().gap(px(SPACE_SM));
    for (idx, ws) in view.draft.workspaces.iter().enumerate() {
        let is_root =
            ws.root_path == view.draft.workspace_root && ws.name == view.draft.profile_name;
        list = list.child(render_workspace_row(
            idx, ws, is_root, can_remove, theme, cx,
        ));
    }

    let add_form = div()
        .flex()
        .flex_col()
        .gap(px(SPACE_SM))
        .p(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(section_label("Add Workspace", theme))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(div().w(px(200.0)).child(view.new_ws_name.clone()))
                .child(div().flex_1().child(view.new_ws_root.clone()))
                .child(action_btn(
                    "ws-browse-btn",
                    "Browse…",
                    theme,
                    cx.listener(|this, _, _, cx| this.browse_workspace_root(cx)),
                ))
                .child(action_btn(
                    "ws-add-btn",
                    "+ Add",
                    theme,
                    cx.listener(|this, _, _, cx| this.add_workspace_from_inputs(cx)),
                )),
        );

    div()
        .id("menu-workspaces-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(SPACE_LG))
        .gap(px(SPACE_MD))
        .child(add_form)
        .child(list)
}

fn render_workspace_row(
    idx: usize,
    ws: &WorkspaceProfileConfig,
    is_root: bool,
    can_remove: bool,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let mut actions = div().flex().items_center().gap(px(SPACE_SM));
    if !is_root {
        actions = actions.child(action_btn(
            SharedString::from(format!("ws-root-{idx}")),
            "Set Default",
            theme,
            cx.listener(move |this, _, _, cx| this.set_default_workspace(idx, cx)),
        ));
    }
    if can_remove {
        actions = actions.child(action_btn(
            SharedString::from(format!("ws-del-{idx}")),
            "Remove",
            theme,
            cx.listener(move |this, _, _, cx| this.remove_workspace(idx, cx)),
        ));
    }
    div()
        .flex()
        .items_center()
        .justify_between()
        .p(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if is_root {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(theme.bg_overlay)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_root {
                            theme.accent_cyan_bright
                        } else {
                            theme.text_primary
                        })
                        .child(if is_root {
                            format!("{} (default)", ws.name)
                        } else {
                            ws.name.clone()
                        }),
                )
                .child(hint_text(ws.root_path.clone(), theme)),
        )
        .child(actions)
}
