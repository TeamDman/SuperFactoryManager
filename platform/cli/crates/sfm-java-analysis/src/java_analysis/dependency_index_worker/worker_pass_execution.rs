use super::super::DependencySymbolIndexCounts;
use super::super::JavaSourceFile;
use super::super::JavaSourceWorkspace;
use super::pass_accumulator::PassAccumulator;
use super::pass_accumulator::consume_worker_output;
use super::pass_output_measurements::PassOutputMeasurements;
use super::worker_invocation::WorkerInvocation;
use super::worker_invocation::write_worker_request;
use super::worker_memory_limit::WORKER_MEMORY_LIMIT_BYTES;
use super::worker_pass::WorkerPass;
use super::worker_process::run_worker;
use super::worker_source_file::WorkerSourceFile;
use crate::cancellation::CancellationToken;
use eyre::WrapErr;
use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

pub(super) const WORKER_CHUNK_SIZE: usize = 32;

#[expect(
    clippy::too_many_arguments,
    reason = "one pass explicitly owns its workspace, worker protocol paths, cancellation, and output evidence"
)]
pub(super) fn run_pass(
    pass: WorkerPass,
    workspace: &JavaSourceWorkspace,
    resolution_body_path: Option<&Path>,
    temporary: &Path,
    context_path: &Path,
    jdk_context_path: Option<&Path>,
    cancellation_token: &CancellationToken,
    records: &mut BufWriter<File>,
    resolution: Option<&mut BufWriter<File>>,
    counts: &mut DependencySymbolIndexCounts,
    diagnostics_seen: &mut BTreeSet<String>,
) -> eyre::Result<()> {
    let mut accumulator = PassAccumulator {
        records,
        resolution,
        counts,
        diagnostics_seen,
        output: PassOutputMeasurements::default(),
    };
    let chunks = workspace
        .files
        .chunks(WORKER_CHUNK_SIZE)
        .collect::<Vec<_>>();
    for (chunk_index, chunk) in chunks.iter().enumerate() {
        run_pass_chunk(
            pass,
            resolution_body_path,
            temporary,
            context_path,
            jdk_context_path,
            cancellation_token,
            chunk,
            &chunk_index.to_string(),
            chunk_index + 1,
            chunks.len(),
            &mut accumulator,
        )?;
        tracing::info!(
            target: "sfm::java_analysis",
            pass = ?pass,
            completed = chunk_index + 1,
            total = chunks.len(),
            "dependency symbol index worker progress"
        );
    }
    tracing::info!(
        target: "sfm::java_analysis",
        pass = ?pass,
        successful_workers = accumulator.output.successful_workers,
        streamed_output_bytes = accumulator.output.streamed_bytes,
        largest_worker_output_bytes = accumulator.output.largest_worker_bytes,
        "dependency symbol index pass completed through bounded worker spools"
    );
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "recursive worker bisection carries explicit pass and evidence context"
)]
fn run_pass_chunk(
    pass: WorkerPass,
    resolution_body_path: Option<&Path>,
    temporary: &Path,
    context_path: &Path,
    jdk_context_path: Option<&Path>,
    cancellation_token: &CancellationToken,
    files: &[JavaSourceFile],
    shard: &str,
    initial_chunk: usize,
    initial_chunk_count: usize,
    accumulator: &mut PassAccumulator<'_>,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let request_path = temporary.join(format!("{pass:?}-{shard}-request.json"));
    let output_path = temporary.join(format!("{pass:?}-{shard}-output.json"));
    let request = WorkerInvocation {
        pass,
        files: files
            .iter()
            .map(|file| WorkerSourceFile {
                path: file.absolute_path.display().to_string(),
                report_path: file.report_path.clone(),
                source_set: file.source_set.clone(),
            })
            .collect(),
        jdk_context_path: jdk_context_path.map(|path| path.display().to_string()),
        resolution_body_path: resolution_body_path.map(|path| path.display().to_string()),
        output_path: output_path.display().to_string(),
    };
    write_worker_request(&request_path, &request, context_path)?;
    if let Some(status) = run_worker(&request_path, cancellation_token).wrap_err_with(|| {
        format!(
            "dependency symbol index {pass:?} pass worker infrastructure failed; request={} output={}",
            request_path.display(),
            output_path.display()
        )
    })? {
        if files.len() > 1 {
            let split = files.len() / 2;
            tracing::warn!(
                target: "sfm::java_analysis",
                pass = ?pass,
                shard,
                source_count = files.len(),
                %status,
                "dependency symbol index worker failed; retrying deterministic half-shards"
            );
            run_pass_chunk(
                pass,
                resolution_body_path,
                temporary,
                context_path,
                jdk_context_path,
                cancellation_token,
                &files[..split],
                &format!("{shard}a"),
                initial_chunk,
                initial_chunk_count,
                accumulator,
            )?;
            return run_pass_chunk(
                pass,
                resolution_body_path,
                temporary,
                context_path,
                jdk_context_path,
                cancellation_token,
                &files[split..],
                &format!("{shard}b"),
                initial_chunk,
                initial_chunk_count,
                accumulator,
            );
        }
        eyre::bail!(
            "dependency symbol index {pass:?} pass worker for one source exited with {status}; request={} output={}; each worker is limited to {} bytes",
            request_path.display(),
            output_path.display(),
            WORKER_MEMORY_LIMIT_BYTES
        );
    }
    let output_bytes = consume_worker_output(&output_path, accumulator)?;
    fs::remove_file(&request_path).wrap_err_with(|| {
        format!(
            "Failed to remove consumed dependency symbol worker request {}",
            request_path.display()
        )
    })?;
    tracing::info!(
        target: "sfm::java_analysis",
        pass = ?pass,
        shard,
        source_count = files.len(),
        output_bytes,
        successful_workers = accumulator.output.successful_workers,
        pass_streamed_output_bytes = accumulator.output.streamed_bytes,
        initial_chunk,
        initial_chunk_count,
        "dependency symbol index worker shard completed"
    );
    Ok(())
}
