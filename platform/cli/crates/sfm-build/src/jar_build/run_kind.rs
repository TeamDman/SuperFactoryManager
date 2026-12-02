use super::GamePuppetKeepOpen;
use super::RunOptions;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub enum RunKind {
    Client,
    ClientSmoke,
    ClientPuppet,
    GameTestPreview,
    Server,
    Data,
    GameTestServer,
    Test,
}

impl RunKind {
    pub(super) const fn userdev_name(self) -> &'static str {
        match self {
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => {
                "client"
            }
            Self::Server => "server",
            Self::Data => "data",
            Self::GameTestServer => "gameTestServer",
            Self::Test => "test",
        }
    }

    pub(super) const fn userdev_names(self) -> &'static [&'static str] {
        match self {
            Self::Data => &["data", "clientData"],
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => {
                &["client"]
            }
            Self::Server => &["server"],
            Self::GameTestServer => &["gameTestServer"],
            Self::Test => &["test"],
        }
    }

    pub(super) const fn command_name(self) -> &'static str {
        match self {
            Self::Client => "runClient",
            Self::ClientSmoke => "runClientSmoke",
            Self::ClientPuppet => "runClientPuppet",
            Self::GameTestPreview => "runGameTestPreview",
            Self::Server => "runServer",
            Self::Data => "runData",
            Self::GameTestServer => "runGameTestServer",
            Self::Test => "runTest",
        }
    }

    pub(super) const fn working_dir_name(self) -> &'static str {
        match self {
            Self::Client => "run",
            Self::ClientSmoke => "runClientSmoke",
            Self::ClientPuppet => "runClientPuppet",
            Self::GameTestPreview => "runGameTestPreview",
            Self::Server => "runServer",
            Self::Data => "runData",
            Self::GameTestServer => "runGameTest",
            Self::Test => "runTest",
        }
    }

    pub(super) const fn optional_source_set(self) -> &'static str {
        match self {
            Self::Client
            | Self::ClientSmoke
            | Self::ClientPuppet
            | Self::GameTestPreview
            | Self::Server
            | Self::GameTestServer => "gametest",
            Self::Data => "datagen",
            Self::Test => "test",
        }
    }

    pub(super) const fn enables_game_tests(self) -> bool {
        matches!(
            self,
            Self::Client
                | Self::ClientSmoke
                | Self::ClientPuppet
                | Self::GameTestPreview
                | Self::Server
                | Self::GameTestServer
        )
    }

    pub(super) const fn game_test_max_program_run_millis(self) -> &'static str {
        match self {
            Self::Client | Self::ClientSmoke | Self::ClientPuppet | Self::GameTestPreview => "1000",
            Self::Server | Self::GameTestServer | Self::Data | Self::Test => "150",
        }
    }

    pub(super) const fn automation_mode(self) -> Option<&'static str> {
        match self {
            Self::ClientSmoke => Some("smoke"),
            Self::ClientPuppet => Some("puppet"),
            Self::GameTestPreview => Some("game-puppet"),
            _ => None,
        }
    }

    pub(super) fn launch_timeout(self, run_options: &RunOptions) -> Option<Duration> {
        match self {
            Self::ClientSmoke => Some(Duration::from_mins(2)),
            Self::ClientPuppet => client_puppet_launch_timeout(run_options),
            Self::GameTestPreview => game_puppet_launch_timeout(run_options),
            _ => None,
        }
    }
}

pub(super) fn game_puppet_launch_timeout(run_options: &RunOptions) -> Option<Duration> {
    if matches!(
        run_options.game_puppet_keep_open,
        GamePuppetKeepOpen::Forever
    ) {
        return None;
    }
    let keep_open_seconds = run_options
        .game_puppet_keep_open
        .countdown_seconds()
        .unwrap_or_default();
    Some(
        Duration::from_mins(15)
            .checked_add(Duration::from_secs(keep_open_seconds))
            .unwrap_or(Duration::MAX),
    )
}

fn client_puppet_launch_timeout(run_options: &RunOptions) -> Option<Duration> {
    let keep_open_seconds = run_options.client_puppet_keep_open.countdown_seconds()?;
    Some(
        Duration::from_mins(15)
            .checked_add(Duration::from_secs(keep_open_seconds))
            .unwrap_or(Duration::MAX),
    )
}
