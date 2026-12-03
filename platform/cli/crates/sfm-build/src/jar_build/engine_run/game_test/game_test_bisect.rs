use super::super::build_execution::execution_context::ExecutionContext;
use super::super::runtime::runtime_launch::execute_run_with_context;
use super::game_test_bisect_attempt::GameTestBisectAttempt;
use super::game_test_results::dedup_strings_preserve_order;
use super::game_test_results::extract_failed_gametest_names;
use super::game_test_results::extract_sfm_game_test_names;
use super::game_test_results::format_game_test_list;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::GameTestServerOptions;
use crate::jar_build::RunAction;
use crate::jar_build::RunRequest;
use crate::jar_build::RuntimeLaunchOptions;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotReceipt;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::run_launch_state::RunLaunchState;
use eyre::Context as _;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::iter::once;
use std::path::Path;
use std::path::PathBuf;

#[expect(
    clippy::too_many_lines,
    reason = "The bisection loop is easier to audit when the target/subset/complement flow stays together."
)]
pub(in crate::jar_build::engine) fn execute_game_test_bisect(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    launch: &RuntimeLaunchOptions,
    game_test: &GameTestServerOptions,
    dry_run: bool,
    build_cache_lock: &mut Option<ArtifactLock>,
) -> eyre::Result<()> {
    let plan = context.plan;
    let cancellation_token = &context.cancellation_token;
    if dry_run {
        eyre::bail!("Game-test bisection launches Minecraft and does not support --dry-run.");
    }
    let bisect_options = game_test
        .game_test_bisect
        .as_ref()
        .ok_or_else(|| eyre::eyre!("Missing game-test bisection options"))?;
    if matches!(bisect_options.max_runs, Some(0 | 1)) {
        eyre::bail!("Game-test bisection needs at least 2 runs.");
    }

    let target = normalize_sfm_game_test_name(&bisect_options.target);
    if target.is_empty() {
        eyre::bail!("Game-test bisection target must not be empty.");
    }

    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Starting game-test bisection for {} on {}.",
        qualify_sfm_game_test_name(&target),
        plan.target_label()
    );

    let mut run_count = 0usize;
    let baseline_selection =
        initial_game_test_bisect_selection(&target, game_test.game_test_filter.as_deref());
    let baseline = run_game_test_bisect_attempt(
        context,
        snapshot,
        launch,
        game_test,
        baseline_selection.as_deref(),
        &target,
        "baseline",
        &mut run_count,
        cancellation_token,
        build_cache_lock,
    )?;
    if !baseline
        .selected_tests
        .iter()
        .any(|test| game_test_name_matches(test, &target))
    {
        eyre::bail!(
            "Baseline game-test run did not discover target {}. See {}",
            qualify_sfm_game_test_name(&target),
            baseline.saved_log.display()
        );
    }
    if !baseline.target_failed {
        eyre::bail!(
            "Baseline game-test run did not fail target {} (failed tests: {}). See {}",
            qualify_sfm_game_test_name(&target),
            format_game_test_list(&baseline.failed_tests),
            baseline.saved_log.display()
        );
    }

    let target_only_selection = exact_game_test_selection(&target, &[]);
    let target_only = run_game_test_bisect_attempt(
        context,
        snapshot,
        launch,
        game_test,
        Some(&target_only_selection),
        &target,
        "target-only",
        &mut run_count,
        cancellation_token,
        build_cache_lock,
    )?;
    if target_only.target_failed {
        eyre::bail!(
            "Target {} also fails when run alone. See {}",
            qualify_sfm_game_test_name(&target),
            target_only.saved_log.display()
        );
    }

    let mut current = baseline
        .selected_tests
        .iter()
        .map(|name| normalize_sfm_game_test_name(name))
        .filter(|name| !name.is_empty() && !game_test_name_matches(name, &target))
        .collect::<Vec<_>>();
    current = dedup_strings_preserve_order(current);
    if current.is_empty() {
        eyre::bail!(
            "Baseline failed {}, but no other SFM game tests were discovered to bisect.",
            qualify_sfm_game_test_name(&target)
        );
    }

    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Baseline reproduced target failure with {} other SFM game test(s); target-only passed.",
        current.len()
    );

    let mut granularity = 2usize;
    let mut stopped_by_budget = false;
    while current.len() > 1 {
        if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
            stopped_by_budget = true;
            break;
        }

        let partitions = partition_game_test_candidates(&current, granularity);
        let mut reduced = false;

        for subset in &partitions {
            if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
                stopped_by_budget = true;
                break;
            }
            let selection = exact_game_test_selection(&target, subset);
            let attempt = run_game_test_bisect_attempt(
                context,
                snapshot,
                launch,
                game_test,
                Some(&selection),
                &target,
                &format!("subset-{}-of-{}", subset.len(), current.len()),
                &mut run_count,
                cancellation_token,
                build_cache_lock,
            )?;
            if attempt.target_failed {
                tracing::info!(target: ENGINE_TRACE_TARGET,
                    "Reduced inducing set from {} to {} test(s) using subset run #{}.",
                    current.len(),
                    subset.len(),
                    attempt.run_number
                );
                current.clone_from(subset);
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if stopped_by_budget || reduced {
            continue;
        }

        for subset in &partitions {
            if game_test_bisect_budget_exhausted(run_count, bisect_options.max_runs) {
                stopped_by_budget = true;
                break;
            }
            let complement = game_test_candidate_complement(&current, subset);
            if complement.is_empty() {
                continue;
            }
            let selection = exact_game_test_selection(&target, &complement);
            let attempt = run_game_test_bisect_attempt(
                context,
                snapshot,
                launch,
                game_test,
                Some(&selection),
                &target,
                &format!("complement-{}-of-{}", complement.len(), current.len()),
                &mut run_count,
                cancellation_token,
                build_cache_lock,
            )?;
            if attempt.target_failed {
                tracing::info!(target: ENGINE_TRACE_TARGET,
                    "Reduced inducing set from {} to {} test(s) using complement run #{}.",
                    current.len(),
                    complement.len(),
                    attempt.run_number
                );
                current = complement;
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
        }
        if stopped_by_budget || reduced {
            continue;
        }

        if granularity >= current.len() {
            break;
        }
        granularity = (granularity * 2).min(current.len());
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "No reduction at previous granularity; increasing to {} partition(s).",
            granularity
        );
    }

    write_game_test_bisect_result(
        baseline
            .saved_log
            .parent()
            .ok_or_else(|| eyre::eyre!("owned bisection log has no parent"))?,
        &target,
        &current,
        run_count,
        stopped_by_budget,
    )?;
    if stopped_by_budget {
        tracing::warn!(target: ENGINE_TRACE_TARGET,
            "Stopped game-test bisection after {run_count} run(s) due to --max-runs. Current inducing set has {} test(s).",
            current.len()
        );
    } else {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Game-test bisection finished after {run_count} run(s). Inducing set has {} test(s).",
            current.len()
        );
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Reproduce with --filter {}",
        exact_game_test_selection(&target, &current)
    );
    for test in &current {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Inducing companion test: {}",
            qualify_sfm_game_test_name(test)
        );
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "The attempt runner carries explicit bisect context for clear trace/log labels."
)]
fn run_game_test_bisect_attempt(
    context: &ExecutionContext<'_>,
    snapshot: &BuildSnapshotReceipt,
    launch: &RuntimeLaunchOptions,
    game_test: &GameTestServerOptions,
    selection: Option<&str>,
    target: &str,
    label: &str,
    run_count: &mut usize,
    cancellation_token: &CancellationToken,
    build_cache_lock: &mut Option<ArtifactLock>,
) -> eyre::Result<GameTestBisectAttempt> {
    cancellation_token.bail_if_cancelled()?;
    *run_count += 1;
    let run_number = *run_count;
    let request = RunRequest {
        launch: launch.clone(),
        action: RunAction::GameTestServer(GameTestServerOptions {
            game_test_filter: selection.map(str::to_string),
            ..game_test.clone()
        }),
    };
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Game-test bisect run #{run_number}: {label}; selected {}.",
        selection.unwrap_or("(all SFM game tests)")
    );

    let mut owned_log = None;
    let launch_result = execute_run_with_context(
        context,
        snapshot,
        &request,
        false,
        RunLaunchState {
            build_cache_lock,
            owned_console_log: &mut owned_log,
            build_holds: None,
        },
    );
    let launch_error = launch_result.as_ref().err().map(ToString::to_string);
    if let Some(error) = launch_error.as_deref() {
        tracing::debug!(target: ENGINE_TRACE_TARGET, "Game-test bisect run #{run_number} launch returned error: {error}");
    }
    let console_log = owned_log.ok_or_else(|| {
        eyre::eyre!(
            "Game-test bisect attempt has no owned console log: {}",
            launch_error
                .as_deref()
                .unwrap_or("launch returned without a session log")
        )
    })?;
    let (log_text, saved_log) = read_owned_game_test_bisect_log(&console_log, run_number, label)?;

    let selected_tests = extract_sfm_game_test_names(&log_text);
    let failed_tests = extract_failed_gametest_names(&log_text);
    let target_failed = failed_tests
        .iter()
        .any(|test| game_test_name_matches(test, target))
        || log_text.contains(&format!("Test failed: {target}"));

    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Game-test bisect run #{run_number}: target_failed={}, failed_tests={}, log={}",
        target_failed,
        format_game_test_list(&failed_tests),
        saved_log.display()
    );

    Ok(GameTestBisectAttempt {
        run_number,
        selected_tests,
        failed_tests,
        target_failed,
        saved_log,
    })
}

