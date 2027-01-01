use std::collections::HashMap;

use crate::config_types::ShortcutsConfig;
use crate::shortcuts::parse_combo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutBindingSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub value: String,
}

pub fn shortcut_entries(s: &ShortcutsConfig) -> Vec<ShortcutBindingSpec> {
    vec![
        spec("new_pane", "New Pane", &s.new_pane),
        spec("close_pane", "Close Pane", &s.close_pane),
        spec("focus_prev_pane", "Focus Prev Pane", &s.focus_prev_pane),
        spec("focus_next_pane", "Focus Next Pane", &s.focus_next_pane),
        spec("zoom_pane", "Toggle Zoom Pane", &s.zoom_pane),
        spec("zoom_in", "Zoom In (App & Terminal)", &s.zoom_in),
        spec("zoom_out", "Zoom Out (App & Terminal)", &s.zoom_out),
        spec("zoom_reset", "Reset Zoom (App & Terminal)", &s.zoom_reset),
        spec("command_palette", "Command Palette", &s.command_palette),
        spec(
            "next_waiting_agent",
            "Next Waiting Agent",
            &s.next_waiting_agent,
        ),
        spec("copy", "Copy Selection", &s.copy),
        spec("paste", "Paste Clipboard", &s.paste),
        spec("view_1", "Tab 1 · Home", &s.view_1),
        spec("view_2", "Tab 2 · Files", &s.view_2),
        spec("view_3", "Tab 3 · Git", &s.view_3),
        spec("view_4", "Tab 4 · Terminal", &s.view_4),
        spec("view_5", "Tab 5 · Tasks", &s.view_5),
        spec("view_6", "Tab 6 · Docker", &s.view_6),
        spec("view_7", "Tab 7 · Ports", &s.view_7),
        spec("view_8", "Tab 8 · Review", &s.view_8),
        spec("view_9", "Tab 9 · Agents", &s.view_9),
        spec("view_0", "Tab 0 · Menu", &s.view_0),
    ]
}

pub fn set_shortcut_by_key(s: &mut ShortcutsConfig, key: &str, value: String) -> bool {
    let slot = match key {
        "new_pane" => &mut s.new_pane,
        "close_pane" => &mut s.close_pane,
        "focus_prev_pane" => &mut s.focus_prev_pane,
        "focus_next_pane" => &mut s.focus_next_pane,
        "zoom_pane" => &mut s.zoom_pane,
        "zoom_in" => &mut s.zoom_in,
        "zoom_out" => &mut s.zoom_out,
        "zoom_reset" => &mut s.zoom_reset,
        "command_palette" => &mut s.command_palette,
        "next_waiting_agent" => &mut s.next_waiting_agent,
        "copy" => &mut s.copy,
        "paste" => &mut s.paste,
        "view_1" => &mut s.view_1,
        "view_2" => &mut s.view_2,
        "view_3" => &mut s.view_3,
        "view_4" => &mut s.view_4,
        "view_5" => &mut s.view_5,
        "view_6" => &mut s.view_6,
        "view_7" => &mut s.view_7,
        "view_8" => &mut s.view_8,
        "view_9" => &mut s.view_9,
        "view_0" => &mut s.view_0,
        _ => return false,
    };
    *slot = value;
    true
}

pub fn canonical_combo(combo: &str) -> String {
    let parsed = parse_combo(combo);
    if parsed.key.is_empty() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(5);
    if parsed.ctrl {
        parts.push("ctrl");
    }
    if parsed.alt {
        parts.push("alt");
    }
    if parsed.shift {
        parts.push("shift");
    }
    if parsed.meta {
        parts.push("meta");
    }
    parts.push(parsed.key.as_str());
    parts.join("+")
}

pub fn find_shortcut_conflicts(shortcuts: &ShortcutsConfig) -> Vec<(String, String, String)> {
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut conflicts = Vec::new();
    for entry in shortcut_entries(shortcuts) {
        let canon = canonical_combo(&entry.value);
        if canon.is_empty() {
            continue;
        }
        if let Some(first_label) = seen.get(&canon) {
            conflicts.push((first_label.clone(), entry.label.to_string(), entry.value));
        } else {
            seen.insert(canon, entry.label.to_string());
        }
    }
    conflicts
}

pub fn unbind_conflicting_omitted_defaults(raw_toml: &str, shortcuts: &mut ShortcutsConfig) {
    let Ok(parsed) = raw_toml.parse::<toml::Table>() else {
        return;
    };
    let tbl = parsed.get("shortcuts").and_then(toml::Value::as_table);
    let omitted = |k: &str| !tbl.is_some_and(|t| t.contains_key(k));
    for key in ["command_palette", "next_waiting_agent"] {
        if !omitted(key) {
            continue;
        }
        let entries = shortcut_entries(shortcuts);
        let Some(target) = entries.iter().find(|e| e.key == key) else {
            continue;
        };
        let canon = canonical_combo(&target.value);
        if !canon.is_empty()
            && entries
                .iter()
                .any(|e| e.key != key && canonical_combo(&e.value) == canon)
        {
            tracing::warn!(
                key,
                "default shortcut conflicts with existing user shortcut; unbinding"
            );
            set_shortcut_by_key(shortcuts, key, String::new());
        }
    }
}

fn spec(key: &'static str, label: &'static str, value: &str) -> ShortcutBindingSpec {
    ShortcutBindingSpec {
        key,
        label,
        value: value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_have_zero_conflicts() {
        assert!(find_shortcut_conflicts(&ShortcutsConfig::default()).is_empty());
    }

    #[test]
    fn detects_normalized_shortcut_conflicts() {
        let mut s = ShortcutsConfig::default();
        assert!(set_shortcut_by_key(
            &mut s,
            "close_pane",
            "shift+ctrl+t".to_string()
        ));
        let conflicts = find_shortcut_conflicts(&s);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].0, "New Pane");
        assert_eq!(conflicts[0].1, "Close Pane");

        let mut p = ShortcutsConfig::default();
        assert!(set_shortcut_by_key(
            &mut p,
            "new_pane",
            "Ctrl+Shift+P".to_string()
        ));
        let p_conflicts = find_shortcut_conflicts(&p);
        assert_eq!(p_conflicts.len(), 1);
        assert_eq!(p_conflicts[0].1, "Command Palette");
    }
}
