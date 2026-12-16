use std::sync::Arc;

use gpui::{
    Context, Entity, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px, rgb,
};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG,
    SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::theme_presets::{PRIMARY_THEMES, ThemePresetSpec, all_theme_presets, total_theme_count};
use crate::views::text_field::InlineTextField;

pub type ThemeSelectCallback = Arc<dyn Fn(String, &mut gpui::App) + Send + Sync>;

const CARD_WIDTH: f32 = 228.0;
const CARD_RADIUS: f32 = 10.0;
const SWATCH_WIDTH: f32 = 28.0;
const SWATCH_HEIGHT: f32 = 14.0;

pub struct MenuView {
    active_theme_id: String,
    show_all: bool,
    search_input: Entity<InlineTextField>,
    theme: ThemeTokens,
    on_select: ThemeSelectCallback,
}

impl MenuView {
    pub fn new(
        active_theme_id: String,
        theme: ThemeTokens,
        on_select: ThemeSelectCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| {
            InlineTextField::new(
                "palette-search",
                "Filter palettes…",
                theme.clone(),
                None,
                None,
                cx,
            )
        });
        Self {
            active_theme_id,
            show_all: false,
            search_input,
            theme,
            on_select,
        }
    }

    pub fn set_theme(&mut self, theme_id: String, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.active_theme_id = theme_id;
        self.theme = theme.clone();
        self.search_input
            .update(cx, |inp, cx| inp.set_theme(theme, cx));
        cx.notify();
    }

    fn visible_presets(&self, query: &str) -> Vec<&'static ThemePresetSpec> {
        let searching = !query.is_empty();
        let source: Vec<&'static ThemePresetSpec> = if self.show_all || searching {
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
}

impl Render for MenuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let presets = self.visible_presets(&query);
        let theme = &self.theme;
        let total = total_theme_count();
        let count_text = format!("{} / {total} palettes", presets.len());

        let header = div()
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
                            .child("Palette"),
                    )
                    .child(
                        div()
                            .px(px(SPACE_SM))
                            .py(px(2.0))
                            .rounded(px(RADIUS_CONTROL))
                            .bg(theme.bg_overlay)
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(count_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(div().w(px(220.0)).child(self.search_input.clone()))
                    .child(
                        div()
                            .id("palette-show-all-btn")
                            .px(px(SPACE_MD))
                            .py(px(5.0))
                            .rounded(px(RADIUS_CONTROL))
                            .border_1()
                            .border_color(if self.show_all {
                                theme.border_focused
                            } else {
                                theme.border_subtle
                            })
                            .bg(if self.show_all {
                                theme.bg_active_surface
                            } else {
                                theme.bg_overlay
                            })
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if self.show_all {
                                theme.accent_cyan_bright
                            } else {
                                theme.text_primary
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.show_all = !this.show_all;
                                    cx.notify();
                                }),
                            )
                            .child(if self.show_all {
                                "⌃ Show Primary Palettes"
                            } else {
                                "⌄ Show All Palettes"
                            }),
                    ),
            );

        let mut grid = div().flex().flex_wrap().gap(px(14.0)).p(px(SPACE_LG));

        for preset in presets {
            let is_active = preset.id == self.active_theme_id;
            grid = grid.child(render_palette_card(preset, is_active, cx));
        }

        div()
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
            .child(header)
            .child(
                div()
                    .id("palette-grid-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(grid),
            )
    }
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

    let mut card = div()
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
                let cb = Arc::clone(&this.on_select);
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

    card = if is_active {
        card.border_2().border_color(rgb(preset.border_focused))
    } else {
        card.border_1().border_color(rgb(preset.border_unfocused))
    };
    card
}
