use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn canonical_dir_str(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_dir_str(&resolved.to_string_lossy())
}

pub(crate) fn normalize_dir_str(raw: &str) -> String {
    let t = raw.trim().replace("%20", " ");
    if t == "/" {
        "/".to_string()
    } else {
        t.trim_end_matches('/').to_string()
    }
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

pub(crate) fn read_tail_utf8(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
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
