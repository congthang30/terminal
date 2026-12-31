# CT-Terminal Shared Context — Implementation Status

**Last Updated:** 2026-12-31  
**Current Milestone:** R10 — Search Optimization (Vietnamese FTS5) & Template Summaries  
**Current Task:** `R10-001`  
**Completed Milestones:** `R7.0` (`CONDITIONAL GO`), `R7.1` (`DONE`), `R7.2` (`DONE`), `R7.3` (`DONE` local), `R8.1` (`DONE`), `R8.2` (`DONE`), `R9.1–R9.4` (`DONE` local/guarded; Agy L3 `UNSUPPORTED`; native pilots `NOT VERIFIED`)  
**Last Successful Check:** `scripts/check.sh` (`91/91` workspace tests green, zero clippy warnings, all files `<= 300` lines)  

## Next Exact Implementation Step

Execute `R10`: Pin pre-approved `unicode-normalization = "=0.1.26"`, implement Vietnamese NFC/NFD + diacritic + `Đ/đ -> d` folding (`search_norm.rs`), add SQLite FTS5 derived index + v4 migration + immediate purge on tombstone delete + rebuild index (`search_fts.rs`), implement zero-LLM source-attributed template thread summary with stale invalidation + L0–L3 token/byte budgets (`summary.rs`), wire FTS5 search & Thread Summary into `ContextStore` and `ContextPanelView`, and run real Normal/Extended benchmarks!
