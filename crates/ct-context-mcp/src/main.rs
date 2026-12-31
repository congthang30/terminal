use std::io::{self, BufReader};
use std::path::PathBuf;
use std::process::ExitCode;

use ct_context_mcp::server::McpServer;
use ct_context_mcp::tools::AdapterSession;
use ct_core::context::{
    AppRunId, BootstrapIpcRequest, BootstrapIpcResponse, OperationKey, send_bootstrap_request,
};
use ct_core::pty::platform_ipc::read_inherited_pipe_fd;

const MAX_NONCE_BYTES: usize = 128;

struct CliOptions {
    bootstrap_socket: Option<PathBuf>,
    bootstrap_fd: Option<i32>,
    app_run_id: Option<String>,
    launch_id: Option<String>,
    stable_op_key: Option<String>,
    pair_mode: bool,
    inline_schema: bool,
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("ct-context-mcp: {msg}");
            return ExitCode::from(2);
        }
    };
    let mut session = build_session(&opts);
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
    if let (Some(sock), Some(fd), Some(run_raw), Some(launch_id)) = (
        opts.bootstrap_socket.as_ref(),
        opts.bootstrap_fd,
        opts.app_run_id.as_deref(),
        opts.launch_id.as_deref(),
    ) && let Ok(app_run_id) = AppRunId::parse(run_raw)
        && let Ok(raw_nonce) = read_inherited_pipe_fd(fd, MAX_NONCE_BYTES)
        && let Ok(nonce_hex) = String::from_utf8(raw_nonce)
    {
        let req = BootstrapIpcRequest::Redeem {
            app_run_id,
            launch_id: launch_id.to_string(),
            nonce_hex: nonce_hex.trim().to_string(),
        };
        if let Ok(BootstrapIpcResponse::Granted { payload }) = send_bootstrap_request(sock, &req)
            && let Ok(bound) = AdapterSession::from_bound(payload)
        {
            return bound;
        }
    }
    AdapterSession::unbound(opts.bootstrap_socket.clone(), opts.pair_mode)
}

fn parse_args() -> Result<CliOptions, String> {
    let mut args = std::env::args().skip(1);
    let mut opts = CliOptions {
        bootstrap_socket: None,
        bootstrap_fd: None,
        app_run_id: None,
        launch_id: None,
        stable_op_key: None,
        pair_mode: false,
        inline_schema: true,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bootstrap-socket" => {
                let val = args.next().ok_or("missing value for --bootstrap-socket")?;
                opts.bootstrap_socket = Some(PathBuf::from(val));
            }
            "--bootstrap-fd" => {
                let val = args.next().ok_or("missing value for --bootstrap-fd")?;
                opts.bootstrap_fd = Some(
                    val.parse::<i32>()
                        .map_err(|_| "invalid integer for --bootstrap-fd")?,
                );
            }
            "--app-run-id" => {
                opts.app_run_id = Some(args.next().ok_or("missing value for --app-run-id")?);
            }
            "--launch-id" => {
                opts.launch_id = Some(args.next().ok_or("missing value for --launch-id")?);
            }
            "--stable-op-key" => {
                opts.stable_op_key = Some(args.next().ok_or("missing value for --stable-op-key")?);
            }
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
