#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = ct_terminal_lib::run() {
        eprintln!("ct-terminal failed to start: {err:#}");
        std::process::exit(1);
    }
}
