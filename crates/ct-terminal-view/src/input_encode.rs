use std::path::PathBuf;

use alacritty_terminal::term::TermMode;

pub const DEFAULT_NEWLINE_SEQUENCE: &str = "\x1b\r";

pub fn encode_key_sequence(
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    mode: TermMode,
    newline_sequence: &str,
) -> Option<Vec<u8>> {
    if key == "enter" && shift && !ctrl && !alt {
        let seq = if newline_sequence.is_empty() {
            DEFAULT_NEWLINE_SEQUENCE
        } else {
            newline_sequence
        };
        return Some(seq.as_bytes().to_vec());
    }

    if ctrl && !alt && key.len() == 1 {
        let byte = key.as_bytes()[0].to_ascii_lowercase();
        let ctrl_byte = match byte {
            b'a'..=b'z' => Some(byte - b'a' + 1),
            b'[' => Some(0x1b),
            b'\\' => Some(0x1c),
            b']' => Some(0x1d),
            b'^' | b'6' => Some(0x1e),
            b'_' | b'-' => Some(0x1f),
            b' ' | b'@' => Some(0x00),
            _ => None,
        };
        if let Some(code) = ctrl_byte {
            return Some(vec![code]);
        }
    }

    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    let fixed: Option<&[u8]> = match key {
        "enter" => Some(b"\r"),
        "backspace" => Some(if alt { b"\x1b\x7f" } else { b"\x7f" }),
        "tab" => Some(if shift { b"\x1b[Z" } else { b"\t" }),
        "escape" => Some(b"\x1b"),
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        "insert" => Some(b"\x1b[2~"),
        "delete" => Some(b"\x1b[3~"),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };
    if let Some(seq) = fixed {
        return Some(seq.to_vec());
    }

    if alt && !ctrl && key.len() == 1 {
        let mut out = Vec::with_capacity(2);
        out.push(0x1b);
        out.extend_from_slice(key.as_bytes());
        return Some(out);
    }

    None
}

pub fn encode_sgr_mouse(
    button_code: u8,
    col: usize,
    row: usize,
    is_release: bool,
    mode: TermMode,
) -> Option<Vec<u8>> {
    if !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    let suffix = if is_release { 'm' } else { 'M' };
    if mode.contains(TermMode::SGR_MOUSE) {
        let seq = format!("\x1b[<{button_code};{};{}{suffix}", col + 1, row + 1);
        return Some(seq.into_bytes());
    }
    None
}

pub fn normalize_ime_text(text: &str) -> String {
    text.replace('\u{00a0}', " ")
}

pub fn wrap_paste_bytes(text: &str, mode: TermMode) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let mut out = Vec::with_capacity(normalized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

pub fn format_dropped_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| shell_quote_path(&path.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote_path(raw: &str) -> String {
    if raw.is_empty() {
        return "''".to_string();
    }
    let is_safe_unquoted = raw.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'/' | b'.' | b'_' | b'-' | b':' | b'@' | b'+' | b'%' | b'=' | b','
            )
    });
    if is_safe_unquoted {
        return raw.to_string();
    }
    let mut quoted = String::with_capacity(raw.len() + 2);
    quoted.push('\'');
    for ch in raw.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

pub fn extract_url_at_column(line_text: &str, target_col: usize) -> Option<String> {
    let target_byte = line_text
        .char_indices()
        .enumerate()
        .find(|(col, _)| *col == target_col)
        .map(|(_, (byte_idx, _))| byte_idx)?;

    for scheme in ["https://", "http://"] {
        let mut search_from = 0usize;
        while let Some(rel) = line_text[search_from..].find(scheme) {
            let start = search_from + rel;
            let rest = &line_text[start..];
            let end_rel = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}')
                })
                .unwrap_or(rest.len());
            let end = start + end_rel;
            if target_byte >= start && target_byte < end {
                let trimmed = line_text[start..end].trim_end_matches(['.', ',', ';', ':']);
                if trimmed.len() > scheme.len() {
                    return Some(trimmed.to_string());
                }
            }
            search_from = end.max(start + scheme.len());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_shift_enter_and_ctrl_sequences() {
        let mode = TermMode::empty();
        assert_eq!(
            encode_key_sequence("enter", false, false, true, mode, "\x1b\r"),
            Some(b"\x1b\r".to_vec())
        );
        assert_eq!(
            encode_key_sequence("c", true, false, false, mode, "\x1b\r"),
            Some(vec![3])
        );
        assert_eq!(
            encode_key_sequence("up", false, false, false, TermMode::APP_CURSOR, "\x1b\r"),
            Some(b"\x1bOA".to_vec())
        );
    }

    #[test]
    fn normalizes_ime_nbsp_and_extracts_urls() {
        assert_eq!(normalize_ime_text("Tiếng\u{00a0}Việt"), "Tiếng Việt");
        assert_eq!(
            extract_url_at_column("visit https://gpui.rs/docs, now", 10).as_deref(),
            Some("https://gpui.rs/docs")
        );
        assert_eq!(
            extract_url_at_column("visit https://gpui.rs/docs, now", 1),
            None
        );
    }

    #[test]
    fn wraps_bracketed_paste_only_when_mode_enabled() {
        assert_eq!(
            wrap_paste_bytes("a\nb", TermMode::BRACKETED_PASTE),
            b"\x1b[200~a\rb\x1b[201~"
        );
        assert_eq!(wrap_paste_bytes("a\nb", TermMode::empty()), b"a\rb");
    }

    #[test]
    fn formats_and_shell_quotes_dropped_external_paths() {
        assert_eq!(format_dropped_paths(&[]), "");
        assert_eq!(
            format_dropped_paths(&[PathBuf::from("/tmp/hello-world.rs")]),
            "/tmp/hello-world.rs"
        );
        assert_eq!(
            format_dropped_paths(&[
                PathBuf::from("/tmp/My Docs/Tiếng Việt.png"),
                PathBuf::from("/tmp/it's.txt"),
            ]),
            "'/tmp/My Docs/Tiếng Việt.png' '/tmp/it'\\''s.txt'"
        );
    }
}
