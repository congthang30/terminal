use std::sync::Arc;

use crate::theme::ui_px as px;
use gpui::{
    App, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*,
};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_XS, ThemeTokens,
};

pub type TextCallback = Arc<dyn Fn(String) + Send + Sync>;

pub struct InlineTextField {
    id: SharedString,
    placeholder: String,
    value: String,
    focus_handle: FocusHandle,
    theme: ThemeTokens,
    on_change: Option<TextCallback>,
    on_submit: Option<TextCallback>,
}

impl InlineTextField {
    pub fn new(
        id: impl Into<SharedString>,
        placeholder: impl Into<String>,
        theme: ThemeTokens,
        on_change: Option<TextCallback>,
        on_submit: Option<TextCallback>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            placeholder: placeholder.into(),
            value: String::new(),
            focus_handle: cx.focus_handle(),
            theme,
            on_change,
            on_submit,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn with_value(mut self, initial: impl Into<String>) -> Self {
        self.value = initial.into();
        self
    }

    pub fn set_value(&mut self, value: String, cx: &mut Context<Self>) {
        self.value = value;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.value.clear();
        if let Some(cb) = &self.on_change {
            cb(String::new());
        }
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.modifiers.control && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let single_line = text.replace(['\r', '\n'], " ");
                self.value.push_str(&single_line);
                if let Some(cb) = &self.on_change {
                    cb(self.value.clone());
                }
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if ks.modifiers.control && ks.key.eq_ignore_ascii_case("c") {
            if !self.value.is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.value.clone()));
            }
            cx.stop_propagation();
            return;
        }
        if ks.modifiers.control && ks.key.eq_ignore_ascii_case("u") {
            self.clear(cx);
            cx.stop_propagation();
            return;
        }
        if ks.modifiers.control && ks.key == "backspace" {
            delete_last_word(&mut self.value);
            if let Some(cb) = &self.on_change {
                cb(self.value.clone());
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        match ks.key.as_str() {
            "enter" => {
                if let Some(cb) = &self.on_submit {
                    cb(self.value.clone());
                    cx.stop_propagation();
                }
            }
            "backspace" => {
                self.value.pop();
                if let Some(cb) = &self.on_change {
                    cb(self.value.clone());
                }
                cx.stop_propagation();
                cx.notify();
            }
            "escape" => {
                if !self.value.is_empty() {
                    self.clear(cx);
                    cx.stop_propagation();
                }
            }
            _ => {
                if !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && let Some(ch) = &ks.key_char
                {
                    self.value.push_str(ch);
                    if let Some(cb) = &self.on_change {
                        cb(self.value.clone());
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }
        }
    }
}

impl Focusable for InlineTextField {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for InlineTextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        let is_empty = self.value.is_empty();
        let display = if is_empty {
            self.placeholder.clone()
        } else if is_focused {
            format!("{}▏", self.value)
        } else {
            self.value.clone()
        };

        div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .w_full()
            .h(px(CONTROL_HEIGHT))
            .px(px(SPACE_MD))
            .py(px(SPACE_XS))
            .rounded(px(RADIUS_CONTROL))
            .bg(self.theme.bg_input)
            .border_1()
            .border_color(if is_focused {
                self.theme.border_focus_ring
            } else {
                self.theme.border_subtle
            })
            .text_size(px(FONT_SIZE_STATUS))
            .text_color(if is_empty {
                self.theme.text_dim
            } else {
                self.theme.text_primary
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .cursor_text()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }),
            )
            .child(display)
    }
}

pub(crate) fn delete_last_word(value: &mut String) {
    let trimmed = value.trim_end();
    let cut = trimmed
        .char_indices()
        .rev()
        .find(|&(_, ch)| ch.is_whitespace())
        .map(|(idx, ch)| idx + ch.len_utf8())
        .unwrap_or(0);
    value.truncate(cut);
}

#[cfg(test)]
mod tests {
    use super::delete_last_word;

    #[test]
    fn delete_last_word_handles_multibyte_unicode_whitespace_safely() {
        let mut s = "hello\u{3000}world".to_string();
        delete_last_word(&mut s);
        assert_eq!(s, "hello\u{3000}");

        let mut nbsp = "Tiếng\u{00a0}Việt  ".to_string();
        delete_last_word(&mut nbsp);
        assert_eq!(nbsp, "Tiếng\u{00a0}");

        let mut single = "onlyword".to_string();
        delete_last_word(&mut single);
        assert_eq!(single, "");
    }
}
