use crate::theme_presets_classic::CLASSIC_THEMES;
use crate::theme_presets_modern::MODERN_THEMES;

pub const DEFAULT_THEME_ID: &str = "nord";

#[derive(Debug, Clone, Copy)]
pub struct ThemePresetSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub bg_window: u32,
    pub bg_header: u32,
    pub bg_overlay: u32,
    pub accent: u32,
    pub accent_bright: u32,
    pub border_accent: u32,
    pub border_focused: u32,
    pub border_unfocused: u32,
    pub border_subtle: u32,
    pub text_primary: u32,
    pub text_muted: u32,
    pub text_dim: u32,
    pub ansi: [u32; 16],
}

pub(crate) const fn spec(
    id: &'static str,
    name: &'static str,
    ui: [u32; 10],
    ansi: [u32; 16],
) -> ThemePresetSpec {
    ThemePresetSpec {
        id,
        name,
        bg_window: ui[0],
        bg_header: ui[1],
        bg_overlay: ui[2],
        accent: ui[3],
        accent_bright: ui[4],
        border_accent: ui[5],
        border_focused: ui[3],
        border_unfocused: ui[6],
        border_subtle: ui[2],
        text_primary: ui[7],
        text_muted: ui[8],
        text_dim: ui[9],
        ansi,
    }
}

pub const PRIMARY_THEMES: &[ThemePresetSpec] = &[
    spec(
        "campbell",
        "Campbell",
        [
            0x0c0c0c, 0x121212, 0x1b1b1b, 0x3b78ff, 0x699bff, 0x3b78ff, 0x333333, 0xcccccc,
            0x9e9e9e, 0x767676,
        ],
        [
            0x0c0c0c, 0xc50f1f, 0x13a10e, 0xc19c00, 0x0037da, 0x881798, 0x3a96dd, 0xcccccc,
            0x767676, 0xe74856, 0x16c60c, 0xf9f1a5, 0x3b78ff, 0xb4009e, 0x61d6d6, 0xf2f2f2,
        ],
    ),
    spec(
        "dracula",
        "Dracula",
        [
            0x282a36, 0x21222c, 0x343746, 0xbd93f9, 0xd6b8ff, 0x6272a4, 0x44475a, 0xf8f8f2,
            0xb6bed9, 0x6272a4,
        ],
        [
            0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
            0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
        ],
    ),
    spec(
        "gnome",
        "GNOME",
        [
            0x1e1e1e, 0x171717, 0x2b2b2b, 0x3584e4, 0x62a0ea, 0x3584e4, 0x3d3d3d, 0xf2f2f2,
            0xb5b5b5, 0x77767b,
        ],
        [
            0x171421, 0xc01c28, 0x26a269, 0xa2734c, 0x12488b, 0xa347ba, 0x2aa1b3, 0xd0cfcc,
            0x5e5c64, 0xf66151, 0x33da7a, 0xe9ad0c, 0x2a7bde, 0xc061cb, 0x33c7de, 0xffffff,
        ],
    ),
    spec(
        "high-contrast",
        "High Contrast",
        [
            0x000000, 0x080808, 0x121212, 0x18ffff, 0x80ffff, 0x18ffff, 0x424242, 0xffffff,
            0xd0d0d0, 0x909090,
        ],
        [
            0x000000, 0xff4d4d, 0x00e676, 0xffea00, 0x448aff, 0xe040fb, 0x18ffff, 0xffffff,
            0x808080, 0xff8a80, 0x69f0ae, 0xffff8d, 0x82b1ff, 0xea80fc, 0x84ffff, 0xffffff,
        ],
    ),
    spec(
        "horizon",
        "Horizon",
        [
            0x1c1e26, 0x16161c, 0x232530, 0x26bbd9, 0x59e1e3, 0xe95678, 0x2e303e, 0xd5d8da,
            0xa4a7b5, 0x6c6f93,
        ],
        [
            0x16161c, 0xe95678, 0x29d398, 0xfab795, 0x26bbd9, 0xee64ae, 0x59e1e3, 0xd5d8da,
            0x5b5858, 0xec6a88, 0x3fdaa4, 0xfbc3a7, 0x3fc4de, 0xf075b5, 0x6be4e6, 0xf0f2f4,
        ],
    ),
    spec(
        "linux",
        "Linux",
        [
            0x000000, 0x0a0a0a, 0x161616, 0x00aaaa, 0x55ffff, 0x00aaaa, 0x383838, 0xb2b2b2,
            0x8a8a8a, 0x686868,
        ],
        [
            0x000000, 0xaa0000, 0x00aa00, 0xaa5500, 0x0000aa, 0xaa00aa, 0x00aaaa, 0xaaaaaa,
            0x555555, 0xff5555, 0x55ff55, 0xffff55, 0x5555ff, 0xff55ff, 0x55ffff, 0xffffff,
        ],
    ),
    spec(
        "nord",
        "Nord",
        [
            0x2e3440, 0x292e39, 0x3b4252, 0x88c0d0, 0xa3d5e5, 0x5e81ac, 0x434c5e, 0xeceff4,
            0xb8c2d1, 0x7b88a1,
        ],
        [
            0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
            0x4c566a, 0xd08770, 0xb5d29c, 0xf3d9a4, 0x8fbcbb, 0xc8a5c3, 0x9ad2e1, 0xeceff4,
        ],
    ),
    spec(
        "solarized",
        "Solarized",
        [
            0x002b36, 0x00242d, 0x073642, 0x2aa198, 0x47c4ba, 0x268bd2, 0x144956, 0xeee8d5,
            0x93a1a1, 0x657b83,
        ],
        [
            0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
            0x586e75, 0xcb4b16, 0x99b014, 0xd4a418, 0x48a3e4, 0x6c71c4, 0x43c0b7, 0xfdf6e3,
        ],
    ),
    spec(
        "tango",
        "Tango",
        [
            0x2e3436, 0x252a2c, 0x3a4042, 0x729fcf, 0x8fb5dc, 0x3465a4, 0x555753, 0xd3d7cf,
            0xbabdb6, 0x888a85,
        ],
        [
            0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf,
            0x555753, 0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
        ],
    ),
    spec(
        "vscode",
        "VS Code",
        [
            0x1e1e1e, 0x181818, 0x252526, 0x3794ff, 0x66b2ff, 0x007acc, 0x3c3c3c, 0xd4d4d4,
            0x9d9d9d, 0x6e6e6e,
        ],
        [
            0x1e1e1e, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
            0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
        ],
    ),
    spec(
        "xterm",
        "XTerm",
        [
            0x000000, 0x0b0b0b, 0x181818, 0x00cdcd, 0x00ffff, 0x0000ee, 0x3a3a3a, 0xe5e5e5,
            0xb0b0b0, 0x7f7f7f,
        ],
        [
            0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5,
            0x7f7f7f, 0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
        ],
    ),
    spec(
        "cyan-neon",
        "Cyan Neon",
        [
            0x0c0d11, 0x0c0d11, 0x11151c, 0x22d3ee, 0x5ef2ff, 0x1b9bb5, 0x2d4a54, 0xf4f8fa,
            0x9bb0b8, 0x64748b,
        ],
        [
            0x1e2430, 0xf87171, 0x4ade80, 0xfacc15, 0x60a5fa, 0xc084fc, 0x22d3ee, 0xe2e8f0,
            0x64748b, 0xfca5a5, 0x86efac, 0xfde047, 0x93c5fd, 0xd8b4fe, 0x67e8f9, 0xf8fafc,
        ],
    ),
];

