# CT-Terminal Shared Context — Implementation Status

**Last Updated:** 2026-12-31  
**Current Milestone:** R9.1–R9.4 — Provider-Specific Assisted Auto Publish  
**Current Task:** `R9.0-001`  
**Completed Milestones:** `R7.0` (`CONDITIONAL GO`), `R7.1` (`DONE`), `R7.2` (`DONE`), `R7.3` (`DONE` local), `R8.1` (`DONE`), `R8.2` (`DONE`)  
**Last Successful Check:** `scripts/check.sh` (`89/89` workspace tests green, zero clippy warnings, all files `<= 300` lines)  

## Completed Task IDs

- `R7.0-001..020` (`DONE`), `R7.0-021` (`NOT VERIFIED`), `R7.0-022` (`NOT APPLICABLE`)
- `R7.1-001..021` (`DONE`), `R7.2-001..015` (`DONE`), `R7.3-001..017` (`DONE`), `R7.3-018` (`NOT VERIFIED`)
- `R8.1-001..011` (`DONE`), `R8.2-001..013` (`DONE`)

## Next Exact Implementation Step

Execute `R9.1–R9.4`: Implement provider-specific Level 1/2/3 ingestion framework (`crates/ct-core/src/context/ingest/`):
- `mod.rs` (consent gate, version allowlist, per-version kill switch, privacy filter, disabled by default)
- `codex.rs` (R9.1 Codex Stop hook)
- `claude.rs` (R9.2 Claude Code Stop hook rejecting StopFailure/SubagentStop/continuation)
- `agy.rs` (R9.3 explicit `Unsupported` Level 3 enforcement + `--no-server` guard, NEVER reading `transcriptPath`)
- `gemini.rs` (R9.4 Gemini `AfterAgent` hook rejecting `AfterModel`/retries)
- Wire `--ingest-hook <provider>` CLI subcommand in `ct-context-mcp` and comprehensive positive/negative ingestion tests!
