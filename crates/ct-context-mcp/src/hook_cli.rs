use std::io::Read;

use ct_core::context::ingest::{
    AutoPublishConsent, IngestDecision, agy::evaluate_agy_stop_hook,
    claude::evaluate_claude_stop_hook, codex::evaluate_codex_stop_hook,
    gemini::evaluate_gemini_after_agent_hook,
};

pub const MAX_HOOK_STDIN_BYTES: usize = 64 * 1024;

pub fn evaluate_hook_stdin(
    provider: &str,
    consent: &AutoPublishConsent,
    now_ms: i64,
    mut reader: impl Read,
) -> Result<IngestDecision, String> {
    let mut buf = Vec::new();
    let cap = u64::try_from(MAX_HOOK_STDIN_BYTES + 1).unwrap_or(65537);
    reader
        .by_ref()
        .take(cap)
        .read_to_end(&mut buf)
        .map_err(|_| "failed reading hook payload".to_string())?;
    if buf.len() > MAX_HOOK_STDIN_BYTES {
        return Err("hook payload exceeds 64 KiB cap".to_string());
    }
    let raw = String::from_utf8(buf).map_err(|_| "hook payload is not utf-8".to_string())?;
    let decision = match provider {
        "codex" => evaluate_codex_stop_hook(&raw, consent, now_ms),
        "claude" => evaluate_claude_stop_hook(&raw, consent, now_ms),
        "agy" => evaluate_agy_stop_hook(&raw, consent, now_ms),
        "gemini" => evaluate_gemini_after_agent_hook(&raw, consent, now_ms),
        _ => return Err("unsupported hook provider".to_string()),
    };
    Ok(decision)
}
