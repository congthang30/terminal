use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentCliPreset {
    pub id: String,
    pub name: String,
    pub command: String,
    pub icon: String,
    pub watermark: String,
    pub is_installed: bool,
    pub resolved_path: Option<String>,
}

struct AgentCatalogSpec {
    id: &'static str,
    name: &'static str,
    command: &'static str,
    icon: &'static str,
    watermark: &'static str,
}

const AGENT_CATALOG: &[AgentCatalogSpec] = &[
    AgentCatalogSpec {
        id: "agy",
        name: "Antigravity CLI",
        command: "agy",
        icon: "sparkles",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "claude",
        name: "Claude Code",
        command: "claude",
        icon: "bot",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "codex",
        name: "OpenAI Codex",
        command: "codex",
        icon: "terminal",
        watermark: "swirl",
    },
    AgentCatalogSpec {
        id: "opencode",
        name: "OpenCode",
        command: "opencode",
        icon: "terminal",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "gemini",
        name: "Gemini CLI",
        command: "gemini",
        icon: "sparkles",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "aider",
        name: "Aider",
        command: "aider",
        icon: "bot",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "copilot",
        name: "GitHub Copilot",
        command: "copilot",
        icon: "bot",
        watermark: "none",
    },
    AgentCatalogSpec {
        id: "goose",
        name: "Goose CLI",
        command: "goose",
        icon: "bot",
        watermark: "none",
    },
];

pub fn list_agent_presets() -> Vec<AgentCliPreset> {
    let search_dirs = collect_search_dirs();
    let mut presets: Vec<AgentCliPreset> = AGENT_CATALOG
        .iter()
        .map(|spec| {
            let found = find_executable(spec.command, &search_dirs);
            AgentCliPreset {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                command: spec.command.to_string(),
                icon: spec.icon.to_string(),
                watermark: spec.watermark.to_string(),
                is_installed: found.is_some(),
                resolved_path: found.map(|path| path.to_string_lossy().into_owned()),
            }
        })
        .collect();

    presets.sort_by_key(|preset| std::cmp::Reverse(preset.is_installed));
    presets.push(AgentCliPreset {
        id: "shell".to_string(),
        name: "Plain Shell".to_string(),
        command: String::new(),
        icon: "terminal".to_string(),
        watermark: "none".to_string(),
        is_installed: true,
        resolved_path: default_shell_display_path(),
    });
    presets
}

fn collect_search_dirs() -> Vec<PathBuf> {
    let mut dirs_list: Vec<PathBuf> = env::var_os("PATH")
        .map(|raw| env::split_paths(&raw).collect())
        .unwrap_or_default();

    if let Some(home) = dirs::home_dir() {
        let extras = [
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            home.join(".gemini/antigravity-cli/bin"),
        ];
        for extra in extras {
            if extra.is_dir() && !dirs_list.contains(&extra) {
                dirs_list.push(extra);
            }
        }
        collect_nvm_bins(&home, &mut dirs_list);
    }
    dirs_list
}

fn collect_nvm_bins(home: &Path, dirs_list: &mut Vec<PathBuf>) {
    let nvm_versions = home.join(".nvm/versions/node");
    let Ok(entries) = fs::read_dir(nvm_versions) else {
        return;
    };
    for entry in entries.flatten() {
        let bin = entry.path().join("bin");
        if bin.is_dir() && !dirs_list.contains(&bin) {
            dirs_list.push(bin);
        }
    }
}

#[cfg(not(windows))]
fn default_shell_display_path() -> Option<String> {
    env::var("SHELL").ok()
}

#[cfg(windows)]
fn default_shell_display_path() -> Option<String> {
    env::var("COMSPEC")
        .ok()
        .or_else(|| Some("powershell.exe".to_string()))
}

fn find_executable(binary_name: &str, search_dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in search_dirs {
        let candidate = dir.join(binary_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat", "com"] {
            let with_ext = dir.join(format!("{binary_name}.{ext}"));
            if is_executable_file(&with_ext) {
                return Some(with_ext);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_agent_catalog_with_plain_shell_last() {
        let presets = list_agent_presets();
        assert!(presets.len() >= 5);
        assert_eq!(presets.last().unwrap().id, "shell");
        assert!(presets.iter().any(|item| item.id == "agy"));
        assert!(presets.iter().any(|item| item.id == "claude"));
        assert!(presets.iter().any(|item| item.id == "codex"));
        assert!(presets.iter().any(|item| item.id == "opencode"));
    }
}
