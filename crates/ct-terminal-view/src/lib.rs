mod canvas;
mod input_encode;
mod links;
pub mod palette;
mod session;
mod session_sink;
mod snapshot;
pub mod view;
mod view_ime;
mod view_input;
mod view_mouse;

#[cfg(test)]
mod tests;

pub use ct_core::pty::PaneId;
pub use palette::TerminalPalette;
pub use session_sink::{TerminalLaunchConfig, TerminalRuntimeInfo};
pub use view::{TerminalPaneCallbacks, TerminalPaneView};

pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;
