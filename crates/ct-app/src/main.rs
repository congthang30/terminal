use ct_core::config::load_or_create_config;
use ct_core::logging::init_logging;
use ct_terminal_view::DEFAULT_SCROLLBACK_LINES;
use gpui::{
    App, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_platform::application;

struct BootstrapView {
    title: String,
}

impl Render for BootstrapView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .bg(rgb(0x0c0d11))
            .rounded(px(14.0))
            .border_1()
            .border_color(rgb(0x1b9bb5))
            .text_color(rgb(0xf4f8fa))
            .child(format!(
                "{} · GPUI workspace scaffold (scrollback {DEFAULT_SCROLLBACK_LINES})",
                self.title
            ))
    }
}

fn main() {
    let _log_guard = init_logging().ok();
    let config = load_or_create_config().unwrap_or_default();
    let title = config.app_title.clone();

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1672.0), px(941.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1100.0), px(650.0))),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            titlebar: None,
            ..Default::default()
        };
        let app_title = title.clone();
        cx.open_window(options, move |_, cx| {
            cx.new(|_| BootstrapView { title: app_title })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
