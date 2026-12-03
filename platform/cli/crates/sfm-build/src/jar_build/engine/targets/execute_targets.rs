use super::target_execution_report::TargetExecutionReport;
use super::target_execution_summary::TargetExecutionSummary;
use super::target_failure::TargetFailure;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildOptions;
use crate::jar_build::ErrorAction;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::model::BuildPlan;
use crate::paths::CacheHomeRequired;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::mpsc;
use std::thread;
use std::time::Instant;
use std::time::SystemTime;

pub(in crate::jar_build::engine) fn execute_targets(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
) -> eyre::Result<TargetExecutionSummary> {
    let Some(limit) = options.parallelism.limit() else {
        return execute_targets_sequential(options, targets, cancellation_token, execute);
    };
    execute_targets_parallel(options, targets, action, limit, cancellation_token, execute)
}

fn execute_targets_sequential(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>,
) -> eyre::Result<TargetExecutionSummary> {
    let mut plans = Vec::new();
    let mut failures = Vec::new();
    let mut reports = Vec::new();

    for target in targets {
        cancellation_token.bail_if_cancelled()?;
        let started_at = SystemTime::now();
        let started = Instant::now();
        let result = execute(options, &target, cancellation_token);
        let report =
            TargetExecutionReport::from_result(&target, started_at, started.elapsed(), &result);
        reports.push(report);
        match result {
            Ok(plan) => plans.push(plan),
            Err(error) if error.downcast_ref::<CacheHomeRequired>().is_some() => {
                return Err(error);
            }
            Err(error) => {
                tracing::error!(target: ENGINE_TRACE_TARGET, error = %error, "target_failed");
                failures.push(TargetFailure::new(&target, &error));
                if !options.error_action.should_continue() {
                    break;
                }
            }
        }
        cancellation_token.bail_if_cancelled()?;
    }
    cancellation_token.bail_if_cancelled()?;

    Ok(TargetExecutionSummary {
        plans,
        failures,
        reports,
    })
}

pub(in crate::jar_build::engine) fn execute_targets_parallel(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    limit: usize,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets_parallel_with_cancellation(
        options,
        targets,
        action,
        limit,
        execute,
        cancellation_token,
    )
}

pub(in crate::jar_build::engine) fn execute_targets_parallel_with_cancellation(
    options: &BuildOptions,
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    limit: usize,
    execute: impl Fn(&BuildOptions, &WorktreeTarget, &CancellationToken) -> eyre::Result<BuildPlan>
    + Send
    + Sync,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_parallel_targets(
        targets,
        action,
        options.error_action,
        limit,
        cancellation_token,
        |target, cancellation_token| {
            let started_at = SystemTime::now();
            let started = Instant::now();
            let result = execute(options, target, cancellation_token);
            let report =
                TargetExecutionReport::from_result(target, started_at, started.elapsed(), &result);
            let failed = result.is_err();
            ((report, result), failed)
        },
        |results| {
            cancellation_token.bail_if_cancelled()?;
            let mut summary = TargetExecutionSummary::default();
            for (target, (report, result)) in results {
                summary.reports.push(report);
                match result {
                    Ok(plan) => summary.plans.push(plan),
                    Err(error) if error.downcast_ref::<CacheHomeRequired>().is_some() => {
                        return Err(error);
                    }
                    Err(error) => {
                        tracing::error!(target: ENGINE_TRACE_TARGET, branch = %target.branch, error = %error, "target_failed");
                        summary.failures.push(TargetFailure::new(&target, &error));
                    }
                }
            }
            Ok(summary)
        },
    )
}

pub(in crate::jar_build::engine) fn execute_parallel_targets<R: Send, S: Default>(
    targets: Vec<WorktreeTarget>,
    action: &'static str,
    error_action: ErrorAction,
    limit: usize,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&WorktreeTarget, &CancellationToken) -> (R, bool) + Sync,
    finish: impl FnOnce(Vec<(WorktreeTarget, R)>) -> eyre::Result<S>,
) -> eyre::Result<S> {
    if targets.is_empty() {
        return Ok(S::default());
    }

    let target_count = targets.len();
    let worker_count = limit.min(target_count);
    tracing::info!(target: ENGINE_TRACE_TARGET,
        action,
        worker_count,
        target_count,
        error_action = %error_action,
        "parallel target execution starting"
    );

    let queue = Mutex::new(targets.into_iter().enumerate().collect::<VecDeque<_>>());
    let stop_starting = AtomicBool::new(false);
    let (sender, receiver) = mpsc::channel();

    let mut results = thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_index in 0..worker_count {
            let queue = &queue;
            let stop_starting = &stop_starting;
            let sender = sender.clone();
            let execute = &execute;
            let cancellation_token = cancellation_token.clone();
            workers.push(scope.spawn(move || -> eyre::Result<()> {
                loop {
                    if stop_starting.load(AtomicOrdering::Acquire)
                        || cancellation_token.is_cancelled()
                    {
                        break;
                    }
                    let next = queue
                        .lock()
                        .map_err(|_poisoned| eyre::eyre!("Target execution queue was poisoned"))?
                        .pop_front();
                    let Some((target_index, target)) = next else {
                        break;
                    };

                    let _worker_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
                        "sfm_parallel_worker",
                        worker = worker_index,
                        branch = %target.branch,
                        worktree = %target.worktree_path.display(),
                    )
                    .entered();
                    let (result, failed) = execute(&target, &cancellation_token);
                    if failed && !error_action.should_continue() {
                        stop_starting.store(true, AtomicOrdering::Release);
                    }
                    if sender.send((target_index, (target, result))).is_err() {
                        break;
                    }
                }
                Ok(())
            }));
        }
        drop(sender);

        let results = receiver.into_iter().collect::<Vec<_>>();
        for worker in workers {
            worker
                .join()
                .map_err(|_panic| eyre::eyre!("Target execution worker panicked"))??;
        }
        Ok::<_, eyre::Report>(results)
    })?;
    results.sort_by_key(|(target_index, _)| *target_index);
    finish(results.into_iter().map(|(_, result)| result).collect())
}
