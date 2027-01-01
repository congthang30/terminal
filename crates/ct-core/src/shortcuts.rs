use crate::config_types::ShortcutsConfig;

#[path = "shortcuts_edit.rs"]
mod edit;

pub use edit::{
    ShortcutBindingSpec, canonical_combo, find_shortcut_conflicts, set_shortcut_by_key,
    shortcut_entries,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    NewPane,
    ClosePane,
    FocusPrevPane,
    FocusNextPane,
    ZoomPane,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    View1,
    View2,
    View3,
    View4,
    View5,
    View6,
    View7,
    View8,
    View9,
    View0,
    NextWaitingAgent,
    CommandPalette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInput<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedCombo {
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) meta: bool,
    pub(crate) key: String,
}

pub fn match_global_shortcut(
    input: KeyInput<'_>,
    shortcuts: &ShortcutsConfig,
) -> Option<ShortcutAction> {
    let candidates: [(ShortcutAction, &str); 19] = [
        (ShortcutAction::NewPane, &shortcuts.new_pane),
        (ShortcutAction::ClosePane, &shortcuts.close_pane),
        (ShortcutAction::FocusPrevPane, &shortcuts.focus_prev_pane),
        (ShortcutAction::FocusNextPane, &shortcuts.focus_next_pane),
        (ShortcutAction::ZoomPane, &shortcuts.zoom_pane),
        (ShortcutAction::ZoomIn, &shortcuts.zoom_in),
        (ShortcutAction::ZoomOut, &shortcuts.zoom_out),
        (ShortcutAction::ZoomReset, &shortcuts.zoom_reset),
        (ShortcutAction::View1, &shortcuts.view_1),
        (ShortcutAction::View2, &shortcuts.view_2),
        (ShortcutAction::View3, &shortcuts.view_3),
        (ShortcutAction::View4, &shortcuts.view_4),
        (ShortcutAction::View5, &shortcuts.view_5),
        (ShortcutAction::View6, &shortcuts.view_6),
        (ShortcutAction::View7, &shortcuts.view_7),
        (ShortcutAction::View8, &shortcuts.view_8),
        (ShortcutAction::View9, &shortcuts.view_9),
        (ShortcutAction::View0, &shortcuts.view_0),
        (
            ShortcutAction::NextWaitingAgent,
            &shortcuts.next_waiting_agent,
        ),
    ];

    for (action, binding) in candidates {
        if matches_shortcut_binding(input, binding) {
            return Some(action);
        }
    }
    if is_zoom_plus_alias(input, &shortcuts.zoom_in) {
        return Some(ShortcutAction::ZoomIn);
    }
    if matches_shortcut_binding(input, "Ctrl+Shift+P") {
        return Some(ShortcutAction::CommandPalette);
    }
    None
}

pub fn matches_shortcut_binding(input: KeyInput<'_>, combo: &str) -> bool {
    let parsed = parse_combo(combo);
    if parsed.key.is_empty() {
        return false;
    }
    input.ctrl == parsed.ctrl
        && input.shift == parsed.shift
        && input.alt == parsed.alt
        && input.meta == parsed.meta
        && normalize_key_name(input.key) == parsed.key
}

fn is_zoom_plus_alias(input: KeyInput<'_>, zoom_in_binding: &str) -> bool {
    zoom_in_binding == "Ctrl+=" && input.ctrl && !input.alt && !input.meta && input.key == "+"
}

pub(crate) fn parse_combo(combo: &str) -> ParsedCombo {
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut meta = false;
    let mut key = String::new();

    for part in combo.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" => alt = true,
            "meta" | "super" => meta = true,
            _ => key = normalize_key_name(part),
        }
    }
    ParsedCombo {
        ctrl,
        shift,
        alt,
        meta,
        key,
    }
}

fn normalize_key_name(raw_key: &str) -> String {
    match raw_key.to_ascii_lowercase().as_str() {
        "left" | "arrowleft" => "arrowleft".to_string(),
        "right" | "arrowright" => "arrowright".to_string(),
        "up" | "arrowup" => "arrowup".to_string(),
        "down" | "arrowdown" => "arrowdown".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_default_pane_and_zoom_shortcuts() {
        let defaults = ShortcutsConfig::default();
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "T",
                    ctrl: true,
                    shift: true,
                    alt: false,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::NewPane)
        );
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "left",
                    ctrl: true,
                    shift: true,
                    alt: false,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::FocusPrevPane)
        );
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "+",
                    ctrl: true,
                    shift: true,
                    alt: false,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::ZoomIn)
        );
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "-",
                    ctrl: true,
                    shift: false,
                    alt: false,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::ZoomOut)
        );
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "0",
                    ctrl: true,
                    shift: false,
                    alt: false,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::ZoomReset)
        );
    }

    #[test]
    fn matches_view_tab_shortcuts_alt_0_through_9() {
        let defaults = ShortcutsConfig::default();
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "1",
                    ctrl: false,
                    shift: false,
                    alt: true,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::View1)
        );
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "0",
                    ctrl: false,
                    shift: false,
                    alt: true,
                    meta: false,
                },
                &defaults
            ),
            Some(ShortcutAction::View0)
        );
    }

    #[test]
    fn respects_custom_shortcut_overrides() {
        let custom = ShortcutsConfig {
            new_pane: "Ctrl+Alt+N".to_string(),
            ..ShortcutsConfig::default()
        };
        assert_eq!(
            match_global_shortcut(
                KeyInput {
                    key: "n",
                    ctrl: true,
                    shift: false,
                    alt: true,
                    meta: false,
                },
                &custom
            ),
            Some(ShortcutAction::NewPane)
        );
        assert!(matches_shortcut_binding(
            KeyInput {
                key: "c",
                ctrl: true,
                shift: true,
                alt: false,
                meta: false,
            },
            &custom.copy
        ));
    }

    #[test]
    fn command_palette_matches_ctrl_shift_p_without_capturing_plain_ctrl_p() {
        let d = ShortcutsConfig::default();
        let kp = |shift| KeyInput {
            key: "p",
            ctrl: true,
            shift,
            alt: false,
            meta: false,
        };
        assert_eq!(
            match_global_shortcut(kp(true), &d),
            Some(ShortcutAction::CommandPalette)
        );
        assert_eq!(match_global_shortcut(kp(false), &d), None);
    }
}
