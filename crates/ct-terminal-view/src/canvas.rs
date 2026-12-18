use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, Bounds, CursorStyle, Element, ElementId, ElementInputHandler, Entity, FocusHandle, Font,
    FontFallbacks, FontFeatures, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, Pixels, SharedString, Style, TextAlign, TextRun, UnderlineStyle,
    Window, fill, point, px, size,
};

use crate::palette::TerminalPalette;
use crate::snapshot::RenderSnapshot;
use crate::view::TerminalPaneView;

pub const LINE_HEIGHT_RATIO: f32 = 1.45;
const FONT_FAMILY: &str = "JetBrains Mono";
const NERD_FALLBACK: &str = "Symbols Nerd Font Mono";

pub(crate) struct TerminalCanvas {
    pub entity: Entity<TerminalPaneView>,
    pub element_id: SharedString,
}

pub(crate) struct CanvasPrepaint {
    hitbox: Hitbox,
    snapshot: RenderSnapshot,
    palette: TerminalPalette,
    font_size: Pixels,
    cell_width: Pixels,
    cell_height: Pixels,
    preedit: String,
    focus_handle: FocusHandle,
    is_focused: bool,
    is_hovering_link: bool,
}

impl Element for TerminalCanvas {
    type RequestLayoutState = ();
    type PrepaintState = CanvasPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(self.element_id.clone()))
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
        let font_size_px = self.entity.read(cx).font_size_px();
        let font = make_font(false, false);
        let font_id = window.text_system().resolve_font(&font);
        let font_size = px(font_size_px);
        let cell_width = window
            .text_system()
            .advance(font_id, font_size, 'm')
            .map(|adv| adv.width)
            .unwrap_or(px(8.0))
            .max(px(4.0));
        let cell_height = px((font_size_px * LINE_HEIGHT_RATIO).ceil());
        let cols = (f32::from(bounds.size.width) / f32::from(cell_width))
            .floor()
            .max(2.0) as u16;
        let rows = (f32::from(bounds.size.height) / f32::from(cell_height))
            .floor()
            .max(1.0) as u16;

        let is_focused = self.entity.read(cx).focus_handle_ref().is_focused(window);
        self.entity.update(cx, |view, _| {
            view.update_geometry(bounds, cell_width, cell_height, cols, rows);
            let palette = view.palette().clone();
            let snapshot = view.session_snapshot();
            let is_hovering_link = view.is_hovering_link();
            CanvasPrepaint {
                hitbox,
                snapshot,
                palette,
                font_size,
                cell_width,
                cell_height,
                preedit: view.preedit().to_string(),
                focus_handle: view.focus_handle_ref().clone(),
                is_focused,
                is_hovering_link,
            }
        })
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
        let cursor_style = if prepaint.is_hovering_link {
            CursorStyle::PointingHand
        } else {
            CursorStyle::IBeam
        };
        window.set_cursor_style(cursor_style, &prepaint.hitbox);
        window.handle_input(
            &prepaint.focus_handle,
            ElementInputHandler::new(bounds, self.entity.clone()),
            cx,
        );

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
                prepaint.font_size,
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
                tracing::debug!(error = %err, "terminal line paint skipped");
            }
        }

        paint_cursor(bounds, prepaint, window);
        paint_preedit(bounds, prepaint, window, cx);
        paint_scrollbar(bounds, prepaint, window);
    }
}

fn paint_cursor(bounds: Bounds<Pixels>, prepaint: &CanvasPrepaint, window: &mut Window) {
    if !prepaint.snapshot.cursor_visible || prepaint.snapshot.cursor_shape == CursorShape::Hidden {
        return;
    }
    let cw = prepaint.cell_width;
    let ch = prepaint.cell_height;
    let x = bounds.origin.x + cw * prepaint.snapshot.cursor_col as f32;
    let y = bounds.origin.y + ch * prepaint.snapshot.cursor_row as f32;
    let mut color = prepaint.palette.cursor;
    color.a = if prepaint.is_focused { 0.78 } else { 0.35 };
    let rect = match prepaint.snapshot.cursor_shape {
        CursorShape::Beam => Bounds::new(point(x, y), size(px(2.0), ch)),
        CursorShape::Underline => Bounds::new(point(x, y + ch - px(2.0)), size(cw, px(2.0))),
        _ => Bounds::new(point(x, y), size(cw, ch)),
    };
    window.paint_quad(fill(rect, color));
}

fn paint_preedit(
    bounds: Bounds<Pixels>,
    prepaint: &CanvasPrepaint,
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
    let cols = prepaint.preedit.chars().count().max(1) as f32;
    let pre_bounds = Bounds::new(point(x, y), size(cw * cols, ch));
    window.paint_quad(fill(pre_bounds, prepaint.palette.preedit_bg));
    let run = TextRun {
        len: prepaint.preedit.len(),
        font: make_font(false, false),
        color: prepaint.palette.foreground,
        background_color: None,
        underline: Some(UnderlineStyle {
            thickness: px(1.5),
            color: Some(prepaint.palette.cursor),
            wavy: false,
        }),
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(prepaint.preedit.clone()),
        prepaint.font_size,
        &[run],
        None,
    );
    if let Err(err) = shaped.paint(point(x, y), ch, TextAlign::Left, None, window, cx) {
        tracing::debug!(error = %err, "preedit paint skipped");
    }
}

fn paint_scrollbar(bounds: Bounds<Pixels>, prepaint: &CanvasPrepaint, window: &mut Window) {
    let history = prepaint.snapshot.history_size;
    let offset = prepaint.snapshot.display_offset;
    if offset == 0 || history == 0 {
        return;
    }
    let visible = prepaint.snapshot.lines.len().max(1) as f32;
    let total = visible + history as f32;
    let track_h = f32::from(bounds.size.height);
    let thumb_h = ((visible / total) * track_h).clamp(24.0, track_h);
    let progress = 1.0 - (offset as f32 / history as f32).clamp(0.0, 1.0);
    let thumb_y = f32::from(bounds.origin.y) + progress * (track_h - thumb_h);
    let thumb_w = 4.0f32;
    let thumb_x = f32::from(bounds.origin.x) + f32::from(bounds.size.width) - thumb_w - 2.0;
    let mut color = prepaint.palette.foreground;
    color.a = 0.35;
    let rect = Bounds::new(
        point(px(thumb_x), px(thumb_y)),
        size(px(thumb_w), px(thumb_h)),
    );
    window.paint_quad(fill(rect, color));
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
