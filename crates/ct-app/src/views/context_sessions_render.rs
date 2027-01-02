use ct_core::context::ContextSessionLifecycle;
use gpui::{Context, FontWeight, div, prelude::*};

use crate::theme::ui_px as px;
use crate::theme::{FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_SM, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_state::format_storage_kb;
use crate::views::context_sessions_state::{ContextSessionUiRow, format_last_active};
use crate::views::context_view::ContextPanelView;
use crate::views::primitives::{ButtonTone, NoticeTone, ui_button, ui_notice};

pub(crate) fn render_context_sessions_section(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut section = div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(SPACE_SM))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Workspace Context Sessions"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("New agents use the Selected session. Running tabs stay on their bound session without restarting PTY."),
        )
        .child(render_session_create_bar(view, theme, cx));

    let mut list = div().flex().flex_col().w_full().gap(px(SPACE_XS));
    for row in &view.sessions_state.rows {
        list = list.child(render_session_row(view, row, theme, cx));
    }
    section = section.child(list);
    section
}

fn render_session_create_bar(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .w_full()
        .child(div().w(px(220.0)).child(view.new_session_input.clone()))
        .child(ctx_btn(
            "ctx-ses-new",
            "+ New Session",
            false,
            theme,
            cx.listener(|this, _, _, cx| this.create_context_session_async(cx)),
        ))
        .child(ctx_btn(
            "ctx-ses-rename",
            "Rename Selected",
            false,
            theme,
            cx.listener(|this, _, _, cx| this.rename_selected_context_session_async(cx)),
        ))
}

fn render_session_row(
    view: &ContextPanelView,
    row: &ContextSessionUiRow,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rec = &row.record;
    let sid = rec.session_id.clone();
    let is_selected = rec.is_selected;
    let is_pinned = rec.is_pinned;
    let is_in_use = row.in_use_count > 0;
    let is_protected = is_selected || is_pinned || is_in_use;
    let is_pending_del = view.sessions_state.pending_delete_id.as_ref() == Some(&sid);
    let age_label = format_last_active(rec.last_active_at_ms);
    let size_label = format_storage_kb(row.storage_bytes);

    let mut badges = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_XS))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(rec.name.clone()),
        );
    if is_selected {
        badges = badges.child(badge_pill("Selected", theme.status_ready, theme));
    }
    if is_in_use {
        badges = badges.child(badge_pill(
            &format!("In Use ({})", row.in_use_count),
            theme.accent_cyan,
            theme,
        ));
    }
    if is_pinned {
        badges = badges.child(badge_pill("Pinned", theme.text_muted, theme));
    }
    if rec.lifecycle == ContextSessionLifecycle::DeleteFailed {
        badges = badges.child(badge_pill("Delete Failed", theme.status_error, theme));
    }

    let sid_sel = sid.clone();
    let sid_pin = sid.clone();
    let mut actions = div().flex().items_center().gap(px(SPACE_XS));
    if !is_selected && rec.lifecycle == ContextSessionLifecycle::Active {
        actions = actions.child(ctx_btn(
            format!("ctx-ses-sel-{}", sid.as_str()),
            "Select",
            false,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.select_context_session_async(sid_sel.clone(), cx);
            }),
        ));
    }
    if rec.lifecycle == ContextSessionLifecycle::Active {
        actions = actions.child(ctx_btn(
            format!("ctx-ses-pin-{}", sid.as_str()),
            if is_pinned { "Unpin" } else { "Pin" },
            is_pinned,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.toggle_pin_context_session_async(sid_pin.clone(), !is_pinned, cx);
            }),
        ));
    }
    if !is_protected {
        actions = render_delete_controls(actions, &sid, rec.lifecycle, is_pending_del, theme, cx);
    }

    let mut card = div()
        .flex()
        .flex_col()
        .w_full()
        .p(px(SPACE_SM))
        .gap(px(SPACE_XS))
        .rounded(px(RADIUS_SM))
        .bg(theme.bg_pane_header)
        .border_1()
        .border_color(if is_selected {
            theme.accent_cyan
        } else {
            theme.border_subtle
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(SPACE_SM))
                .child(badges)
                .child(actions),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(format!("{size_label} · Last active: {age_label}")),
        );
    if let Some(err) = &rec.last_error {
        card = card.child(ui_notice(
            NoticeTone::Error,
            "Deletion error",
            err.clone(),
            theme,
        ));
    }
    card
}

fn render_delete_controls(
    actions: gpui::Div,
    sid: &ct_core::context::ContextSessionId,
    lifecycle: ContextSessionLifecycle,
    is_pending_del: bool,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> gpui::Div {
    let sid_del = sid.clone();
    if is_pending_del {
        return actions
            .child(ui_button(
                format!("ctx-ses-confirm-del-{}", sid.as_str()),
                "Confirm Delete",
                ButtonTone::Danger,
                false,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.confirm_delete_context_session_async(sid_del.clone(), cx);
                }),
            ))
            .child(ctx_btn(
                format!("ctx-ses-cancel-del-{}", sid.as_str()),
                "Cancel",
                false,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.sessions_state.pending_delete_id = None;
                    cx.notify();
                }),
            ));
    }
    let label = if lifecycle == ContextSessionLifecycle::DeleteFailed {
        "Retry Delete"
    } else {
        "Delete"
    };
    actions.child(ui_button(
        format!("ctx-ses-del-{}", sid.as_str()),
        label,
        ButtonTone::Danger,
        false,
        theme,
        cx.listener(move |this, _, _, cx| {
            this.sessions_state.pending_delete_id = Some(sid_del.clone());
            cx.notify();
        }),
    ))
}

fn badge_pill(label: &str, color: gpui::Hsla, theme: &ThemeTokens) -> impl IntoElement + use<> {
    div()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(RADIUS_SM))
        .bg(theme.bg_window)
        .border_1()
        .border_color(color)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(color)
        .child(label.to_string())
}
