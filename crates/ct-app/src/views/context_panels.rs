use gpui::{ClipboardItem, Context, FontWeight, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_preview_pane(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut pane = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(280.0))
        .min_h_0()
        .gap(px(SPACE_SM))
        .p(px(SPACE_MD))
        .overflow_hidden();

    let Some(read) = &view.selected_entry else {
        if let Some(ref summary) = view.thread_summary_text {
            return pane
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("L1 Thread Summary (Template · Source-Attributed)"),
                )
                .child(
                    div()
                        .id("ctx-summary-scroll")
                        .flex_1()
                        .min_h_0()
                        .p(px(SPACE_SM))
                        .rounded(px(RADIUS_CONTROL))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_overlay)
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_primary)
                        .overflow_y_scroll()
                        .child(summary.clone()),
                );
        }
        return pane.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(
                    "Select a timeline item or click 'L1 Summary' to inspect plain-text context.",
                ),
        );
    };
    let meta = &read.meta;
    let entry_id = meta.entry_ref.id.clone();
    let is_confirming_del = view.pending_delete_id.as_deref() == Some(entry_id.as_str());
    let copy_body = read.body.clone();
    let has_more_preview = read.truncated && read.next.is_some();
    let loaded_bytes = read.body.len();
    let details_line = read.details.as_ref().map(|d| {
        let mut parts = Vec::new();
        if let Some(ch) = &d.changes
            && !ch.is_empty()
        {
            let files: Vec<&str> = ch.iter().map(|c| c.file.as_str()).collect();
            parts.push(format!("Reported files: {}", files.join(", ")));
        }
        if let Some(t) = &d.tests {
            parts.push(format!(
                "Reported tests: {} passed / {} failed",
                t.passed, t.failed
            ));
        }
        if let Some(ki) = &d.known_issues
            && !ki.is_empty()
        {
            parts.push(format!("Issues: {}", ki.join("; ")));
        }
        parts.join("  |  ")
    });

    pane = pane
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(SPACE_SM))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(
                            meta.title
                                .clone()
                                .unwrap_or_else(|| meta.kind.as_str().to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_XS))
                        .child(ctx_btn(
                            "ctx-copy-entry",
                            "Copy",
                            false,
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_body.clone()));
                                this.status_notice =
                                    Some("Copied authorized entry content to clipboard.".into());
                                cx.notify();
                            }),
                        ))
                        .child(ctx_btn(
                            "ctx-delete-entry",
                            if is_confirming_del {
                                "Confirm Delete"
                            } else {
                                "Delete"
                            },
                            is_confirming_del,
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                if this.pending_delete_id.as_deref() == Some(entry_id.as_str()) {
                                    this.confirm_delete_selected_entry(entry_id.clone(), cx);
                                } else {
                                    this.pending_delete_id = Some(entry_id.as_str().to_string());
                                    cx.notify();
                                }
                            }),
                        )),
                ),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(format!(
                    "Ref: {}@v{} | Author: {} | Source: {} | Freshness: {} | Verification: {} | Rev: {}",
                    meta.entry_ref.id.as_str(),
                    meta.entry_ref.version,
                    meta.author,
                    meta.source.as_str(),
                    meta.freshness.as_str(),
                    meta.verification_status.as_str(),
                    meta.created_revision
                )),
        )
        .child(
            div()
                .id("ctx-preview-body-scroll")
                .flex_1()
                .min_h_0()
                .p(px(SPACE_SM))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_overlay)
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_primary)
                .overflow_y_scroll()
                .child(read.body.clone()),
        );

    if read.truncated {
        let mut tr_row = div().flex().items_center().gap(px(SPACE_SM)).child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_busy)
                .child(format!("Preview truncated ({loaded_bytes} bytes loaded).")),
        );
        if has_more_preview {
            tr_row = tr_row.child(ctx_btn(
                "ctx-preview-more",
                "Load More Preview",
                true,
                theme,
                cx.listener(|this, _, _, cx| this.load_more_preview_async(cx)),
            ));
        }
        pane = pane.child(tr_row);
    }
    if let Some(dline) = details_line.filter(|s| !s.is_empty()) {
        pane = pane.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(dline),
        );
    }

    if let Some(parents) = &meta.parent_refs {
        let mut p_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_XS))
            .child(
                div()
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .child("Parents:"),
            );
        for pref in parents {
            let target = pref.clone();
            p_row = p_row.child(ctx_btn(
                format!("ctx-parent-{}", pref.id.as_str()),
                format!("{}@v{}", pref.id.as_str(), pref.version),
                false,
                theme,
                cx.listener(move |this, _, _, cx| this.select_entry_ref(target.clone(), cx)),
            ));
        }
        pane = pane.child(p_row);
    }

    if !view.series_history.is_empty() {
        let hist_text = view
            .series_history
            .iter()
            .map(|h| {
                format!(
                    "v{} ({}, rev {})",
                    h.entry_ref.version,
                    h.lifecycle.as_str(),
                    h.created_revision
                )
            })
            .collect::<Vec<_>>()
            .join("  →  ");
        pane = pane.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(format!("History: {hist_text}")),
        );
    }
    pane
}
