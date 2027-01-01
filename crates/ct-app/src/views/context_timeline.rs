use crate::theme::ui_px as px;
use ct_core::context::EntryKind;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_entries_column(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut kinds = div().flex().flex_wrap().gap(px(4.0));
    kinds = kinds.child(ctx_btn(
        "ctx-kind-all",
        "All",
        view.kind_filter.is_none(),
        theme,
        cx.listener(|this, _, _, cx| {
            this.kind_filter = None;
            this.next_cursor = None;
            this.refresh_workspace_async(cx);
        }),
    ));
    for kind in EntryKind::all() {
        let k = *kind;
        kinds = kinds.child(ctx_btn(
            format!("ctx-kind-{}", k.as_str()),
            k.as_str(),
            view.kind_filter == Some(k),
            theme,
            cx.listener(move |this, _, _, cx| {
                this.kind_filter = Some(k);
                this.next_cursor = None;
                this.refresh_workspace_async(cx);
            }),
        ));
    }

    let mut providers = div().flex().flex_wrap().gap(px(4.0));
    for (id, lbl, val) in [
        ("all", "All Providers", None),
        ("codex", "Codex", Some("codex")),
        ("agy", "Agy", Some("agy")),
        ("claude", "Claude", Some("claude")),
        ("gemini", "Gemini", Some("gemini")),
        ("unknown", "Unknown", Some("unknown")),
    ] {
        let active = view.provider_filter.as_deref() == val;
        let next_val = val.map(str::to_string);
        providers = providers.child(ctx_btn(
            format!("ctx-prov-{id}"),
            lbl,
            active,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.provider_filter = next_val.clone();
                this.next_cursor = None;
                this.refresh_workspace_async(cx);
            }),
        ));
    }

    let mut rows = div()
        .id("ctx-entries-scroll")
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll();
    if view.entries.is_empty() {
        rows = rows.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No shared context entries in this thread yet."),
        );
    } else {
        for item in &view.entries {
            let eref = item.entry_ref.clone();
            let selected = view
                .selected_entry
                .as_ref()
                .is_some_and(|e| e.meta.entry_ref == item.entry_ref);
            let title = item
                .title
                .clone()
                .unwrap_or_else(|| format!("{} · {}", item.kind.as_str(), item.author));
            rows = rows.child(
                div()
                    .id(SharedString::from(format!(
                        "ctx-ent-{}",
                        item.entry_ref.id.as_str()
                    )))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(if selected {
                        theme.border_focused
                    } else {
                        theme.border_subtle
                    })
                    .bg(if selected {
                        theme.bg_hover
                    } else {
                        theme.bg_overlay
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.select_entry_ref(eref.clone(), cx)),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_dim)
                            .child(format!(
                                "{} · {} · v{} · {} · {}",
                                item.kind.as_str(),
                                item.author,
                                item.entry_ref.version,
                                item.freshness.as_str(),
                                item.verification_status.as_str()
                            )),
                    ),
            );
        }
        if view.next_cursor.is_some() {
            rows = rows.child(ctx_btn(
                "ctx-load-more",
                "Load More...",
                false,
                theme,
                cx.listener(|this, _, _, cx| this.load_more_entries_async(cx)),
            ));
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(260.0))
        .min_h_0()
        .gap(px(SPACE_SM))
        .p(px(SPACE_SM))
        .border_r_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_XS))
                .child(div().flex_1().child(view.search_input.clone()))
                .child(ctx_btn(
                    "ctx-search-go",
                    "Search",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.next_cursor = None;
                        this.refresh_workspace_async(cx);
                    }),
                ))
                .child(ctx_btn(
                    "ctx-search-clear",
                    "Clear",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.search_input.update(cx, |f, cx| f.clear(cx));
                        this.kind_filter = None;
                        this.provider_filter = None;
                        this.next_cursor = None;
                        this.refresh_workspace_async(cx);
                    }),
                )),
        )
        .child(ctx_btn(
            "ctx-toggle-filters",
            if view.show_filters {
                "Hide filters"
            } else if view.kind_filter.is_some() || view.provider_filter.is_some() {
                "Filters applied"
            } else {
                "Filters"
            },
            view.show_filters || view.kind_filter.is_some() || view.provider_filter.is_some(),
            theme,
            cx.listener(|this, _, _, cx| {
                this.show_filters = !this.show_filters;
                cx.notify();
            }),
        ))
        .when(view.show_filters, |el| el.child(kinds).child(providers))
        .child(rows)
}
