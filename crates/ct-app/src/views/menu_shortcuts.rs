use std::collections::HashSet;

use crate::theme::ui_px as px;
use ct_core::shortcuts::{find_shortcut_conflicts, shortcut_entries};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::menu_view::MenuView;

pub(crate) fn render_shortcuts_section(
    view: &MenuView,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let draft_shortcuts = view.collect_shortcuts_from_inputs(cx);
    let conflicts = find_shortcut_conflicts(&draft_shortcuts);
    let conflicting_labels: HashSet<&str> = conflicts
        .iter()
        .flat_map(|(a, b, _)| [a.as_str(), b.as_str()])
        .collect();
    let entries = shortcut_entries(&draft_shortcuts);

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("Format: Ctrl+Shift+T, Alt+1, Ctrl+= (applies live on Save)."),
        )
        .child(
            div()
                .id("shortcuts-reset-btn")
                .px(px(SPACE_MD))
                .py(px(4.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_overlay)
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover).border_color(theme.border_focused))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.reset_shortcuts_to_default(cx)),
                )
                .child("Reset Defaults"),
        );

    let mut body = div().flex().flex_col().gap(px(SPACE_SM)).p(px(SPACE_LG));

    if !conflicts.is_empty() {
        let mut banner = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .p(px(SPACE_MD))
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.status_error)
            .bg(theme.bg_overlay)
            .text_size(px(FONT_SIZE_SMALL))
            .text_color(theme.status_error);
        for (a, b, combo) in &conflicts {
            banner = banner.child(format!("Conflict: '{a}' and '{b}' both bound to {combo}"));
        }
        body = body.child(banner);
    }

    for (entry, (_, field)) in entries.iter().zip(view.shortcut_fields.iter()) {
        let has_conflict = conflicting_labels.contains(entry.label);
        body = body.child(render_shortcut_row(
            entry.label,
            field.clone(),
            has_conflict,
            theme,
        ));
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(header)
        .child(
            div()
                .id("menu-shortcuts-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
}

fn render_shortcut_row(
    label: &'static str,
    field: impl IntoElement,
    has_conflict: bool,
    theme: &ThemeTokens,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(SPACE_MD))
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if has_conflict {
            theme.status_error
        } else {
            theme.border_subtle
        })
        .bg(theme.bg_pane_header)
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .text_color(if has_conflict {
                    theme.status_error
                } else {
                    theme.text_primary
                })
                .child(label),
        )
        .child(div().w(px(220.0)).child(field))
}
