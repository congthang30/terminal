use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub profile_name: String,
    pub app_title: String,
    pub avatar_path: Option<String>,
    pub workspace_root: String,
    pub font_size: u16,
    #[serde(default = "default_ui_scale_percent")]
    pub ui_scale_percent: u16,
    pub theme: String,
    pub force_dom_renderer: bool,
    #[serde(default = "default_context_session_auto_clean_days")]
    pub context_session_auto_clean_days: u32,
    pub workspaces: Vec<WorkspaceProfileConfig>,
    pub shortcuts: ShortcutsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceProfileConfig {
    pub name: String,
    pub root_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShortcutsConfig {
    pub new_pane: String,
    pub close_pane: String,
    pub focus_prev_pane: String,
    pub focus_next_pane: String,
    pub zoom_pane: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub zoom_reset: String,
    pub view_1: String,
    pub view_2: String,
    pub view_3: String,
    pub view_4: String,
    pub view_5: String,
    pub view_6: String,
    pub view_7: String,
    pub view_8: String,
    pub view_9: String,
    pub view_0: String,
    pub copy: String,
    pub paste: String,
    pub newline_sequence: String,
    #[serde(default = "default_next_waiting_agent")]
    pub next_waiting_agent: String,
    #[serde(default = "default_command_palette")]
    pub command_palette: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedPaneState {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub watermark: String,
    pub cwd: String,
    pub startup_cmd: Option<String>,
    pub ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedTerminalTabState {
    pub id: String,
    pub title: String,
    pub cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedTerminalGroupState {
    pub id: String,
    pub active_tab_id: String,
    pub ratio: f64,
    pub tabs: Vec<SavedTerminalTabState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedTerminalViewState {
    pub layout_preset: String,
    pub main_split_ratio: f64,
    pub focused_group_id: String,
    pub groups: Vec<SavedTerminalGroupState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SavedReviewFileMark {
    pub path: String,
    pub content_hash: String,
    pub is_reviewed: bool,
    #[serde(default)]
    pub reviewed_hunks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SavedReviewState {
    #[serde(default)]
    pub files: Vec<SavedReviewFileMark>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SavedPaneThreadPin {
    pub pane_id: String,
    pub thread_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SavedContextState {
    #[serde(default)]
    pub is_enabled: bool,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default)]
    pub delivery_budget: Option<String>,
    #[serde(default)]
    pub default_thread_id: Option<String>,
    #[serde(default)]
    pub pane_pins: Vec<SavedPaneThreadPin>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    pub active_workspace: String,
    pub workspace_root: String,
    pub layout_preset: String,
    pub main_split_ratio: f64,
    pub focused_pane_id: String,
    #[serde(default)]
    pub font_size: Option<u16>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub panes: Vec<SavedPaneState>,
    #[serde(default)]
    pub terminal: Option<SavedTerminalViewState>,
    #[serde(default)]
    pub review: Option<SavedReviewState>,
    #[serde(default)]
    pub shared_context: Option<SavedContextState>,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            new_pane: "Ctrl+Shift+T".to_string(),
            close_pane: "Ctrl+Shift+W".to_string(),
            focus_prev_pane: "Ctrl+Shift+Left".to_string(),
            focus_next_pane: "Ctrl+Shift+Right".to_string(),
            zoom_pane: "Ctrl+Shift+Z".to_string(),
            zoom_in: "Ctrl+=".to_string(),
            zoom_out: "Ctrl+-".to_string(),
            zoom_reset: "Ctrl+0".to_string(),
            view_1: "Alt+1".to_string(),
            view_2: "Alt+2".to_string(),
            view_3: "Alt+3".to_string(),
            view_4: "Alt+4".to_string(),
            view_5: "Alt+5".to_string(),
            view_6: "Alt+6".to_string(),
            view_7: "Alt+7".to_string(),
            view_8: "Alt+8".to_string(),
            view_9: "Alt+9".to_string(),
            view_0: "Alt+0".to_string(),
            copy: "Ctrl+Shift+C".to_string(),
            paste: "Ctrl+Shift+V".to_string(),
            newline_sequence: "\u{001b}\r".to_string(),
            next_waiting_agent: default_next_waiting_agent(),
            command_palette: default_command_palette(),
        }
    }
}

fn default_next_waiting_agent() -> String {
    "Ctrl+Shift+A".to_string()
}
fn default_command_palette() -> String {
    "Ctrl+Shift+P".to_string()
}
fn default_ui_scale_percent() -> u16 {
    100
}
fn default_context_session_auto_clean_days() -> u32 {
    crate::context::DEFAULT_AUTO_CLEAN_DAYS
}

impl Default for AppConfig {
    fn default() -> Self {
        let root = default_workspace_root();
        Self {
            profile_name: "Cong Thang IT".to_string(),
            app_title: "CONG THANG IT".to_string(),
            avatar_path: None,
            workspace_root: root.clone(),
            font_size: 13,
            ui_scale_percent: default_ui_scale_percent(),
            theme: "nord".to_string(),
            force_dom_renderer: false,
            context_session_auto_clean_days: default_context_session_auto_clean_days(),
            workspaces: vec![WorkspaceProfileConfig {
                name: "Cong Thang IT".to_string(),
                root_path: root,
            }],
            shortcuts: ShortcutsConfig::default(),
        }
    }
}

impl SessionState {
    pub fn from_config(config: &AppConfig) -> Self {
        let ws = WorkspaceProfileConfig {
            name: config.profile_name.clone(),
            root_path: config.workspace_root.clone(),
        };
        Self::for_workspace(config, &ws)
    }

    pub fn for_workspace(config: &AppConfig, workspace: &WorkspaceProfileConfig) -> Self {
        Self {
            active_workspace: workspace.name.clone(),
            workspace_root: workspace.root_path.clone(),
            layout_preset: "columns".to_string(),
            main_split_ratio: 55.0,
            focused_pane_id: String::new(),
            font_size: Some(config.font_size),
            theme: Some(config.theme.clone()),
            panes: Vec::new(),
            terminal: None,
            review: None,
            shared_context: None,
        }
    }
}

fn default_workspace_root() -> String {
    std::env::current_dir()
        .ok()
        .or_else(dirs::home_dir)
        .map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned())
}

pub fn workspace_session_slug(name: &str, root_path: &str) -> String {
    let mut prefix: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while prefix.contains("--") {
        prefix = prefix.replace("--", "-");
    }
    let trimmed = prefix.trim_matches('-');
    let short = if trimmed.is_empty() {
        "workspace"
    } else if trimmed.len() > 36 {
        &trimmed[..36]
    } else {
        trimmed
    };
    let mut hash: u32 = 0x811c_9dc5;
    for &b in root_path.as_bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{short}-{hash:08x}")
}

pub(crate) fn unique_backup_path(dir: &std::path::Path, file_name: &str) -> std::path::PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let first = dir.join(format!("{file_name}.bak.{ts}"));
    if !first.exists() {
        return first;
    }
    (1u32..10_000)
        .map(|n| dir.join(format!("{file_name}.bak.{ts}-{n}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{file_name}.bak.{ts}-overflow")))
}
