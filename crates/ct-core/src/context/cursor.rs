use crate::context::digest::sha256_hex;
use crate::context::entry::EntryRef;
use crate::context::error::ContextError;
use crate::context::identity::ThreadId;
use crate::context::policy::CURSOR_TTL_MS;
use crate::context::store::WorkspaceState;
use crate::context::store_search::SearchInput;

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
    let exp = now_ms.saturating_add(CURSOR_TTL_MS);
    let mac = read_cursor_mac(
        ws,
        binding_epoch,
        principal,
        thread_id,
        entry_ref,
        next_offset,
        ws.current_revision,
        exp,
    );
    Ok(format!(
        "r1:{mac}:{next_offset}:{}:{exp}",
        ws.current_revision
    ))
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
    let Some(raw) = cursor else {
        return Ok(0);
    };
    let (mac, offset, wm, exp) = parse_compact_cursor(raw, "r1")?;
    if wm != ws.current_revision || exp <= now_ms {
        return Err(ContextError::stale_cursor(
            "cursor expired or scope changed",
        ));
    }
    let expected = read_cursor_mac(
        ws,
        binding_epoch,
        principal,
        thread_id,
        entry_ref,
        offset,
        wm,
        exp,
    );
    if mac != expected {
        return Err(ContextError::stale_cursor(
            "cursor expired or scope changed",
        ));
    }
    Ok(offset)
}

#[allow(
    clippy::too_many_arguments,
    reason = "binds compact search cursor to workspace, epochs, actor, thread, and filter"
)]
pub(crate) fn make_search_cursor(
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    input: &SearchInput,
    next_offset: usize,
    now_ms: i64,
) -> Result<String, ContextError> {
    let exp = now_ms.saturating_add(CURSOR_TTL_MS);
    let mac = search_cursor_mac(
        ws,
        binding_epoch,
        principal,
        thread_id,
        input,
        next_offset,
        ws.current_revision,
        exp,
    );
    Ok(format!(
        "s1:{mac}:{next_offset}:{}:{exp}",
        ws.current_revision
    ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "validates compact search cursor against workspace, epochs, actor, thread, and filter"
)]
pub(crate) fn decode_search_cursor(
    cursor: Option<&str>,
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    input: &SearchInput,
    now_ms: i64,
) -> Result<usize, ContextError> {
    let Some(raw) = cursor else {
        return Ok(0);
    };
    let (mac, offset, wm, exp) = parse_compact_cursor(raw, "s1")?;
    if wm != ws.current_revision || exp <= now_ms {
        return Err(ContextError::stale_cursor("search cursor expired or stale"));
    }
    let expected = search_cursor_mac(
        ws,
        binding_epoch,
        principal,
        thread_id,
        input,
        offset,
        wm,
        exp,
    );
    if mac != expected {
        return Err(ContextError::stale_cursor("search cursor expired or stale"));
    }
    Ok(offset)
}

fn parse_compact_cursor<'a>(
    raw: &'a str,
    expected_prefix: &str,
) -> Result<(&'a str, usize, i64, i64), ContextError> {
    if raw.len() > 256 {
        return Err(ContextError::stale_cursor("cursor exceeds max length"));
    }
    let mut parts = raw.split(':');
    let prefix = parts.next().unwrap_or("");
    let mac = parts.next().unwrap_or("");
    let off_s = parts.next().unwrap_or("");
    let wm_s = parts.next().unwrap_or("");
    let exp_s = parts.next().unwrap_or("");
    if prefix != expected_prefix || parts.next().is_some() || mac.len() != 32 {
        return Err(ContextError::stale_cursor("malformed cursor"));
    }
    let offset = off_s
        .parse::<usize>()
        .map_err(|_| ContextError::stale_cursor("malformed cursor offset"))?;
    let wm = wm_s
        .parse::<i64>()
        .map_err(|_| ContextError::stale_cursor("malformed cursor watermark"))?;
    let exp = exp_s
        .parse::<i64>()
        .map_err(|_| ContextError::stale_cursor("malformed cursor expiry"))?;
    Ok((mac, offset, wm, exp))
}

#[allow(
    clippy::too_many_arguments,
    reason = "canonical read cursor MAC inputs"
)]
fn read_cursor_mac(
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    entry_ref: &EntryRef,
    offset: usize,
    wm: i64,
    exp: i64,
) -> String {
    let payload = format!(
        "ct-rc-v1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        ws.id.as_str(),
        ws.store_epoch.as_str(),
        ws.policy_epoch,
        binding_epoch,
        principal,
        thread_id.as_str(),
        entry_ref.id.as_str(),
        entry_ref.version,
        offset,
        wm,
        exp
    );
    sha256_hex(payload.as_bytes())[..32].to_string()
}

#[allow(
    clippy::too_many_arguments,
    reason = "canonical search cursor MAC inputs"
)]
fn search_cursor_mac(
    ws: &WorkspaceState,
    binding_epoch: i64,
    principal: &str,
    thread_id: &ThreadId,
    input: &SearchInput,
    offset: usize,
    wm: i64,
    exp: i64,
) -> String {
    let rel = input
        .related_to
        .as_ref()
        .map(|r| format!("{}@{}", r.id.as_str(), r.version))
        .unwrap_or_default();
    let prov_key = if input.provider_unknown_only {
        "__unknown__"
    } else {
        input.provider.as_ref().map_or("", |p| p.as_str())
    };
    let payload = format!(
        "ct-sc-v1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        ws.id.as_str(),
        ws.store_epoch.as_str(),
        ws.policy_epoch,
        binding_epoch,
        principal,
        thread_id.as_str(),
        input.kind.map_or("", |k| k.as_str()),
        prov_key,
        input.query.as_deref().unwrap_or(""),
        rel,
        input.task_id.as_deref().unwrap_or(""),
        offset,
        wm,
        exp
    );
    sha256_hex(payload.as_bytes())[..32].to_string()
}
