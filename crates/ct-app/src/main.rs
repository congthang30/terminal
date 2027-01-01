mod app;
mod app_agents;
mod app_context;
mod app_context_launch;
mod app_context_restore;
mod app_lifecycle;
mod app_nav;
mod app_shortcuts;
mod app_workspaces;
mod assets;
mod chrome;
mod command_palette;
mod command_palette_render;
mod home_actions;
mod home_layout;
mod home_view;
mod modal_keys;
mod nav;
mod pane_tile;
mod popovers;
mod sidebar_rail;
mod statusbar;
mod theme;
mod theme_contrast;
mod theme_presets;
mod theme_presets_classic;
mod theme_presets_modern;
mod topbar;
mod views;
mod workspace_picker;

use ct_core::config::{load_or_create_config, load_or_create_session};
use ct_core::logging::init_logging;
use gpui::{
    App, Bounds, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
    prelude::*, px, size,
};
use gpui_platform::application;

use crate::app::CtTerminalApp;
use crate::assets::{EmbeddedAssets, register_bundled_fonts};
use crate::theme::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};

fn main() {
    let _log_guard = init_logging().ok();
    let (config, config_load_error) = match load_or_create_config() {
        Ok(cfg) => (cfg, None),
        Err(err) => {
            tracing::error!(error = %err, "failed to load config.toml; using defaults");
            (
                ct_core::config_types::AppConfig::default(),
                Some(err.to_string()),
            )
        }
    };
    let (session, session_load_error) = match load_or_create_session(&config) {
        Ok(sess) => (sess, None),
        Err(err) => {
            tracing::error!(error = %err, "failed to load session; entering session recovery mode");
            (
                ct_core::config_types::SessionState::from_config(&config),
                Some(err.to_string()),
            )
        }
    };

    application()
        .with_assets(EmbeddedAssets)
        .run(move |cx: &mut App| {
            register_bundled_fonts(cx);
            let bounds = Bounds::centered(
                None,
                size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)),
                cx,
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                window_background: WindowBackgroundAppearance::Transparent,
                window_decorations: Some(WindowDecorations::Client),
                titlebar: None,
                app_id: Some("com.congthang.ct-terminal".to_string()),
                ..Default::default()
            };
            let cfg = config.clone();
            let sess = session.clone();
            let cfg_err = config_load_error.clone();
            let sess_err = session_load_error.clone();
            cx.open_window(options, move |window, cx| {
                let app_entity =
                    cx.new(|cx| CtTerminalApp::new(cfg, sess, cfg_err, sess_err, window, cx));
                let close_ref = app_entity.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    let busy = close_ref.read(cx).total_busy_panes(cx);
                    if busy > 0 {
                        close_ref.update(cx, |app, cx| app.request_close_window(window, cx));
                        return false;
                    }
                    close_ref.update(cx, |app, cx| app.force_quit(window, cx));
                    true
                });
                app_entity
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
