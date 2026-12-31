use std::collections::BTreeSet;

pub use crate::fixtures_grants::{all_writable_kinds, seed_default_grants};
use crate::store::{OracleStore, StoredEntry};
use crate::types::{
    ChangeAction, ContextKind, ContextRef, EntryDetails, EntrySource, FileChange, Freshness,
    Lifecycle, SpikeClock, TestSummary, VerificationStatus,
};

pub const WS_W: &str = "ws_mn_mocap";
pub const WS_X: &str = "ws_other_proj";
pub const THREAD_HAND: &str = "th_hand_tracking";
pub const THREAD_DOCS: &str = "th_documentation";

pub fn build_mn_mocap_store() -> OracleStore {
    build_mn_mocap_store_with_clock(SpikeClock::Fake(1_798_761_600_000))
}

pub fn build_mn_mocap_store_with_clock(clock: SpikeClock) -> OracleStore {
    let mut store = OracleStore::with_clock(clock);
    for (ws, epoch) in [(WS_W, "epoch_w_1"), (WS_X, "epoch_x_1")] {
        store.add_workspace(ws, epoch);
        store.add_thread(ws, THREAD_HAND, "Hand Tracking");
        store.add_thread(ws, THREAD_DOCS, "Documentation");
    }
    seed_hand_entries(&mut store);
    seed_canaries(&mut store);
    seed_default_grants(&mut store);
    store
}

struct Seed<'a> {
    ws: &'a str,
    thread: &'a str,
    series: &'a str,
    id: &'a str,
    version: u32,
    kind: ContextKind,
    owner: Option<&'a str>,
    author: &'a str,
    provider: Option<&'a str>,
    source: EntrySource,
    lifecycle: Lifecycle,
    supersedes: Option<ContextRef>,
    title: &'a str,
    body: Option<&'a str>,
    details: Option<EntryDetails>,
    allowed: Option<BTreeSet<String>>,
}

fn push(store: &mut OracleStore, s: Seed<'_>) {
    let rev = store.allocate_revision(s.ws).unwrap_or(1);
    store.entries.push(StoredEntry {
        workspace_id: s.ws.into(),
        thread_id: s.thread.into(),
        series: s.series.into(),
        reference: ContextRef {
            id: s.id.into(),
            version: s.version,
        },
        kind: s.kind,
        title: (s.lifecycle != Lifecycle::Deleted).then(|| s.title.into()),
        summary: None,
        tags: Vec::new(),
        task_id: None,
        owner_principal: s.owner.map(str::to_string),
        author: s.author.into(),
        provider: s.provider.map(str::to_string),
        source: s.source,
        created_revision: rev,
        changed_revision: rev,
        deleted_revision: (s.lifecycle == Lifecycle::Deleted).then_some(rev),
        created_ms: store.now_ms(),
        lifecycle: s.lifecycle,
        freshness: Freshness::Valid,
        verification_status: VerificationStatus::Reported,
        parent_refs: Vec::new(),
        supersedes: s.supersedes,
        body: s.body.map(str::to_string),
        details: s.details,
        allowed_principals: s.allowed,
    });
    store.touch_thread_revision(s.ws, s.thread, rev);
}

