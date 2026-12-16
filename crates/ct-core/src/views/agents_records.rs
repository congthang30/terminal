use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

const MAX_TAIL_BYTES: u64 = 64 * 1024;
const MAX_HEAD_BYTES: usize = 8 * 1024;
const MAX_CODEX_SCAN_FILES: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordHint {
    WaitingForYou,
    Running,
}

pub fn inspect_agent_session_record(agent_id: &str, cwd: &str) -> Option<RecordHint> {
    let home = dirs::home_dir()?;
    match agent_id {
        "claude" => inspect_claude_session_in(&home.join(".claude"), cwd),
        "codex" => inspect_codex_session_in(&home.join(".codex"), cwd),
        _ => None,
    }
}

pub fn inspect_claude_session_in(claude_root: &Path, cwd: &str) -> Option<RecordHint> {
    let encoded = encode_claude_project_dir(cwd);
    let project_dir = claude_root.join("projects").join(encoded);
    let latest = newest_jsonl_in(&project_dir)?;
    let tail = read_file_tail(&latest, MAX_TAIL_BYTES)?;
    parse_claude_jsonl_tail(&tail)
}

pub fn inspect_codex_session_in(codex_root: &Path, cwd: &str) -> Option<RecordHint> {
    let sessions_dir = codex_root.join("sessions");
    let mut files = Vec::new();
    collect_jsonl_files(&sessions_dir, 4, MAX_CODEX_SCAN_FILES, &mut files);
    files.sort_by_key(|(_, mtime)| std::cmp::Reverse(*mtime));

    let norm_cwd = normalize_dir(cwd);
    for (path, _) in files.into_iter().take(24) {
        if codex_file_matches_cwd(&path, &norm_cwd) {
            let tail = read_file_tail(&path, MAX_TAIL_BYTES)?;
            return parse_codex_jsonl_tail(&tail);
        }
    }
    None
}

pub fn encode_claude_project_dir(cwd: &str) -> String {
    normalize_dir(cwd)
        .chars()
        .map(|c| if c == '/' || c == '.' { '-' } else { c })
        .collect()
}

fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed == "/" {
        "/".to_string()
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn newest_jsonl_in(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(PathBuf, SystemTime)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(_, cur)| mtime > *cur) {
            best = Some((path, mtime));
        }
    }
    best.map(|(p, _)| p)
}

fn collect_jsonl_files(
    dir: &Path,
    depth_left: usize,
    limit: usize,
    out: &mut Vec<(PathBuf, SystemTime)>,
) {
    if depth_left == 0 || out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_jsonl_files(&path, depth_left - 1, limit, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((path, mtime));
        }
    }
}

fn read_file_tail(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn codex_file_matches_cwd(path: &Path, norm_cwd: &str) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; MAX_HEAD_BYTES];
    let Ok(n) = file.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    for line in head.lines().take(12) {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let found = val
            .get("payload")
            .and_then(|p| p.get("cwd"))
            .or_else(|| val.get("cwd"))
            .and_then(Value::as_str);
        if let Some(dir) = found {
            return normalize_dir(dir) == norm_cwd;
        }
    }
    false
}

pub fn parse_claude_jsonl_tail(tail: &str) -> Option<RecordHint> {
    for line in tail.lines().rev() {
        let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let kind = val.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "system" && val.get("subtype").and_then(Value::as_str) == Some("turn_duration") {
            return Some(RecordHint::WaitingForYou);
        }
        let stop_reason = val
            .get("message")
            .and_then(|m| m.get("stop_reason"))
            .or_else(|| val.get("stop_reason"))
            .and_then(Value::as_str);
        if let Some(reason) = stop_reason {
            return match reason {
                "end_turn" | "stop_sequence" => Some(RecordHint::WaitingForYou),
                "tool_use" => Some(RecordHint::Running),
                _ => None,
            };
        }
        if kind == "user" || kind == "progress" {
            return Some(RecordHint::Running);
        }
    }
    None
}

pub fn parse_codex_jsonl_tail(tail: &str) -> Option<RecordHint> {
    for line in tail.lines().rev() {
        let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let payload_type = val
            .get("payload")
            .and_then(|p| p.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let top_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match payload_type {
            "task_complete" | "turn_complete" | "agent_message" => {
                return Some(RecordHint::WaitingForYou);
            }
            "function_call" | "custom_tool_call" | "agent_reasoning" | "task_started"
            | "user_message" => {
                return Some(RecordHint::Running);
            }
            _ => {}
        }
        if top_type == "turn_completed" {
            return Some(RecordHint::WaitingForYou);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ct-agents-rec-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_claude_end_turn_and_tool_use_records() {
        let root = temp_root("claude");
        let proj = root
            .join("projects")
            .join(encode_claude_project_dir("/tmp/proj"));
        fs::create_dir_all(&proj).unwrap();
        let log = proj.join("session-1.jsonl");

        fs::write(
            &log,
            "{\"type\":\"assistant\",\"message\":{\"stop_reason\":\"end_turn\"}}\n",
        )
        .unwrap();
        assert_eq!(
            inspect_claude_session_in(&root, "/tmp/proj"),
            Some(RecordHint::WaitingForYou)
        );

        fs::write(
            &log,
            "{\"type\":\"assistant\",\"message\":{\"stop_reason\":\"tool_use\"}}\n",
        )
        .unwrap();
        assert_eq!(
            inspect_claude_session_in(&root, "/tmp/proj"),
            Some(RecordHint::Running)
        );

        fs::write(&log, "not valid json at all\n").unwrap();
        assert_eq!(inspect_claude_session_in(&root, "/tmp/proj"), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn parses_codex_session_matching_cwd_and_degrades_on_mismatch() {
        let root = temp_root("codex");
        let day = root.join("sessions/2026/12/16");
        fs::create_dir_all(&day).unwrap();
        let file = day.join("rollout-001.jsonl");
        fs::write(
            &file,
            concat!(
                "{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/tmp/ws-a\"}}\n",
                "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\"}}\n"
            ),
        )
        .unwrap();

        assert_eq!(
            inspect_codex_session_in(&root, "/tmp/ws-a"),
            Some(RecordHint::WaitingForYou)
        );
        assert_eq!(inspect_codex_session_in(&root, "/tmp/other"), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
