use super::ClientAutomationTooling;
use super::GamePuppetKeepOpen;

#[derive(Clone, Debug, Default)]
pub struct GamePuppetPreviewOptions {
    pub tooling: Option<ClientAutomationTooling>,
    pub client_hotswap_port: Option<u16>,
    pub game_puppet_filter: Option<String>,
    pub game_puppet_game_test: Option<String>,
    pub game_puppet_viewport_selection: String,
    pub game_puppet_keep_open: GamePuppetKeepOpen,
    pub game_puppet_mute: bool,
    pub preview_width: u16,
    pub preview_height: u16,
}
