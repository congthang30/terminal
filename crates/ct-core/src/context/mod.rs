pub mod bootstrap;
pub mod bootstrap_discovery;
pub mod bootstrap_ipc;
pub mod bootstrap_managed;
pub mod bootstrap_pair;
pub mod bootstrap_revoke;
pub mod bootstrap_types;
pub mod changes;
pub mod claim;
pub mod cursor;
pub mod digest;
pub mod entry;
pub mod error;
pub mod export;
pub mod git_evidence;
pub mod handoff;
pub mod host;
pub mod host_cleanup;
pub mod host_context_sessions;
pub mod host_health;
pub mod host_managed;
pub mod host_pairing;
pub mod host_sessions;
pub mod identity;
pub mod ingest;
pub mod maintenance;
pub mod policy;
pub mod policy_auth;
pub mod provider_setup;
pub mod registry;
pub mod resolve;
pub mod safety;
pub mod safety_details;
pub mod schema;
pub mod schema_ddl;
pub mod schema_ddl_conversation;
pub mod schema_ddl_event;
pub mod schema_ddl_runtime;
pub mod schema_ddl_v9;
pub mod search_fts;
pub mod search_norm;
pub mod session_catalog;
pub mod session_catalog_access;
pub mod session_catalog_cleanup;
pub mod session_catalog_leases;
pub mod session_catalog_links;
pub mod session_catalog_ops;
pub mod snapshot;
pub mod store;
pub mod store_auto_publish;
pub mod store_auto_publish_ops;
pub mod store_claims;
pub mod store_evidence;
pub mod store_grants;
pub mod store_grants_ops;
pub mod store_grants_row;
pub mod store_handoff;
pub mod store_handoff_finish;
pub mod store_handoff_ops;
pub mod store_handoff_resume;
pub mod store_handoff_row;
pub mod store_open;
pub mod store_publish;
pub mod store_publish_validate;
pub mod store_read;
pub mod store_read_row;
pub mod store_search;
pub mod store_search_rank;
pub mod store_snapshot;
pub mod store_summary;
pub mod store_threads;
pub mod summary;
pub mod worker;

pub use bootstrap::{
    BOOTSTRAP_NONCE_TTL_MS, BootstrapGrantPayload, BootstrapRegistry, ConnectionStatus,
    ConnectionVerificationLevel, IssueBootstrapInput, IssuedBootstrap, LiveConnectionRecord,
    MANUAL_PAIR_WINDOW_TTL_MS, ManagedPaneLaunch, ManualPairFingerprint, PaneGrantOwnership,
    PendingPairSummary, TypedLaunchRecord,
};
pub use bootstrap_discovery::{
    HostEndpointRecord, discover_bootstrap_endpoints, instance_socket_path_for,
};
#[cfg(unix)]
pub use bootstrap_ipc::BootstrapIpcServer;
pub use bootstrap_ipc::{
    BOOTSTRAP_SOCKET_ENV_VAR, BootstrapIpcRequest, BootstrapIpcResponse,
    default_bootstrap_socket_path, send_bootstrap_request,
};
pub use changes::{ChangeNotice, EntryVersionSummary};
pub use claim::{ADVISORY_CLAIM_DISCLAIMER, ClaimConflictWarning, FileClaim};
pub use digest::{CanonicalDigestInput, OperationIdentity, OperationNamespace};
pub use entry::{
    EntryDetails, EntryKind, EntryMeta, EntryRef, EntrySource, FileChange, FileChangeAction,
    Freshness, Lifecycle, PublishReceipt, SearchResolution, TestSummary, ThreadRecord,
    VerificationStatus,
};
pub use error::{ContextError, ContextErrorCode, WireContextError};
pub use export::ExportResult;
pub use git_evidence::{
    GitRepoIdentity, SnapshotDelta, WorktreeInfo, compute_snapshot_delta,
    is_review_stale_against_snapshot, list_existing_worktrees, probe_git_identity,
};
pub use handoff::{
    AgentTask, CreateTaskInput, DEFAULT_TASK_LEASE_MS, DEFAULT_TASK_OFFER_TTL_MS,
    MAX_HANDOFF_DEPTH, TaskEvent, TaskPriority, TaskStatus,
};
pub use host::SharedStateRuntime;
pub use host_health::{RuntimeConfig, RuntimeHealthReport};
pub use identity::{
    AgentId, AgentInstanceId, AppRunId, ConnectionId, ContextSessionId, ConversationId,
    ConversationIdentity, ConversationKey, EntryId, EventId, EvidenceLevel, GrantId, MessageId,
    OperationKey, PaneGeneration, ProviderId, SeriesId, SessionId, StoreEpoch, ThreadId, WindowId,
    WorkspaceId,
};
pub use maintenance::{delete_workspace_storage, quarantine_corrupt_db, restore_verified_backup};
pub use policy::{
    Actor, ActorKind, AuthorizationMode, ContextClock, DEFAULT_GRANT_TTL_MS, DEFAULT_IDLE_TTL_MS,
    DUPLICATE_WINDOW_MS, GrantBinding, GrantScope, SINGLE_DOC_TTL_MS, resolve_grant_policy,
};
pub use provider_setup::{ProviderSetupTemplate, generate_provider_templates};
pub use registry::{RegisteredWorkspace, WorkspaceLookupOutcome, WorkspaceRegistry};
pub use safety::{check_no_secrets, sanitize_plain_text, validate_safe_rel_path};
pub use schema::{
    CURRENT_SCHEMA_VERSION, MIN_SQLITE_VERSION_NUMBER, sqlite_version_number,
    sqlite_version_string, supports_wal_safely,
};
pub use search_norm::{build_fts5_query, fold_vietnamese_search, normalize_nfc};
pub use session_catalog::{
    CATALOG_DB_FILENAME, ContextSessionLifecycle, ContextSessionRecord,
    DEFAULT_CONTEXT_SESSION_NAME, NativeConversationLink, SessionCleanupReport,
    WorkspaceSessionCatalog, session_id_from_db_path, workspace_dir_from_db_path,
};
pub use session_catalog_access::{ExternalSessionAccess, acquire_external_session_access};
pub use session_catalog_cleanup::{
    DEFAULT_AUTO_CLEAN_DAYS, LEGACY_DEFAULT_GRACE_MS, MS_PER_DAY, is_session_expired,
    remove_session_db_files,
};
pub use session_catalog_leases::SessionLeaseGuard;
pub use session_catalog_links::NativeSyncDecision;
pub use session_catalog_ops::storage_bytes_for_session;
pub use snapshot::{
    EvidenceSnapshot, FileManifestEntry, SnapshotTestEvidence, capture_git_snapshot,
};
pub use store::{ContextStore, StorageUsage, StoreConfig, WorkspaceState};
pub use store_auto_publish::AutoPublishProviderPolicy;
pub use store_evidence::AcquireClaimInput;
pub use store_grants::CreateGrantInput;
pub use store_publish::PublishInput;
pub use store_read::{ReadInput, ReadOutput};
pub use store_search::{SearchInput, SearchOutput};
pub use store_snapshot::{WorkspaceSnapshot, WorkspaceSnapshotRequest};
pub use summary::{ContextLevel, SummaryItem, ThreadSummary, truncate_to_budget_utf8};
pub use worker::ContextWorker;
