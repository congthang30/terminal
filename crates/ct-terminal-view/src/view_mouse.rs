use alacritty_terminal::index::Side;
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use ct_core::opener::open_external_url;
use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
};

use crate::input_encode::encode_sgr_mouse;
use crate::view::TerminalPaneView;

impl TerminalPaneView {
    pub(crate) fn position_to_cell_and_side(&self, pos: Point<Pixels>) -> (usize, usize, Side) {
        let rel_x = (f32::from(pos.x) - f32::from(self.last_bounds.origin.x)).max(0.0);
        let rel_y = (f32::from(pos.y) - f32::from(self.last_bounds.origin.y)).max(0.0);
        let cw = f32::from(self.cell_width).max(1.0);
        let ch = f32::from(self.cell_height).max(1.0);
        let col = (rel_x / cw).floor() as usize;
        let row = (rel_y / ch).floor() as usize;
        let side = if (rel_x % cw) >= cw * 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        (col, row, side)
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
        let (col, row, side) = self.position_to_cell_and_side(event.position);
        let bypass_mouse_mode = event.modifiers.shift;

        if event.button == MouseButton::Left
            && event.modifiers.control
            && let Some(link) = self.session.hovered_link_at(col, row)
        {
            if let Err(err) = open_external_url(&link.uri) {
                tracing::warn!(error = %err, "failed to open terminal URL");
            }
            return;
        }

        if !bypass_mouse_mode
            && let Some(code) = mouse_button_code(event.button)
            && let Some(seq) = encode_sgr_mouse(code, col, row, false, self.session.mode())
        {
            self.mouse_drag_button = Some(code);
            self.write_fifo(seq);
            return;
        }

        if event.button == MouseButton::Middle {
            self.paste_primary_or_clipboard(cx);
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }

        let sel_kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.hovered_link = None;
        self.is_selecting = true;
        self.session.start_selection(col, row, side, sel_kind);
        cx.notify();
    }

    fn paste_primary_or_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = read_selection_clipboard(cx) {
            self.session.clear_selection();
            self.session.scroll_to_bottom();
            self.paste_text(&text);
        }
    }

    pub(crate) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (col, row, side) = self.position_to_cell_and_side(event.position);
        if self.is_selecting {
            // WHY: releasing mouse outside the OS window may skip mouse_up; stop selecting if button is up.
            if !event.dragging() {
                self.finish_selection(cx);
                return;
            }
            self.session.update_selection(col, row, side);
            cx.notify();
            return;
        }
        if self.forward_mouse_motion(event, col, row) {
            return;
        }
        let next_link = self.session.hovered_link_at(col, row);
        if next_link != self.hovered_link {
            self.hovered_link = next_link;
            cx.notify();
        }
    }

    fn forward_mouse_motion(&mut self, event: &MouseMoveEvent, col: usize, row: usize) -> bool {
        let mode = self.session.mode();
        if event.modifiers.shift {
            return false;
        }
        if let Some(code) = self.mouse_drag_button {
            if event.pressed_button.is_none() {
                self.mouse_drag_button = None;
                return false;
            }
            if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
                && let Some(seq) = encode_sgr_mouse(32 + code, col, row, false, mode)
            {
                self.write_fifo(seq);
                return true;
            }
        } else if mode.contains(TermMode::MOUSE_MOTION)
            && let Some(seq) = encode_sgr_mouse(35, col, row, false, mode)
        {
            self.write_fifo(seq);
            return true;
        }
        false
    }

    pub(crate) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (col, row, _) = self.position_to_cell_and_side(event.position);
        if let Some(code) = self.mouse_drag_button.take()
            && let Some(seq) = encode_sgr_mouse(code, col, row, true, self.session.mode())
        {
            self.write_fifo(seq);
        }
        if self.is_selecting {
            self.finish_selection(cx);
        }
    }

    pub(crate) fn on_hover_change(
        &mut self,
        is_hovered: &bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !*is_hovered && self.hovered_link.take().is_some() {
            cx.notify();
        }
    }

    fn finish_selection(&mut self, cx: &mut Context<Self>) {
        self.is_selecting = false;
        if let Some(text) = self.session.selected_text() {
            write_primary_selection(cx, text);
        } else {
            self.session.clear_selection();
        }
        cx.notify();
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn read_selection_clipboard(cx: &mut Context<TerminalPaneView>) -> Option<String> {
    cx.read_from_primary()
        .or_else(|| cx.read_from_clipboard())
        .and_then(|item| item.text())
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn read_selection_clipboard(cx: &mut Context<TerminalPaneView>) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn write_primary_selection(cx: &mut Context<TerminalPaneView>, text: String) {
    cx.write_to_primary(gpui::ClipboardItem::new_string(text));
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn write_primary_selection(_cx: &mut Context<TerminalPaneView>, _text: String) {}

fn mouse_button_code(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => None,
    }
}
