use std::borrow::Cow;

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};

const FONT_JB_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const FONT_JB_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-SemiBold.ttf");
const FONT_JB_BOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");
const FONT_NERD: &[u8] = include_bytes!("../../../assets/fonts/SymbolsNerdFontMono-Regular.ttf");
const AVATAR_PLACEHOLDER: &[u8] = include_bytes!("../../../assets/avatar-placeholder.png");

pub const AVATAR_PLACEHOLDER_PATH: &str = "avatar-placeholder.png";

pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == AVATAR_PLACEHOLDER_PATH {
            return Ok(Some(Cow::Borrowed(AVATAR_PLACEHOLDER)));
        }
        let svg = match path {
            "icons/chevron-down.svg" => Some(SVG_CHEVRON_DOWN),
            "icons/plus.svg" => Some(SVG_PLUS),
            "icons/layout-grid.svg" => Some(SVG_LAYOUT_GRID),
            "icons/menu.svg" => Some(SVG_MENU),
            "icons/close.svg" => Some(SVG_CLOSE),
            "icons/folder-solid.svg" => Some(SVG_FOLDER_SOLID),
            "icons/shell-monitor.svg" => Some(SVG_SHELL_MONITOR),
            "icons/cpu.svg" => Some(SVG_CPU),
            "icons/ram.svg" => Some(SVG_RAM),
            "icons/clock.svg" => Some(SVG_CLOCK),
            "icons/pane-folder.svg" => Some(SVG_FOLDER_SOLID),
            "icons/pane-file.svg" => Some(SVG_FILE),
            "icons/pane-terminal.svg" => Some(SVG_TERMINAL),
            "icons/pane-cpu.svg" => Some(SVG_CPU),
            "icons/pane-bot.svg" => Some(SVG_BOT),
            "icons/pane-sparkles.svg" => Some(SVG_SPARKLES),
            "icons/watermark-swirl.svg" => Some(SVG_WATERMARK_SWIRL),
            "icons/watermark-terminal.svg" => Some(SVG_WATERMARK_TERMINAL),
            _ => None,
        };
        Ok(svg.map(|text| Cow::Borrowed(text.as_bytes())))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn register_bundled_fonts(cx: &App) {
    let fonts = vec![
        Cow::Borrowed(FONT_JB_REGULAR),
        Cow::Borrowed(FONT_JB_SEMIBOLD),
        Cow::Borrowed(FONT_JB_BOLD),
        Cow::Borrowed(FONT_NERD),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        tracing::error!(error = %err, "failed to register bundled fonts");
    }
}

pub fn pane_icon_asset(icon_id: &str) -> Option<&'static str> {
    match icon_id {
        "folder" => Some("icons/pane-folder.svg"),
        "file" => Some("icons/pane-file.svg"),
        "terminal" => Some("icons/pane-terminal.svg"),
        "cpu" => Some("icons/pane-cpu.svg"),
        "bot" => Some("icons/pane-bot.svg"),
        "sparkles" => Some("icons/pane-sparkles.svg"),
        _ => None,
    }
}

pub fn watermark_icon_asset(watermark_id: &str) -> Option<&'static str> {
    match watermark_id {
        "swirl" => Some("icons/watermark-swirl.svg"),
        "terminal" => Some("icons/watermark-terminal.svg"),
        _ => None,
    }
}

const SVG_CHEVRON_DOWN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"#;
const SVG_PLUS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>"#;
const SVG_LAYOUT_GRID: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>"#;
const SVG_MENU: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/></svg>"#;
const SVG_CLOSE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="5" x2="19" y2="19"/><line x1="19" y1="5" x2="5" y2="19"/></svg>"#;
const SVG_FOLDER_SOLID: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6z"/></svg>"#;
const SVG_SHELL_MONITOR: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="14" rx="2"/><path d="M8 20h8"/><path d="M12 18v2"/></svg>"#;
const SVG_CPU: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg>"#;
const SVG_RAM: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 11v2M11 11v2M15 11v2M17 7v10"/></svg>"#;
const SVG_CLOCK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>"#;
const SVG_FILE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>"#;
const SVG_TERMINAL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 10 3 2-3 2"/><path d="M13 14h4"/></svg>"#;
const SVG_BOT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="7" width="16" height="12" rx="3"/><path d="M12 3v4"/><circle cx="9" cy="13" r="1"/><circle cx="15" cy="13" r="1"/></svg>"#;
const SVG_SPARKLES: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/></svg>"#;
const SVG_WATERMARK_SWIRL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" fill="none" stroke="currentColor" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"><path d="M60 18c14 0 25 11 25 25v24L52 48"/><path d="M96 39c7 12 3 27-9 34L66 85V47"/><path d="M96 81c-7 12-22 16-34 9L41 78l33-19"/><path d="M60 102c-14 0-25-11-25-25V53l33 19"/><path d="M24 81c-7-12-3-27 9-34l21-12v38"/><path d="M24 39c7-12 22-16 34-9l21 12-33 19"/></svg>"#;
const SVG_WATERMARK_TERMINAL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" fill="none" stroke="currentColor" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"><rect x="14" y="20" width="92" height="80" rx="12"/><path d="m34 48 18 14-18 14"/><path d="M60 76h26"/></svg>"#;
