use std::collections::HashSet;

use crate::context::error::ContextError;
use crate::context::identity::validate_id_str;

pub use crate::context::safety_details::{extract_related_files, validate_details};

pub const MAX_BODY_BYTES: usize = 32 * 1024;
pub const MAX_DETAILS_BYTES: usize = 4 * 1024;
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_SUMMARY_CHARS: usize = 320;
pub const MAX_TAGS: usize = 8;
pub const MAX_TAG_CHARS: usize = 32;
pub const MAX_PARENTS: usize = 8;
pub const MAX_CHANGES: usize = 16;
pub const MAX_LIST_ITEMS: usize = 8;
pub const MAX_ITEM_CHARS: usize = 256;
pub const MAX_RELATED_FILES: usize = 5;

const SECRET_PREFIXES: &[&str] = &[
    "sk-ant-",
    "sk-proj-",
    "sk-live-",
    "ghp_",
    "gho_",
    "github_pat_",
    "AKIA",
    "AIzaSy",
    "xoxb-",
    "xoxp-",
    "-----BEGIN PRIVATE KEY-----",
    "-----BEGIN RSA PRIVATE KEY-----",
    "-----BEGIN OPENSSH PRIVATE KEY-----",
    "-----BEGIN EC PRIVATE KEY-----",
    "CT_SECRET_CANARY_",
];

const SECRET_ASSIGNMENTS: &[&str] = &[
    "api_key=",
    "apikey=",
    "secret_key=",
    "access_token=",
    "bearer ",
    "authorization: bearer ",
    "password=",
];

const SENSITIVE_PATH_FRAGMENTS: &[&str] = &[
    ".env",
    ".ssh/",
    "id_rsa",
    "id_ed25519",
    "credentials.json",
    ".aws/credentials",
    ".npmrc",
    ".netrc",
    "cookies.sqlite",
];

pub fn check_no_secrets(text: &str) -> Result<(), ContextError> {
    for prefix in SECRET_PREFIXES {
        if text.contains(prefix) {
            return Err(ContextError::secret_blocked(
                "sensitive secret pattern blocked",
            ));
        }
    }
    let lower = text.to_ascii_lowercase();
    for marker in SECRET_ASSIGNMENTS {
        let mut rest = lower.as_str();
        while let Some(pos) = rest.find(marker) {
            let after = &rest[pos + marker.len()..];
            let token_len = after
                .bytes()
                .take_while(|b| !b.is_ascii_whitespace() && *b != b'"' && *b != b'\'')
                .count();
            if token_len >= 12 {
                return Err(ContextError::secret_blocked(
                    "sensitive credential assignment blocked",
                ));
            }
            rest = after;
        }
    }
    Ok(())
}

pub fn sanitize_plain_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            skip_ansi_escape(&mut chars);
            continue;
        }
        if ch == '\n' || ch == '\t' || (!ch.is_control() && !is_bidi_override(ch)) {
            out.push(ch);
        }
    }
    out
}

fn skip_ansi_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.peek().copied() {
        Some('[') => {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
        Some(']') => {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '\x07' || (c == '\x1b' && chars.peek() == Some(&'\\')) {
                    if c == '\x1b' {
                        chars.next();
                    }
                    break;
                }
            }
        }
        _ => {}
    }
}

fn is_bidi_override(ch: char) -> bool {
    matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub fn validate_body(body: &str) -> Result<String, ContextError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(ContextError::too_large("body exceeds 32 KiB limit"));
    }
    check_no_secrets(body)?;
    let clean = sanitize_plain_text(body);
    check_no_secrets(&clean)?;
    if clean.trim().is_empty() {
        return Err(ContextError::invalid("body cannot be empty"));
    }
    Ok(clean)
}

pub fn validate_optional_text(
    value: Option<&str>,
    max_chars: usize,
    label: &str,
) -> Result<Option<String>, ContextError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    check_no_secrets(raw)?;
    let clean = sanitize_plain_text(raw).trim().to_string();
    check_no_secrets(&clean)?;
    if clean.is_empty() {
        return Err(ContextError::invalid(format!("{label} cannot be empty")));
    }
    if clean.chars().count() > max_chars {
        return Err(ContextError::too_large(format!(
            "{label} exceeds max length"
        )));
    }
    Ok(Some(clean))
}

pub fn validate_tags(tags: &[String]) -> Result<Vec<String>, ContextError> {
    if tags.len() > MAX_TAGS {
        return Err(ContextError::too_large("too many tags"));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(tags.len());
    for tag in tags {
        check_no_secrets(tag)?;
        let clean = sanitize_plain_text(tag).trim().to_string();
        check_no_secrets(&clean)?;
        if clean.is_empty() || clean.chars().count() > MAX_TAG_CHARS {
            return Err(ContextError::invalid("invalid tag length"));
        }
        if !seen.insert(clean.clone()) {
            return Err(ContextError::invalid("duplicate tag"));
        }
        out.push(clean);
    }
    Ok(out)
}

pub fn validate_safe_rel_path(path: &str) -> Result<String, ContextError> {
    let clean = sanitize_plain_text(path).trim().to_string();
    if clean.is_empty() || clean.chars().count() > MAX_ITEM_CHARS {
        return Err(ContextError::invalid("invalid relative path length"));
    }
    let bytes = clean.as_bytes();
    if clean.starts_with('/')
        || clean.starts_with('\\')
        || clean.contains('\0')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
    {
        return Err(ContextError::invalid("absolute or null path rejected"));
    }
    let normalized = clean.replace('\\', "/");
    if normalized.split('/').any(|seg| seg == "..") {
        return Err(ContextError::invalid("path traversal rejected"));
    }
    let lower = normalized.to_ascii_lowercase();
    for seg in lower.split('/') {
        if seg == ".env"
            || seg.starts_with(".env.")
            || seg == "id_rsa"
            || seg.starts_with("id_rsa.")
            || seg == "id_ed25519"
            || seg.starts_with("id_ed25519.")
        {
            return Err(ContextError::secret_blocked("sensitive file path blocked"));
        }
    }
    for denied in SENSITIVE_PATH_FRAGMENTS {
        if lower == *denied || lower.ends_with(denied) || lower.contains(&format!("/{denied}")) {
            return Err(ContextError::secret_blocked("sensitive file path blocked"));
        }
    }
    Ok(clean)
}

pub fn validate_optional_id(
    value: Option<&str>,
    label: &str,
) -> Result<Option<String>, ContextError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    validate_id_str(raw, label)?;
    Ok(Some(raw.to_string()))
}

pub fn estimate_tokens(body: &str) -> i32 {
    let chars = body.chars().count();
    i32::try_from(chars.div_ceil(4)).unwrap_or(i32::MAX)
}
