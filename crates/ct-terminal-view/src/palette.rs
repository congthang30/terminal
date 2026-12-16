use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor};
use gpui::{Hsla, rgb};

#[derive(Debug, Clone)]
pub struct TerminalPalette {
    pub foreground: Hsla,
    pub background: Hsla,
    pub cursor: Hsla,
    pub selection_bg: Hsla,
    pub preedit_bg: Hsla,
    pub banner_bg: Hsla,
    pub banner_border: Hsla,
    pub banner_text: Hsla,
    pub ansi: [Hsla; 16],
}

impl Default for TerminalPalette {
    fn default() -> Self {
        Self::cyan_neon()
    }
}

impl TerminalPalette {
    pub fn cyan_neon() -> Self {
        let mut selection_bg: Hsla = rgb(0x22d3ee).into();
        selection_bg.a = 0.25;
        Self {
            foreground: rgb(0xf4f8fa).into(),
            background: rgb(0x0c0d11).into(),
            cursor: rgb(0x22d3ee).into(),
            selection_bg,
            preedit_bg: rgb(0x11151c).into(),
            banner_bg: rgb(0x11151c).into(),
            banner_border: rgb(0x4fd1e5).into(),
            banner_text: rgb(0x5ef2ff).into(),
            ansi: [
                rgb(0x1e2430).into(),
                rgb(0xf87171).into(),
                rgb(0x4ade80).into(),
                rgb(0xfacc15).into(),
                rgb(0x60a5fa).into(),
                rgb(0xc084fc).into(),
                rgb(0x22d3ee).into(),
                rgb(0xe2e8f0).into(),
                rgb(0x64748b).into(),
                rgb(0xfca5a5).into(),
                rgb(0x86efac).into(),
                rgb(0xfde047).into(),
                rgb(0x93c5fd).into(),
                rgb(0xd8b4fe).into(),
                rgb(0x67e8f9).into(),
                rgb(0xf8fafc).into(),
            ],
        }
    }

    pub fn resolve(&self, color: AnsiColor) -> Hsla {
        match color {
            AnsiColor::Spec(spec) => {
                let packed = ((spec.r as u32) << 16) | ((spec.g as u32) << 8) | (spec.b as u32);
                rgb(packed).into()
            }
            AnsiColor::Named(named) => self.resolve_named(named),
            AnsiColor::Indexed(idx) => self.resolve_indexed(idx),
        }
    }

    fn resolve_named(&self, named: NamedColor) -> Hsla {
        match named {
            NamedColor::Foreground | NamedColor::BrightForeground => self.foreground,
            NamedColor::Background => self.background,
            NamedColor::Cursor => self.cursor,
            NamedColor::Black | NamedColor::DimBlack => self.ansi[0],
            NamedColor::Red | NamedColor::DimRed => self.ansi[1],
            NamedColor::Green | NamedColor::DimGreen => self.ansi[2],
            NamedColor::Yellow | NamedColor::DimYellow => self.ansi[3],
            NamedColor::Blue | NamedColor::DimBlue => self.ansi[4],
            NamedColor::Magenta | NamedColor::DimMagenta => self.ansi[5],
            NamedColor::Cyan | NamedColor::DimCyan => self.ansi[6],
            NamedColor::White | NamedColor::DimWhite => self.ansi[7],
            NamedColor::BrightBlack => self.ansi[8],
            NamedColor::BrightRed => self.ansi[9],
            NamedColor::BrightGreen => self.ansi[10],
            NamedColor::BrightYellow => self.ansi[11],
            NamedColor::BrightBlue => self.ansi[12],
            NamedColor::BrightMagenta => self.ansi[13],
            NamedColor::BrightCyan => self.ansi[14],
            NamedColor::BrightWhite => self.ansi[15],
            NamedColor::DimForeground => {
                let mut dim = self.foreground;
                dim.a = 0.7;
                dim
            }
        }
    }

    fn resolve_indexed(&self, idx: u8) -> Hsla {
        if (idx as usize) < self.ansi.len() {
            return self.ansi[idx as usize];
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
}
