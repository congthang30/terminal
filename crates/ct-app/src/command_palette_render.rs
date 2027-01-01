use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use crate::theme::ui_px as px;
use gpui::{Context, Entity, FontWeight, MouseButton, SharedString, Window, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::command_palette::filter_palette_commands;
use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG, SPACE_MD, SPACE_SM,
    SPACE_XS, ThemeTokens,
};
use crate::views::text_field::InlineTextField;

pub(crate) fn build_palette_query(
    selected: &Arc<AtomicUsize>,
    scroll_reset: &Arc<AtomicBool>,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<InlineTextField> {
    let sel = Arc::clone(selected);
    let reset = Arc::clone(scroll_reset);
    cx.new(|cx| {
        InlineTextField::new(
            "command-palette-input",
            "Type a command or route…",
            theme.clone(),
            Some(Arc::new(move |_| {
                sel.store(0, Ordering::Release);
                reset.store(true, Ordering::Release);
            })),
            None,
            cx,
        )
    })
}

impl CtTerminalApp {
    pub(crate) fn handle_palette_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = self.palette_query.read(cx).value().to_string();
        let can_rail = self.can_toggle_rail(window);
        let items = filter_palette_commands(&query, can_rail, &self.config.shortcuts);
        let max_idx = items.len().saturating_sub(1);
        let current = self.palette_selected.load(Ordering::Acquire).min(max_idx);
        self.palette_selected.store(current, Ordering::Release);
        match key {
            "escape" => {
                cx.stop_propagation();
                self.close_command_palette(window, cx);
            }
            "up" => {
                cx.stop_propagation();
                let next = current.saturating_sub(1);
                self.palette_selected.store(next, Ordering::Release);
                self.palette_scroll.scroll_to_item(next);
                cx.notify();
            }
            "down" => {
                cx.stop_propagation();
                let next = if current < max_idx {
                    current + 1
                } else {
                    current
                };
                self.palette_selected.store(next, Ordering::Release);
                self.palette_scroll.scroll_to_item(next);
                cx.notify();
            }
            "enter" => {
                cx.stop_propagation();
                if let Some(item) = items.get(current) {
                    self.execute_palette_command(item.command, window, cx);
                }
            }
            _ => {}
        }
    }
}

pub fn render_command_palette(
    app: &CtTerminalApp,
    can_toggle_rail: bool,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    if app.palette_scroll_reset.swap(false, Ordering::AcqRel) {
        app.palette_scroll.scroll_to_item(0);
    }
    let query = app.palette_query.read(cx).value().to_string();
    let items = filter_palette_commands(&query, can_toggle_rail, &app.config.shortcuts);
    let selected = app
        .palette_selected
        .load(Ordering::Acquire)
        .min(items.len().saturating_sub(1));

    let mut list = div()
        .id("palette-list-scroll")
        .track_scroll(&app.palette_scroll)
        .flex()
        .flex_col()
        .max_h(px(340.0))
        .overflow_y_scroll()
        .gap(px(2.0));

    if items.is_empty() {
        list = list.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No matching commands."),
        );
    } else {
        for (idx, item) in items.into_iter().enumerate() {
            let is_sel = idx == selected;
            let cmd = item.command;
            list = list.child(
                div()
                    .id(SharedString::from(format!("cmd-item-{idx}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(SPACE_MD))
                    .py(px(7.0))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(if is_sel {
                        theme.bg_active_surface
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.execute_palette_command(cmd, window, cx);
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_SM))
                            .child(
                                div()
                                    .text_size(px(FONT_SIZE_SMALL))
                                    .text_color(theme.text_dim)
                                    .child(item.category),
                            )
                            .child(
                                div()
                                    .text_size(px(FONT_SIZE_STATUS))
                                    .font_weight(if is_sel {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(theme.text_primary)
                                    .child(item.label),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(item.shortcut),
                    ),
            );
        }
    }

    div()
        .id("command-palette-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .pt(px(64.0))
        .bg(theme.bg_backdrop)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.close_command_palette(window, cx);
            }),
        )
        .child(
            div()
                .id("command-palette-box")
                .flex()
                .flex_col()
                .w(px(540.0))
                .max_h(px(440.0))
                .p(px(SPACE_MD))
                .gap(px(SPACE_SM))
                .rounded(px(RADIUS_PANEL))
                .bg(theme.bg_overlay)
                .border_1()
                .border_color(theme.border_focus_ring)
                .shadow(theme.popover_shadow())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(app.palette_query.clone())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .pb(px(SPACE_XS))
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .overflow_hidden()
                        .child(list),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .pt(px(SPACE_XS))
                        .px(px(SPACE_LG))
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_dim)
                        .child("↑↓ navigate · Enter run · Esc close")
                        .child(app.config.shortcuts.command_palette.clone()),
                ),
        )
}
