mod bench;
mod colors;
mod terminal_canvas;
mod terminal_engine;
mod terminal_snapshot;
mod terminal_view;

use std::borrow::Cow;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, CursorStyle, Entity, Focusable, MouseButton, MouseDownEvent, ResizeEdge,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use gpui_platform::application;

use crate::colors::{ACCENT_CYAN, BG_WINDOW, BORDER_CYAN, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY};
use crate::terminal_engine::TerminalEngine;
use crate::terminal_view::TerminalView;

const FONT_JB_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const FONT_JB_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-SemiBold.ttf");
const FONT_JB_BOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");
const FONT_NERD: &[u8] = include_bytes!("../../../assets/fonts/SymbolsNerdFontMono-Regular.ttf");

const WINDOW_WIDTH: f32 = 1672.0;
const WINDOW_HEIGHT: f32 = 941.0;
const MIN_WIDTH: f32 = 1100.0;
const MIN_HEIGHT: f32 = 650.0;
const EDGE_SIZE: f32 = 6.0;
const CORNER_SIZE: f32 = 12.0;

struct SpikeRoot {
    terminal: Entity<TerminalView>,
    boot_ms: u128,
}

impl SpikeRoot {
    fn new(
        boot_start: Instant,
        cmd_override: Option<(&str, &[&str])>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, String> {
        let engine = TerminalEngine::spawn(120, 36, cmd_override)?;
        let terminal = cx.new(|cx| TerminalView::new(engine, cx));
        let focus = terminal.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        Ok(Self {
            terminal,
            boot_ms: boot_start.elapsed().as_millis(),
        })
    }

    fn render_resize_strips(&self) -> impl IntoElement {
        type Strip = (&'static str, ResizeEdge, CursorStyle);
        let edges: [Strip; 8] = [
            ("rn", ResizeEdge::Top, CursorStyle::ResizeUpDown),
            ("rs", ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
            ("rw", ResizeEdge::Left, CursorStyle::ResizeLeftRight),
            ("re", ResizeEdge::Right, CursorStyle::ResizeLeftRight),
            (
                "rnw",
                ResizeEdge::TopLeft,
                CursorStyle::ResizeUpLeftDownRight,
            ),
            (
                "rne",
                ResizeEdge::TopRight,
                CursorStyle::ResizeUpRightDownLeft,
            ),
            (
                "rsw",
                ResizeEdge::BottomLeft,
                CursorStyle::ResizeUpRightDownLeft,
            ),
            (
                "rse",
                ResizeEdge::BottomRight,
                CursorStyle::ResizeUpLeftDownRight,
            ),
        ];
        let mut root = div().absolute().inset_0();
        for (id, edge, cursor) in edges {
            let strip = div().id(id).absolute().cursor(cursor);
            let positioned = match edge {
                ResizeEdge::Top => strip
                    .top_0()
                    .left(px(CORNER_SIZE))
                    .right(px(CORNER_SIZE))
                    .h(px(EDGE_SIZE)),
                ResizeEdge::Bottom => strip
                    .bottom_0()
                    .left(px(CORNER_SIZE))
                    .right(px(CORNER_SIZE))
                    .h(px(EDGE_SIZE)),
                ResizeEdge::Left => strip
                    .left_0()
                    .top(px(CORNER_SIZE))
                    .bottom(px(CORNER_SIZE))
                    .w(px(EDGE_SIZE)),
                ResizeEdge::Right => strip
                    .right_0()
                    .top(px(CORNER_SIZE))
                    .bottom(px(CORNER_SIZE))
                    .w(px(EDGE_SIZE)),
                ResizeEdge::TopLeft => strip.top_0().left_0().w(px(CORNER_SIZE)).h(px(CORNER_SIZE)),
                ResizeEdge::TopRight => strip
                    .top_0()
                    .right_0()
                    .w(px(CORNER_SIZE))
                    .h(px(CORNER_SIZE)),
                ResizeEdge::BottomLeft => strip
                    .bottom_0()
                    .left_0()
                    .w(px(CORNER_SIZE))
                    .h(px(CORNER_SIZE)),
                ResizeEdge::BottomRight => strip
                    .bottom_0()
                    .right_0()
                    .w(px(CORNER_SIZE))
                    .h(px(CORNER_SIZE)),
            };
            root = root.child(
                positioned.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge);
                }),
            );
        }
        root
    }
}

