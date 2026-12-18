use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::TermMode;
use ct_core::shortcuts::{KeyInput, match_global_shortcut, matches_shortcut_binding};
use gpui::{ClipboardItem, Context, ExternalPaths, KeyDownEvent, ScrollDelta, ScrollEvent, Window};

use crate::input_encode::{encode_key_sequence, encode_sgr_mouse, format_dropped_paths};
use crate::view::TerminalPaneView;

impl TerminalPaneView {
    pub(crate) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let mods = ks.modifiers;
        let input = KeyInput {
            key: &ks.key,
            ctrl: mods.control,
            shift: mods.shift,
            alt: mods.alt,
            meta: mods.platform,
        };

        if self.session.is_exited() && ks.key == "enter" && !mods.control && !mods.alt {
            self.restart(cx);
            cx.stop_propagation();
            return;
        }
        if match_global_shortcut(input, &self.shortcuts).is_some() {
            return;
        }
        if self.handle_scrollback_shortcut(&ks.key, mods.shift, mods.control, mods.alt, cx) {
            return;
        }
        if self.handle_clipboard_shortcut(input, cx) {
            return;
        }
        if let Some(seq) = encode_key_sequence(
            &ks.key,
            mods.control,
            mods.alt,
            mods.shift,
            self.session.mode(),
            &self.shortcuts.newline_sequence,
        ) {
            self.preedit.clear();
            self.session.clear_selection();
            self.session.scroll_to_bottom();
            self.write_fifo(seq);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn handle_scrollback_shortcut(
        &mut self,
        key: &str,
        shift: bool,
        ctrl: bool,
        alt: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !shift || ctrl || alt || self.session.mode().contains(TermMode::ALT_SCREEN) {
            return false;
        }
        let scroll = match key {
            "pageup" => Scroll::PageUp,
            "pagedown" => Scroll::PageDown,
            "home" => Scroll::Top,
            "end" => Scroll::Bottom,
            _ => return false,
        };
        self.session.scroll_display(scroll);
        self.hovered_link = None;
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn handle_clipboard_shortcut(&mut self, input: KeyInput<'_>, cx: &mut Context<Self>) -> bool {
        if matches_shortcut_binding(input, &self.shortcuts.copy)
            && let Some(selected) = self.session.selected_text()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
            cx.stop_propagation();
            return true;
        }
        if matches_shortcut_binding(input, &self.shortcuts.paste) {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.session.clear_selection();
                self.session.scroll_to_bottom();
                self.paste_text(&text);
            }
            cx.stop_propagation();
            return true;
        }
        false
    }

    pub(crate) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_y = match event.delta {
            ScrollDelta::Lines(delta) => {
                self.scroll_pixel_remainder = 0.0;
                delta.y
            }
            ScrollDelta::Pixels(delta) => {
                let total = self.scroll_pixel_remainder
                    + f32::from(delta.y) / f32::from(self.cell_height).max(1.0);
                let whole = total.trunc();
                self.scroll_pixel_remainder = total - whole;
                whole
            }
        };
        if event.modifiers.control && delta_y != 0.0 {
            if let Some(cb) = &self.callbacks.on_font_delta {
                cb(if delta_y > 0.0 { 1 } else { -1 });
            }
            cx.stop_propagation();
            return;
        }
        let lines = delta_y.round() as i32;
        if lines == 0 {
            return;
        }
        self.hovered_link = None;
        if self.session.mode().intersects(TermMode::MOUSE_MODE) {
            let (col, row, _) = self.position_to_cell_and_side(event.position);
            let button = if lines > 0 { 64 } else { 65 };
            if let Some(seq) = encode_sgr_mouse(button, col, row, false, self.session.mode()) {
                self.write_fifo(seq);
            }
            return;
        }
        self.session.scroll_display(Scroll::Delta(lines));
        cx.notify();
    }

    pub(crate) fn on_external_paths_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        if let Some(cb) = &self.callbacks.on_focus {
            cb(self.session.pane_id());
        }
        let formatted = format_dropped_paths(paths.paths());
        if !formatted.is_empty() {
            self.session.clear_selection();
            self.session.scroll_to_bottom();
            self.paste_text(&formatted);
        }
        cx.stop_propagation();
        cx.notify();
    }
}
