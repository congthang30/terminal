use std::borrow::Cow;

use ct_core::config::load_or_create_config;
use ct_core::logging::init_logging;
use ct_core::pty::PaneId;
use ct_terminal_view::{
    TerminalLaunchConfig, TerminalPalette, TerminalPaneCallbacks, TerminalPaneView,
};
use gpui::{
    App, Bounds, Context, Entity, Focusable, Window, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_platform::application;

const FONT_JB_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const FONT_JB_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-SemiBold.ttf");
const FONT_JB_BOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");
const FONT_NERD: &[u8] = include_bytes!("../../../assets/fonts/SymbolsNerdFontMono-Regular.ttf");

struct SinglePaneShell {
    terminal: Entity<TerminalPaneView>,
}

impl Render for SinglePaneShell {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x0c0d11))
            .rounded(px(14.0))
            .border_1()
            .border_color(rgb(0x1b9bb5))
            .p(px(9.0))
            .overflow_hidden()
            .child(self.terminal.clone())
    }
}

fn main() {
    let _log_guard = init_logging().ok();
    let config = load_or_create_config().unwrap_or_default();

    application().run(move |cx: &mut App| {
        if let Err(err) = cx.text_system().add_fonts(vec![
            Cow::Borrowed(FONT_JB_REGULAR),
            Cow::Borrowed(FONT_JB_SEMIBOLD),
            Cow::Borrowed(FONT_JB_BOLD),
            Cow::Borrowed(FONT_NERD),
        ]) {
            eprintln!("[ct-terminal] failed to register bundled fonts: {err:#}");
        }

        let bounds = Bounds::centered(None, size(px(1672.0), px(941.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1100.0), px(650.0))),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            titlebar: None,
            ..Default::default()
        };
        let cfg = config.clone();
        cx.open_window(options, move |window, cx| {
            let pane_id = PaneId::generated("pane", 1);
            let launch = TerminalLaunchConfig {
                pane_id,
                cwd: Some(cfg.workspace_root.clone()),
                shell: None,
                startup_cmd: None,
            };
            let terminal = cx.new(|cx| {
                TerminalPaneView::new(
                    launch,
                    f32::from(cfg.font_size),
                    TerminalPalette::cyan_neon(),
                    cfg.shortcuts.clone(),
                    TerminalPaneCallbacks::default(),
                    cx,
                )
            });
            let handle = terminal.read(cx).focus_handle(cx);
            handle.focus(window, cx);
            cx.new(|_| SinglePaneShell { terminal })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
