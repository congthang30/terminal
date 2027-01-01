use std::sync::Arc;

use crate::theme::ui_px as px;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*, rgb};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD,
    SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::theme_presets::{PRIMARY_THEMES, ThemePresetSpec, all_theme_presets, total_theme_count};
use crate::views::menu_view::MenuView;

const CARD_WIDTH: f32 = 228.0;
const CARD_RADIUS: f32 = 10.0;
const SWATCH_WIDTH: f32 = 28.0;
const SWATCH_HEIGHT: f32 = 14.0;

pub(crate) fn render_palette_section(
    view: &MenuView,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let query = view
        .palette_search
        .read(cx)
        .value()
        .trim()
        .to_ascii_lowercase();
    let presets = visible_presets(view.show_all_palettes, &query);
    let theme = &view.theme;
    let count_text = format!("{} / {} palettes", presets.len(), total_theme_count());

    let toolbar = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .px(px(SPACE_SM))
                .py(px(2.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(theme.bg_overlay)
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(count_text),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(div().w(px(220.0)).child(view.palette_search.clone()))
                .child(render_show_all_button(view.show_all_palettes, theme, cx)),
        );

    let mut grid = div().flex().flex_wrap().gap(px(14.0)).p(px(SPACE_LG));
    for preset in presets {
        let is_active = preset.id == view.active_theme_id;
        grid = grid.child(render_palette_card(preset, is_active, cx));
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(toolbar)
        .child(
            div()
                .id("palette-grid-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(grid),
        )
}

fn visible_presets(show_all: bool, query: &str) -> Vec<&'static ThemePresetSpec> {
    let searching = !query.is_empty();
    let source: Vec<&'static ThemePresetSpec> = if show_all || searching {
        all_theme_presets().collect()
    } else {
        PRIMARY_THEMES.iter().collect()
    };
    source
        .into_iter()
        .filter(|p| {
            !searching
                || p.name.to_ascii_lowercase().contains(query)
                || p.id.to_ascii_lowercase().contains(query)
        })
        .collect()
}

fn render_show_all_button(
    show_all: bool,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    div()
        .id("palette-show-all-btn")
        .flex()
        .items_center()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if show_all {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if show_all {
            theme.bg_active_surface
        } else {
            theme.bg_overlay
        })
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if show_all {
            theme.accent_cyan_bright
        } else {
            theme.text_primary
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.show_all_palettes = !this.show_all_palettes;
                cx.notify();
            }),
        )
        .child(if show_all {
            "⌃ Primary Palettes"
        } else {
            "⌄ All Palettes"
        })
}

fn render_palette_card(
    preset: &'static ThemePresetSpec,
    is_active: bool,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let pid = preset.id.to_string();
    let mut head = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(preset.text_primary))
                .child(preset.name),
        );

    if is_active {
        head = head.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(10.0))
                .bg(rgb(preset.accent))
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(preset.bg_window))
                .child("✓"),
        );
    }

    let mut swatches = div().flex().items_center().gap(px(5.0)).pt(px(SPACE_XS));
    for &hex in &preset.ansi[1..=6] {
        swatches = swatches.child(
            div()
                .w(px(SWATCH_WIDTH))
                .h(px(SWATCH_HEIGHT))
                .rounded(px(4.0))
                .bg(rgb(hex)),
        );
    }

    let card = div()
        .id(SharedString::from(format!("palette-card-{}", preset.id)))
        .flex()
        .flex_col()
        .justify_between()
        .w(px(CARD_WIDTH))
        .p(px(14.0))
        .gap(px(SPACE_SM))
        .rounded(px(CARD_RADIUS))
        .bg(rgb(preset.bg_window))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.active_theme_id = pid.clone();
                this.draft.theme = pid.clone();
                let cb = Arc::clone(&this.on_select_theme);
                cb(pid.clone(), cx);
                cx.notify();
            }),
        )
        .child(head)
        .child(
            div()
                .flex()
                .flex_col()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(rgb(preset.text_muted))
                .child("The quick brown")
                .child("fox jumps over")
                .child("the lazy dog"),
        )
        .child(swatches);

    if is_active {
        card.border_2().border_color(rgb(preset.border_focused))
    } else {
        card.border_1().border_color(rgb(preset.border_unfocused))
    }
}
