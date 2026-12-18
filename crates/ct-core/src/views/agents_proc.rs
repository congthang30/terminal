#[cfg(target_os = "linux")]
use std::fs;
use std::process::Command;

pub const KNOWN_AGENT_CMDS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "OpenAI Codex"),
    ("agy", "Antigravity CLI"),
    ("opencode", "OpenCode"),
    ("gemini", "Gemini CLI"),
    ("aider", "Aider"),
    ("copilot", "GitHub Copilot"),
    ("goose", "Goose CLI"),
];

#[derive(Debug, Clone, Default)]
pub struct ProcessProbe {
    pub foreground_comm: Option<String>,
    pub detected_agent_id: Option<String>,
    pub detected_agent_name: Option<String>,
}

pub fn agent_display_name(id: &str) -> Option<&'static str> {
    KNOWN_AGENT_CMDS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, name)| *name)
}

pub fn match_known_agent_in_text(text: &str) -> Option<(&'static str, &'static str)> {
    for token in text.split(|c: char| c.is_whitespace() || c == '\0' || c == '/') {
        let low = token.to_ascii_lowercase();
        for &(cmd, name) in KNOWN_AGENT_CMDS {
            if low == cmd {
                return Some((cmd, name));
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn inspect_process_tree(shell_pid: u32, foreground_pgid: Option<i32>) -> ProcessProbe {
    let mut probe = ProcessProbe::default();
    let fg_pid = foreground_pgid
        .and_then(|p| u32::try_from(p).ok())
        .unwrap_or(0);
    if fg_pid > 0 && fg_pid != shell_pid {
        probe.foreground_comm = read_proc_comm(fg_pid);
        if let Some((id, name)) = read_proc_agent(fg_pid) {
            probe.detected_agent_id = Some(id.to_string());
            probe.detected_agent_name = Some(name.to_string());
            return probe;
        }
    }
    if shell_pid == 0 {
        return probe;
    }
    for child in direct_children(shell_pid).into_iter().take(16) {
        if probe.foreground_comm.is_none() {
            probe.foreground_comm = read_proc_comm(child);
        }
        if let Some((id, name)) = read_proc_agent(child) {
            probe.detected_agent_id = Some(id.to_string());
            probe.detected_agent_name = Some(name.to_string());
            return probe;
        }
    }
    probe
}

#[cfg(not(target_os = "linux"))]
pub fn inspect_process_tree(_shell_pid: u32, _foreground_pgid: Option<i32>) -> ProcessProbe {
    ProcessProbe::default()
}

#[cfg(target_os = "linux")]
fn read_proc_comm(pid: u32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
fn read_proc_agent(pid: u32) -> Option<(&'static str, &'static str)> {
    if let Ok(cmdline) = fs::read(format!("/proc/{pid}/cmdline")) {
        let text = String::from_utf8_lossy(&cmdline);
        if let Some(found) = match_known_agent_in_text(&text) {
            return Some(found);
        }
    }
    let comm = read_proc_comm(pid)?;
    match_known_agent_in_text(&comm)
}

#[cfg(target_os = "linux")]
fn direct_children(parent_pid: u32) -> Vec<u32> {
    let path = format!("/proc/{parent_pid}/task/{parent_pid}/children");
    fs::read_to_string(path)
        .ok()
        .map(|raw| {
            raw.split_whitespace()
                .filter_map(|tok| tok.parse::<u32>().ok())
                .collect()
        })
        .unwrap_or_default()
}

pub fn send_local_desktop_notification(title: &str, body: &str) {
    if let Err(err) = Command::new("notify-send")
        .args(["-a", "ct-terminal", title, body])
        .spawn()
    {
        tracing::debug!(error = %err, "notify-send unavailable");
    }
}
