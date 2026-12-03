use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::structured_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::logs::LogTail;
use sfm_control::logs::LogsRequest;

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
        let report = LogsRequest {
            tail: self
                .tail
                .map(LogTail::try_from)
                .transpose()?
                .unwrap_or_default(),
            level: self
                .log_filter
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or_default(),
            target: self.target.into(),
        }
        .execute()
        .await?;
        structured_output(report, "logs")
    }
}
