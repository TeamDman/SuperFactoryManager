use super::GameTestBisectOptions;

#[derive(Clone, Debug, Default)]
pub struct GameTestServerOptions {
    pub game_test_filter: Option<String>,
    pub game_test_bisect: Option<GameTestBisectOptions>,
}
