use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn canonical_dir_str(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_dir_str(&resolved.to_string_lossy())
}

pub(crate) fn normalize_dir_str(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .replace("%20", " ")
        .replace("%3A", ":")
        .replace("%3a", ":");
    let no_verbatim = trimmed.strip_prefix(r"\\?\").unwrap_or(&trimmed);
    let drive_stripped = no_verbatim
        .strip_prefix('/')
        .filter(|s| has_windows_drive_prefix(s))
        .unwrap_or(no_verbatim);
    let unified = if drive_stripped.contains('\\') || has_windows_drive_prefix(drive_stripped) {
        drive_stripped.replace('\\', "/").to_ascii_lowercase()
    } else {
        drive_stripped.to_string()
    };
    if unified == "/" {
        "/".to_string()
    } else {
        unified.trim_end_matches('/').to_string()
    }
}

pub(crate) fn normalize_workspace_uri(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    normalize_dir_str(without_scheme)
}

fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub(crate) fn file_mtime_ms(path: &Path, fallback_ms: i64) -> i64 {
    let Ok(meta) = fs::metadata(path) else {
        return fallback_ms;
    };
    let Ok(mtime) = meta.modified() else {
        return fallback_ms;
    };
    let Ok(dur) = mtime.duration_since(UNIX_EPOCH) else {
        return fallback_ms;
    };
    i64::try_from(dur.as_millis())
        .unwrap_or(fallback_ms)
        .min(fallback_ms)
}

pub(crate) fn read_head_utf8(path: &Path, max_bytes: u64) -> Result<String, std::io::Error> {
    let file = File::open(path)?;
    let mut buf = Vec::new();
    file.take(max_bytes).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub(crate) fn read_tail_utf8(path: &Path, max_bytes: u64) -> Result<String, std::io::Error> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub(crate) fn collect_jsonl(
    dir: &Path,
    depth: usize,
    limit: usize,
    out: &mut Vec<(PathBuf, SystemTime)>,
) {
    if depth == 0 || out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<(String, PathBuf, fs::Metadata)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name, e.path(), meta))
        })
        .collect();
    // Sort descending by name so YYYY/MM/DD date folders and newest rollouts are scanned first.
    items.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path, meta) in items {
        if out.len() >= limit {
            break;
        }
        if meta.is_dir() {
            collect_jsonl(&path, depth - 1, limit, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((path, mtime));
        }
    }
}

pub(crate) fn codex_file_has_cwd(path: &Path, norm_root: &str, raw_root: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    for _ in 0..12 {
        line.clear();
        let Ok(n) = reader.read_line(&mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        if line.len() > 512 * 1024 {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let found = val
            .get("payload")
            .and_then(|p| p.get("cwd"))
            .or_else(|| val.get("cwd"))
            .and_then(serde_json::Value::as_str);
        if let Some(dir) = found {
            let d = normalize_dir_str(dir);
            return d == norm_root || d == raw_root;
        }
    }
    false
}

pub(crate) fn find_latest_jsonl(dir: &Path) -> Result<Option<PathBuf>, std::io::Error> {
    let mut latest: Option<(PathBuf, SystemTime)> = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if latest.as_ref().is_none_or(|(_, cur)| mtime > *cur) {
            latest = Some((p, mtime));
        }
    }
    Ok(latest.map(|(p, _)| p))
}

pub(crate) fn query_agy_matched_conversations(
    db_path: &Path,
    uri_norm: &str,
    uri_raw: &str,
    max_convs: usize,
) -> (Vec<String>, Vec<String>) {
    use rusqlite::{Connection, OpenFlags};
    let mut matched = Vec::new();
    let mut errors = Vec::new();
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = match Connection::open_with_flags(db_path, flags) {
        Ok(c) => c,
        Err(err) => {
            errors.push(format!("agy summaries db open failed: {err}"));
            return (matched, errors);
        }
    };
    let mut stmt = match conn.prepare(
        "SELECT conversation_id,workspace_uris FROM conversation_summaries
         ORDER BY last_modified_time DESC LIMIT 40",
    ) {
        Ok(s) => s,
        Err(err) => {
            errors.push(format!("agy summaries db prepare failed: {err}"));
            return (matched, errors);
        }
    };
    let rows = match stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
        Ok(r) => r,
        Err(err) => {
            errors.push(format!("agy summaries db query failed: {err}"));
            return (matched, errors);
        }
    };
    for row in rows {
        let (conv_id, uris_json) = match row {
            Ok(pair) => pair,
            Err(err) => {
                errors.push(format!("agy summaries row read failed: {err}"));
                continue;
            }
        };
        let uris: Vec<String> = match serde_json::from_str(&uris_json) {
            Ok(list) => list,
            Err(_) => {
                errors.push("agy summaries malformed workspace_uris json".into());
                continue;
            }
        };
        if uris.iter().any(|u| {
            let norm = normalize_workspace_uri(u);
            norm == uri_norm || norm == uri_raw
        }) {
            matched.push(conv_id);
            if matched.len() >= max_convs {
                break;
            }
        }
    }
    (matched, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_verbatim_paths_and_agy_file_uris() {
        let raw = normalize_dir_str(r"F:\Data\Terminal\");
        let canonical = normalize_dir_str(r"\\?\F:\Data\Terminal");
        let agy_uri = normalize_workspace_uri("file:///F:/Data/Terminal");
        let agy_encoded = normalize_workspace_uri("file:///f%3A/Data/Terminal/");
        assert_eq!(raw, "f:/data/terminal");
        assert_eq!(canonical, raw);
        assert_eq!(agy_uri, raw);
        assert_eq!(agy_encoded, raw);
    }

    #[test]
    fn preserves_unix_paths_and_file_uris() {
        let raw = normalize_dir_str("/home/user/My%20Repo/");
        let uri = normalize_workspace_uri("file:///home/user/My%20Repo");
        assert_eq!(raw, "/home/user/My Repo");
        assert_eq!(uri, raw);
    }
}
