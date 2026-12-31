# Kiểm kê thành phần Shared Context

**Cơ sở:** source hiện tại ở `HEAD 7f79e5e`, các test đi kèm, cùng hai sửa đổi working-tree có trước audit. Phân loại mô tả hướng kiến trúc tiếp theo, không phải phán quyết xóa code.

| Thành phần / bằng chứng source | Caller hoặc dữ liệu dùng | Phân loại | Lý do và hướng xử lý |
| --- | --- | --- | --- |
| Native terminal `ct-terminal-view/src/{session,view,session_sink}.rs`; `ct-core/src/pty/*` | `HomeView`, `TerminalView` | KEEP | Giữ native PTY/TUI. Context không được can thiệp stream terminal. |
| `ContextStore` `ct-core/src/context/store.rs` | `SharedContextHost`, MCP adapter, UI actions | KEEP | SQLite là authoritative source cho context docs hiện tại. Tiếp tục mở rộng schema bằng migrations có kiểm soát. |
| Schema/migrations `schema.rs`, `schema_ddl.rs` | `ContextStore::open` | REUSE | Schema v1–v5 đang transaction-migrate và bảo toàn các record đã có. Không thay bằng event sourcing toàn phần khi chưa có requirement/migration. |
| Identity `identity.rs`, registry `registry.rs` | host, pairing, grant, UI | REUSE | Newtype/opaque ID và scope đang được dùng ở caller thật. Bổ sung session/message identity còn thiếu. |
| `SharedContextHost` `host.rs`, `host_managed.rs`, `host_pairing.rs` | `ct-app/src/app_context.rs`, MCP IPC | REUSE | Là lifecycle owner và façade hợp lý. Theo dõi socket/worker shutdown và revoke theo generation. |
| `ContextWorker` `worker.rs` | `SharedContextHost::run_on_workspace` | KEEP | Một worker/workspace, sync channel 64 jobs + 2 MiB estimate, `try_send`, cancellation generation. Không cần Tokio. |
| MCP transport/server `ct-context-mcp/{transport,server,tools,tools_collab,tools_pair}.rs` | native CLI MCP stdio | KEEP | Protocol adapter tách khỏi domain; các tool gọi chung core policy. Sửa mismatch trong test protocol đang có cần xử lý riêng. |
| Managed pairing/bootstrap `bootstrap*.rs`, `platform_ipc.rs` | launcher, MCP child, pairing UI | REFACTOR | Giữ cơ chế và tests; chuẩn hóa capability/capture claims theo mức xác minh thực. Không coi process ancestry là bằng chứng conversation identity. |
| Grant policy `policy.rs`, `policy_auth.rs`, `store_grants*.rs` | tất cả read/write/search/MCP | REUSE | Central ACL là đúng hướng; tiếp tục kiểm tra trước retrieval/cache/export/replay. Cùng UID vẫn không phải security boundary chống process xấu. |
| Thread management `store_threads.rs`, `context_actions_threads.rs` | Shared Context UI/managed launch | KEEP | Thread là ranh giới chia sẻ hiện có; không đại diện session/conversation của provider. |
| Entry/version/link `entry.rs`, `store_publish*.rs`, DDL `entry`, `link` | UI, MCP search/read/publish | REFACTOR | Mô hình tài liệu có version, provenance, freshness. Mở rộng bằng session/conversation/message record thay vì nhét raw messages vào `EntryKind`. |
| FTS5 `search_fts.rs`, `search_norm.rs`, `store_search*.rs` | `context_search`, UI search | REUSE | Có lexical search, BM25 candidate ordering, accent folding và ACL. Không phải exact conversation retrieval vì corpus chỉ entry đang hiệu lực. |
| Summary `summary.rs`, `store_summary.rs` | context panel | KEEP | Summary deterministic/derived và invalidatable; không thay original source. |
| Git evidence `git_evidence.rs`, `snapshot.rs`, `store_evidence.rs` | context action + MCP evidence/claims | KEEP | Chạy read-only; có manifest/hash và state không ổn định/incomplete. Cần tiếp tục phân biệt agent-reported và observed. |
| File claims `claim.rs`, `store_claims.rs` | MCP collab + UI | KEEP | Advisory conflict warning, không ngăn external CLI ghi file. Không quảng bá như lock. |
| Handoff `handoff.rs`, `store_handoff*.rs`, `context_inbox.rs`, `tools_collab.rs` | user-created task offers | KEEP | CAS/lease/fencing và human verification đã hiện diện. Không phải autonomous executor. |
| Hook ingestion `ingest/{codex,claude,gemini,agy}.rs`, `hook_cli.rs` | provider hook config | KEEP | Guarded/opt-in Level 3, exact final-response proof còn provider-specific; Agy UNSUPPORTED. Không thay thế capture engine đầy đủ. |
| Auto-publish policy `store_auto_publish*.rs`, `context_actions_claims.rs`, `hook_cli.rs` | hook path | REUSE | Có durable policy/kill switch/audit; vẫn phải phân biệt consent policy với provider capability đã kiểm chứng live. |
| Markdown export `export.rs` | explicit UI action | KEEP | Projection theo yêu cầu, không phải source of truth; chỉ export thread được phép. |
| Workspace snapshot `store_snapshot.rs` | refresh UI / consistency | KEEP | Một DB read snapshot với epoch/revision giảm race của nhiều query. Không phải event stream subscriber. |
| Live sync 2s `context_actions_sync.rs`, timer ở `app.rs` | context panel | REFACTOR | Poll nhẹ hiện tại; đổi sang durable revision subscription/replay khi thật sự cần, giữ bounded backpressure và recovery. |
| App context UI `context_view.rs`, `context_actions*.rs`, `context_*render.rs` | tab Agents | MERGE | Nhiều file chia theo trách nhiệm, không thấy bản implementation thứ hai. Giữ tách file; hội tụ state transition/thread epoch ở API rõ ràng. |
| R7 spike `spikes/context/` | không nằm workspace | DEPRECATE | Giữ làm lịch sử và kiểm chứng; production đã dùng `ct-core` + MCP. Không nhập spike vào production hoặc xóa lịch sử. |
| GPUI spike `spikes/gpui/` | không nằm workspace | DEPRECATE | Giữ bằng chứng feasibility; không phải runtime hiện hành. |
| Session manager / raw conversation capture | Không có module/table canonical tương ứng | REPLACE | Đây là chức năng còn thiếu, không phải code cũ cần dọn. Cần thiết kế component mới sau khi chốt source/API per provider. |
| Generic event store / in-memory realtime bus | Không có event table/bus tổng quát; `change_notice` là projection/cursor | REPLACE | Không giả định `change_notice` là event sourcing. Chỉ bổ sung nếu requirement yêu cầu durable typed events và consumer replay. |
| Generic context graph | Không có `context_nodes`/`context_edges`; chỉ có `link` giữa entry và quan hệ giới hạn | REFACTOR | Có dependencies cơ bản, chưa đủ graph node types/traversal tổng quát của objective. |
| Provider capability registry | `PROVIDER-SETUP.md` + hard-coded adapters; không thấy registry runtime version/capability matrix | REFACTOR | Tách “CLI có trong PATH”, “protocol test pass” và “native pilot verified”; không tự nhận capability. |
| Redis/DB ngoài/model embeddings | Không có dependency | REMOVE | Không thêm; current stack SQLite đáp ứng local document collaboration. Chỉ xét lại theo benchmark có bằng chứng. |

## Caller path đã xác minh

```mermaid
sequenceDiagram
  participant UI as ct-app
  participant Host as SharedContextHost
  participant Worker as ContextWorker
  participant Store as ContextStore
  participant MCP as ct-context-mcp
  participant CLI as Native CLI
  UI->>Host: enable / grant / publish / refresh
  Host->>Worker: bounded try_submit
  Worker->>Store: SQLite operation + policy check
  CLI->>MCP: MCP stdio JSON-RPC
  MCP->>Host: bootstrap bind / workspace worker
  MCP->>Store: search/read/publish/task/claim
  Store-->>UI: revision + authorized records
```

## Chưa phân loại là dead code

Không xóa module theo kết quả grep. `cargo clippy --workspace --all-targets -- -D warnings` qua tại baseline audit run; chưa có bằng chứng compiler dead-code/unused dependency cho production workspace. Migrations lịch sử phải giữ lại. Spike là artifact lịch sử được exclude khỏi workspace, không phải dead code production.
