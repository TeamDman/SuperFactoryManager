use std::io;
use std::io::IsTerminal as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LaunchOutputMode {
    Terminal,
    LogFile,
}

pub(super) fn launch_output_mode() -> LaunchOutputMode {
    if io::stdout().is_terminal() {
        LaunchOutputMode::Terminal
    } else {
        LaunchOutputMode::LogFile
    }
}
