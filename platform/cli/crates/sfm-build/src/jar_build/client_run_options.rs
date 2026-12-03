use super::ClientAutomationTooling;
use super::ClientTitleScreen;

#[derive(Clone, Debug, Default)]
pub struct ClientRunOptions {
    pub tooling: Option<ClientAutomationTooling>,
    pub client_title_screen: Option<ClientTitleScreen>,
    pub client_solo: bool,
    pub client_hotswap_port: Option<u16>,
}
