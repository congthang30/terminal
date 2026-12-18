use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub profile_name: String,
    pub app_title: String,
    pub avatar_path: Option<String>,
    pub workspace_root: String,
    pub font_size: u16,
    pub theme: String,
    pub force_dom_renderer: bool,
    pub workspaces: Vec<WorkspaceProfileConfig>,
    pub shortcuts: ShortcutsConfig,
    pub default_panes: Vec<PaneTemplateConfig>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PaneTemplateConfig {
    pub title: String,
    pub icon: String,
    pub watermark: String,
    pub cwd: Option<String>,
    pub startup_cmd: Option<String>,
    pub ratio: f64,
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
        }
    }
}

fn default_next_waiting_agent() -> String {
    "Ctrl+Shift+A".to_string()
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
            theme: "nord".to_string(),
            force_dom_renderer: false,
            workspaces: vec![WorkspaceProfileConfig {
                name: "Cong Thang IT".to_string(),
                root_path: root,
            }],
            shortcuts: ShortcutsConfig::default(),
            default_panes: default_initial_panes(),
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
        let templates = if config.default_panes.is_empty() {
            default_initial_panes()
        } else {
            config.default_panes.clone()
        };
        let panes: Vec<SavedPaneState> = templates
            .into_iter()
            .enumerate()
            .map(|(index, tpl)| SavedPaneState {
                id: format!("pane-{}", index + 1),
                title: tpl.title,
                icon: tpl.icon,
                watermark: tpl.watermark,
                cwd: tpl.cwd.unwrap_or_else(|| workspace.root_path.clone()),
                startup_cmd: tpl.startup_cmd,
                ratio: tpl.ratio,
            })
            .collect();
        let focused = panes
            .get(1)
            .or_else(|| panes.first())
            .map(|pane| pane.id.clone())
            .unwrap_or_else(|| "pane-1".to_string());
        Self {
            active_workspace: workspace.name.clone(),
            workspace_root: workspace.root_path.clone(),
            layout_preset: "columns".to_string(),
            main_split_ratio: 55.0,
            focused_pane_id: focused,
            font_size: Some(config.font_size),
            theme: Some(config.theme.clone()),
            panes,
            terminal: None,
            review: None,
        }
    }
}

fn default_workspace_root() -> String {
    std::env::current_dir()
        .ok()
        .or_else(dirs::home_dir)
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string())
}

fn default_initial_panes() -> Vec<PaneTemplateConfig> {
    vec![pane_template("", "terminal", "none", 100.0)]
}

fn pane_template(title: &str, icon: &str, watermark: &str, ratio: f64) -> PaneTemplateConfig {
    PaneTemplateConfig {
        title: title.to_string(),
        icon: icon.to_string(),
        watermark: watermark.to_string(),
        cwd: None,
        startup_cmd: None,
        ratio,
    }
}
