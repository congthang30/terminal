use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor};
use gpui::{Hsla, rgb};

pub const BG_WINDOW: u32 = 0x0c0d11;
pub const BG_OVERLAY: u32 = 0x11151c;
pub const ACCENT_CYAN: u32 = 0x22d3ee;
pub const BORDER_CYAN: u32 = 0x1b9bb5;
pub const BORDER_SUBTLE: u32 = 0x2a3038;
pub const TEXT_PRIMARY: u32 = 0xf4f8fa;
pub const TEXT_MUTED: u32 = 0x9bb0b8;

const ANSI_PALETTE: [u32; 16] = [
    0x1e2430, 0xf87171, 0x4ade80, 0xfacc15, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xe2e8f0, 0x64748b,
    0xfca5a5, 0x86efac, 0xfde047, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf8fafc,
];

pub fn resolve_color(color: AnsiColor, default_fg: Hsla, default_bg: Hsla) -> Hsla {
    match color {
        AnsiColor::Spec(rgb_val) => {
            let packed =
                ((rgb_val.r as u32) << 16) | ((rgb_val.g as u32) << 8) | (rgb_val.b as u32);
            rgb(packed).into()
        }
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::BrightForeground => default_fg,
            NamedColor::Background => default_bg,
            NamedColor::Black => rgb(ANSI_PALETTE[0]).into(),
            NamedColor::Red => rgb(ANSI_PALETTE[1]).into(),
            NamedColor::Green => rgb(ANSI_PALETTE[2]).into(),
            NamedColor::Yellow => rgb(ANSI_PALETTE[3]).into(),
            NamedColor::Blue => rgb(ANSI_PALETTE[4]).into(),
            NamedColor::Magenta => rgb(ANSI_PALETTE[5]).into(),
            NamedColor::Cyan => rgb(ANSI_PALETTE[6]).into(),
            NamedColor::White => rgb(ANSI_PALETTE[7]).into(),
            NamedColor::BrightBlack => rgb(ANSI_PALETTE[8]).into(),
            NamedColor::BrightRed => rgb(ANSI_PALETTE[9]).into(),
            NamedColor::BrightGreen => rgb(ANSI_PALETTE[10]).into(),
            NamedColor::BrightYellow => rgb(ANSI_PALETTE[11]).into(),
            NamedColor::BrightBlue => rgb(ANSI_PALETTE[12]).into(),
            NamedColor::BrightMagenta => rgb(ANSI_PALETTE[13]).into(),
            NamedColor::BrightCyan => rgb(ANSI_PALETTE[14]).into(),
            NamedColor::BrightWhite => rgb(ANSI_PALETTE[15]).into(),
            _ => default_fg,
        },
        AnsiColor::Indexed(idx) => indexed_color(idx),
    }
}

fn indexed_color(idx: u8) -> Hsla {
    if (idx as usize) < ANSI_PALETTE.len() {
        return rgb(ANSI_PALETTE[idx as usize]).into();
    }
    if idx < 232 {
        let v = idx - 16;
        let r = (v / 36) % 6;
        let g = (v / 6) % 6;
        let b = v % 6;
        let level = |c: u8| if c == 0 { 0u32 } else { 55 + u32::from(c) * 40 };
        let packed = (level(r) << 16) | (level(g) << 8) | level(b);
        return rgb(packed).into();
    }
    let gray = 8 + u32::from(idx - 232) * 10;
    let packed = (gray << 16) | (gray << 8) | gray;
    rgb(packed).into()
}
