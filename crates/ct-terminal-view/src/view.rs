use std::sync::Arc;
use std::time::Duration;

use ct_core::config_types::ShortcutsConfig;
use ct_core::pty::PaneId;
use gpui::{
    App, Bounds, Context, ExternalPaths, FocusHandle, Focusable, MouseButton, Pixels, SharedString,
    Window, div, prelude::*, px,
};

use crate::canvas::{LINE_HEIGHT_RATIO, TerminalCanvas};
use crate::input_encode::wrap_paste_bytes;
use crate::links::HoveredLink;
use crate::palette::TerminalPalette;
use crate::session::TerminalSession;
use crate::session_sink::{TerminalLaunchConfig, TerminalRuntimeInfo};
use crate::snapshot::RenderSnapshot;

const DRAIN_TICK: Duration = Duration::from_millis(8);

pub type PaneEventCallback = Arc<dyn Fn(&PaneId) + Send + Sync>;
pub type PaneTitleCallback = Arc<dyn Fn(&PaneId, String) + Send + Sync>;
pub type FontDeltaCallback = Arc<dyn Fn(i8) + Send + Sync>;

#[derive(Default)]
pub struct TerminalPaneCallbacks {
    pub on_focus: Option<PaneEventCallback>,
    pub on_title: Option<PaneTitleCallback>,
    pub on_status_changed: Option<PaneEventCallback>,
    pub on_font_delta: Option<FontDeltaCallback>,
}

pub struct TerminalPaneView {
    pub(crate) session: TerminalSession,
    pub(crate) palette: TerminalPalette,
    pub(crate) shortcuts: ShortcutsConfig,
    pub(crate) callbacks: TerminalPaneCallbacks,
    pub(crate) focus_handle: FocusHandle,
    font_size_px: f32,
    pub(crate) preedit: String,
    pub(crate) last_bounds: Bounds<Pixels>,
    pub(crate) cell_width: Pixels,
    pub(crate) cell_height: Pixels,
    pub(crate) is_selecting: bool,
    pub(crate) hovered_link: Option<HoveredLink>,
    pub(crate) scroll_pixel_remainder: f32,
    pub(crate) mouse_drag_button: Option<u8>,
}

