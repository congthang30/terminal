#![allow(
    clippy::expect_used,
    reason = "benchmark test harness asserts setup invariants"
)]

use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Instant;

use ct_core::context::{
    Actor, ContextStore, EntryKind, OperationIdentity, PublishInput, SearchInput, StoreConfig,
    ThreadId, WorkspaceId,
};
use tempfile::tempdir;

fn seed_corpus(store: &mut ContextStore, tid: &ThreadId, count: usize) {
    let actor = Actor::human("User");
    let topics = [
        (
            "Đăng nhập hệ thống xác thực",
            "Xử lý token đăng nhập và gia hạn phiên cho module auth_session_v2 trong src/auth/login.rs",
        ),
        (
            "Tối ưu theo dõi bàn tay 3D",
            "Giảm độ giật khi xử lý khớp bàn tay hand_tracking_v2 tại crates/mocap/src/hand_filter.rs",
        ),
        (
            "Kiểm thử đồng bộ cơ sở dữ liệu",
            "Đánh giá WAL checkpoint và khóa ghi song song sqlite_wal_sync trong src/store.rs",
        ),
        (
            "Đánh giá hiệu năng kết xuất GPUI",
            "Tối ưu bố cục terminal và bộ đệm cuộn scrollback_ring trong src/render.rs",
        ),
        (
            "Phân tích xung đột nhánh Git",
            "So sánh snapshot tệp thay đổi và phát hiện review cũ stale_review_guard",
        ),
    ];
    for i in 0..count {
        let (title_base, body_base) = topics[i % topics.len()];
        let op = OperationIdentity::mint_manual().expect("op");
        let is_target = i == count / 2;
        let title = if is_target {
            format!("Đăng nhập OAuth2 đặc biệt #{i}")
        } else {
            format!("{title_base} #{i}")
        };
        let body = if is_target {
            format!(
                "Báo cáo xử lý lỗi đăng nhập đặc biệt cho hand_tracking_v2 với ký tự Đặng và đỗ #{i}"
            )
        } else {
            format!("{body_base} — bản ghi tổng hợp số {i}")
        };
        store
            .publish(
                &actor,
                &op,
                PublishInput {
                    thread_id: tid.clone(),
                    kind: EntryKind::Analysis,
                    body,
                    title: Some(title),
                    summary: Some(format!("Tóm tắt mục {i}")),
                    tags: vec!["perf".into(), format!("batch-{}", i % 10)],
                    task_id: None,
                    parents: Vec::new(),
                    supersedes: None,
                    details: None,
                    source_turn: None,
                    audience_principals: None,
                    verification_status: None,
                    allow_duplicate_intent: true,
                },
            )
            .expect("publish");
    }
}

fn percentile_us(samples: &mut [u128], p: usize) -> u128 {
    samples.sort_unstable();
    let idx = ((samples.len().saturating_sub(1)) * p) / 100;
    samples[idx]
}

fn measure_search(size: usize, query: &str, rounds: usize) -> (u128, u128, u128, usize, u64) {
    let dir = tempdir().expect("tempdir");
    let db = dir.path().join(format!("bench_{size}.sqlite"));
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");
    let tid = store.create_thread("Bench Thread").expect("thread").id;
    seed_corpus(&mut store, &tid, size);
    let actor = Actor::human("User");
    let mut samples = Vec::with_capacity(rounds);
    let mut matched = 0usize;
    for _ in 0..rounds {
        let start = Instant::now();
        let out = store
            .search(
                &actor,
                &tid,
                SearchInput {
                    query: Some(query.to_string()),
                    limit: Some(10),
                    ..Default::default()
                },
            )
            .expect("search");
        samples.push(start.elapsed().as_micros());
        matched = out.items.len();
    }
    let usage = store.storage_usage();
    let p50 = percentile_us(&mut samples, 50);
    let p95 = percentile_us(&mut samples, 95);
    let p99 = percentile_us(&mut samples, 99);
    (p50, p95, p99, matched, usage.total_bytes)
}

#[test]
fn benchmark_search_normal_and_extended_and_writers() {
    for &(size, rounds) in &[(200usize, 20usize), (2_000usize, 10usize)] {
        let (p50, p95, p99, matched, wal) = measure_search(size, "hand_tracking_v2", rounds);
        eprintln!(
            "BENCH_SEARCH_FTS5 size={size} query=hand_tracking_v2 matched={matched} p50_us={p50} p95_us={p95} p99_us={p99} total_bytes={wal}"
        );
        assert!(matched > 0, "expected matches for identifier query");
        let (vp50, vp95, vp99, vmatched, _) = measure_search(size, "dang nhap", rounds);
        eprintln!(
            "BENCH_SEARCH_FTS5 size={size} query=dang_nhap matched={vmatched} p50_us={vp50} p95_us={vp95} p99_us={vp99}"
        );
        assert!(
            vmatched > 0,
            "expected Vietnamese folded match for dang nhap"
        );
    }

    // 20-writer concurrency benchmark
    let dir = tempdir().expect("tempdir");
    let db = dir.path().join("bench_writers.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let tid = {
        let mut s = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");
        s.create_thread("Writers").expect("thread").id
    };
    let writers = 20usize;
    let barrier = Arc::new(Barrier::new(writers));
    let start = Instant::now();
    let mut handles = Vec::with_capacity(writers);
    for idx in 0..writers {
        let b = Arc::clone(&barrier);
        let db_p = db.clone();
        let ws_c = ws.clone();
        let tid_c = tid.clone();
        handles.push(thread::spawn(move || {
            let mut s = ContextStore::open(&db_p, StoreConfig::for_app(ws_c)).expect("open");
            let actor = Actor::human("User");
            b.wait();
            for j in 0..3 {
                let op = OperationIdentity::mint_manual().expect("op");
                let mut attempts = 0;
                loop {
                    let res = s.publish(
                        &actor,
                        &op,
                        PublishInput {
                            thread_id: tid_c.clone(),
                            kind: EntryKind::Analysis,
                            body: format!("Writer {idx} msg {j}"),
                            title: Some(format!("W{idx}-{j}")),
                            summary: None,
                            tags: Vec::new(),
                            task_id: None,
                            parents: Vec::new(),
                            supersedes: None,
                            details: None,
                            source_turn: None,
                            audience_principals: None,
                            verification_status: None,
                            allow_duplicate_intent: true,
                        },
                    );
                    if res.is_ok() {
                        break;
                    }
                    attempts += 1;
                    assert!(attempts < 25, "writer {idx} exceeded busy retries");
                    thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        }));
    }
    for h in handles {
        h.join().expect("join writer");
    }
    let elapsed_ms = start.elapsed().as_millis();
    eprintln!("BENCH_WRITERS writers={writers} total_commits=60 elapsed_ms={elapsed_ms}");
}

#[test]
#[ignore = "extended 10k corpus benchmark run explicitly"]
fn benchmark_search_10k_corpus() {
    let (p50, p95, p99, matched, wal) = measure_search(10_000, "hand_tracking_v2", 5);
    eprintln!(
        "BENCH_SEARCH size=10000 query=hand_tracking_v2 matched={matched} p50_us={p50} p95_us={p95} p99_us={p99} wal_bytes={wal}"
    );
    assert!(matched > 0);
}
