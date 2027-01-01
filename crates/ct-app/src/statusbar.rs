use crate::theme::ui_px as px;
use ct_core::sysstats::SysStatsSnapshot;
use gpui::{div, prelude::*, svg};

use crate::theme::{
    COMPACT_NAV_BREAKPOINT, FONT_SIZE_SMALL, GAP_PANE_STATUSBAR, GAP_STATUS_ITEMS, ICON_SM,
    RADIUS_CONTROL, RADIUS_STATUSBAR, SPACE_MD, SPACE_SM, STATUS_DIVIDER_HEIGHT, STATUS_DOT_SIZE,
    STATUSBAR_HEIGHT, ThemeTokens,
};

const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const BYTES_PER_MIB: f64 = 1024.0 * 1024.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppStatusLevel {
    Ready,
    Busy,
    Error,
}

impl AppStatusLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ready",
            Self::Busy => "Busy",
            Self::Error => "Error",
        }
    }
}

pub struct StatusbarProps<'a> {
    pub level: AppStatusLevel,
    pub background_busy_count: usize,
    pub workspace_root: &'a str,
    pub notice: Option<&'a str>,
    pub stats: &'a SysStatsSnapshot,
    pub clock_hhmm: &'a str,
    pub viewport_width: f32,
    pub theme: &'a ThemeTokens,
}

pub fn render_statusbar(props: StatusbarProps<'_>) -> impl IntoElement {
    let theme = props.theme;
    let is_compact = props.viewport_width < COMPACT_NAV_BREAKPOINT;
    let (dot_color, glow_color) = match props.level {
        AppStatusLevel::Ready => (theme.status_ready, theme.glow_ready_color),
        AppStatusLevel::Busy => (theme.status_busy, theme.glow_busy_color),
        AppStatusLevel::Error => (theme.status_error, theme.glow_error_color),
    };

    let mut left_group = div()
        .flex()
        .items_center()
        .gap(px(GAP_STATUS_ITEMS))
        .min_w_0()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .flex_shrink_0()
                .child(
                    div()
                        .w(px(STATUS_DOT_SIZE))
                        .h(px(STATUS_DOT_SIZE))
                        .rounded_full()
                        .bg(dot_color)
                        .shadow(theme.status_dot_shadow(glow_color)),
                )
                .child(props.level.label()),
        );

    if props.background_busy_count > 0 {
        left_group = left_group.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.status_busy)
                .text_color(theme.status_busy)
                .text_size(px(FONT_SIZE_SMALL))
                .flex_shrink_0()
                .child(format!("{} bg", props.background_busy_count)),
        );
    }

    let max_path_chars = if is_compact { 38 } else { 68 };
    let display_root = compact_middle_path(props.workspace_root, max_path_chars);
    left_group = left_group.child(status_divider(theme)).child(metric_item(
        "icons/folder-solid.svg",
        &display_root,
        theme,
    ));
    if let Some(notice) = props.notice {
        left_group = left_group.child(status_divider(theme)).child(
            div()
                .text_color(theme.status_ready)
                .whitespace_nowrap()
                .child(notice.to_string()),
        );
    }

    let cpu_text = format!("{}%", props.stats.cpu_percent.round() as u32);
    let ram_text = format_ram_used(props.stats.ram_used_bytes);

    let mut right_group = div()
        .flex()
        .items_center()
        .gap(px(GAP_STATUS_ITEMS))
        .flex_shrink_0();
    if !is_compact {
        right_group = right_group
            .child(metric_item(
                "icons/shell-monitor.svg",
                &props.stats.shell,
                theme,
            ))
            .child(status_divider(theme));
    }
    right_group = right_group
        .child(metric_item("icons/cpu.svg", &cpu_text, theme))
        .child(status_divider(theme))
        .child(metric_item("icons/ram.svg", &ram_text, theme))
        .child(status_divider(theme))
        .child(metric_item("icons/clock.svg", props.clock_hhmm, theme));

    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(STATUSBAR_HEIGHT))
        .min_h(px(STATUSBAR_HEIGHT))
        .mt(px(GAP_PANE_STATUSBAR))
        .px(px(SPACE_MD))
        .rounded(px(RADIUS_STATUSBAR))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_pane_header)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_muted)
        .child(left_group)
        .child(right_group)
}

pub fn format_ram_used(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= BYTES_PER_GIB {
        format!("{:.1}G", b / BYTES_PER_GIB)
    } else {
        format!("{}M", (b / BYTES_PER_MIB).round() as u64)
    }
}

pub fn compact_middle_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars || max_chars < 12 {
        return path.to_string();
    }
    let tail_len = (max_chars / 2).max(6);
    let head_len = max_chars.saturating_sub(tail_len + 1);
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}…{tail}")
}

fn metric_item(icon_path: &'static str, value: &str, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .whitespace_nowrap()
        .child(
            svg()
                .path(icon_path)
                .size(px(ICON_SM))
                .text_color(theme.text_muted)
                .flex_shrink_0(),
        )
        .child(value.to_string())
}

fn status_divider(theme: &ThemeTokens) -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(STATUS_DIVIDER_HEIGHT))
        .bg(theme.border_subtle)
        .flex_shrink_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ram_in_gib_and_mib() {
        assert_eq!(format_ram_used(1_288_490_189), "1.2G");
        assert_eq!(format_ram_used(512 * 1024 * 1024), "512M");
    }

    #[test]
    fn compacts_long_unicode_paths_preserving_suffix() {
        let long = "/home/congthang/du-an/tieng-viet-rat-dai/ct-terminal/workspace";
        let compact = compact_middle_path(long, 32);
        assert!(compact.contains('…'));
        assert!(compact.ends_with("workspace"));
        assert!(compact.chars().count() <= 32);
    }
}
