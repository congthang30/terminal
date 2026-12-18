use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::Hsla;

use crate::links::HoveredLink;
use crate::palette::TerminalPalette;
use crate::session_sink::TermEventProxy;

pub struct StyledSpan {
    pub byte_len: usize,
    pub fg: Hsla,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

pub struct BgRect {
    pub col: usize,
    pub width_cols: usize,
    pub color: Hsla,
}

pub struct PaintedLine {
    pub row: usize,
    pub text: String,
    pub spans: Vec<StyledSpan>,
    pub bg_rects: Vec<BgRect>,
}

pub struct RenderSnapshot {
    pub lines: Vec<PaintedLine>,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_shape: CursorShape,
    pub cursor_visible: bool,
    pub display_offset: usize,
    pub history_size: usize,
}

pub(crate) fn capture_snapshot(
    term: &Term<TermEventProxy>,
    cols: u16,
    rows: u16,
    palette: &TerminalPalette,
    hovered_link: Option<&HoveredLink>,
) -> RenderSnapshot {
    let content = term.renderable_content();
    let num_rows = usize::from(rows);
    let num_cols = usize::from(cols);
    let selection = content.selection;
    let lines = (0..num_rows)
        .map(|row| {
            build_painted_line(
                term,
                row,
                num_cols,
                content.display_offset,
                selection,
                hovered_link,
                palette,
            )
        })
        .collect();
    let raw_cursor_row = content.cursor.point.line.0 + content.display_offset as i32;
    let cursor_visible = raw_cursor_row >= 0 && raw_cursor_row < num_rows as i32;
    let cursor_row = raw_cursor_row.clamp(0, num_rows.saturating_sub(1) as i32) as usize;
    let cursor_col = content
        .cursor
        .point
        .column
        .0
        .min(num_cols.saturating_sub(1));
    RenderSnapshot {
        lines,
        cursor_col,
        cursor_row,
        cursor_shape: content.cursor.shape,
        cursor_visible,
        display_offset: content.display_offset,
        history_size: term.grid().history_size(),
    }
}

fn build_painted_line(
    term: &Term<TermEventProxy>,
    row_idx: usize,
    num_cols: usize,
    display_offset: usize,
    selection: Option<alacritty_terminal::selection::SelectionRange>,
    hovered_link: Option<&HoveredLink>,
    palette: &TerminalPalette,
) -> PaintedLine {
    let grid_line = Line(row_idx as i32 - display_offset as i32);
    let mut text = String::with_capacity(num_cols);
    let mut spans: Vec<StyledSpan> = Vec::new();
    let mut bg_rects: Vec<BgRect> = Vec::new();
    let mut col = 0usize;

    while col < num_cols {
        let point = Point::new(grid_line, Column(col));
        let cell = &term.grid()[point];
        if cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
            col += 1;
            continue;
        }
        let width_cols = if cell.flags.contains(CellFlags::WIDE_CHAR) {
            2
        } else {
            1
        };
        let (mut fg, mut bg) = (palette.resolve(cell.fg), palette.resolve(cell.bg));
        if cell.flags.contains(CellFlags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if selection.is_some_and(|range| range.contains(point)) {
            bg = palette.selection_bg;
        }
        if bg != palette.background {
            push_bg_rect(&mut bg_rects, col, width_cols, bg);
        }

        let before = text.len();
        text.push(if cell.c == '\0' { ' ' } else { cell.c });
        if let Some(zerowidth) = cell.zerowidth() {
            for &zw in zerowidth {
                text.push(zw);
            }
        }
        let added = text.len() - before;
        let bold = cell.flags.contains(CellFlags::BOLD);
        let italic = cell.flags.contains(CellFlags::ITALIC);
        let is_hovered_link = hovered_link.is_some_and(|link| link.contains(grid_line, col));
        let underline = cell.flags.contains(CellFlags::UNDERLINE)
            || cell.hyperlink().is_some()
            || is_hovered_link;
        push_styled_span(&mut spans, added, fg, bold, italic, underline);
        col += width_cols;
    }

    PaintedLine {
        row: row_idx,
        text,
        spans,
        bg_rects,
    }
}

fn push_bg_rect(rects: &mut Vec<BgRect>, col: usize, width_cols: usize, color: Hsla) {
    if let Some(last) = rects.last_mut()
        && last.col + last.width_cols == col
        && last.color == color
    {
        last.width_cols += width_cols;
    } else {
        rects.push(BgRect {
            col,
            width_cols,
            color,
        });
    }
}

fn push_styled_span(
    spans: &mut Vec<StyledSpan>,
    byte_len: usize,
    fg: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
) {
    if let Some(last) = spans.last_mut()
        && last.fg == fg
        && last.bold == bold
        && last.italic == italic
        && last.underline == underline
    {
        last.byte_len += byte_len;
    } else {
        spans.push(StyledSpan {
            byte_len,
            fg,
            bold,
            italic,
            underline,
        });
    }
}
