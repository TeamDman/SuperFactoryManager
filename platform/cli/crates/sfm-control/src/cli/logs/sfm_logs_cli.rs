use crate::cli::TargetArgs;
use crate::cli::structured_action::invoke_structured_action;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct LogsArgs {
    /// Number of records to return, from 1 through 200 (default 100).
    #[facet(default, args::named)]
    pub tail: Option<u16>,
    /// Minimum Log4j severity, such as error, warn, or info.
    #[facet(default, args::named)]
    pub log_filter: Option<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl LogsArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let tail = self.tail.unwrap_or(100);
        eyre::ensure!(
            (1..=200).contains(&tail),
            "--tail must be between 1 and 200"
        );
        let filter = self
            .log_filter
            .unwrap_or_else(|| "info".to_owned())
            .to_ascii_lowercase();
        eyre::ensure!(
            matches!(
                filter.as_str(),
                "trace" | "debug" | "info" | "warn" | "error" | "fatal" | "all"
            ),
            "--log-filter must be a Log4j level"
        );
        invoke_structured_action(
            self.target,
            vec!["sfm:logs".to_owned(), tail.to_string(), filter],
            "sfm.logs/1",
            "logs",
        )
        .await
    }
}