impl Render for SpikeRoot {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let term = self.terminal.read(cx);
        let frames = term.frame_count;
        let last_us = term.last_frame_us;
        let bytes = term.total_drained_bytes;
        let header_info = format!(
            "G0 GPUI 0.3.0 · {} · boot {}ms · frames {} · paint {}us · rx {}B",
            term.title, self.boot_ms, frames, last_us, bytes
        );

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BG_WINDOW))
            .rounded(px(14.0))
            .border_1()
            .border_color(rgb(BORDER_CYAN))
            .overflow_hidden()
            .px(px(9.0))
            .pb(px(12.0))
            .child(
                div()
                    .id("spike-topbar")
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(48.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                        if event.click_count == 2 {
                            window.zoom_window();
                        } else {
                            window.start_window_move();
                        }
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(div().text_color(rgb(ACCENT_CYAN)).child("ct-terminal"))
                            .child(
                                div()
                                    .text_color(rgb(TEXT_MUTED))
                                    .text_xs()
                                    .child(header_info),
                            ),
                    )
                    .child(
                        div()
                            .id("spike-close")
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .text_color(rgb(TEXT_PRIMARY))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                cx.stop_propagation();
                                window.remove_window();
                                cx.quit();
                            })
                            .child("✕"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .mt(px(8.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(rgb(BORDER_CYAN))
                    .overflow_hidden()
                    .p(px(6.0))
                    .child(self.terminal.clone()),
            )
            .child(self.render_resize_strips())
    }
}

fn register_bundled_fonts(cx: &App) -> Result<usize, String> {
    let fonts = vec![
        Cow::Borrowed(FONT_JB_REGULAR),
        Cow::Borrowed(FONT_JB_SEMIBOLD),
        Cow::Borrowed(FONT_JB_BOLD),
        Cow::Borrowed(FONT_NERD),
    ];
    cx.text_system()
        .add_fonts(fonts)
        .map_err(|err| format!("add_fonts failed: {err:#}"))?;
    Ok(cx.text_system().all_font_names().len())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--bench") {
        if let Err(err) = bench::run_headless_benchmarks() {
            eprintln!("BENCH FAILED: {err}");
            std::process::exit(1);
        }
        return;
    }

    let smoke_ms: Option<u64> = args
        .windows(2)
        .find(|w| w[0] == "--smoke-exit-ms")
        .and_then(|w| w[1].parse().ok());
    let live_flood = args.iter().any(|arg| arg == "--live-flood");
    let boot_start = Instant::now();

    application().run(move |cx: &mut App| {
        match register_bundled_fonts(cx) {
            Ok(count) => println!("[gpui-spike] bundled fonts loaded (total families={count})"),
            Err(err) => {
                eprintln!("[gpui-spike] {err}");
                cx.quit();
                return;
            }
        }

        let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            titlebar: None,
            ..Default::default()
        };

        let open_task = cx.open_window(options, move |window, cx| {
            let cmd = if live_flood {
                Some(("sh", &["-c", "yes | head -n 500000"][..]))
            } else {
                None
            };
            cx.new(|cx| match SpikeRoot::new(boot_start, cmd, window, cx) {
                Ok(root) => root,
                Err(err) => {
                    eprintln!("[gpui-spike] init error: {err}");
                    std::process::exit(1);
                }
            })
        });

        cx.activate(true);

        if let Some(ms) = smoke_ms {
            cx.spawn(async move |cx| {
                let Ok(win_handle) = open_task.await else {
                    eprintln!("[gpui-spike] failed to open window");
                    cx.update(|cx| cx.quit());
                    return;
                };
                cx.background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
                cx.update(|cx| {
                    if let Err(err) = win_handle.update(cx, |root, _window, cx| {
                        let term = root.terminal.read(cx);
                        println!(
                            "[gpui-spike] LIVE SUMMARY: boot_ms={} frames={} last_paint_us={} drained_bytes={} exited={}",
                            root.boot_ms,
                            term.frame_count,
                            term.last_frame_us,
                            term.total_drained_bytes,
                            term.engine.is_exited()
                        );
                    }) {
                        eprintln!("[gpui-spike] window summary error: {err:#}");
                    }
                    cx.quit();
                });
            })
            .detach();
        } else {
            open_task.detach_and_log_err(cx);
        }
    });
}
