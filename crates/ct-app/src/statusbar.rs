use ct_core::sysstats::SysStatsSnapshot;
use gpui::{div, prelude::*, px, svg};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, GAP_PANE_STATUSBAR, GAP_STATUS_ITEMS, ICON_MD,
    RADIUS_CONTROL, RADIUS_STATUSBAR, SPACE_LG, SPACE_SM, STATUS_DIVIDER_HEIGHT, STATUS_DOT_SIZE,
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
    pub stats: &'a SysStatsSnapshot,
    pub clock_hhmm: &'a str,
    pub theme: &'a ThemeTokens,
}

pub fn render_statusbar(props: StatusbarProps<'_>) -> impl IntoElement {
    let theme = props.theme;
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
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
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
                .px(px(SPACE_SM))
                .py(px(2.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.status_busy)
                .text_color(theme.status_busy)
                .text_size(px(FONT_SIZE_SMALL))
                .child(format!("{} bg", props.background_busy_count)),
        );
    }

    left_group = left_group.child(status_divider(theme)).child(metric_item(
        "icons/folder-solid.svg",
        props.workspace_root,
        theme,
    ));

    let cpu_text = format!("{}%", props.stats.cpu_percent.round() as u32);
    let ram_text = format_ram_used(props.stats.ram_used_bytes);

    let right_group = div()
        .flex()
        .items_center()
        .gap(px(GAP_STATUS_ITEMS))
        .flex_shrink_0()
        .child(metric_item(
            "icons/shell-monitor.svg",
            &props.stats.shell,
            theme,
        ))
        .child(status_divider(theme))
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
        .px(px(SPACE_LG))
        .rounded(px(RADIUS_STATUSBAR))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_window)
        .text_size(px(FONT_SIZE_STATUS))
        .text_color(theme.text_primary)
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

fn metric_item(icon_path: &'static str, value: &str, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(SPACE_SM))
        .whitespace_nowrap()
        .child(
            svg()
                .path(icon_path)
                .size(px(ICON_MD))
                .text_color(theme.text_primary)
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
}
