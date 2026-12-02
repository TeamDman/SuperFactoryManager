use super::JavaDefinitionResolutionSurface;
use super::JavaUsageResolutionTelemetry;
use super::collect_file_usages::collect_selected_file_usages;
use super::java_index_model::JavaIndexModel;
use super::usage_at_position_scan::USAGE_AT_POSITION_MAX_DIAGNOSTICS;
use super::usage_at_position_scan::UsageAtPositionScan;
use super::usage_target_cache::UsageTargetCache;
use crate::cancellation::CancellationToken;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::syntax::JavaSyntaxFile;
use crate::java_analysis::usage_at_position::USAGE_AT_POSITION_MAX_RESULTS;
use eyre::Ok as eyre_ok;
use eyre::Result;
use rayon::ThreadPool;
use rayon::ThreadPoolBuilder;
use rayon::iter::IntoParallelRefIterator;
use rayon::iter::ParallelIterator;
use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::TryLockError;
use std::thread::available_parallelism;
use std::thread::park_timeout;
use std::time::Duration;
use std::time::Instant;

/// Exact-target reference results cached against one immutable linked surface.
///
/// A previous implementation eagerly retained usages for every symbol in the
/// workspace. The real SFM/JDK surface peaked above 50 GiB. This cache instead
/// keeps only symbols the user actually requests. A cheap, correctness-safe
/// identifier prefilter narrows semantic parsing to candidate files; the full
/// resolver still verifies every retained row.
pub(crate) struct JavaUsageResolutionSurface {
    targets: Mutex<UsageTargetCache>,
    pool: ThreadPool,
}

impl JavaUsageResolutionSurface {
    pub(crate) fn new() -> Result<Arc<Self>> {
        let worker_count = available_parallelism().map_or(1, NonZeroUsize::get).min(16);
        let pool = ThreadPoolBuilder::new()
            .num_threads(worker_count)
            .thread_name(|index| format!("sfm-java-usage-target-{index}"))
            .build()?;
        Ok(Arc::new(Self {
            targets: Mutex::new(UsageTargetCache::default()),
            pool,
        }))
    }

    pub(super) fn selected_or_build(
        &self,
        resolution: &Arc<JavaDefinitionResolutionSurface>,
        files: &[JavaSourceFile],
        sources: &[String],
        target: &JavaSymbolIdentityOutput,
        cancellation_token: &CancellationToken,
    ) -> Result<(UsageAtPositionScan, JavaUsageResolutionTelemetry)> {
        cancellation_token.bail_if_cancelled()?;
        let mut targets = loop {
            match self.targets.try_lock() {
                Ok(targets) => break targets,
                Err(TryLockError::WouldBlock) => {
                    cancellation_token.bail_if_cancelled()?;
                    park_timeout(Duration::from_millis(2));
                }
                Err(TryLockError::Poisoned(poisoned)) => {
                    break poisoned.into_inner();
                }
            }
        };
        if let Some(cached) = targets.get(target) {
            let (cache_entries, cache_retained_bytes, cache_evictions) = targets.telemetry();
            return Ok((
                cached.as_ref().clone(),
                JavaUsageResolutionTelemetry {
                    target_cache_hits: 1,
                    retained_rows: cached.usages.len().try_into().unwrap_or(u64::MAX),
                    discarded_candidates: cached.discarded_candidate_count,
                    cache_entries,
                    cache_retained_bytes,
                    cache_evictions,
                    ..JavaUsageResolutionTelemetry::default()
                },
            ));
        }

        let started = Instant::now();
        let needle = usage_candidate_identifier(target);
        let candidate_indices = sources
            .iter()
            .enumerate()
            .filter_map(|(index, source)| {
                source_contains_java_identifier(source, needle).then_some(index)
            })
            .collect::<Vec<_>>();
        let selected = BTreeSet::from([target.clone()]);
        let scan = self.pool.install(|| {
            candidate_indices
                .par_iter()
                .map(|index| {
                    cancellation_token.bail_if_cancelled()?;
                    let mut file = files[*index].clone();
                    file.source_override = Some(sources[*index].clone());
                    let parsed = JavaSyntaxFile::parse_with_diagnostic_limit(
                        &file,
                        Some(USAGE_AT_POSITION_MAX_DIAGNOSTICS),
                    )?;
                    let mut diagnostics = parsed.diagnostics.clone();
                    let model = JavaIndexModel {
                        files: vec![parsed],
                        resolution: Arc::clone(resolution),
                    };
                    let (usages, mut usage_diagnostics, _, discarded_candidates) =
                        collect_selected_file_usages(
                            &model,
                            0,
                            &selected,
                            USAGE_AT_POSITION_MAX_RESULTS,
                            USAGE_AT_POSITION_MAX_DIAGNOSTICS,
                            cancellation_token,
                        )?;
                    diagnostics.append(&mut usage_diagnostics);
                    let mut partial = UsageAtPositionScan::new();
                    partial.discarded_candidate_count = discarded_candidates;
                    for usage in usages {
                        partial.record_usage(usage);
                    }
                    for diagnostic in diagnostics {
                        partial.record_diagnostic(diagnostic);
                    }
                    cancellation_token.bail_if_cancelled()?;
                    eyre_ok(partial)
                })
                .try_reduce(UsageAtPositionScan::new, |mut left, right| {
                    left.merge(right);
                    Ok(left)
                })
        })?;
        cancellation_token.bail_if_cancelled()?;
        targets.insert(target.clone(), Arc::new(scan.clone()));
        let (cache_entries, cache_retained_bytes, cache_evictions) = targets.telemetry();
        let telemetry = JavaUsageResolutionTelemetry {
            target_cache_hits: 0,
            target_build_micros: started.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
            candidate_files: candidate_indices.len().try_into().unwrap_or(u64::MAX),
            parsed_files: candidate_indices.len().try_into().unwrap_or(u64::MAX),
            retained_rows: scan.usages.len().try_into().unwrap_or(u64::MAX),
            discarded_candidates: scan.discarded_candidate_count,
            cache_entries,
            cache_retained_bytes,
            cache_evictions,
        };
        Ok((scan, telemetry))
    }
}

fn usage_candidate_identifier(target: &JavaSymbolIdentityOutput) -> &str {
    if target.kind == JavaSymbolKind::Constructor {
        target.owner.rsplit('.').next().unwrap_or(&target.name)
    } else {
        &target.name
    }
}

fn source_contains_java_identifier(source: &str, needle: &str) -> bool {
    if needle.is_empty() || !needle.is_ascii() {
        return true;
    }
    source.match_indices(needle).any(|(start, matched)| {
        let before = start.checked_sub(1).map(|index| source.as_bytes()[index]);
        let after = source.as_bytes().get(start + matched.len()).copied();
        !before.is_some_and(is_java_identifier_byte) && !after.is_some_and(is_java_identifier_byte)
    })
}

fn is_java_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}