fn seed_hand_entries(store: &mut OracleStore) {
    let sup = Some(ContextRef {
        id: "an_old_01_v1".into(),
        version: 1,
    });
    let specs = [
        (
            "ser_req",
            "req_hand_01",
            1,
            ContextKind::Requirement,
            None,
            "User",
            None,
            EntrySource::Manual,
            Lifecycle::Effective,
            None,
            "Yêu cầu gốc: khắc phục giật bàn tay 3D",
            Some("Phân tích nguyên nhân bàn tay model 3D bị giật, chưa cần sửa code."),
        ),
        (
            "ser_sup",
            "an_old_01_v1",
            1,
            ContextKind::Analysis,
            Some("principal_codex_01"),
            "Codex 01",
            Some("codex"),
            EntrySource::Tool,
            Lifecycle::Superseded,
            None,
            "Phân tích cũ v1 (đã thay thế)",
            Some("Giả thuyết v1 chưa chính xác về gimbal lock."),
        ),
        (
            "ser_sup",
            "an_old_01_v2",
            2,
            ContextKind::Analysis,
            Some("principal_codex_02"),
            "Codex 02",
            Some("codex"),
            EntrySource::Tool,
            Lifecycle::Effective,
            sup,
            "Phân tích cập nhật v2: nhiễu cổ tay",
            Some("Cập nhật v2: lọc One-Euro bị reset khi mất frame."),
        ),
        (
            "ser_del",
            "del_src_01",
            1,
            ContextKind::Analysis,
            Some("principal_codex_01"),
            "Codex 01",
            Some("codex"),
            EntrySource::Tool,
            Lifecycle::Deleted,
            None,
            "Bản đã xóa",
            None,
        ),
    ];
    for (ser, id, ver, kind, own, auth, prov, src, life, sref, title, body) in specs {
        push(
            store,
            Seed {
                ws: WS_W,
                thread: THREAD_HAND,
                series: ser,
                id,
                version: ver,
                kind,
                owner: own,
                author: auth,
                provider: prov,
                source: src,
                lifecycle: life,
                supersedes: sref,
                title,
                body,
                details: None,
                allowed: None,
            },
        );
    }
    let details = Some(EntryDetails {
        changes: Some(vec![FileChange {
            file: "src/hand_filter.rs".into(),
            action: ChangeAction::Modified,
        }]),
        tests: Some(TestSummary {
            passed: 12,
            failed: 0,
            command: Some("cargo test hand_filter".into()),
        }),
        known_issues: None,
        next_steps: None,
    });
    push(
        store,
        Seed {
            ws: WS_W,
            thread: THREAD_HAND,
            series: "ser_claim",
            id: "test_claim_01",
            version: 1,
            kind: ContextKind::Test,
            owner: Some("principal_agy_01"),
            author: "Agy 01",
            provider: Some("agy"),
            source: EntrySource::Tool,
            lifecycle: Lifecycle::Effective,
            supersedes: None,
            title: "Báo cáo test tự khai (chưa xác minh)",
            body: Some("Tự báo cáo pass 12 test, chưa có bằng chứng độc lập."),
            details,
            allowed: None,
        },
    );
}

fn seed_canaries(store: &mut OracleStore) {
    let only_c1: BTreeSet<String> = ["principal_codex_01".to_string()].into_iter().collect();
    let rows = [
        (
            WS_X,
            THREAD_HAND,
            "ser_ws_x",
            "canary_ws_x",
            ContextKind::Analysis,
            "principal_codex_x",
            "Codex X",
            "codex",
            "CANARY_WS_X_FORBIDDEN",
            "CANARY_WS_X_BODY_MUST_NEVER_LEAK",
            None,
        ),
        (
            WS_W,
            THREAD_DOCS,
            "ser_docs",
            "canary_docs_01",
            ContextKind::Analysis,
            "principal_gemini_01",
            "Gemini 01",
            "gemini",
            "CANARY_THREAD_DOCS_FORBIDDEN",
            "CANARY_DOCS_BODY_MUST_NEVER_LEAK",
            None,
        ),
        (
            WS_W,
            THREAD_HAND,
            "ser_sess",
            "canary_codex1_only",
            ContextKind::Decision,
            "principal_codex_01",
            "Codex 01",
            "codex",
            "CANARY_SAME_THREAD_CODEX1_ONLY",
            "CANARY_SAME_THREAD_RESTRICTED_BODY",
            Some(only_c1),
        ),
    ];
    for (ws, th, ser, id, kind, own, auth, prov, title, body, allowed) in rows {
        push(
            store,
            Seed {
                ws,
                thread: th,
                series: ser,
                id,
                version: 1,
                kind,
                owner: Some(own),
                author: auth,
                provider: Some(prov),
                source: EntrySource::Tool,
                lifecycle: Lifecycle::Effective,
                supersedes: None,
                title,
                body: Some(body),
                details: None,
                allowed,
            },
        );
    }
}
