use ct_terminal_view::TerminalPalette;
use gpui::{BoxShadow, Hsla, point, px, rgb, rgba};

use crate::theme_contrast::{blend_hex, ensure_min_contrast, is_light_surface};
use crate::theme_presets::{DEFAULT_THEME_ID, ThemePresetSpec, find_theme_preset};

pub const FONT_MONO: &str = "JetBrains Mono";
pub const DEFAULT_WINDOW_WIDTH: f32 = 1672.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 941.0;
pub const MIN_WINDOW_WIDTH: f32 = 1100.0;
pub const MIN_WINDOW_HEIGHT: f32 = 650.0;

pub const RADIUS_WINDOW: f32 = 14.0;
pub const RADIUS_PANEL: f32 = 10.0;
pub const RADIUS_STATUSBAR: f32 = 8.0;
pub const RADIUS_AVATAR: f32 = 8.0;
pub const RADIUS_CONTROL: f32 = 6.0;
pub const RADIUS_SM: f32 = 4.0;

pub const TOPBAR_HEIGHT: f32 = 46.0;
pub const PANE_HEADER_HEIGHT: f32 = 30.0;
pub const STATUSBAR_HEIGHT: f32 = 32.0;
pub const AVATAR_SIZE: f32 = 26.0;
pub const AVATAR_PREVIEW_SIZE: f32 = 48.0;
pub const SIDEBAR_RAIL_WIDTH: f32 = 224.0;
pub const COMPACT_NAV_BREAKPOINT: f32 = 1220.0;
pub const ICON_SM: f32 = 14.0;
pub const ICON_MD: f32 = 15.0;
pub const ICON_LG: f32 = 16.0;
pub const STATUS_DOT_SIZE: f32 = 8.0;
pub const TOPBAR_DIVIDER_HEIGHT: f32 = 20.0;
pub const STATUS_DIVIDER_HEIGHT: f32 = 14.0;
pub const WATERMARK_SIZE: f32 = 180.0;
pub const WATERMARK_OPACITY: f32 = 0.06;
pub const UNFOCUSED_HEADER_OPACITY: f32 = 0.80;

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_INSET_X: f32 = 9.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 20.0;
pub const GAP_TABS: f32 = 4.0;
pub const GAP_TOPBAR_ACTIONS: f32 = 6.0;
pub const GAP_STATUS_ITEMS: f32 = 10.0;
pub const GAP_PANE_STATUSBAR: f32 = 4.0;
pub const MARGIN_BOTTOM_WINDOW: f32 = 8.0;

pub const RESIZE_EDGE_SIZE: f32 = 6.0;
pub const RESIZE_CORNER_SIZE: f32 = 12.0;
pub const SPLITTER_VISIBLE_SIZE: f32 = 1.0;
pub const SPLITTER_HIT_SIZE: f32 = 6.0;

pub const FONT_SIZE_PROFILE: f32 = 13.0;
pub const FONT_SIZE_TAB: f32 = 12.0;
pub const FONT_SIZE_PANE_HDR: f32 = 12.5;
pub const FONT_SIZE_STATUS: f32 = 12.5;
pub const FONT_SIZE_SMALL: f32 = 12.0;
pub const MIN_TERM_FONT_SIZE: u16 = 8;
pub const MAX_TERM_FONT_SIZE: u16 = 32;
pub const MIN_UI_SCALE_PERCENT: u16 = 80;
pub const MAX_UI_SCALE_PERCENT: u16 = 150;
pub const UI_SCALE_STEP_PERCENT: u16 = 5;
pub const UI_SCALE_SETTINGS_STEP: u16 = 10;

/// Converts a 100%-scale pixel length into `Rems` so the app UI scales with `Window::set_rem_size`.
#[inline]
pub fn ui_px(px_at_100: f32) -> gpui::Rems {
    gpui::rems(px_at_100 / 16.0)
}

pub fn clamp_ui_scale(ui_scale_percent: u16) -> u16 {
    ui_scale_percent.clamp(MIN_UI_SCALE_PERCENT, MAX_UI_SCALE_PERCENT)
}

pub fn step_ui_scale(current: u16, delta: i16) -> u16 {
    let next = i32::from(current) + i32::from(delta) * i32::from(UI_SCALE_STEP_PERCENT);
    next.clamp(
        i32::from(MIN_UI_SCALE_PERCENT),
        i32::from(MAX_UI_SCALE_PERCENT),
    ) as u16
}

