use std::time::Instant;

use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, Bounds, CursorStyle, Element, ElementId, ElementInputHandler, Entity, FocusHandle, Font,
    FontFallbacks, FontFeatures, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, InspectorElementId, LayoutId, Pixels, SharedString, Style, TextAlign, TextRun,
    UnderlineStyle, Window, fill, point, px, rgb, size,
};

use crate::colors::{ACCENT_CYAN, BG_OVERLAY, TEXT_PRIMARY};
use crate::terminal_snapshot::RenderSnapshot;
use crate::terminal_view::TerminalView;

pub const FONT_SIZE_PX: f32 = 13.0;
pub const LINE_HEIGHT_RATIO: f32 = 1.45;
const FONT_FAMILY: &str = "JetBrains Mono";
const NERD_FALLBACK: &str = "Symbols Nerd Font Mono";

pub struct TerminalCanvas {
    pub entity: Entity<TerminalView>,
}

pub struct CanvasPrepaint {
    hitbox: Hitbox,
    snapshot: RenderSnapshot,
    cell_width: Pixels,
    cell_height: Pixels,
    preedit: String,
    focus_handle: FocusHandle,
}

impl Element for TerminalCanvas {
    type RequestLayoutState = ();
    type PrepaintState = CanvasPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some("spike-terminal-canvas".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let font = make_font(false, false);
        let font_id = window.text_system().resolve_font(&font);
        let font_size = px(FONT_SIZE_PX);
        let cell_width = window
            .text_system()
            .advance(font_id, font_size, 'm')
            .map(|adv| adv.width)
            .unwrap_or(px(8.0))
            .max(px(4.0));
        let cell_height = px(FONT_SIZE_PX * LINE_HEIGHT_RATIO);
        let cols = (f32::from(bounds.size.width) / f32::from(cell_width))
            .floor()
            .max(2.0) as u16;
        let rows = (f32::from(bounds.size.height) / f32::from(cell_height))
            .floor()
            .max(1.0) as u16;

        let (snapshot, preedit, focus_handle) = self.entity.update(cx, |view, _| {
            view.set_metrics(bounds, cell_width, cell_height);
            view.engine.resize(cols, rows);
            (
                view.engine.snapshot(),
                view.preedit.clone(),
                view.focus_handle.clone(),
            )
        });

        CanvasPrepaint {
            hitbox,
            snapshot,
            cell_width,
            cell_height,
            preedit,
            focus_handle,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let start = Instant::now();
        window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        window.handle_input(
            &prepaint.focus_handle,
            ElementInputHandler::new(bounds, self.entity.clone()),
            cx,
        );

        let font_size = px(FONT_SIZE_PX);
        let cw = prepaint.cell_width;
        let ch = prepaint.cell_height;

        for line in &prepaint.snapshot.lines {
            let y = bounds.origin.y + ch * line.row as f32;
            for rect in &line.bg_rects {
                let rect_bounds = Bounds::new(
                    point(bounds.origin.x + cw * rect.col as f32, y),
                    size(cw * rect.width_cols as f32, ch),
                );
                window.paint_quad(fill(rect_bounds, rect.color));
            }
            if line.text.trim().is_empty() {
                continue;
            }
            let runs: Vec<TextRun> = line
                .spans
                .iter()
                .map(|span| TextRun {
                    len: span.byte_len,
                    font: make_font(span.bold, span.italic),
                    color: span.fg,
                    background_color: None,
                    underline: span.underline.then_some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(span.fg),
                        wavy: false,
                    }),
                    strikethrough: None,
                })
                .collect();
            let shaped = window.text_system().shape_line(
                SharedString::from(line.text.clone()),
                font_size,
                &runs,
                Some(cw),
            );
            if let Err(err) = shaped.paint(
                point(bounds.origin.x, y),
                ch,
                TextAlign::Left,
                None,
                window,
                cx,
            ) {
                eprintln!("[gpui-spike] line paint error: {err:#}");
            }
        }

        paint_cursor(bounds, &prepaint.snapshot, cw, ch, window);
        paint_preedit(bounds, prepaint, font_size, window, cx);

        let elapsed_us = start.elapsed().as_micros() as u64;
        let next_title = prepaint.snapshot.title.clone();
        self.entity.update(cx, |view, _| {
            view.frame_count += 1;
            view.last_frame_us = elapsed_us;
            view.title = next_title;
        });
    }
}

fn paint_cursor(
    bounds: Bounds<Pixels>,
    snap: &RenderSnapshot,
    cw: Pixels,
    ch: Pixels,
    window: &mut Window,
) {
    if snap.cursor_shape == CursorShape::Hidden {
        return;
    }
    let x = bounds.origin.x + cw * snap.cursor_col as f32;
    let y = bounds.origin.y + ch * snap.cursor_row as f32;
    let mut color: Hsla = rgb(ACCENT_CYAN).into();
    color.a = 0.72;
    let rect = match snap.cursor_shape {
        CursorShape::Beam => Bounds::new(point(x, y), size(px(2.0), ch)),
        CursorShape::Underline => Bounds::new(point(x, y + ch - px(2.0)), size(cw, px(2.0))),
        _ => Bounds::new(point(x, y), size(cw, ch)),
    };
    window.paint_quad(fill(rect, color));
}

fn paint_preedit(
    bounds: Bounds<Pixels>,
    prepaint: &CanvasPrepaint,
    font_size: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    if prepaint.preedit.is_empty() {
        return;
    }
    let cw = prepaint.cell_width;
    let ch = prepaint.cell_height;
    let x = bounds.origin.x + cw * prepaint.snapshot.cursor_col as f32;
    let y = bounds.origin.y + ch * prepaint.snapshot.cursor_row as f32;
    let preedit_cols = prepaint.preedit.chars().count().max(1) as f32;
    let pre_bounds = Bounds::new(point(x, y), size(cw * preedit_cols, ch));
    window.paint_quad(fill(pre_bounds, rgb(BG_OVERLAY)));
    let run = TextRun {
        len: prepaint.preedit.len(),
        font: make_font(false, false),
        color: rgb(TEXT_PRIMARY).into(),
        background_color: None,
        underline: Some(UnderlineStyle {
            thickness: px(1.5),
            color: Some(rgb(ACCENT_CYAN).into()),
            wavy: false,
        }),
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(prepaint.preedit.clone()),
        font_size,
        &[run],
        None,
    );
    if let Err(err) = shaped.paint(point(x, y), ch, TextAlign::Left, None, window, cx) {
        eprintln!("[gpui-spike] preedit paint error: {err:#}");
    }
}

fn make_font(bold: bool, italic: bool) -> Font {
    Font {
        family: SharedString::from(FONT_FAMILY),
        features: FontFeatures::default(),
        fallbacks: Some(FontFallbacks::from_fonts(vec![NERD_FALLBACK.to_string()])),
        weight: if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
    }
}
