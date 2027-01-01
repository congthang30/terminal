use crate::theme::ui_px as px;
use ct_core::layout::{LayoutPlan, LayoutPreset};
use gpui::{
    Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, SharedString, div, prelude::*,
    relative,
};

use crate::home_view::{ActiveDrag, HomeView, NewPaneSpec};
use crate::statusbar::compact_middle_path;
use crate::theme::{
    FONT_SIZE_PANE_HDR, FONT_SIZE_SMALL, FONT_SIZE_STATUS, SPACE_LG, SPACE_MD, SPACE_SM,
    SPLITTER_HIT_SIZE, SPLITTER_VISIBLE_SIZE,
};
use crate::views::primitives::{ButtonTone, ui_button};

pub(crate) fn render_home_layout_body(
    view: &HomeView,
    plan: &LayoutPlan,
    cx: &mut Context<HomeView>,
) -> gpui::AnyElement {
    if view.panes.is_empty() {
        return render_empty_home(view, cx);
    }
    match plan.preset {
        LayoutPreset::Single => {
            let idx = plan.visible_indices.first().copied().unwrap_or(0);
            div()
                .flex_1()
                .size_full()
                .child(view.render_tile_at(idx, cx))
                .into_any_element()
        }
        LayoutPreset::Columns => render_columns(view, plan, cx),
        LayoutPreset::Grid2x2 => render_grid(view, plan, cx),
        LayoutPreset::MainStack => render_main_stack(view, plan, cx),
    }
}

fn render_empty_home(view: &HomeView, cx: &mut Context<HomeView>) -> gpui::AnyElement {
    let theme = &view.theme;
    let ws = compact_middle_path(&view.workspace_root, 56);
    let hint = format!(
        "Start a shell below, or click + / press {} to launch an AI CLI in this workspace.",
        view.shortcuts.new_pane
    );
    div()
        .id("home-empty-state")
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(
            div()
                .text_size(px(FONT_SIZE_PANE_HDR))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("No active panes in Home"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(ws),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .text_color(theme.text_dim)
                .child(hint),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .pt(px(SPACE_SM))
                .child(ui_button(
                    "home-empty-new-shell",
                    "+ Open Shell",
                    ButtonTone::Primary,
                    false,
                    theme,
                    cx.listener(|this, _, window, cx| {
                        let cwd = Some(this.workspace_root.clone());
                        this.add_pane(
                            NewPaneSpec {
                                title: "Shell".to_string(),
                                icon: "terminal".to_string(),
                                watermark: String::new(),
                                cwd,
                                startup_cmd: None,
                            },
                            window,
                            cx,
                        );
                    }),
                )),
        )
        .into_any_element()
}

fn render_columns(
    view: &HomeView,
    plan: &LayoutPlan,
    cx: &mut Context<HomeView>,
) -> gpui::AnyElement {
    let mut row = div().flex().flex_1().size_full().min_w_0().min_h_0();
    for (pos, &idx) in plan.visible_indices.iter().enumerate() {
        let ratio = plan.ratios.get(pos).copied().unwrap_or(100.0) as f32 / 100.0;
        row = row.child(
            div()
                .w(relative(ratio))
                .h_full()
                .min_w_0()
                .child(view.render_tile_at(idx, cx)),
        );
        if pos + 1 < plan.visible_indices.len() {
            let is_active = view.focused_pane_id.as_ref() == view.panes.get(idx).map(|p| &p.id)
                || view.focused_pane_id.as_ref() == view.panes.get(idx + 1).map(|p| &p.id);
            row = row.child(render_vertical_splitter(
                view,
                format!("col-split-{pos}"),
                ActiveDrag::ColumnSplitter {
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

fn render_grid(view: &HomeView, plan: &LayoutPlan, cx: &mut Context<HomeView>) -> gpui::AnyElement {
    let mut col = div().flex().flex_col().flex_1().size_full().gap(px(1.0));
    for chunk in plan.visible_indices.chunks(2) {
        let mut row = div().flex().flex_1().w_full().min_h_0().gap(px(1.0));
        for &idx in chunk {
            row = row.child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(view.render_tile_at(idx, cx)),
            );
        }
        col = col.child(row);
    }
    col.into_any_element()
}

fn render_main_stack(
    view: &HomeView,
    plan: &LayoutPlan,
    cx: &mut Context<HomeView>,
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
                .child(view.render_tile_at(idx, cx)),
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
                .child(view.render_tile_at(0, cx)),
        )
        .child(render_vertical_splitter(
            view,
            "main-stack-split".to_string(),
            ActiveDrag::MainStackSplitter { start_x: 0.0 },
            true,
            cx,
        ))
        .child(stack_col)
        .into_any_element()
}

fn render_vertical_splitter(
    view: &HomeView,
    id: String,
    drag: ActiveDrag,
    is_active: bool,
    cx: &mut Context<HomeView>,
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
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.begin_splitter_drag(drag, f32::from(event.position.x));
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
