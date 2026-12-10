use super::context_state::ContextState;
use super::execution::CHECK_EVERYTHING_TRACE_TARGET;
use super::invoke_stage::invoke_stage;
use super::receipt::Receipt;
use super::record_output::SCHEMA;
use super::record_output::stamp;
use super::record_output::write_new_json;
use super::row::Row;
use super::stage::Stage;
use super::started_stage::StartedStage;
use super::target_pipeline::TargetPipeline;
use crate::cli::output::OutputFormat;
use eyre::Result;
use sfm_build::jar_build::engine::CompiledProjection;
use sfm_core::cancellation::CancellationToken;
use sfm_core::duration_watchdog::DurationWatchdogGuard;
use sfm_core::duration_watchdog::expected_duration_for_stage;
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

pub(super) fn finish_stage(
    key: &str,
    stage: Stage,
    result: Result<(PathBuf, Receipt)>,
    guard_error: Option<&str>,
) -> Row {
    let result = match result.and_then(|(terminal, mut receipt)| {
        if let Some(reason) = guard_error.filter(|_| receipt.status == "passed") {
            receipt.status = "failed".into();
            receipt.reason = reason.to_owned();
            receipt.exit_code = Some(1);
            receipt.artifact_path = None;
            receipt.ended_utc = stamp();
            writeln!(
                OpenOptions::new().append(true).open(&receipt.log)?,
                "{reason}"
            )?;
        }
        write_new_json(&terminal, &receipt)?;
        Ok(Row::new(
            key,
            stage,
            &receipt.status,
            &receipt.reason,
            Some(terminal.display().to_string()),
            Some(receipt.identity),
        ))
    }) {
        Ok(row) => row,
        Err(error) => Row::new(key, stage, "failed", &format!("{error:#}"), None, None),
    };
    tracing::info!(
        target: CHECK_EVERYTHING_TRACE_TARGET,
        projection = key,
        stage = stage.label(),
        status = result.status,
        reason = result.reason,
        "matrix stage finished"
    );
    result
}

#[tracing::instrument(target = CHECK_EVERYTHING_TRACE_TARGET, level = "info", skip_all, fields(projection = target.key, stage = stage.label()))]
pub(super) fn execute_one(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stage: Stage,
    cancellation: &CancellationToken,
    started: StartedStage,
    compiled: Option<&mut CompiledProjection<'_, '_>>,
) -> Result<(PathBuf, Receipt)> {
    let key = target.key;
    let _watchdog = DurationWatchdogGuard::start(
        format!("matrix {} ({key})", stage.label()),
        expected_duration_for_stage(stage.label()),
    );
    let StartedStage {
        project,
        terminal,
        started,
        log_path,
        mut log,
        preflight,
    } = started;
    let (status, detail, code, artifact) = match preflight {
        Err(error) => ("blocked", format!("{error:#}"), None, None),
        Ok(()) => match invoke_stage(ctx, target, &project, stage, cancellation, compiled) {
            Ok((output, artifact)) => {
                let code = output.exit_code();
                output.emit_to(&mut log, Some(OutputFormat::Json), false)?;
                if code == 0 {
                    ("passed", String::new(), Some(0), artifact)
                } else {
                    (
                        "failed",
                        format!("native operation returned {code}"),
                        Some(i32::from(code)),
                        artifact,
                    )
                }
            }
            Err(error) => ("failed", format!("{error:#}"), Some(1), None),
        },
    };
    if !detail.is_empty() {
        writeln!(log, "{detail}")?;
    }
    let mut inputs = BTreeMap::from([("stage".to_owned(), stage.label().to_owned())]);
    if let Some(name) = ctx.output_name.as_ref().filter(|_| stage == Stage::Jar) {
        inputs.insert("output_name".to_owned(), name.clone());
    }
    if let Some(filter) = ctx.junit_filter.as_ref().filter(|_| stage == Stage::Junit) {
        inputs.insert("selector".to_owned(), filter.clone());
    }
    if stage == Stage::Sync
        && let Some(scope) = ctx.allow_dirty.as_ref()
    {
        inputs.insert(
            "allow_dirty".to_owned(),
            scope.clone().unwrap_or_else(|| "*".to_owned()),
        );
    }
    if stage == Stage::Headless {
        inputs.insert("selector".to_owned(), ctx.filter.clone());
    }
    let receipt = Receipt {
        schema: SCHEMA.to_owned(),
        projection: key.to_owned(),
        stage: stage.label().to_owned(),
        identity: ctx.run_id.clone(),
        status: status.to_owned(),
        reason: detail.clone(),
        inputs,
        started_utc: started,
        ended_utc: if stage == Stage::Check {
            ctx.checks_ended.clone()
        } else {
            stamp()
        },
        exit_code: code,
        log: log_path.display().to_string(),
        artifact_path: artifact.map(|p| p.display().to_string()),
    };
    Ok((terminal, receipt))
}

#[cfg(test)]
mod tests {
    use super::super::receipt::Receipt;
    use super::super::record_output::SCHEMA;
    use super::super::stage::Stage;
    use super::finish_stage;
    use eyre::Result;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    #[test]
    fn final_guard_failure_is_recorded_before_a_stage_can_pass() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("receipt.json");
        let log = fixture.path().join("result.log");
        fs::write(&log, b"operation completed\n")?;
        let jar = fixture.path().join("candidate.jar");
        fs::write(&jar, b"fixture")?;
        let receipt = Receipt {
            schema: SCHEMA.into(),
            projection: "fixture".into(),
            stage: "jar".into(),
            identity: "run".into(),
            status: "passed".into(),
            reason: String::new(),
            inputs: BTreeMap::new(),
            started_utc: "start".into(),
            ended_utc: "end".into(),
            exit_code: Some(0),
            log: log.display().to_string(),
            artifact_path: Some(jar.display().to_string()),
        };
        let passing = fixture.path().join("passing.json");
        let row = finish_stage(
            "fixture",
            Stage::Jar,
            Ok((passing.clone(), receipt.clone())),
            None,
        );
        assert!(row.is_success());
        let saved: Receipt = facet_json::from_slice(&fs::read(passing)?)?;
        assert_eq!(
            saved.artifact_path.as_deref().map(Path::new),
            Some(jar.as_path())
        );
        assert_eq!(Path::new(&saved.log), log);
        let row = finish_stage(
            "fixture",
            Stage::Jar,
            Ok((path.clone(), receipt)),
            Some("SDK ownership changed"),
        );
        assert!(!row.is_success());
        let saved: Receipt = facet_json::from_slice(&fs::read(path)?)?;
        assert_eq!(saved.status, "failed");
        assert_eq!(saved.artifact_path, None);
        assert!(jar.is_file());
        assert_eq!(saved.exit_code, Some(1));
        assert_eq!(saved.reason, row.reason);
        assert!(fs::read_to_string(log)?.contains(&saved.reason));
        Ok(())
    }
}