pub(in crate::jar_build::engine) fn read_owned_game_test_bisect_log(
    console_log: &Path,
    run_number: usize,
    label: &str,
) -> eyre::Result<(String, PathBuf)> {
    let text = fs::read_to_string(console_log).wrap_err_with(|| {
        format!(
            "Cannot read owned game-test console {}",
            console_log.display()
        )
    })?;
    let dir = console_log
        .parent()
        .ok_or_else(|| eyre::eyre!("owned console has no parent"))?
        .join("bisect");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "{run_number:03}-{}.log",
        sanitize_filename_component(label)
    ));
    fs::write(&path, &text)?;
    Ok((text, path))
}

fn write_game_test_bisect_result(
    dir: &Path,
    target: &str,
    inducing_tests: &[String],
    run_count: usize,
    stopped_by_budget: bool,
) -> eyre::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("result.txt");
    let selection = exact_game_test_selection(target, inducing_tests);
    let mut result = String::new();
    writeln!(result, "target={}", qualify_sfm_game_test_name(target))?;
    writeln!(result, "runs={run_count}")?;
    writeln!(result, "stopped_by_budget={stopped_by_budget}")?;
    writeln!(result, "companion_count={}", inducing_tests.len())?;
    writeln!(result, "filter={selection}")?;
    writeln!(result)?;
    for test in inducing_tests {
        writeln!(result, "{}", qualify_sfm_game_test_name(test))?;
    }
    fs::write(&path, result).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    tracing::info!(target: ENGINE_TRACE_TARGET, "Game-test bisect result: {}", path.display());
    Ok(())
}

