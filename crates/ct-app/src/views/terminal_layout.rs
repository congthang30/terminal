use crate::theme::ui_px as px;
use ct_core::layout::{LayoutPlan, LayoutPreset};
use gpui::{
    Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div,
    prelude::*, relative,
};

use crate::theme::{
    FONT_SIZE_PROFILE, RADIUS_CONTROL, SPLITTER_HIT_SIZE, SPLITTER_VISIBLE_SIZE, TABBAR_BTN_SIZE,
    ThemeTokens,
};
use crate::views::terminal_group::render_group_at;
use crate::views::terminal_view::{TermDrag, TerminalView};

pub(crate) fn render_terminal_layout_body(
    view: &TerminalView,
    plan: &LayoutPlan,
    cx: &mut Context<TerminalView>,
) -> gpui::AnyElement {
    match plan.preset {
        LayoutPreset::Single => {
            let idx = plan.visible_indices.first().copied().unwrap_or(0);
            div()
                .flex_1()
                .size_full()
                .child(render_group_at(view, idx, cx))
                .into_any_element()
        }
        LayoutPreset::Columns => render_columns(view, plan, cx),
        LayoutPreset::Grid2x2 => render_grid(view, plan, cx),
        LayoutPreset::MainStack => render_main_stack(view, plan, cx),
    }
}

fn render_columns(
    view: &TerminalView,
    plan: &LayoutPlan,
    cx: &mut Context<TerminalView>,
) -> gpui::AnyElement {
    let mut row = div().flex().flex_1().size_full().min_w_0().min_h_0();
    for (pos, &idx) in plan.visible_indices.iter().enumerate() {
        let ratio = plan.ratios.get(pos).copied().unwrap_or(100.0) as f32 / 100.0;
        row = row.child(
            div()
                .w(relative(ratio))
                .h_full()
                .min_w_0()
                .child(render_group_at(view, idx, cx)),
        );
        if pos + 1 < plan.visible_indices.len() {
            let is_active = view.focused_group_id.as_deref()
                == view.groups.get(idx).map(|g| g.id.as_str())
                || view.focused_group_id.as_deref()
                    == view.groups.get(idx + 1).map(|g| g.id.as_str());
            row = row.child(render_splitter(
                view,
                format!("term-col-split-{pos}"),
                TermDrag::ColumnSplitter {
                    left_idx: pos,
                    start_x: 0.0,
                },
                is_active,
                cx,
            ));
        }
    }
    row.into_any_element()
}

fn render_grid(
    view: &TerminalView,
    plan: &LayoutPlan,
    cx: &mut Context<TerminalView>,
) -> gpui::AnyElement {
    let mut col = div().flex().flex_col().flex_1().size_full().gap(px(1.0));
    for chunk in plan.visible_indices.chunks(2) {
        let mut row = div().flex().flex_1().w_full().min_h_0().gap(px(1.0));
        for &idx in chunk {
            row = row.child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(render_group_at(view, idx, cx)),
            );
        }
        col = col.child(row);
    }
    col.into_any_element()
}

fn render_main_stack(
    view: &TerminalView,
    plan: &LayoutPlan,
    cx: &mut Context<TerminalView>,
) -> gpui::AnyElement {
    let main_frac = plan.main_ratio as f32 / 100.0;
    let stack_frac = (1.0 - main_frac).max(0.1);
    let mut stack_col = div()
        .flex()
        .flex_col()
        .w(relative(stack_frac))
        .h_full()
        .min_w_0()
        .gap(px(1.0));
    for &idx in plan.visible_indices.iter().skip(1) {
        stack_col = stack_col.child(
            div()
                .flex_1()
                .w_full()
                .min_h_0()
                .child(render_group_at(view, idx, cx)),
        );
    }
    div()
        .flex()
        .flex_1()
        .size_full()
        .min_w_0()
        .min_h_0()
        .child(
            div()
                .w(relative(main_frac))
                .h_full()
                .min_w_0()
                .child(render_group_at(view, 0, cx)),
        )
        .child(render_splitter(
            view,
            "term-main-split".to_string(),
            TermDrag::MainStackSplitter { start_x: 0.0 },
            true,
            cx,
        ))
        .child(stack_col)
        .into_any_element()
}

fn render_splitter(
    view: &TerminalView,
    id: String,
    drag: TermDrag,
    is_active: bool,
    cx: &mut Context<TerminalView>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .relative()
        .w(px(SPLITTER_HIT_SIZE))
        .mx(px(-(SPLITTER_HIT_SIZE - SPLITTER_VISIBLE_SIZE) / 2.0))
        .h_full()
        .flex()
        .justify_center()
        .flex_shrink_0()
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.begin_splitter_drag(drag, f32::from(ev.position.x));
            }),
        )
        .child(
            div()
                .w(px(SPLITTER_VISIBLE_SIZE))
                .h_full()
                .bg(if is_active {
                    view.theme.border_focused
                } else {
                    view.theme.border_unfocused
                }),
        )
}

pub(crate) fn group_action_btn(
    id: String,
    glyph: &'static str,
    color: gpui::Hsla,
    is_danger: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let hover_text = if is_danger {
        theme.status_error
    } else {
        theme.accent_cyan_bright
    };
    let hover_border = if is_danger {
        theme.status_error
    } else {
        theme.border_focused
    };
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .w(px(TABBAR_BTN_SIZE))
        .h(px(TABBAR_BTN_SIZE))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_overlay)
        .cursor_pointer()
        .text_size(px(FONT_SIZE_PROFILE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .hover(move |s| {
            s.bg(theme.bg_hover)
                .border_color(hover_border)
                .text_color(hover_text)
        })
        .on_mouse_down(MouseButton::Left, handler)
        .child(glyph)
}

pub(crate) fn compact_tab_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Shell".to_string();
    }
    let path_candidate = if let Some((left, right)) = trimmed.split_once(':')
        && left.contains('@')
        && !left.contains(' ')
        && (right.starts_with('/') || right.starts_with('~'))
    {
        Some(right)
    } else if trimmed.starts_with('/') || trimmed.starts_with("~/") {
        Some(trimmed)
    } else {
        None
    };

    let concise = if let Some(path) = path_candidate {
        let stripped = path.trim_end_matches('/');
        if stripped.is_empty() {
            "/"
        } else if stripped == "~" {
            "~"
        } else {
            stripped.rsplit('/').next().unwrap_or(stripped)
        }
    } else {
        trimmed
    };

    const MAX_CHARS: usize = 24;
    if concise.chars().count() > MAX_CHARS {
        let mut out: String = concise.chars().take(MAX_CHARS - 1).collect();
        out.push('…');
        out
    } else {
        concise.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::compact_tab_title;

    #[test]
    fn compacts_user_host_and_absolute_path_osc_titles() {
        assert_eq!(
            compact_tab_title("congthang@fedora:/run/media/congthang/Data/Terminal"),
            "Terminal"
        );
        assert_eq!(compact_tab_title("congthang@fedora:~"), "~");
        assert_eq!(compact_tab_title("congthang@fedora:/"), "/");
        assert_eq!(compact_tab_title("/home/congthang/projects/app/"), "app");
        assert_eq!(compact_tab_title("claude"), "claude");
    }
}