pub fn all_theme_presets() -> impl Iterator<Item = &'static ThemePresetSpec> {
    PRIMARY_THEMES
        .iter()
        .chain(MODERN_THEMES.iter())
        .chain(CLASSIC_THEMES.iter())
}

pub fn total_theme_count() -> usize {
    PRIMARY_THEMES.len() + MODERN_THEMES.len() + CLASSIC_THEMES.len()
}

pub fn find_theme_preset(theme_id: &str) -> &'static ThemePresetSpec {
    let normalized = match theme_id {
        "catppuccin" => "catppuccin-mocha",
        other => other,
    };
    all_theme_presets()
        .find(|p| p.id == normalized)
        .or_else(|| PRIMARY_THEMES.iter().find(|p| p.id == DEFAULT_THEME_ID))
        .unwrap_or(&PRIMARY_THEMES[0])
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn contains_all_primary_system_palettes_with_unique_ids() {
        let mut seen = HashSet::new();
        for preset in all_theme_presets() {
            assert!(seen.insert(preset.id), "duplicate theme id: {}", preset.id);
        }
        assert_eq!(PRIMARY_THEMES.len(), 12);
        assert_eq!(total_theme_count(), 44);
        for required in [
            "campbell",
            "dracula",
            "gnome",
            "high-contrast",
            "horizon",
            "linux",
            "nord",
            "solarized",
            "tango",
            "vscode",
            "xterm",
            "cyan-neon",
        ] {
            assert_eq!(find_theme_preset(required).id, required);
        }
    }

    #[test]
    fn defaults_to_nord_and_resolves_legacy_aliases() {
        assert_eq!(find_theme_preset("nonexistent").id, "nord");
        assert_eq!(find_theme_preset("catppuccin").id, "catppuccin-mocha");
    }
}
