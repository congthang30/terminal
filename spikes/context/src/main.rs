use std::env;
use std::io::{self, BufReader};

use ct_context_spike::fixtures::build_mn_mocap_store;
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::pairing::ManualPairingSession;
use ct_context_spike::schema::{DescriptionVariant, SchemaMode};

fn main() -> io::Result<()> {
    let config = parse_cli_config();
    let store = build_mn_mocap_store();
    let mut server = McpSpikeServer::new(store, config);
    let stdin = io::stdin();
    let stdout = io::stdout();
    server.run_stdio(BufReader::new(stdin.lock()), stdout.lock())
}

fn parse_cli_config() -> McpServerConfig {
    let mut cfg = McpServerConfig::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--connection" => cfg.connection_id = args.next(),
            "--inline-schema" => cfg.schema_mode = SchemaMode::Inline,
            "--variant" => {
                cfg.variant = match args.next().as_deref() {
                    Some("A") => DescriptionVariant::A,
                    Some("C") => DescriptionVariant::C,
                    Some("D") => DescriptionVariant::D,
                    _ => DescriptionVariant::B,
                };
            }
            "--pair-window" => {
                if let Ok(session) = ManualPairingSession::open(1_798_761_600_000, 60_000) {
                    cfg.pairing_window = Some(session);
                }
            }
            "--drop-next-publish-ack" => cfg.drop_next_publish_ack = true,
            "--op-namespace" => cfg.override_op_namespace = args.next(),
            "--op-key" => cfg.override_op_key = args.next(),
            _ => {}
        }
    }
    cfg
}
