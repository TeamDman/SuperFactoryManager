//! Bounded, prompt-free JSON Lines worker for an existing terminal's foreground process.
//!
//! This module does not discover Minecraft, spawn processes, access files, or
//! execute commands. A locally owned terminal may bootstrap this executable;
//! subsequent stdin is data only. Echoed input has type `touch`/`quit`, never
//! the output-only `ready`/`ack`/`render`/`bye`/`error` types.

mod input;
mod input_type;
mod line;
mod record;
mod terminal_worker_output;
mod terminal_worker_request;
mod wire_input;

pub use terminal_worker_output::TerminalWorkerOutput;
pub use terminal_worker_request::TerminalWorkerRequest;

pub const VERSION: u8 = 1;
pub const MAX_LINE_BYTES: usize = 1024;
pub const MAX_COMMANDS: u32 = 4096;
