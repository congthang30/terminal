use std::process::ExitCode;

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.first().map(String::as_str) == Some("--version") {
        println!("ct-runtime {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if let Some(code) = ct_context_mcp::runtime_cli::try_run_runtime_cli(&raw_args) {
        return code;
    }
    eprintln!("ct-runtime: expected --runtime-deliver, --runtime-capture, or --version");
    ExitCode::from(2)
}
