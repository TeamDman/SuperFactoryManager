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
}
