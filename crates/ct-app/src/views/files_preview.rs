use std::path::PathBuf;

use crate::theme::ui_px as px;
use ct_core::syntax::{SyntaxTokenKind, tokenize_code};
use ct_core::views::files::FilePreview;
use gpui::{Hsla, StyledText, div, img, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};

const MAX_RENDERED_LINES: usize = 1_500;

pub fn is_image_extension(ext: Option<&str>) -> bool {
    matches!(
        ext.map(str::to_ascii_lowercase).as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico")
    )
}

pub fn format_relative_path(root: &str, full_path: &str) -> String {
    full_path
        .strip_prefix(root)
        .map(|rest| rest.trim_start_matches('/'))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(full_path)
        .to_string()
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn render_preview_body(
    preview: Option<&FilePreview>,
    extension: Option<&str>,
    error_message: Option<&str>,
    theme: &ThemeTokens,
) -> impl IntoElement {
    if let Some(err) = error_message {
        return empty_notice(err.to_string(), theme.status_error).into_any_element();
    }
    let Some(file) = preview else {
        return empty_notice(
            "Select a file in the explorer to preview its contents".to_string(),
            theme.text_dim,
        )
        .into_any_element();
    };

    if is_image_extension(extension) {
        return div()
            .flex()
            .flex_1()
            .size_full()
            .items_center()
            .justify_center()
            .p(px(SPACE_LG))
            .child(img(PathBuf::from(&file.path)).max_w_full().max_h_full())
            .into_any_element();
    }

    if file.is_binary {
        return empty_notice(
            format!(
                "Binary file ({}) — text preview unavailable",
                format_file_size(file.size_bytes)
            ),
            theme.text_muted,
        )
        .into_any_element();
    }

    let mut lines_col = div()
        .id("files-code-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .overflow_y_scroll()
        .p(px(SPACE_MD))
        .gap(px(1.0));

    for (idx, line) in file.content.lines().take(MAX_RENDERED_LINES).enumerate() {
        let tokens = tokenize_code(line, extension);
        let mut plain = String::with_capacity(line.len());
        let mut highlights = Vec::new();
        for tok in tokens {
            let start = plain.len();
            plain.push_str(&tok.text);
            let end = plain.len();
            if let Some(color) = token_color(tok.kind, theme) {
                highlights.push((
                    start..end,
                    gpui::HighlightStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                ));
            }
        }
        let line_text = if plain.is_empty() {
            " ".to_string()
        } else {
            plain
        };
        let styled = StyledText::new(line_text).with_highlights(highlights);
        lines_col = lines_col.child(
            div()
                .flex()
                .items_start()
                .gap(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .child(
                    div()
                        .w(px(44.0))
                        .flex_shrink_0()
                        .text_right()
                        .text_color(theme.text_dim)
                        .child(format!("{}", idx + 1)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.text_primary)
                        .child(styled),
                ),
        );
    }

    if file.is_truncated || file.content.lines().count() > MAX_RENDERED_LINES {
        lines_col = lines_col.child(
            div()
                .pt(px(SPACE_SM))
                .px(px(SPACE_XS))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.accent_cyan)
                .child("Preview truncated for responsiveness"),
        );
    }
    lines_col.into_any_element()
}

fn token_color(kind: SyntaxTokenKind, theme: &ThemeTokens) -> Option<Hsla> {
    match kind {
        SyntaxTokenKind::Plain => None,
        SyntaxTokenKind::Keyword => Some(theme.syn_keyword),
        SyntaxTokenKind::Type => Some(theme.syn_type),
        SyntaxTokenKind::String => Some(theme.syn_string),
        SyntaxTokenKind::Number => Some(theme.syn_number),
        SyntaxTokenKind::Comment => Some(theme.syn_comment),
        SyntaxTokenKind::Function => Some(theme.syn_function),
        SyntaxTokenKind::Property => Some(theme.syn_property),
        SyntaxTokenKind::Tag => Some(theme.syn_tag),
    }
}

fn empty_notice(text: String, color: Hsla) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .p(px(SPACE_LG))
        .text_size(px(FONT_SIZE_STATUS))
        .text_color(color)
        .child(text)
}
