use ct_core::config_types::SavedPaneState;
use ct_core::pty::PaneId;
use ct_terminal_view::TerminalPaneView;
use gpui::{
    Context, Entity, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, SharedString, div,
    prelude::*, px, svg,
};

use crate::assets::{pane_icon_asset, watermark_icon_asset};
use crate::home_view::HomeView;
use crate::pane_picker::render_icon_watermark_picker;
use crate::theme::{
    FONT_SIZE_PANE_HDR, ICON_MD, ICON_SM, PANE_HEADER_HEIGHT, RADIUS_CONTROL, SPACE_2XS, SPACE_MD,
    SPACE_SM, SPACE_XL, SPACE_XS, ThemeTokens, UNFOCUSED_HEADER_OPACITY, WATERMARK_OPACITY,
    WATERMARK_SIZE,
};

pub struct HomePaneRecord {
    pub id: PaneId,
    pub title: String,
    pub icon: String,
    pub watermark: String,
    pub cwd: String,
    pub startup_cmd: Option<String>,
    pub terminal: Entity<TerminalPaneView>,
}

impl HomePaneRecord {
    pub fn to_saved(&self, ratio: f64, cx: &gpui::App) -> SavedPaneState {
        let live_cwd = self
            .terminal
            .read(cx)
            .current_cwd()
            .unwrap_or_else(|| self.cwd.clone());
        SavedPaneState {
            id: self.id.as_str().to_string(),
            title: self.title.clone(),
            icon: self.icon.clone(),
            watermark: self.watermark.clone(),
            cwd: live_cwd,
            startup_cmd: self.startup_cmd.clone(),
            ratio,
        }
    }
}

pub struct PaneTileRenderArgs<'a> {
    pub record: &'a HomePaneRecord,
    pub is_focused: bool,
    pub is_single_pane: bool,
    pub is_picker_open: bool,
    pub rename_draft: Option<&'a str>,
    pub theme: &'a ThemeTokens,
}

pub fn render_home_pane_tile(
    args: PaneTileRenderArgs<'_>,
    cx: &mut Context<HomeView>,
) -> impl IntoElement {
    let rec = args.record;
    let theme = args.theme;
    let pane_id = rec.id.clone();
    let hide_header =
        args.is_single_pane && rec.title.trim().is_empty() && args.rename_draft.is_none();

    let mut slot = div()
        .id(SharedString::from(format!(
            "home-pane-{}",
            pane_id.as_str()
        )))
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .min_w_0()
        .min_h_0()
        .bg(theme.bg_window)
        .overflow_hidden()
        .border_1()
        .border_color(if args.is_focused {
            theme.border_focused
        } else {
            theme.border_unfocused
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let pid = pane_id.clone();
                move |this, _, window, cx| this.focus_pane_by_id(&pid, window, cx)
            }),
        );

    if args.is_focused {
        slot = slot.shadow(theme.focused_pane_shadow());
    }
    if !hide_header {
        slot = slot.child(render_pane_header(&args, cx));
    }

    let mut body = div()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .w_full()
        .p(px(SPACE_XS))
        .overflow_hidden();

    if let Some(wm_asset) = watermark_icon_asset(&rec.watermark) {
        body = body.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(WATERMARK_OPACITY)
                .child(
                    svg()
                        .path(wm_asset)
                        .size(px(WATERMARK_SIZE))
                        .text_color(theme.text_primary),
                ),
        );
    }

    body = body.child(rec.terminal.clone());
    slot = slot.child(body);
    if args.is_picker_open {
        slot = slot.child(render_icon_watermark_picker(rec, theme, cx));
    }
    slot
}

fn render_pane_header(
    args: &PaneTileRenderArgs<'_>,
    cx: &mut Context<HomeView>,
) -> impl IntoElement {
    let rec = args.record;
    let theme = args.theme;
    let pane_id = rec.id.clone();

    let icon_trigger = div()
        .id(SharedString::from(format!("icon-btn-{}", pane_id.as_str())))
        .flex()
        .items_center()
        .justify_center()
        .w(px(ICON_MD + 4.0))
        .h(px(ICON_MD + 4.0))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let pid = pane_id.clone();
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_icon_picker(&pid, cx);
                }
            }),
        )
        .child(match pane_icon_asset(&rec.icon) {
            Some(asset) => svg()
                .path(asset)
                .size(px(ICON_MD))
                .text_color(if args.is_focused {
                    theme.accent_cyan_bright
                } else {
                    theme.accent_cyan
                })
                .into_any_element(),
            None => div()
                .text_color(theme.text_dim)
                .child("·")
                .into_any_element(),
        });

    let title_el = if let Some(draft) = args.rename_draft {
        div()
            .id(SharedString::from(format!(
                "rename-box-{}",
                pane_id.as_str()
            )))
            .flex_1()
            .px(px(SPACE_XS))
            .py(px(SPACE_2XS))
            .rounded(px(RADIUS_CONTROL))
            .bg(theme.bg_overlay)
            .border_1()
            .border_color(theme.border_focused)
            .text_color(theme.text_primary)
            .text_size(px(FONT_SIZE_PANE_HDR))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_rename_key(event, window, cx);
            }))
            .child(format!("{draft}▏"))
            .into_any_element()
    } else {
        let label = if rec.title.trim().is_empty() {
            "Terminal".to_string()
        } else {
            rec.title.clone()
        };
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(FONT_SIZE_PANE_HDR))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if args.is_focused {
                theme.accent_cyan_bright
            } else {
                theme.accent_cyan
            })
            .child(label)
            .into_any_element()
    };

    let mut header = div()
        .id(SharedString::from(format!("pane-hdr-{}", pane_id.as_str())))
        .flex()
        .items_center()
        .gap(px(SPACE_SM))
        .h(px(PANE_HEADER_HEIGHT))
        .min_h(px(PANE_HEADER_HEIGHT))
        .px(px(SPACE_MD))
        .bg(theme.bg_pane_header)
        .border_b_1()
        .border_color(theme.border_subtle)
        .opacity(if args.is_focused {
            1.0
        } else {
            UNFOCUSED_HEADER_OPACITY
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let pid = pane_id.clone();
                move |this, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        cx.stop_propagation();
                        this.begin_rename(&pid, window, cx);
                    }
                }
            }),
        )
        .child(icon_trigger)
        .child(title_el);

    if !args.is_single_pane {
        header = header.child(
            div()
                .id(SharedString::from(format!(
                    "pane-close-{}",
                    pane_id.as_str()
                )))
                .flex()
                .items_center()
                .justify_center()
                .w(px(SPACE_XL))
                .h(px(SPACE_XL))
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener({
                        let pid = pane_id.clone();
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_pane_by_id(&pid, window, cx);
                        }
                    }),
                )
                .child(
                    svg()
                        .path("icons/close.svg")
                        .size(px(ICON_SM))
                        .text_color(theme.text_dim),
                ),
        );
    }
    header
}
