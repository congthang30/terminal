use gpui::{Context, div, prelude::*, px};

use crate::theme::{FONT_SIZE_SMALL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens};
use crate::views::context_access_panel::render_access_panel;
use crate::views::context_inbox_render::render_inbox_panel;
use crate::views::context_panels::render_preview_pane;
use crate::views::context_render::ctx_btn;
use crate::views::context_threads_render::{render_manual_share_panel, render_threads_sidebar};
use crate::views::context_timeline::render_entries_column;
use crate::views::context_view::{AdvancedSubPanel, ContextPanelView};

fn adv_tab_btn(
    id: &'static str,
    label: String,
    tab: AdvancedSubPanel,
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> gpui::AnyElement {
    ctx_btn(
        id,
        label,
        view.advanced_tab == tab,
        theme,
        cx.listener(move |this, _, _, cx| {
            this.advanced_tab = tab;
            cx.notify();
        }),
    )
    .into_any_element()
}

pub(crate) fn render_advanced_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mcp_on = view.runtime_state.mcp_enabled;
    let mcp_label = if mcp_on {
        "MCP Adapter & Pairing (ON)".to_string()
    } else {
        "MCP Adapter & Pairing (OFF)".to_string()
    };
    let sub_bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .px(px(SPACE_LG))
        .py(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_overlay)
        .child(adv_tab_btn(
            "adv-mcp",
            mcp_label,
            AdvancedSubPanel::McpAdapter,
            view,
            theme,
            cx,
        ))
        .child(adv_tab_btn(
            "adv-docs",
            "Shared Documents".into(),
            AdvancedSubPanel::Documents,
            view,
            theme,
            cx,
        ))
        .child(adv_tab_btn(
            "adv-share",
            "Manual Share".into(),
            AdvancedSubPanel::ManualShare,
            view,
            theme,
            cx,
        ))
        .child(adv_tab_btn(
            "adv-handoff",
            format!("Agent Handoff ({})", view.tasks.len()),
            AdvancedSubPanel::Handoff,
            view,
            theme,
            cx,
        ))
        .child(adv_tab_btn(
            "adv-export",
            "Export & Projections".into(),
            AdvancedSubPanel::ExportProjections,
            view,
            theme,
            cx,
        ));

    let content = match view.advanced_tab {
        AdvancedSubPanel::McpAdapter => div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_LG))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(ctx_btn(
                        "adv-toggle-mcp",
                        if view.runtime_state.is_mcp_toggling {
                            "Updating MCP..."
                        } else if mcp_on {
                            "Disable MCP Adapter"
                        } else {
                            "Enable MCP Adapter"
                        },
                        mcp_on,
                        theme,
                        cx.listener(|this, _, _, cx| this.toggle_mcp_adapter_mode(cx)),
                    ))
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(if mcp_on {
                                "MCP stdio & local Bootstrap IPC are active."
                            } else {
                                "MCP is OFF (default). Native Shared State Runtime remains active."
                            }),
                    ),
            )
            .child(render_access_panel(view, theme, cx))
            .into_any_element(),
        AdvancedSubPanel::Documents => div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(render_threads_sidebar(view, theme, cx))
            .child(render_entries_column(view, theme, cx))
            .child(render_preview_pane(view, theme, cx))
            .into_any_element(),
        AdvancedSubPanel::ManualShare => {
            render_manual_share_panel(view, theme, cx).into_any_element()
        }
        AdvancedSubPanel::Handoff => render_inbox_panel(view, theme, cx).into_any_element(),
        AdvancedSubPanel::ExportProjections => div()
            .flex()
            .flex_col()
            .flex_1()
            .p(px(SPACE_LG))
            .gap(px(SPACE_MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(ctx_btn(
                        "adv-gen-proj",
                        "Generate .ct-context/ Projections",
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| this.generate_projections_async(cx)),
                    ))
                    .child(ctx_btn(
                        "adv-git-snap",
                        "Capture Git Evidence Snapshot",
                        false,
                        theme,
                        cx.listener(|this, _, _, cx| this.capture_git_evidence_snapshot(cx)),
                    )),
            )
            .child(
                div()
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_muted)
                    .child("SQLite remains canonical. Generated .ct-context/ files are optional one-way projections."),
            )
            .into_any_element(),
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(sub_bar)
        .child(content)
}
