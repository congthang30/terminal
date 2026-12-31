use crate::types::{ContractError, EntryDetails, ErrorCode};

const SECRET_MARKERS: &[&str] = &[
    "-----BEGIN PRIVATE KEY-----",
    "-----BEGIN RSA PRIVATE KEY-----",
    "-----BEGIN OPENSSH PRIVATE KEY-----",
    "AKIA",
    "ghp_",
    "sk-",
    "Bearer ",
    "ANTHROPIC_API_KEY=",
    "OPENAI_API_KEY=",
    "AWS_SECRET_ACCESS_KEY=",
    "CANARY_SECRET_",
];

const SENSITIVE_PATH_FRAGMENTS: &[&str] = &[
    ".env",
    "id_rsa",
    "id_ed25519",
    ".aws/credentials",
    ".netrc",
    "cookies.sqlite",
];

pub fn is_valid_id(value: &str) -> bool {
    let len = value.len();
    (1..=80).contains(&len)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty() || path.len() > 256 || path.starts_with('/') || path.starts_with('\\') {
        return false;
    }
    if path.contains('\0') || path.contains('\x1b') || path.contains("..") {
        return false;
    }
    !path.contains(':')
}

pub fn contains_secret_pattern(text: &str) -> bool {
    if SECRET_MARKERS.iter().any(|marker| text.contains(marker)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    SENSITIVE_PATH_FRAGMENTS
        .iter()
        .any(|frag| lower.contains(frag))
}

pub fn contains_terminal_escape_or_bidi(text: &str) -> bool {
    text.chars().any(is_disallowed_control_or_bidi)
}

fn is_disallowed_control_or_bidi(ch: char) -> bool {
    let code = ch as u32;
    let is_ctrl = (code < 0x20 && !matches!(ch, '\n' | '\r' | '\t')) || code == 0x7f;
    let is_bidi = matches!(
        code,
        0x202A..=0x202E | 0x2066..=0x2069 | 0x200E | 0x200F | 0x061C
    );
    is_ctrl || is_bidi
}

pub fn validate_text_safety(text: &str) -> Result<(), ContractError> {
    if contains_secret_pattern(text) {
        return Err(ContractError::fatal(ErrorCode::SecretBlocked));
    }
    if contains_terminal_escape_or_bidi(text) {
        return Err(ContractError::fatal(ErrorCode::Invalid));
    }
    Ok(())
}

pub fn validate_details_safety(details: &EntryDetails) -> Result<(), ContractError> {
    if let Some(changes) = &details.changes {
        for change in changes {
            if !is_safe_relative_path(&change.file) {
                return Err(ContractError::fatal(ErrorCode::Invalid));
            }
            validate_text_safety(&change.file)?;
        }
    }
    if let Some(tests) = &details.tests
        && let Some(cmd) = &tests.command
    {
        validate_text_safety(cmd)?;
    }
    for list in [&details.known_issues, &details.next_steps]
        .into_iter()
        .flatten()
    {
        for item in list {
            validate_text_safety(item)?;
        }
    }
    Ok(())
}

pub fn slice_utf8_page(body: &str, offset: usize, max_bytes: usize) -> (&str, Option<usize>) {
    if offset >= body.len() {
        return ("", None);
    }
    let remaining = &body[offset..];
    if remaining.len() <= max_bytes {
        return (remaining, None);
    }
    let mut end = max_bytes;
    while end > 0 && !remaining.is_char_boundary(end) {
        end -= 1;
    }
    let next_offset = offset + end;
    let next = (next_offset < body.len()).then_some(next_offset);
    (&remaining[..end], next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_secrets_paths_escapes_and_bidi() {
        assert!(contains_secret_pattern("token sk-test12345"));
        assert!(contains_secret_pattern("see .env.local"));
        assert!(contains_terminal_escape_or_bidi("hello \x1b]0;pwn\x07"));
        assert!(contains_terminal_escape_or_bidi("fake \u{202E}file.rs"));
        assert!(!is_safe_relative_path("../etc/passwd"));
        assert!(!is_safe_relative_path("/etc/shadow"));
        assert!(is_safe_relative_path("src/hand_tracking.rs"));
    }

    #[test]
    fn utf8_paging_preserves_vietnamese_boundaries() {
        let text = "Phân tích bàn tay model 3D bị giật do lọc cổ tay chưa mượt.";
        let mut offset = 0;
        let mut reconstructed = String::new();
        loop {
            let (chunk, next) = slice_utf8_page(text, offset, 15);
            reconstructed.push_str(chunk);
            match next {
                Some(n) => offset = n,
                None => break,
            }
        }
        assert_eq!(reconstructed, text);
    }
}
