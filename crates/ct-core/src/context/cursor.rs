use serde::{Deserialize, Serialize};

use crate::context::entry::EntryRef;
use crate::context::error::ContextError;
use crate::context::identity::{ThreadId, encode_hex};
use crate::context::policy::CURSOR_TTL_MS;
use crate::context::store::WorkspaceState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ReadCursorToken {
    pub ws: String,
    pub se: String,
    pub pe: i64,
    pub be: i64,
    pub pr: String,
    pub th: String,
    pub id: String,
    pub ver: i32,
    pub wm: i64,
    pub off: usize,
    pub exp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SearchCursorToken {
    pub ws: String,
    pub se: String,
    pub pe: i64,
    pub be: i64,
    pub pr: String,
    pub th: String,
    pub wm: i64,
    pub off: usize,
    pub exp: i64,
}

pub(crate) fn slice_utf8_page(
    body: &str,
    offset: usize,
    max_bytes: usize,
) -> Result<(&str, Option<usize>), ContextError> {
    if offset >= body.len() || !body.is_char_boundary(offset) {
        return Err(ContextError::stale_cursor("invalid read cursor offset"));
    }
    let remaining = &body[offset..];
    if remaining.len() <= max_bytes {
        return Ok((remaining, None));
    }
    let mut end = max_bytes;
    while end > 0 && !remaining.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 {
        return Err(ContextError::invalid(
            "page size too small for UTF-8 character",
        ));
    }
    Ok((&remaining[..end], Some(offset + end)))
}

pub(crate) fn make_read_cursor(
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    entry_ref: &EntryRef,
    next_offset: usize,
    now_ms: i64,
) -> Result<String, ContextError> {
    let tok = ReadCursorToken {
        ws: ws.id.as_str().to_string(),
        se: ws.store_epoch.as_str().to_string(),
        pe: ws.policy_epoch,
        be: binding_epoch,
        pr: principal.to_string(),
        th: thread_id.as_str().to_string(),
        id: entry_ref.id.as_str().to_string(),
        ver: entry_ref.version,
        wm: ws.current_revision,
        off: next_offset,
        exp: now_ms.saturating_add(CURSOR_TTL_MS),
    };
    let raw =
        serde_json::to_vec(&tok).map_err(|_| ContextError::invalid("cursor encode failed"))?;
    Ok(encode_hex(&raw))
}

pub(crate) fn decode_read_cursor(
    cursor: Option<&str>,
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    entry_ref: &EntryRef,
    now_ms: i64,
) -> Result<usize, ContextError> {
    let Some(hex) = cursor else {
        return Ok(0);
    };
    let bytes = decode_hex(hex)?;
    let tok: ReadCursorToken = serde_json::from_slice(&bytes)
        .map_err(|_| ContextError::stale_cursor("malformed cursor"))?;
    let valid = tok.ws == ws.id.as_str()
        && tok.se == ws.store_epoch.as_str()
        && tok.pe == ws.policy_epoch
        && tok.be == binding_epoch
        && tok.pr == principal
        && tok.th == thread_id.as_str()
        && tok.id == entry_ref.id.as_str()
        && tok.ver == entry_ref.version
        && tok.wm == ws.current_revision
        && tok.exp > now_ms;
    if !valid {
        return Err(ContextError::stale_cursor(
            "cursor expired or scope changed",
        ));
    }
    Ok(tok.off)
}

pub(crate) fn make_search_cursor(
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    next_offset: usize,
    now_ms: i64,
) -> Result<String, ContextError> {
    let tok = SearchCursorToken {
        ws: ws.id.as_str().to_string(),
        se: ws.store_epoch.as_str().to_string(),
        pe: ws.policy_epoch,
        be: binding_epoch,
        pr: principal.to_string(),
        th: thread_id.as_str().to_string(),
        wm: ws.current_revision,
        off: next_offset,
        exp: now_ms.saturating_add(CURSOR_TTL_MS),
    };
    let raw =
        serde_json::to_vec(&tok).map_err(|_| ContextError::invalid("cursor encode failed"))?;
    Ok(encode_hex(&raw))
}

pub(crate) fn decode_search_cursor(
    cursor: Option<&str>,
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    now_ms: i64,
) -> Result<usize, ContextError> {
    let Some(hex) = cursor else {
        return Ok(0);
    };
    let bytes = decode_hex(hex)?;
    let tok: SearchCursorToken = serde_json::from_slice(&bytes)
        .map_err(|_| ContextError::stale_cursor("malformed cursor"))?;
    let valid = tok.ws == ws.id.as_str()
        && tok.se == ws.store_epoch.as_str()
        && tok.pe == ws.policy_epoch
        && tok.be == binding_epoch
        && tok.pr == principal
        && tok.th == thread_id.as_str()
        && tok.wm == ws.current_revision
        && tok.exp > now_ms;
    if !valid {
        return Err(ContextError::stale_cursor("search cursor expired or stale"));
    }
    Ok(tok.off)
}

pub(crate) fn decode_hex(hex: &str) -> Result<Vec<u8>, ContextError> {
    if !hex.len().is_multiple_of(2) || hex.len() > 1024 {
        return Err(ContextError::stale_cursor("invalid cursor format"));
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        let hi = hex_val(pair[0])?;
        let lo = hex_val(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_val(b: u8) -> Result<u8, ContextError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(ContextError::stale_cursor("invalid hex cursor")),
    }
}
