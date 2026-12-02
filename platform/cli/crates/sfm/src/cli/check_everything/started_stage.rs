use super::context_state::ContextState;
use super::record_output::stamp;
use super::stage::Stage;
use super::stage_preflight::stage_preflight;
use eyre::Result;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::path::PathBuf;

pub(super) struct StartedStage {
    pub(super) project: PathBuf,
    pub(super) terminal: PathBuf,
    pub(super) started: String,
    pub(super) log_path: PathBuf,
    pub(super) log: File,
    pub(super) preflight: Result<()>,
}

impl StartedStage {
    pub(super) fn open(ctx: &ContextState<'_>, key: &str, stage: Stage) -> Result<Self> {
        let project = ctx
            .catalog
            .repo_root
            .join(ctx.catalog.catalog.project_dir(key)?);
        let dir = ctx
            .state_root
            .join("receipts")
            .join(key.replace('/', "_"))
            .join(stage.label());
        fs::create_dir_all(&dir)?;
        let path = |suffix: &str| dir.join(format!("{}.{suffix}", ctx.run_id));
        let started = if stage == Stage::Check {
            ctx.checks_started.clone()
        } else {
            stamp()
        };
        let log_path = path("result.log");
        let log = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&log_path)?;
        let preflight = stage_preflight(ctx, key, &project, stage);
        Ok(Self {
            project,
            terminal: path("receipt.json"),
            started,
            log_path,
            log,
            preflight,
        })
    }
}