impl TerminalPaneView {
    pub fn new(
        launch: TerminalLaunchConfig,
        font_size_px: f32,
        palette: TerminalPalette,
        shortcuts: ShortcutsConfig,
        callbacks: TerminalPaneCallbacks,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = TerminalSession::spawn(launch, 80, 24);
        let focus_handle = cx.focus_handle();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DRAIN_TICK).await;
                let keep_going = this.update(cx, |view, cx| {
                    let drain = view.session.drain_frame();
                    if let Some(title) = drain.new_title
                        && let Some(cb) = &view.callbacks.on_title
                    {
                        cb(view.session.pane_id(), title);
                    }
                    if drain.exited.is_some()
                        && let Some(cb) = &view.callbacks.on_status_changed
                    {
                        cb(view.session.pane_id());
                    }
                    if drain.bytes_drained > 0 || drain.exited.is_some() {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            session,
            palette,
            shortcuts,
            callbacks,
            focus_handle,
            font_size_px: font_size_px.clamp(8.0, 32.0),
            preedit: String::new(),
            last_bounds: Bounds::default(),
            cell_width: px(8.0),
            cell_height: px((font_size_px * LINE_HEIGHT_RATIO).ceil()),
            is_selecting: false,
            hovered_link: None,
            scroll_pixel_remainder: 0.0,
            mouse_drag_button: None,
        }
    }

    pub fn pane_id(&self) -> &PaneId {
        self.session.pane_id()
    }

    pub fn has_foreground_job(&self) -> bool {
        self.session.has_foreground_job()
    }

    pub fn has_error(&self) -> bool {
        self.session.has_error()
    }

    pub fn runtime_info(&self) -> TerminalRuntimeInfo {
        self.session.runtime_info()
    }

    pub fn selected_text(&self) -> Option<String> {
        self.session.selected_text()
    }

    pub fn write_text_without_enter(&mut self, text: &str) {
        self.paste_text(text);
    }

    pub fn current_cwd(&self) -> Option<String> {
        self.session.current_cwd()
    }

    pub fn set_font_size(&mut self, font_size_px: f32, cx: &mut Context<Self>) {
        self.font_size_px = font_size_px.clamp(8.0, 32.0);
        cx.notify();
    }

    pub fn set_palette(&mut self, palette: TerminalPalette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    pub fn set_shortcuts(&mut self, shortcuts: ShortcutsConfig) {
        self.shortcuts = shortcuts;
    }

    pub fn restart(&mut self, cx: &mut Context<Self>) {
        self.preedit.clear();
        self.session.restart();
        if let Some(cb) = &self.callbacks.on_status_changed {
            cb(self.session.pane_id());
        }
        cx.notify();
    }

    pub fn terminate_now(&mut self) {
        self.session.terminate_sync();
    }

    pub fn focus_terminal(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle.focus(window, cx);
    }

    pub(crate) fn font_size_px(&self) -> f32 {
        self.font_size_px
    }

    pub(crate) fn palette(&self) -> &TerminalPalette {
        &self.palette
    }

    pub(crate) fn preedit(&self) -> &str {
        &self.preedit
    }

    pub(crate) fn focus_handle_ref(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub(crate) fn session_snapshot(&self) -> RenderSnapshot {
        self.session
            .snapshot(&self.palette, self.hovered_link.as_ref())
    }

    pub(crate) fn is_hovering_link(&self) -> bool {
        !self.is_selecting && self.hovered_link.is_some()
    }

    pub(crate) fn update_geometry(
        &mut self,
        bounds: Bounds<Pixels>,
        cw: Pixels,
        ch: Pixels,
        cols: u16,
        rows: u16,
    ) {
        self.last_bounds = bounds;
        self.cell_width = cw;
        self.cell_height = ch;
        self.session.request_resize(cols, rows);
        self.session.apply_pending_resize(false);
    }

    pub(crate) fn write_fifo(&mut self, bytes: Vec<u8>) {
        if let Err(err) = self.session.enqueue_write(bytes) {
            tracing::warn!(pane_id = %self.session.pane_id().as_str(), error = %err, "PTY write failed");
        }
    }

    pub(crate) fn paste_text(&mut self, text: &str) {
        if text.is_empty() || self.session.is_exited() {
            return;
        }
        let bytes = wrap_paste_bytes(text, self.session.mode());
        self.write_fifo(bytes);
    }
}

impl Focusable for TerminalPaneView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalPaneView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = SharedString::from(format!("term-{}", self.session.pane_id().as_str()));
        let banner = self.session.exit_banner_text();
        let palette = self.palette.clone();
        let drop_border = palette.banner_border;

        let mut root = div()
            .id(id)
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_hover(cx.listener(Self::on_hover_change))
            .on_scroll(cx.listener(Self::on_scroll))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(drop_border)
            })
            .on_drop(cx.listener(Self::on_external_paths_drop))
            .child(TerminalCanvas {
                entity: cx.entity(),
                element_id: SharedString::from(format!(
                    "canvas-{}",
                    self.session.pane_id().as_str()
                )),
            });

        if let Some(banner_text) = banner {
            root = root.child(
                div()
                    .id(SharedString::from(format!(
                        "banner-{}",
                        self.session.pane_id().as_str()
                    )))
                    .absolute()
                    .left(px(12.0))
                    .right(px(12.0))
                    .bottom(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(palette.banner_border)
                    .bg(palette.banner_bg)
                    .text_color(palette.banner_text)
                    .text_xs()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| {
                            cx.stop_propagation();
                            view.restart(cx);
                        }),
                    )
                    .child(banner_text),
            );
        }
        root
    }
}