pub fn rem_size_for_scale(ui_scale_percent: u16) -> gpui::Pixels {
    px(16.0 * f32::from(clamp_ui_scale(ui_scale_percent)) / 100.0)
}

pub fn effective_viewport_width(raw_width: f32, ui_scale_percent: u16) -> f32 {
    raw_width * 100.0 / f32::from(clamp_ui_scale(ui_scale_percent))
}

pub const POPOVER_MIN_WIDTH: f32 = 200.0;
pub const MODAL_WIDTH: f32 = 420.0;
pub const CONTROL_HEIGHT: f32 = 30.0;
pub const ROW_BTN_HEIGHT: f32 = 26.0;
pub const SEARCH_INPUT_WIDTH: f32 = 260.0;
pub const TABBAR_BTN_SIZE: f32 = 26.0;
pub const TAB_CHIP_HEIGHT: f32 = 26.0;
pub const FILES_SIDEBAR_DEFAULT: f32 = 290.0;
pub const FILES_SIDEBAR_MIN: f32 = 200.0;
pub const FILES_SIDEBAR_MAX: f32 = 560.0;
pub const GIT_SIDEBAR_WIDTH: f32 = 340.0;

#[derive(Debug, Clone)]
pub struct ThemeTokens {
    pub bg_window: Hsla,
    pub bg_pane_header: Hsla,
    pub bg_overlay: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_input: Hsla,
    pub bg_backdrop: Hsla,
    pub bg_hover: Hsla,
    pub bg_active_surface: Hsla,
    pub bg_danger_surface: Hsla,
    pub bg_success_surface: Hsla,
    pub bg_diff_add: Hsla,
    pub bg_diff_del: Hsla,
    pub accent_cyan: Hsla,
    pub accent_cyan_bright: Hsla,
    pub border_cyan: Hsla,
    pub border_focused: Hsla,
    pub border_focus_ring: Hsla,
    pub border_danger: Hsla,
    pub border_unfocused: Hsla,
    pub border_subtle: Hsla,
    pub border_window_outer: Hsla,
    pub text_primary: Hsla,
    pub text_muted: Hsla,
    pub text_dim: Hsla,
    pub status_ready: Hsla,
    pub status_busy: Hsla,
    pub status_error: Hsla,
    pub diff_add_text: Hsla,
    pub diff_del_text: Hsla,
    pub syn_keyword: Hsla,
    pub syn_type: Hsla,
    pub syn_string: Hsla,
    pub syn_number: Hsla,
    pub syn_comment: Hsla,
    pub syn_function: Hsla,
    pub syn_property: Hsla,
    pub syn_tag: Hsla,
    pub glow_focused_color: Hsla,
    pub glow_ready_color: Hsla,
    pub glow_busy_color: Hsla,
    pub glow_error_color: Hsla,
    pub shadow_popover_color: Hsla,
    pub ansi: [Hsla; 16],
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::by_id(DEFAULT_THEME_ID)
    }
}

fn with_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut c: Hsla = rgb(hex).into();
    c.a = alpha;
    c
}

impl ThemeTokens {
    pub fn by_id(theme_id: &str) -> Self {
        Self::from_preset(find_theme_preset(theme_id))
    }

