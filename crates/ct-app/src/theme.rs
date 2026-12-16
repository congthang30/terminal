use ct_terminal_view::TerminalPalette;
use gpui::{BoxShadow, Hsla, point, px, rgb, rgba};

pub const FONT_MONO: &str = "JetBrains Mono";
pub const DEFAULT_WINDOW_WIDTH: f32 = 1672.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 941.0;
pub const MIN_WINDOW_WIDTH: f32 = 1100.0;
pub const MIN_WINDOW_HEIGHT: f32 = 650.0;

pub const RADIUS_WINDOW: f32 = 14.0;
pub const RADIUS_PANEL: f32 = 12.0;
pub const RADIUS_STATUSBAR: f32 = 10.0;
pub const RADIUS_AVATAR: f32 = 6.0;
pub const RADIUS_CONTROL: f32 = 6.0;

pub const TOPBAR_HEIGHT: f32 = 85.0;
pub const PANE_HEADER_HEIGHT: f32 = 35.0;
pub const STATUSBAR_HEIGHT: f32 = 52.0;
pub const AVATAR_SIZE: f32 = 40.0;
pub const ICON_SM: f32 = 14.0;
pub const ICON_MD: f32 = 16.0;
pub const ICON_LG: f32 = 20.0;
pub const STATUS_DOT_SIZE: f32 = 10.0;
pub const TOPBAR_DIVIDER_HEIGHT: f32 = 42.0;
pub const STATUS_DIVIDER_HEIGHT: f32 = 16.0;
pub const WATERMARK_SIZE: f32 = 180.0;
pub const WATERMARK_OPACITY: f32 = 0.06;
pub const UNFOCUSED_HEADER_OPACITY: f32 = 0.80;

pub const SPACE_2XS: f32 = 2.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_INSET_X: f32 = 9.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 20.0;
pub const SPACE_2XL: f32 = 24.0;
pub const GAP_TABS: f32 = 18.0;
pub const GAP_TOPBAR_ACTIONS: f32 = 14.0;
pub const GAP_STATUS_ITEMS: f32 = 14.0;
pub const GAP_PANE_STATUSBAR: f32 = 4.0;
pub const MARGIN_BOTTOM_WINDOW: f32 = 12.0;

pub const RESIZE_EDGE_SIZE: f32 = 6.0;
pub const RESIZE_CORNER_SIZE: f32 = 12.0;
pub const SPLITTER_VISIBLE_SIZE: f32 = 1.0;
pub const SPLITTER_HIT_SIZE: f32 = 6.0;

pub const FONT_SIZE_TITLE: f32 = 16.0;
pub const FONT_SIZE_PROFILE: f32 = 14.0;
pub const FONT_SIZE_TAB: f32 = 13.0;
pub const FONT_SIZE_PANE_HDR: f32 = 13.0;
pub const FONT_SIZE_STATUS: f32 = 13.0;
pub const FONT_SIZE_SMALL: f32 = 12.0;
pub const DEFAULT_TERM_FONT_SIZE: u16 = 13;
pub const MIN_TERM_FONT_SIZE: u16 = 8;
pub const MAX_TERM_FONT_SIZE: u16 = 32;

pub const POPOVER_MIN_WIDTH: f32 = 200.0;
pub const MODAL_WIDTH: f32 = 420.0;
pub const FILES_SIDEBAR_DEFAULT: f32 = 290.0;
pub const FILES_SIDEBAR_MIN: f32 = 200.0;
pub const FILES_SIDEBAR_MAX: f32 = 560.0;
pub const GIT_SIDEBAR_WIDTH: f32 = 340.0;

#[derive(Debug, Clone)]
pub struct ThemeTokens {
    pub bg_window: Hsla,
    pub bg_pane_header: Hsla,
    pub bg_overlay: Hsla,
    pub bg_backdrop: Hsla,
    pub bg_hover: Hsla,
    pub bg_active_surface: Hsla,
    pub bg_danger_surface: Hsla,
    pub bg_diff_add: Hsla,
    pub bg_diff_del: Hsla,
    pub accent_cyan: Hsla,
    pub accent_cyan_bright: Hsla,
    pub border_cyan: Hsla,
    pub border_focused: Hsla,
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
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::cyan_neon()
    }
}

impl ThemeTokens {
    pub fn cyan_neon() -> Self {
        Self {
            bg_window: rgb(0x0c0d11).into(),
            bg_pane_header: rgb(0x0c0d11).into(),
            bg_overlay: rgb(0x11151c).into(),
            bg_backdrop: rgba(0x04060ab8).into(),
            bg_hover: rgba(0x22d3ee1a).into(),
            bg_active_surface: rgba(0x22d3ee2e).into(),
            bg_danger_surface: rgba(0xef444429).into(),
            bg_diff_add: rgba(0x4ade801f).into(),
            bg_diff_del: rgba(0xf871711f).into(),
            accent_cyan: rgb(0x22d3ee).into(),
            accent_cyan_bright: rgb(0x5ef2ff).into(),
            border_cyan: rgb(0x1b9bb5).into(),
            border_focused: rgb(0x4fd1e5).into(),
            border_unfocused: rgb(0x2d4a54).into(),
            border_subtle: rgb(0x2a3038).into(),
            border_window_outer: rgba(0x22d3ee6b).into(),
            text_primary: rgb(0xf4f8fa).into(),
            text_muted: rgb(0x9bb0b8).into(),
            text_dim: rgb(0x64748b).into(),
            status_ready: rgb(0x22d3ee).into(),
            status_busy: rgb(0xf59e0b).into(),
            status_error: rgb(0xef4444).into(),
            diff_add_text: rgb(0x4ade80).into(),
            diff_del_text: rgb(0xf87171).into(),
            syn_keyword: rgb(0xc586c0).into(),
            syn_type: rgb(0x4ec9b0).into(),
            syn_string: rgb(0xce9178).into(),
            syn_number: rgb(0xb5cea8).into(),
            syn_comment: rgb(0x6a9955).into(),
            syn_function: rgb(0xdcdcaa).into(),
            syn_property: rgb(0x9cdcfe).into(),
            syn_tag: rgb(0x569cd6).into(),
            glow_focused_color: rgba(0x22d3ee38).into(),
            glow_ready_color: rgba(0x22d3ee8c).into(),
            glow_busy_color: rgba(0xf59e0b8c).into(),
            glow_error_color: rgba(0xef44448c).into(),
            shadow_popover_color: rgba(0x0000008c).into(),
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
        TerminalPalette::cyan_neon()
    }
}
