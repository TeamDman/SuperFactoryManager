use super::ClientPuppetKeepOpen;
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct ClientPuppetOptions {
    pub control_cli_source_root: Option<PathBuf>,
    pub game_test_filter: Option<String>,
    pub client_puppet_keep_open: ClientPuppetKeepOpen,
}
