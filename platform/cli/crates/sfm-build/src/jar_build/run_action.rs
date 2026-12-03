use super::ClientAutomationTooling;
use super::ClientPuppetOptions;
use super::ClientRunOptions;
use super::GamePuppetKeepOpen;
use super::GamePuppetPreviewOptions;
use super::GameTestServerOptions;
use super::RunKind;
use std::path::Path;
use std::time::Duration;

/// Selects a Minecraft runtime together with the inputs accepted by that runtime.
///
/// A client cannot carry a `GameTest` bisection request.
///
/// ```compile_fail
/// use sfm_build::jar_build::{GameTestBisectOptions, GameTestServerOptions, RunAction};
/// let options = GameTestServerOptions {
///     game_test_filter: None,
///     game_test_bisect: Some(GameTestBisectOptions { target: "example".into(), max_runs: None }),
/// };
/// let action = RunAction::Client(options);
/// ```
///
/// A `GameTest` server cannot carry a preview viewport or a hotswap port.
///
/// ```compile_fail
/// use sfm_build::jar_build::{GamePuppetPreviewOptions, RunAction};
/// let options = GamePuppetPreviewOptions {
///     preview_width: 1600,
///     preview_height: 900,
///     client_hotswap_port: Some(5005),
///     ..Default::default()
/// };
/// let action = RunAction::GameTestServer(options);
/// ```
#[derive(Clone, Debug)]
pub enum RunAction {
    Client(ClientRunOptions),
    ClientSmoke { solo: bool },
    ClientPuppet(ClientPuppetOptions),
    GameTestPreview(GamePuppetPreviewOptions),
    Server,
    Data,
    GameTestServer(GameTestServerOptions),
}

impl RunAction {
    #[must_use]
    pub const fn kind(&self) -> RunKind {
        match self {
            Self::Client(_) => RunKind::Client,
            Self::ClientSmoke { .. } => RunKind::ClientSmoke,
            Self::ClientPuppet(_) => RunKind::ClientPuppet,
            Self::GameTestPreview(_) => RunKind::GameTestPreview,
            Self::Server => RunKind::Server,
            Self::Data => RunKind::Data,
            Self::GameTestServer(_) => RunKind::GameTestServer,
        }
    }

    pub(super) const fn is_solo(&self) -> bool {
        match self {
            Self::Client(options) => options.client_solo,
            Self::ClientSmoke { solo } => *solo,
            _ => false,
        }
    }

    pub(super) const fn hotswap_port(&self) -> Option<u16> {
        match self {
            Self::Client(options) => options.client_hotswap_port,
            Self::GameTestPreview(options) => options.client_hotswap_port,
            _ => None,
        }
    }

    pub(super) fn game_test_filter(&self) -> Option<&str> {
        match self {
            Self::GameTestServer(options) => options.game_test_filter.as_deref(),
            Self::ClientPuppet(options) => options.game_test_filter.as_deref(),
            _ => None,
        }
    }

    pub(super) fn tooling(&self) -> Option<&ClientAutomationTooling> {
        match self {
            Self::Client(options) => options.tooling.as_ref(),
            Self::GameTestPreview(options) => options.tooling.as_ref(),
            _ => None,
        }
    }

    pub(super) fn control_cli_source_root(&self) -> Option<&Path> {
        match self {
            Self::ClientPuppet(options) => options.control_cli_source_root.as_deref(),
            _ => self.tooling()?.control_cli_source_root.as_deref(),
        }
    }

    pub(super) fn launch_timeout(&self) -> Option<Duration> {
        let keep_open_seconds = match self {
            Self::ClientSmoke { .. } => return Some(Duration::from_mins(2)),
            Self::ClientPuppet(options) => options.client_puppet_keep_open.countdown_seconds()?,
            Self::GameTestPreview(options) => match options.game_puppet_keep_open {
                GamePuppetKeepOpen::None => 0,
                GamePuppetKeepOpen::Countdown { seconds } => seconds,
                GamePuppetKeepOpen::Forever => return None,
            },
            _ => return None,
        };
        Some(
            Duration::from_mins(15)
                .checked_add(Duration::from_secs(keep_open_seconds))
                .unwrap_or(Duration::MAX),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jar_build::RunRequest;
    use crate::jar_build::RuntimeLaunchOptions;
    use std::path::PathBuf;

    #[test]
    fn client_tooling_and_hotswap_are_independent_of_runtime_slot_selection() {
        let request = RunRequest {
            action: RunAction::Client(ClientRunOptions {
                tooling: Some(ClientAutomationTooling {
                    control_cli_source_root: Some(PathBuf::from("control-tools")),
                    ..Default::default()
                }),
                client_hotswap_port: Some(5005),
                ..Default::default()
            }),
            launch: RuntimeLaunchOptions {
                runtime_slot: Some(3),
                share_runtime: true,
                ..Default::default()
            },
        };

        assert_eq!(request.action.hotswap_port(), Some(5005));
        assert_eq!(
            request.action.control_cli_source_root(),
            Some(Path::new("control-tools"))
        );

        let server = RunRequest {
            action: RunAction::Server,
            launch: request.launch,
        };
        assert_eq!(server.launch.runtime_slot, Some(3));
        assert!(server.launch.share_runtime);
        assert!(server.action.hotswap_port().is_none());
        assert!(server.action.control_cli_source_root().is_none());
    }
}
