use std::ops::Range;
use std::time::Duration;

use alacritty_terminal::term::TermMode;
use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent, UTF16Selection, Window,
    div, point, prelude::*, px, rgb, size,
};

use crate::colors::BG_WINDOW;
use crate::terminal_canvas::{FONT_SIZE_PX, LINE_HEIGHT_RATIO, TerminalCanvas};
use crate::terminal_engine::TerminalEngine;

pub struct TerminalView {
    pub engine: TerminalEngine,
    pub focus_handle: FocusHandle,
    pub preedit: String,
    last_bounds: Bounds<Pixels>,
    cell_width: Pixels,
    cell_height: Pixels,
    pub frame_count: u64,
    pub last_frame_us: u64,
    pub total_drained_bytes: usize,
    pub title: String,
}

impl TerminalView {
    pub fn new(engine: TerminalEngine, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let ok = this.update(cx, |view, cx| {
                    let n = view.engine.drain_output();
                    if n > 0 {
                        view.total_drained_bytes += n;
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            engine,
            focus_handle,
            preedit: String::new(),
            last_bounds: Bounds::default(),
            cell_width: px(8.0),
            cell_height: px(FONT_SIZE_PX * LINE_HEIGHT_RATIO),
            frame_count: 0,
            last_frame_us: 0,
            total_drained_bytes: 0,
            title: String::from("gpui-spike"),
        }
    }

    pub fn set_metrics(&mut self, bounds: Bounds<Pixels>, cw: Pixels, ch: Pixels) {
        self.last_bounds = bounds;
        self.cell_width = cw;
        self.cell_height = ch;
    }

    fn send_input_bytes(&mut self, bytes: &[u8]) {
        if !self.engine.is_exited()
            && let Err(err) = self.engine.write_bytes(bytes)
        {
            eprintln!("[gpui-spike] {err}");
        }
    }

    fn paste_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.engine.mode().contains(TermMode::BRACKETED_PASTE) {
            self.send_input_bytes(b"\x1b[200~");
            self.send_input_bytes(text.as_bytes());
            self.send_input_bytes(b"\x1b[201~");
        } else {
            self.send_input_bytes(text.as_bytes());
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let mods = ks.modifiers;

        if mods.shift && !mods.control && !mods.alt && ks.key == "enter" {
            self.send_input_bytes(b"\x1b\r");
            cx.stop_propagation();
            return;
        }
        if mods.control && mods.shift && !mods.alt && ks.key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                self.paste_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        if mods.control && mods.shift && !mods.alt && ks.key.eq_ignore_ascii_case("c") {
            let snap = self.engine.snapshot();
            let line = snap
                .lines
                .get(snap.cursor_row)
                .map(|l| l.text.trim_end().to_string())
                .unwrap_or_default();
            if !line.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(line));
            }
            cx.stop_propagation();
            return;
        }

        if let Some(seq) = encode_special_key(&ks.key, mods.control, mods.alt) {
            self.preedit.clear();
            self.send_input_bytes(&seq);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        if event.button == MouseButton::Middle {
            let text = cx
                .read_from_primary()
                .or_else(|| cx.read_from_clipboard())
                .and_then(|item| item.text());
            if let Some(text) = text {
                self.paste_text(&text);
            }
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y.round() as i32,
            ScrollDelta::Pixels(delta) => {
                (f32::from(delta.y) / f32::from(self.cell_height)).round() as i32
            }
        };
        if lines != 0 {
            self.engine.scroll_lines(lines);
            cx.notify();
        }
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for TerminalView {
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
            let normalized = text.replace('\u{00a0}', " ");
            self.send_input_bytes(normalized.as_bytes());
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
        let snap = self.engine.snapshot();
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

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("spike-terminal")
            .size_full()
            .bg(rgb(BG_WINDOW))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(TerminalCanvas {
                entity: cx.entity(),
            })
    }
}

fn encode_special_key(key: &str, ctrl: bool, alt: bool) -> Option<Vec<u8>> {
    if ctrl && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
    }
    let bytes: &[u8] = match key {
        "enter" => b"\r",
        "backspace" => b"\x7f",
        "tab" => b"\t",
        "escape" => b"\x1b",
        "up" => b"\x1b[A",
        "down" => b"\x1b[B",
        "right" => b"\x1b[C",
        "left" => b"\x1b[D",
        "home" => b"\x1b[H",
        "end" => b"\x1b[F",
        "pageup" => b"\x1b[5~",
        "pagedown" => b"\x1b[6~",
        "delete" => b"\x1b[3~",
        _ => {
            if alt && key.len() == 1 {
                let mut seq = Vec::with_capacity(2);
                seq.push(0x1b);
                seq.extend_from_slice(key.as_bytes());
                return Some(seq);
            }
            return None;
        }
    };
    Some(bytes.to_vec())
}
