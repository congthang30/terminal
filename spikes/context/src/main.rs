use std::env;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::os::unix::io::FromRawFd;
use std::path::PathBuf;

use ct_context_spike::backend::ContextBackend;
use ct_context_spike::fixtures::build_mn_mocap_store_with_clock;
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::oracle_client::IpcOracleClient;
use ct_context_spike::oracle_ipc::{SharedOracleServer, SharedOracleState};
use ct_context_spike::pairing::{BootstrapRedeemRequest, ManualPairingSession};
use ct_context_spike::pairing_os::read_and_unlink_bootstrap_file;
use ct_context_spike::schema::{DescriptionVariant, SchemaMode};
use ct_context_spike::types::SpikeClock;

struct CliOptions {
    oracle_server: Option<PathBuf>,
    oracle_socket: Option<PathBuf>,
    real_clock: bool,
    bootstrap_fd: Option<i32>,
    bootstrap_file: Option<PathBuf>,
    app_run_id: Option<String>,
    launch_id: Option<String>,
    open_pair_window: bool,
    mcp: McpServerConfig,
}

fn main() -> io::Result<()> {
    let mut opts = parse_cli_options();
    let clock = if opts.real_clock {
        SpikeClock::System
    } else {
        SpikeClock::Fake(1_798_761_600_000)
    };
    if let Some(sock_path) = opts.oracle_server {
        let store = build_mn_mocap_store_with_clock(clock);
        let state = SharedOracleState::new(store, clock);
        return SharedOracleServer::bind(&sock_path, state)?.run();
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    if let Some(sock_path) = opts.oracle_socket.take() {
        let mut client = IpcOracleClient::connect(&sock_path)?;
        try_redeem_bootstrap(&mut client, &mut opts);
        let mut server = McpSpikeServer::with_backend(client, opts.mcp);
        return server.run_stdio(BufReader::new(stdin.lock()), stdout.lock());
    }
    if opts.open_pair_window {
        opts.mcp.pairing_window = ManualPairingSession::open(clock.now_ms(), 60_000).ok();
    }
    let store = build_mn_mocap_store_with_clock(clock);
    let mut server = McpSpikeServer::new(store, opts.mcp);
    server.run_stdio(BufReader::new(stdin.lock()), stdout.lock())
}

fn try_redeem_bootstrap(client: &mut IpcOracleClient, opts: &mut CliOptions) {
    let nonce = read_bootstrap_nonce(opts.bootstrap_fd, opts.bootstrap_file.as_ref());
    let (Some(nonce), Some(app_run_id), Some(launch_id)) =
        (nonce, opts.app_run_id.clone(), opts.launch_id.clone())
    else {
        return;
    };
    let req = BootstrapRedeemRequest {
        nonce,
        app_run_id,
        launch_id,
    };
    if let Ok(bound_conn) = client.redeem_bootstrap(&req) {
        opts.mcp.connection_id = Some(bound_conn);
    }
}

fn read_bootstrap_nonce(fd: Option<i32>, file_path: Option<&PathBuf>) -> Option<String> {
    if let Some(raw_fd) = fd
        && raw_fd >= 3
    {
        // SAFETY: raw_fd >= 3 is an inherited read-only pipe FD passed by the launcher.
        let mut file = unsafe { File::from_raw_fd(raw_fd) };
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            let trimmed = text.trim().to_string();
            return (!trimmed.is_empty()).then_some(trimmed);
        }
        return None;
    }
    if let Some(path) = file_path {
        let bytes = read_and_unlink_bootstrap_file(path).ok()?;
        let trimmed = String::from_utf8(bytes).ok()?.trim().to_string();
        return (!trimmed.is_empty()).then_some(trimmed);
    }
    None
}

fn parse_cli_options() -> CliOptions {
    let mut opts = CliOptions {
        oracle_server: None,
        oracle_socket: None,
        real_clock: false,
        bootstrap_fd: None,
        bootstrap_file: None,
        app_run_id: None,
        launch_id: None,
        open_pair_window: false,
        mcp: McpServerConfig::default(),
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--oracle-server" => opts.oracle_server = args.next().map(PathBuf::from),
            "--oracle-socket" => opts.oracle_socket = args.next().map(PathBuf::from),
            "--real-clock" => opts.real_clock = true,
            "--bootstrap-fd" => opts.bootstrap_fd = args.next().and_then(|v| v.parse().ok()),
            "--bootstrap-file" => opts.bootstrap_file = args.next().map(PathBuf::from),
            "--app-run-id" => opts.app_run_id = args.next(),
            "--launch-id" => opts.launch_id = args.next(),
            "--connection" => opts.mcp.connection_id = args.next(),
            "--inline-schema" => opts.mcp.schema_mode = SchemaMode::Inline,
            "--variant" => {
                opts.mcp.variant = match args.next().as_deref() {
                    Some("A") => DescriptionVariant::A,
                    Some("C") => DescriptionVariant::C,
                    Some("D") => DescriptionVariant::D,
                    _ => DescriptionVariant::B,
                };
            }
            "--pair-window" => opts.open_pair_window = true,
            "--drop-next-publish-ack" => opts.mcp.drop_next_publish_ack = true,
            "--op-namespace" => opts.mcp.override_op_namespace = args.next(),
            "--op-key" => opts.mcp.override_op_key = args.next(),
            _ => {}
        }
    }
    opts
}
