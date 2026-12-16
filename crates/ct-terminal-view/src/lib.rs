pub mod canvas;
pub mod input_encode;
pub mod palette;
pub mod session;
mod session_sink;
pub mod snapshot;
pub mod view;
mod view_input;

#[cfg(test)]
mod tests;

pub use ct_core::pty::PaneId;
pub use palette::TerminalPalette;
pub use session::{TerminalLaunchConfig, TerminalSession};
pub use view::{TerminalPaneCallbacks, TerminalPaneView};

pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;