    pub fn from_preset(p: &ThemePresetSpec) -> Self {
        let mut ansi = [Hsla::default(); 16];
        for (slot, &hex) in ansi.iter_mut().zip(p.ansi.iter()) {
            *slot = rgb(hex).into();
        }
        let is_light = is_light_surface(p.bg_window);
        let text_primary_hex = ensure_min_contrast(p.text_primary, p.bg_window, p.bg_overlay, 7.0);
        let text_muted_hex = ensure_min_contrast(p.text_muted, p.bg_window, p.bg_overlay, 4.8);
        let text_dim_hex = ensure_min_contrast(p.text_dim, p.bg_window, p.bg_overlay, 4.5);
        let status_ready_hex = ensure_min_contrast(p.ansi[2], p.bg_window, p.bg_overlay, 4.5);
        let status_busy_hex = ensure_min_contrast(p.ansi[3], p.bg_window, p.bg_overlay, 4.5);
        let status_error_hex = ensure_min_contrast(p.ansi[1], p.bg_window, p.bg_overlay, 4.5);
        let focus_ring_hex = ensure_min_contrast(p.accent_bright, p.bg_window, p.bg_overlay, 3.5);
        let bg_sidebar_hex = blend_hex(p.bg_window, p.bg_header, 0.72);
        let bg_input_hex = blend_hex(p.bg_window, p.bg_overlay, 0.55);
        // WHY: neutral chrome derived from text_primary avoids eye strain while keeping ANSI 16 colors untouched.
        Self {
            bg_window: rgb(p.bg_window).into(),
            bg_pane_header: rgb(p.bg_header).into(),
            bg_overlay: rgb(p.bg_overlay).into(),
            bg_sidebar: rgb(bg_sidebar_hex).into(),
            bg_input: rgb(bg_input_hex).into(),
            bg_backdrop: if is_light {
                rgba(0x0b101866).into()
            } else {
                rgba(0x04060ab8).into()
            },
            bg_hover: with_alpha(text_primary_hex, 0.08),
            bg_active_surface: with_alpha(text_primary_hex, 0.14),
            bg_danger_surface: with_alpha(status_error_hex, 0.16),
            bg_success_surface: with_alpha(status_ready_hex, 0.14),
            bg_diff_add: with_alpha(p.ansi[2], 0.14),
            bg_diff_del: with_alpha(p.ansi[1], 0.14),
            accent_cyan: rgb(text_primary_hex).into(),
            accent_cyan_bright: rgb(text_primary_hex).into(),
            border_cyan: with_alpha(text_primary_hex, 0.24),
            border_focused: with_alpha(text_primary_hex, 0.45),
            border_focus_ring: with_alpha(focus_ring_hex, 0.85),
            border_danger: with_alpha(status_error_hex, 0.55),
            border_unfocused: with_alpha(text_primary_hex, 0.14),
            border_subtle: with_alpha(text_primary_hex, 0.16),
            border_window_outer: with_alpha(text_primary_hex, 0.26),
            text_primary: rgb(text_primary_hex).into(),
            text_muted: rgb(text_muted_hex).into(),
            text_dim: rgb(text_dim_hex).into(),
            status_ready: rgb(status_ready_hex).into(),
            status_busy: rgb(status_busy_hex).into(),
            status_error: rgb(status_error_hex).into(),
            diff_add_text: rgb(status_ready_hex).into(),
            diff_del_text: rgb(status_error_hex).into(),
            syn_keyword: rgb(p.ansi[5]).into(),
            syn_type: rgb(p.ansi[6]).into(),
            syn_string: rgb(p.ansi[2]).into(),
            syn_number: rgb(p.ansi[3]).into(),
            syn_comment: rgb(text_dim_hex).into(),
            syn_function: rgb(p.ansi[4]).into(),
            syn_property: rgb(p.accent_bright).into(),
            syn_tag: rgb(p.ansi[1]).into(),
            glow_focused_color: with_alpha(text_primary_hex, 0.08),
            glow_ready_color: with_alpha(status_ready_hex, 0.45),
            glow_busy_color: with_alpha(status_busy_hex, 0.55),
            glow_error_color: with_alpha(status_error_hex, 0.55),
            shadow_popover_color: if is_light {
                rgba(0x00000038).into()
            } else {
                rgba(0x0000008c).into()
            },
            ansi,
        }
    }

    pub fn focused_pane_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.glow_focused_color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(10.0),
            spread_radius: px(0.0),
            inset: true,
        }]
    }

    pub fn popover_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.shadow_popover_color,
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    }

    pub fn status_dot_shadow(&self, color: Hsla) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(8.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    }

    pub fn to_terminal_palette(&self) -> TerminalPalette {
        let mut selection_bg = self.accent_cyan;
        selection_bg.a = 0.25;
        TerminalPalette {
            foreground: self.text_primary,
            background: self.bg_window,
            cursor: self.accent_cyan,
            selection_bg,
            preedit_bg: self.bg_overlay,
            banner_bg: self.bg_overlay,
            banner_border: self.border_focused,
            banner_text: self.accent_cyan_bright,
            ansi: self.ansi,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_scale_clamps_rem_size_and_effective_viewport_width() {
        assert_eq!(f32::from(rem_size_for_scale(100)), 16.0);
        assert_eq!(f32::from(rem_size_for_scale(50)), 12.8);
        assert_eq!(f32::from(rem_size_for_scale(200)), 24.0);
        assert!((effective_viewport_width(1600.0, 100) - 1600.0).abs() < 0.01);
        assert!((effective_viewport_width(1500.0, 150) - 1000.0).abs() < 0.01);
    }
}
