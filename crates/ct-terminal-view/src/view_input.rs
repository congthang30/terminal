use std::ops::Range;

use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use ct_core::opener::open_external_url;
use ct_core::shortcuts::{KeyInput, match_global_shortcut, matches_shortcut_binding};
use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, ExternalPaths, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    UTF16Selection, Window, point, size,
};

use crate::input_encode::{
    encode_key_sequence, encode_sgr_mouse, format_dropped_paths, normalize_ime_text,
};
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
        if matches_shortcut_binding(input, &self.shortcuts.copy)
            && let Some(selected) = self.session.selected_text()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
            cx.stop_propagation();
            return;
        }
        if matches_shortcut_binding(input, &self.shortcuts.paste) {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.paste_text(&text);
            }
            cx.stop_propagation();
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
            self.write_fifo(seq);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(crate) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        if let Some(cb) = &self.callbacks.on_focus {
            cb(self.session.pane_id());
        }
        if event.button == MouseButton::Middle {
            let text = cx
                .read_from_primary()
                .or_else(|| cx.read_from_clipboard())
                .and_then(|item| item.text());
            if let Some(text) = text {
                self.paste_text(&text);
            }
            return;
        }
        let (col, row) = self.position_to_cell(event.position);
        if event.modifiers.control
            && let Some(url) = self.session.hyperlink_at(col, row)
        {
            if let Err(err) = open_external_url(&url) {
                tracing::warn!(error = %err, "failed to open terminal URL");
            }
            return;
        }
        if let Some(seq) = encode_sgr_mouse(0, col, row, false, self.session.mode()) {
            self.write_fifo(seq);
            return;
        }
        let sel_kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.is_selecting = true;
        self.session.start_selection(col, row, sel_kind);
        cx.notify();
    }

    pub(crate) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_selecting {
            return;
        }
        let (col, row) = self.position_to_cell(event.position);
        self.session.update_selection(col, row);
        cx.notify();
    }

    pub(crate) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (col, row) = self.position_to_cell(event.position);
        if let Some(seq) = encode_sgr_mouse(0, col, row, true, self.session.mode()) {
            self.write_fifo(seq);
        }
        if self.is_selecting {
            self.is_selecting = false;
            if self.session.selected_text().is_none() {
                self.session.clear_selection();
            }
            cx.notify();
        }
    }

    pub(crate) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_y = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => f32::from(delta.y) / f32::from(self.cell_height).max(1.0),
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
        if self.session.mode().intersects(TermMode::MOUSE_MODE) {
            let (col, row) = self.position_to_cell(event.position);
            let button = if lines > 0 { 64 } else { 65 };
            if let Some(seq) = encode_sgr_mouse(button, col, row, false, self.session.mode()) {
                self.write_fifo(seq);
            }
            return;
        }
        self.session.scroll_lines(lines);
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
            self.paste_text(&formatted);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for TerminalPaneView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.preedit.clone())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self.preedit.encode_utf16().count();
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.preedit.is_empty()).then(|| 0..self.preedit.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !self.preedit.is_empty() {
            self.preedit.clear();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preedit.clear();
        if !text.is_empty() {
            let normalized = normalize_ime_text(text);
            self.write_fifo(normalized.into_bytes());
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        new_text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preedit = new_text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let snap = self.session.snapshot(&self.palette);
        let x = bounds.origin.x + self.cell_width * snap.cursor_col as f32;
        let y = bounds.origin.y + self.cell_height * snap.cursor_row as f32;
        Some(Bounds::new(
            point(x, y),
            size(self.cell_width, self.cell_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }
}
