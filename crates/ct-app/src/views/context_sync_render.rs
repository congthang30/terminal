use crate::theme::ui_px as px;
use gpui::{Context, FontWeight, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, FONT_SIZE_STATUS, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_state::{format_health_summary, format_storage_kb};
use crate::views::context_sessions_render::render_context_sessions_section;
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};
use crate::views::primitives::{ButtonTone, NoticeTone, ui_button, ui_notice};

const AUTO_CLEAN_PRESETS: &[(u32, &str)] = &[
    (0, "Off"),
    (1, "1d"),
    (3, "3d"),
    (7, "7d"),
    (14, "14d"),
    (30, "30d"),
];

pub(crate) fn render_sync_health_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let health_line = rs.health.as_ref().map_or_else(
        || "Select Refresh to check storage and runtime event-store health.".to_string(),
        |h| {
            format!(
                "{} · {}",
                format_health_summary(h),
                format_storage_kb(h.storage_bytes)
            )
        },
    );
    let sync_line = rs.format_sync_status_line();

    let mut panel = div()
        .id("ctx-sync-health-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
        .items_start()
        .p(px(SPACE_LG))
        .gap(px(SPACE_MD))
        .child(render_context_sessions_section(view, theme, cx))
        .child(render_auto_clean_bar(view, theme, cx))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Native session import"),
        );

    if rs.last_sync_error.is_some() {
        panel = panel.child(ui_notice(
            NoticeTone::Error,
            "Import error (independent of event-store counter below)",
            sync_line,
            theme,
        ));
    } else {
        panel = panel.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_ready)
                .child(sync_line),
        );
    }

    panel
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("SQLite & runtime event-store health"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(health_line),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ctx_btn(
                    "ctx-rebuild-fts",
                    "Rebuild document index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_search_index_async(cx)),
                ))
                .child(ctx_btn(
                    "rt-rebuild-conv-fts",
                    "Rebuild conversation index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_conversation_index_async(cx)),
                )),
        )
        .child(ui_button(
            "ctx-disable",
            match view.toggle_phase {
                ContextTogglePhase::Disabling => "Disabling...",
                ContextTogglePhase::Failed => "Retry turning off sharing",
                _ => "Turn off Shared Context",
            },
            ButtonTone::Danger,
            false,
            theme,
            cx.listener(|this, _, _, cx| this.toggle_enabled(cx)),
        ))
}

fn render_auto_clean_bar(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let cur_days = view.sessions_state.auto_clean_days;
    let mut presets = div().flex().flex_wrap().items_center().gap(px(SPACE_SM));
    for &(days, label) in AUTO_CLEAN_PRESETS {
        presets = presets.child(ctx_btn(
            format!("ctx-autoclean-{days}"),
            label,
            cur_days == days,
            theme,
            cx.listener(move |this, _, _, cx| this.set_auto_clean_days(days, cx)),
        ));
    }
    let clean_label = if cur_days == 0 {
        "Clean Expired (Off)".to_string()
    } else {
        format!("Clean Expired (>{cur_days}d)")
    };
    let clean_btn = ui_button(
        "ctx-clean-expired",
        clean_label,
        ButtonTone::Secondary,
        cur_days == 0,
        theme,
        cx.listener(|this, _, _, cx| {
            if this.sessions_state.auto_clean_days > 0 {
                this.clean_expired_sessions_async(false, cx);
            }
        }),
    );
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(SPACE_SM))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Auto-clean inactive sessions"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_MD))
                .child(presets)
                .child(clean_btn),
        )
}