fn game_test_bisect_budget_exhausted(run_count: usize, max_runs: Option<usize>) -> bool {
    max_runs.is_some_and(|max_runs| run_count >= max_runs)
}

fn initial_game_test_bisect_selection(target: &str, filter: Option<&str>) -> Option<String> {
    filter
        .map(str::trim)
        .filter(|filter| !filter.is_empty())
        .map(|filter| format!("{},{}", qualify_sfm_game_test_name(target), filter))
}

fn exact_game_test_selection(target: &str, companion_tests: &[String]) -> String {
    once(qualify_sfm_game_test_name(target))
        .chain(
            companion_tests
                .iter()
                .map(|test| qualify_sfm_game_test_name(test)),
        )
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn qualify_sfm_game_test_name(name: &str) -> String {
    let normalized = normalize_sfm_game_test_name(name);
    format!("sfm:{normalized}")
}

pub(super) fn normalize_sfm_game_test_name(name: &str) -> String {
    let mut normalized = name.trim();
    if let Some(stripped) = normalized.strip_prefix("- ") {
        normalized = stripped.trim();
    }
    if let Some(stripped) = normalized.strip_prefix("sfm:") {
        normalized = stripped.trim();
    }
    normalized.to_string()
}

fn game_test_name_matches(candidate: &str, target: &str) -> bool {
    let candidate = normalize_sfm_game_test_name(candidate);
    candidate == target
        || candidate.ends_with(&format!(".{target}"))
        || candidate.ends_with(&format!(":{target}"))
}

pub(in crate::jar_build::engine) fn partition_game_test_candidates(
    candidates: &[String],
    granularity: usize,
) -> Vec<Vec<String>> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let partitions = granularity.clamp(1, candidates.len());
    let base_size = candidates.len() / partitions;
    let oversized_count = candidates.len() % partitions;
    let mut start = 0usize;
    let mut output = Vec::with_capacity(partitions);
    for index in 0..partitions {
        let size = base_size + usize::from(index < oversized_count);
        let end = start + size;
        output.push(candidates[start..end].to_vec());
        start = end;
    }
    output
}

fn game_test_candidate_complement(candidates: &[String], subset: &[String]) -> Vec<String> {
    let subset = subset.iter().map(String::as_str).collect::<BTreeSet<_>>();
    candidates
        .iter()
        .filter(|candidate| !subset.contains(candidate.as_str()))
        .cloned()
        .collect()
}

fn sanitize_filename_component(input: &str) -> String {
    let sanitized = input
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() {
        "attempt".to_string()
    } else {
        sanitized
    }
}
