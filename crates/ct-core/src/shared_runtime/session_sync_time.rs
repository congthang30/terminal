use serde_json::Value;

use crate::context::{
    CATALOG_DB_FILENAME, ContextClock, ContextError, ContextSessionRecord, ContextStore,
    NativeSyncDecision, ProviderId, WorkspaceSessionCatalog, session_id_from_db_path,
    workspace_dir_from_db_path,
};
use crate::shared_runtime::NativeIdentityStatus;

pub(crate) struct NativeSyncScope {
    catalog: WorkspaceSessionCatalog,
    target: ContextSessionRecord,
}

impl NativeSyncScope {
    pub(crate) fn open_for_store(store: &ContextStore) -> Result<Option<Self>, ContextError> {
        let Some(db_path) = store.db_path() else {
            return Ok(None);
        };
        let Some(ws_dir) = workspace_dir_from_db_path(db_path) else {
            return Ok(None);
        };
        if !ws_dir.join(CATALOG_DB_FILENAME).is_file() {
            return Ok(None);
        }
        let catalog = WorkspaceSessionCatalog::open(
            &ws_dir,
            store.workspace_id().clone(),
            ContextClock::System,
        )?;
        let target = match catalog.find_session_by_db_path(db_path)? {
            Some(rec) => rec,
            None => catalog.get_session(&session_id_from_db_path(db_path))?,
        };
        Ok(Some(Self { catalog, target }))
    }

    pub(crate) fn should_sync(
        &self,
        store: &ContextStore,
        provider: &str,
        native_sid: &str,
        created_at_ms: Option<i64>,
    ) -> bool {
        let verified_binding = has_verified_native_binding(store, provider, native_sid)
            .then_some(&self.target.session_id);
        matches!(
            self.catalog.decide_native_sync_target(
                provider,
                native_sid,
                &self.target,
                verified_binding,
                created_at_ms,
            ),
            Ok(NativeSyncDecision::Allow)
        )
    }

    pub(crate) fn record_synced(&mut self, provider: &str, native_sid: &str, now_ms: i64) {
        if let Err(err) = self.catalog.bind_native_conversation(
            provider,
            native_sid,
            &self.target.session_id,
            now_ms,
        ) {
            tracing::debug!(error = %err, "native conversation link bind skipped");
        }
    }

    pub(crate) fn touch_activity(&mut self, now_ms: i64) {
        if let Err(err) = self
            .catalog
            .touch_session_activity(&self.target.session_id, now_ms)
        {
            tracing::debug!(error = %err, "native sync activity touch skipped");
        }
    }
}

fn has_verified_native_binding(store: &ContextStore, provider: &str, native_sid: &str) -> bool {
    let Ok(provider_id) = ProviderId::parse(provider) else {
        return false;
    };
    store.list_runtime_sessions(false).is_ok_and(|sessions| {
        sessions.iter().any(|s| {
            s.provider_id == provider_id
                && s.provider_session_id.as_deref() == Some(native_sid)
                && s.identity_status == NativeIdentityStatus::Verified
        })
    })
}

pub(crate) fn extract_agy_created_at_ms(raw: &str) -> Option<i64> {
    for line in raw.lines().take(20) {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed)
            && let Some(ts) = val.get("created_at").and_then(Value::as_str)
            && let Some(ms) = parse_rfc3339_ms(ts)
        {
            return Some(ms);
        }
    }
    None
}

pub(crate) fn extract_codex_created_at_ms(raw: &str) -> Option<i64> {
    for line in raw.lines().take(20) {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(ts) = val
            .get("payload")
            .and_then(|p| p.get("timestamp"))
            .and_then(Value::as_str)
            .and_then(parse_rfc3339_ms)
        {
            return Some(ts);
        }
        if let Some(ts) = val
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_rfc3339_ms)
        {
            return Some(ts);
        }
    }
    None
}

pub(crate) fn extract_claude_created_at_ms(raw: &str) -> Option<i64> {
    for line in raw.lines().take(20) {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed)
            && let Some(ts) = val.get("timestamp").and_then(Value::as_str)
            && let Some(ms) = parse_rfc3339_ms(ts)
        {
            return Some(ms);
        }
    }
    None
}

pub fn parse_rfc3339_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 20 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    let second: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }
    let rest = s.get(19..)?;
    let (millis, tz_part) = parse_frac_and_tz(rest)?;
    let tz_offset_secs = parse_tz_offset(tz_part)?;
    let days = days_from_civil(year, month, day)?;
    let total_secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?
        .checked_sub(tz_offset_secs)?;
    total_secs.checked_mul(1_000)?.checked_add(millis)
}

fn parse_frac_and_tz(rest: &str) -> Option<(i64, &str)> {
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits_len = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 {
            return None;
        }
        let frac_str = &after_dot[..digits_len];
        let mut ms: i64 = 0;
        for idx in 0..3 {
            let d = frac_str
                .as_bytes()
                .get(idx)
                .map_or(0, |b| i64::from(b - b'0'));
            ms = ms * 10 + d;
        }
        Some((ms, &after_dot[digits_len..]))
    } else {
        Some((0, rest))
    }
}

fn parse_tz_offset(tz: &str) -> Option<i64> {
    if tz == "Z" || tz == "z" {
        return Some(0);
    }
    let bytes = tz.as_bytes();
    if bytes.len() != 6 || (bytes[0] != b'+' && bytes[0] != b'-') || bytes[3] != b':' {
        return None;
    }
    let sign: i64 = if bytes[0] == b'-' { -1 } else { 1 };
    let h: i64 = tz.get(1..3)?.parse().ok()?;
    let m: i64 = tz.get(4..6)?.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(sign * (h * 3_600 + m * 60))
}

// Howard Hinnant's civil-from-days inverse: days since 1970-01-01.
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    let m = i64::from(month);
    let d = i64::from(day);
    let y = year - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}
