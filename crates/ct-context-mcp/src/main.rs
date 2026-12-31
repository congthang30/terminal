use std::io::{self, BufReader};
use std::path::PathBuf;
use std::process::ExitCode;

use ct_context_mcp::hook_cli::{
    HookRunOutcome, evaluate_and_commit_hook, load_policy_from_db, read_bounded_consent_file,
};
use ct_context_mcp::server::McpServer;
use ct_context_mcp::tools::AdapterSession;
use ct_core::context::{
    AppRunId, BootstrapIpcRequest, BootstrapIpcResponse, ConnectionId, ContextClock, GrantId,
    OperationKey, WorkspaceId, default_bootstrap_socket_path, discover_bootstrap_endpoints,
    send_bootstrap_request,
};
use ct_core::pty::platform_ipc::read_inherited_pipe_fd;

const MAX_NONCE_BYTES: usize = 128;

struct CliOptions {
    bootstrap_socket: Option<PathBuf>,
    bootstrap_fd: Option<i32>,
    app_run_id: Option<String>,
    launch_id: Option<String>,
    provider_hint: Option<String>,
    stable_op_key: Option<String>,
    ingest_hook_provider: Option<String>,
    consent_file: Option<PathBuf>,
    db_path: Option<PathBuf>,
    workspace_id: Option<String>,
    grant_id: Option<String>,
    connection_id: Option<String>,
    principal: Option<String>,
    pair_mode: bool,
    inline_schema: bool,
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = ct_context_mcp::runtime_cli::try_run_runtime_cli(&raw_args) {
        return code;
    }
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("ct-context-mcp: {msg}");
            return ExitCode::from(2);
        }
    };
    if let Some(ref provider) = opts.ingest_hook_provider {
        return run_hook_cli(provider, &opts);
    }
    let mut session = build_session(&opts);
    session.provider_hint = opts.provider_hint;
    if let Some(raw_key) = opts.stable_op_key
        && let Ok(key) = OperationKey::parse(raw_key)
    {
        session.stable_op_key = Some(key);
    }
    let mut server = McpServer::new(session, opts.inline_schema);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    if let Err(err) = server.run_stdio(&mut reader, &mut writer) {
        eprintln!("ct-context-mcp io error: {err}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn build_session(opts: &CliOptions) -> AdapterSession {
    let resolved_socket = opts
        .bootstrap_socket
        .clone()
        .or_else(|| default_bootstrap_socket_path().ok());

    let explicit_redeem =
        opts.bootstrap_fd.is_some() || opts.app_run_id.is_some() || opts.launch_id.is_some();
    if explicit_redeem {
        if let (Some(sock), Some(fd), Some(run_raw), Some(launch_id)) = (
            resolved_socket.as_ref(),
            opts.bootstrap_fd,
            opts.app_run_id.as_deref(),
            opts.launch_id.as_deref(),
        ) && let Ok(app_run_id) = AppRunId::parse(run_raw)
            // SAFETY: Called once at process startup before opening extra FDs; `--bootstrap-fd` is
            // exclusively inherited from the CT-Terminal launcher pipe and verified with `fstat` S_ISFIFO.
            && let Ok(raw_nonce) = unsafe { read_inherited_pipe_fd(fd, MAX_NONCE_BYTES) }
            && let Ok(nonce_hex) = String::from_utf8(raw_nonce)
        {
            let req = BootstrapIpcRequest::Redeem {
                app_run_id,
                launch_id: launch_id.to_string(),
                nonce_hex: nonce_hex.trim().to_string(),
            };
            if let Ok(BootstrapIpcResponse::Granted { payload }) =
                send_bootstrap_request(sock, &req)
                && let Ok(bound) = AdapterSession::from_bound(payload)
            {
                return bound;
            }
        }
        // Explicit managed Redeem failed: fail closed and do NOT fall through to TryManagedBind.
        return AdapterSession::unbound(resolved_socket, opts.pair_mode);
    }

    if let Some(ref sock) = resolved_socket {
        for endpoint in discover_bootstrap_endpoints(sock) {
            let req = BootstrapIpcRequest::TryManagedBind {
                provider_hint: opts.provider_hint.clone(),
            };
            if let Ok(BootstrapIpcResponse::Granted { payload }) =
                send_bootstrap_request(&endpoint, &req)
                && let Ok(bound) = AdapterSession::from_bound(payload)
            {
                return bound;
            }
        }
        // Keep manual pairing available even if ct-context-mcp launched before Shared Context enabled.
        return AdapterSession::unbound(Some(sock.clone()), true);
    }
    AdapterSession::unbound(None, opts.pair_mode)
}

fn parse_args() -> Result<CliOptions, String> {
    let mut args = std::env::args().skip(1);
    let mut opts = CliOptions {
        bootstrap_socket: None,
        bootstrap_fd: None,
        app_run_id: None,
        launch_id: None,
        provider_hint: None,
        stable_op_key: None,
        ingest_hook_provider: None,
        consent_file: None,
        db_path: None,
        workspace_id: None,
        grant_id: None,
        connection_id: None,
        principal: None,
        pair_mode: false,
        inline_schema: true,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bootstrap-socket" => {
                opts.bootstrap_socket = Some(PathBuf::from(next_val(&mut args, &arg)?));
            }
            "--bootstrap-fd" => {
                let raw = next_val(&mut args, &arg)?;
                opts.bootstrap_fd = Some(raw.parse::<i32>().map_err(|_| "invalid --bootstrap-fd")?);
            }
            "--app-run-id" => opts.app_run_id = Some(next_val(&mut args, &arg)?),
            "--launch-id" => opts.launch_id = Some(next_val(&mut args, &arg)?),
            "--provider" => opts.provider_hint = Some(next_val(&mut args, &arg)?),
            "--stable-op-key" => opts.stable_op_key = Some(next_val(&mut args, &arg)?),
            "--ingest-hook" => opts.ingest_hook_provider = Some(next_val(&mut args, &arg)?),
            "--consent-file" => opts.consent_file = Some(PathBuf::from(next_val(&mut args, &arg)?)),
            "--db" => opts.db_path = Some(PathBuf::from(next_val(&mut args, &arg)?)),
            "--workspace-id" => opts.workspace_id = Some(next_val(&mut args, &arg)?),
            "--grant-id" => opts.grant_id = Some(next_val(&mut args, &arg)?),
            "--connection-id" => opts.connection_id = Some(next_val(&mut args, &arg)?),
            "--principal" => opts.principal = Some(next_val(&mut args, &arg)?),
            "--pair-mode" => opts.pair_mode = true,
            "--inline-schema" => opts.inline_schema = true,
            "--defs-schema" => opts.inline_schema = false,
            "--version" => {
                println!("ct-context-mcp {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(opts)
}

fn next_val(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn run_hook_cli(provider: &str, opts: &CliOptions) -> ExitCode {
    if provider.eq_ignore_ascii_case("agy") {
        eprintln!("ct-context-mcp hook unsupported: Agy Level 3 auto-publish is UNSUPPORTED");
        return ExitCode::from(5);
    }
    let (consent, db_gid, db_cid) = if let Some(path) = opts.consent_file.as_ref() {
        match read_bounded_consent_file(path) {
            Ok(c) => (c, None, None),
            Err(msg) => {
                eprintln!("ct-context-mcp: {msg}");
                return ExitCode::from(3);
            }
        }
    } else if let (Some(db), Some(ws_raw)) = (opts.db_path.as_deref(), opts.workspace_id.as_deref())
    {
        let Ok(ws_id) = WorkspaceId::parse(ws_raw) else {
            eprintln!("ct-context-mcp: invalid --workspace-id");
            return ExitCode::from(2);
        };
        match load_policy_from_db(db, &ws_id, provider) {
            Ok(v) => v,
            Err(msg) => {
                eprintln!("ct-context-mcp: {msg}");
                return ExitCode::from(3);
            }
        }
    } else {
        eprintln!(
            "ct-context-mcp: Level 3 disabled by default (missing --consent-file or --db/--workspace-id)"
        );
        return ExitCode::from(3);
    };
    let gid = opts
        .grant_id
        .as_deref()
        .and_then(|s| GrantId::parse(s).ok())
        .or(db_gid);
    let cid = opts
        .connection_id
        .as_deref()
        .and_then(|s| ConnectionId::parse(s).ok())
        .or(db_cid);
    let stdin = io::stdin();
    match evaluate_and_commit_hook(
        provider,
        &consent,
        opts.db_path.as_deref(),
        gid.as_ref(),
        cid.as_ref(),
        opts.principal.as_deref(),
        ContextClock::System.now_ms(),
        stdin.lock(),
    ) {
        HookRunOutcome::Persisted(r) => {
            eprintln!(
                "ct-context-mcp hook persisted {}@v{} rev={}",
                r.entry_ref.id.as_str(),
                r.entry_ref.version,
                r.committed_revision
            );
            ExitCode::SUCCESS
        }
        HookRunOutcome::Replayed(r) => {
            eprintln!(
                "ct-context-mcp hook replayed {}@v{} rev={}",
                r.entry_ref.id.as_str(),
                r.entry_ref.version,
                r.committed_revision
            );
            ExitCode::SUCCESS
        }
        HookRunOutcome::Rejected(reason) => {
            eprintln!("ct-context-mcp hook rejected ({reason:?})");
            ExitCode::from(4)
        }
        HookRunOutcome::Unsupported(reason) => {
            eprintln!("ct-context-mcp hook unsupported ({reason:?})");
            ExitCode::from(5)
        }
        HookRunOutcome::AuthDenied(msg) => {
            eprintln!("ct-context-mcp hook denied: {msg}");
            ExitCode::from(3)
        }
        HookRunOutcome::StorageFailed(msg) => {
            eprintln!("ct-context-mcp hook storage error: {msg}");
            ExitCode::from(1)
        }
        HookRunOutcome::InvalidInput(msg) => {
            eprintln!("ct-context-mcp hook invalid input: {msg}");
            ExitCode::from(2)
        }
    }
}
