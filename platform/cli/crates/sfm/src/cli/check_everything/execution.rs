use super::context_state::ContextState;
use super::row::Row;
use super::run_mode::RunMode;
use super::stage::Stage;
use super::stage_receipt::execute_one;
use super::stage_receipt::finish_stage;
use super::started_stage::StartedStage;
use super::target_pipeline::TargetPipeline;
use eyre::Result;
use sfm_core::cancellation::CancellationToken;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread;
use tracing::Span;

// Preserve the command target for tracing filters after the module split.
pub(super) const CHECK_EVERYTHING_TRACE_TARGET: &str =
    concat!(env!("CARGO_CRATE_NAME"), "::cli::check_everything");

fn run_target_stages(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stages: &[Stage],
    checked: bool,
    cancellation: &CancellationToken,
) -> Vec<Row> {
    let key = target.key;
    let stages: Vec<_> = stages
        .iter()
        .copied()
        .filter(|stage| *stage != Stage::Check)
        .collect();
    let mut rows = Vec::with_capacity(stages.len());
    let mut prerequisite = (!checked).then_some("source check did not pass");
    let candidate = ctx.output_name.is_some();
    let mut allow_shared = true;
    while rows.len() < stages.len() {
        let remaining = &stages[rows.len()..];
        let stage = remaining[0];
        if let Some(reason) = prerequisite {
            rows.extend(
                remaining
                    .iter()
                    .map(|&stage| Row::skipped(key, stage, reason)),
            );
            break;
        }
        let mut first = Some(StartedStage::open(ctx, key, stage));
        let eligible = remaining.iter().all(|stage| match stage {
            Stage::Compile | Stage::Jar => candidate,
            Stage::Junit | Stage::Headless => true,
            Stage::Sync | Stage::Check => false,
        });
        if allow_shared
            && eligible
            && remaining.len() > 1
            && first
                .as_ref()
                .is_some_and(|started| started.as_ref().is_ok_and(|s| s.preflight.is_ok()))
        {
            let mut pending = Vec::new();
            let shared = target.native(ctx, cancellation).and_then(|native| {
                let output = ctx
                    .output_name
                    .as_deref()
                    .filter(|_| remaining.contains(&Stage::Jar));
                native.with_compiled(output, cancellation, |compiled| {
                    for &stage in remaining {
                        let started = first
                            .take()
                            .unwrap_or_else(|| StartedStage::open(ctx, key, stage));
                        let result = started.and_then(|started| {
                            execute_one(ctx, target, stage, cancellation, started, Some(compiled))
                        });
                        let passed = result
                            .as_ref()
                            .is_ok_and(|(_, receipt)| receipt.status == "passed");
                        pending.push((stage, result));
                        if !passed {
                            break;
                        }
                    }
                })
            });
            // A checked NeoForm consumer can still fail its final image/source recheck.
            // Publish terminal receipts after the owner accepts the entire callback.
            let guard_error = shared.as_ref().err().map(|err| format!("{err:#}"));
            if !pending.is_empty() {
                for (stage, result) in pending {
                    let row = finish_stage(key, stage, result, guard_error.as_deref());
                    if stage == Stage::Compile && !row.is_success() {
                        prerequisite = Some("compile did not pass");
                    }
                    rows.push(row);
                }
                // Failed package/test output may be partial. Reenter the ordinary
                // path for subsequent independent witnesses after dropping all holds.
                allow_shared = false;
                continue;
            }
            if let Some(reason) = guard_error {
                tracing::debug!(target: CHECK_EVERYTHING_TRACE_TARGET, projection = key, %reason, "shared build preparation failed; using individual stage admissions");
                allow_shared = false;
            }
        }
        let result = first
            .take()
            .unwrap_or_else(|| Err(eyre::eyre!("missing first-stage admission for {key}")))
            .and_then(|started| execute_one(ctx, target, stage, cancellation, started, None));
        let row = finish_stage(key, stage, result, None);
        if stage == Stage::Compile && !row.is_success() {
            prerequisite = Some("compile did not pass");
        }
        rows.push(row);
    }
    rows
}

fn run_one(
    ctx: &ContextState<'_>,
    target: &TargetPipeline<'_>,
    stage: Stage,
    cancellation: &CancellationToken,
) -> Row {
    let key = target.key;
    let result = StartedStage::open(ctx, key, stage)
        .and_then(|started| execute_one(ctx, target, stage, cancellation, started, None));
    finish_stage(key, stage, result, None)
}

pub(super) fn execute_stages(
    ctx: &ContextState<'_>,
    mode: RunMode,
    stages: &[Stage],
    check_keys: &[String],
    build_workers: usize,
    cancellation: &CancellationToken,
) -> Result<Vec<Row>> {
    let selected = ctx.selected;
    let mut rows = Vec::new();
    if mode == RunMode::Matrix {
        if stages.contains(&Stage::Check) {
            rows.extend(check_keys.iter().map(|key| match ctx.checks.get(key) {
                Some(Ok(counts)) => Row::new(
                    key,
                    Stage::Check,
                    "passed",
                    &format!("selected={}, omitted={}", counts.selected, counts.omitted),
                    None,
                    Some(ctx.run_id.clone()),
                ),
                Some(Err(error)) => Row::new(
                    key,
                    Stage::Check,
                    "failed",
                    &format!("{error:#}"),
                    None,
                    Some(ctx.run_id.clone()),
                ),
                None => Row::new(
                    key,
                    Stage::Check,
                    "failed",
                    &format!("matrix result missing for {key}"),
                    None,
                    Some(ctx.run_id.clone()),
                ),
            }));
        }

        let parent = Span::current();
        let run_target = |key: &String| {
            let target = TargetPipeline::new(key);
            let _span = tracing::info_span!(target: CHECK_EVERYTHING_TRACE_TARGET, parent: &parent, "matrix_target", projection = key)
                .entered();
            let checked = !rows
                .iter()
                .any(|row| row.projection == *key && row.stage == "check" && !row.is_success());
            run_target_stages(ctx, &target, stages, checked, cancellation)
        };
        // A build can enter Rayon itself. Dedicated lanes keep the bound on
        // live build contexts and JVMs even when a nested Rayon job yields.
        let next = AtomicUsize::new(0);
        let mut indexed = thread::scope(|scope| -> Result<Vec<_>> {
            let mut lanes = Vec::new();
            for _ in 0..build_workers {
                lanes.push(scope.spawn(|| {
                    let mut completed = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(key) = selected.get(i) else { break };
                        completed.push((i, run_target(key)));
                    }
                    completed
                }));
            }
            let mut completed = Vec::with_capacity(selected.len());
            for lane in lanes {
                completed.extend(lane.join().map_err(|payload| {
                    let message = payload
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| payload.downcast_ref::<&str>().copied());
                    message.map_or_else(
                        || eyre::eyre!("matrix worker panicked"),
                        |message| eyre::eyre!("matrix worker panicked: {message}"),
                    )
                })?);
            }
            Ok(completed)
        })?;
        indexed.sort_unstable_by_key(|(index, _)| *index);
        rows.extend(indexed.into_iter().flat_map(|(_, rows)| rows));
    } else {
        let mut stopped = false;
        for key in selected {
            let target = TargetPipeline::new(key);
            for stage in stages {
                if stopped {
                    rows.push(Row::skipped(
                        key,
                        *stage,
                        "stopped after first failed stage",
                    ));
                    continue;
                }
                let result = run_one(ctx, &target, *stage, cancellation);
                stopped = !result.is_success();
                rows.push(result);
            }
        }
    }
    Ok(rows)
}
