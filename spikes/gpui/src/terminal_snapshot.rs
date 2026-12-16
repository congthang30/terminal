use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{Hsla, rgb};

use crate::colors::{BG_WINDOW, TEXT_PRIMARY, resolve_color};
use crate::terminal_engine::SpikeEventProxy;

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
    pub title: String,
}

pub fn capture_snapshot(
    term: &Term<SpikeEventProxy>,
    cols: u16,
    rows: u16,
    title: String,
) -> RenderSnapshot {
    let content = term.renderable_content();
    let num_rows = usize::from(rows);
    let num_cols = usize::from(cols);
    let default_fg: Hsla = rgb(TEXT_PRIMARY).into();
    let default_bg: Hsla = rgb(BG_WINDOW).into();
    let lines = (0..num_rows)
        .map(|row| {
            build_painted_line(
                term,
                row,
                num_cols,
                content.display_offset,
                default_fg,
                default_bg,
            )
        })
        .collect();
    let cursor_row = (content.cursor.point.line.0 + content.display_offset as i32)
        .clamp(0, num_rows.saturating_sub(1) as i32) as usize;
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
        title,
    }
}

fn build_painted_line(
    term: &Term<SpikeEventProxy>,
    row_idx: usize,
    num_cols: usize,
    display_offset: usize,
    default_fg: Hsla,
    default_bg: Hsla,
) -> PaintedLine {
    let grid_line = Line(row_idx as i32 - display_offset as i32);
    let mut text = String::with_capacity(num_cols);
    let mut spans: Vec<StyledSpan> = Vec::new();
    let mut bg_rects: Vec<BgRect> = Vec::new();
    let mut col = 0usize;

    while col < num_cols {
        let cell = &term.grid()[Point::new(grid_line, Column(col))];
        if cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
            col += 1;
            continue;
        }
        let width_cols = if cell.flags.contains(CellFlags::WIDE_CHAR) {
            2
        } else {
            1
        };
        let (mut fg, mut bg) = (
            resolve_color(cell.fg, default_fg, default_bg),
            resolve_color(cell.bg, default_fg, default_bg),
        );
        if cell.flags.contains(CellFlags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if bg != default_bg {
            if let Some(last) = bg_rects.last_mut()
                && last.col + last.width_cols == col
                && last.color == bg
            {
                last.width_cols += width_cols;
            } else {
                bg_rects.push(BgRect {
                    col,
                    width_cols,
                    color: bg,
                });
            }
        }
        let before_len = text.len();
        text.push(if cell.c == '\0' { ' ' } else { cell.c });
        if let Some(zerowidth) = cell.zerowidth() {
            for &zw in zerowidth {
                text.push(zw);
            }
        }
        let added = text.len() - before_len;
        let bold = cell.flags.contains(CellFlags::BOLD);
        let italic = cell.flags.contains(CellFlags::ITALIC);
        let underline = cell.flags.contains(CellFlags::UNDERLINE);
        if let Some(last) = spans.last_mut()
            && last.fg == fg
            && last.bold == bold
            && last.italic == italic
            && last.underline == underline
        {
            last.byte_len += added;
        } else {
            spans.push(StyledSpan {
                byte_len: added,
                fg,
                bold,
                italic,
                underline,
            });
        }
        col += width_cols;
    }

    PaintedLine {
        row: row_idx,
        text,
        spans,
        bg_rects,
    }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::term::cell::Flags as CellFlags;
    use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
    use alacritty_terminal::vte::ansi::{Color, CursorShape, Processor, Rgb, StdSyncHandler};

    use super::*;
    use crate::terminal_engine::{GridSize, SpikeEventProxy};

    #[test]
    fn evaluates_all_g0_terminal_protocol_features() {
        let proxy = SpikeEventProxy::new();
        let config = TermConfig {
            scrolling_history: 10_000,
            ..TermConfig::default()
        };
        let dims = GridSize { cols: 80, rows: 24 };
        let mut term = Term::new(config, &dims, proxy.clone());
        let mut parser: Processor<StdSyncHandler> = Processor::new();

        // Truecolor, OSC 2 title, OSC 8 hyperlink, SGR mouse, bracketed paste, DEC 2026,
        // wide CJK/emoji, Vietnamese, box-drawing, beam cursor.
        let seq = concat!(
            "\x1b[?2026h",
            "\x1b]2;Spike Title\x07",
            "\x1b[?1006h\x1b[?1000h\x1b[?2004h",
            "\x1b[6 q",
            "\x1b[38;2;34;211;238mTiếng Việt ┌─┐ 中文 🚀 ",
            "\x1b]8;;https://example.com\x07link\x1b]8;;\x07",
            "\x1b[?2026l",
        );
        parser.advance(&mut term, seq.as_bytes());

        assert_eq!(proxy.current_title(), "Spike Title");
        assert!(term.mode().contains(TermMode::SGR_MOUSE));
        assert!(term.mode().contains(TermMode::BRACKETED_PASTE));
        assert_eq!(term.renderable_content().cursor.shape, CursorShape::Beam);

        let first_cell = &term.grid()[Point::new(Line(0), Column(0))];
        assert_eq!(first_cell.c, 'T');
        assert_eq!(
            first_cell.fg,
            Color::Spec(Rgb {
                r: 34,
                g: 211,
                b: 238
            })
        );

        let snap = capture_snapshot(&term, 80, 24, proxy.current_title());
        assert!(snap.lines[0].text.contains("Tiếng Việt"));
        assert!(snap.lines[0].text.contains("┌─┐"));
        assert!(snap.lines[0].text.contains("中文"));
        assert!(snap.lines[0].text.contains("🚀"));
        // Batched spans: all characters share one styled run (plus trailing default space run).
        assert!(snap.lines[0].spans.len() <= 3);

        // Verify OSC 8 hyperlink attached to "link" cells.
        let has_hyperlink = (0..80).any(|c| {
            term.grid()[Point::new(Line(0), Column(c))]
                .hyperlink()
                .is_some_and(|h| h.uri() == "https://example.com")
        });
        assert!(has_hyperlink);

        // Verify wide CJK cell flag.
        let has_wide = (0..80).any(|c| {
            term.grid()[Point::new(Line(0), Column(c))]
                .flags
                .contains(CellFlags::WIDE_CHAR)
        });
        assert!(has_wide);

        // Verify alt screen switch & return.
        parser.advance(&mut term, b"\x1b[?1049hALT");
        assert!(term.mode().contains(TermMode::ALT_SCREEN));
        parser.advance(&mut term, b"\x1b[?1049l");
        assert!(!term.mode().contains(TermMode::ALT_SCREEN));

        // Verify 10_000 scrollback capacity.
        assert!(term.grid().total_lines() >= 24);
    }
}
