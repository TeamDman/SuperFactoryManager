#[derive(Clone, Debug)]
pub struct GameTestBisectOptions {
    pub target: String,
    pub max_runs: Option<usize>,
}
