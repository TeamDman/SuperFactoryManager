use super::super::DependencyJavaSymbolIndexStreamHeader;
use super::super::DependencySymbolIndexCounts;
use super::super::DependencySymbolIndexIdentity;
use super::super::JavaDependencyResolutionDefinition;
use super::super::JavaSourceWorkspace;
use super::dependency_index_build_artifacts::DependencyIndexBuildArtifacts;
use super::resolution_index::RESOLUTION_SCHEMA;
use super::resolution_index::combine_resolution_files;
use super::resolution_index::write_resolution_index;
use super::worker_pass::WorkerPass;
use super::worker_pass_execution::run_pass;
use crate::cancellation::CancellationToken;
use std::collections::BTreeSet;
use std::env::var_os;
use std::fs::File;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

const KEEP_FAILED_WORKDIR_ENV: &str = "SFM_KEEP_FAILED_DEPENDENCY_INDEX_WORKDIR";

/// Build a dependency index through short-lived, fixed-size worker processes.
/// The operating system reclaims each parser heap between shards.
///
/// # Errors
///
/// Returns an error when a worker cannot start, is cancelled, exits
/// unsuccessfully, or emits invalid typed output.
pub fn build_dependency_index_sharded(
    workspace: &JavaSourceWorkspace,
    identity: &DependencySymbolIndexIdentity,
    cancellation_token: &CancellationToken,
) -> eyre::Result<DependencyIndexBuildArtifacts> {
    build_java_index_sharded(workspace, identity, &[], true, cancellation_token)
}

/// Build a live query index through the same short-lived parser workers used
/// by dependency refresh. `external_resolution` supplies lockfile-pinned
/// declarations for resolving live signatures without retaining dependency
/// syntax trees in the query process.
/// # Errors
/// Returns an error if an index shard cannot be built, verified, or merged.
pub fn build_java_index_sharded(
    workspace: &JavaSourceWorkspace,
    identity: &DependencySymbolIndexIdentity,
    external_resolution: &[JavaDependencyResolutionDefinition],
    include_usages: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<DependencyIndexBuildArtifacts> {
    let temporary = tempfile::tempdir()?;
    let result = build_java_index_sharded_in_temp(
        workspace,
        identity,
        external_resolution,
        include_usages,
        cancellation_token,
        temporary.path(),
    );
    match result {
        Ok((records_path, counts)) => Ok(DependencyIndexBuildArtifacts {
            _temporary: temporary,
            records_path,
            counts,
        }),
        Err(error) if var_os(KEEP_FAILED_WORKDIR_ENV).is_some() => {
            let preserved = temporary.keep();
            Err(error.wrap_err(format!(
                "preserved failed dependency-index work directory at {} because {KEEP_FAILED_WORKDIR_ENV} is set",
                preserved.display()
            )))
        }
        Err(error) => Err(error),
    }
}

fn build_java_index_sharded_in_temp(
    workspace: &JavaSourceWorkspace,
    identity: &DependencySymbolIndexIdentity,
    external_resolution: &[JavaDependencyResolutionDefinition],
    include_usages: bool,
    cancellation_token: &CancellationToken,
    temporary: &Path,
) -> eyre::Result<(PathBuf, DependencySymbolIndexCounts)> {
    let context_path = temporary.join("context.json");
    let mut context_writer = BufWriter::new(File::create(&context_path)?);
    facet_json::to_writer_std(&mut context_writer, &workspace.context)?;
    context_writer.flush()?;
    drop(context_writer);
    let jdk_context_path = temporary.join("jdk-context.json");
    let jdk_context_path = workspace
        .jdk_sources
        .write_worker_context(&jdk_context_path)?
        .then_some(jdk_context_path);
    let records_path = temporary.join("records.ndjson");
    let mut records = BufWriter::new(File::create(&records_path)?);
    facet_json::to_writer_std(
        &mut records,
        &DependencyJavaSymbolIndexStreamHeader::new(identity.clone()),
    )?;
    records.write_all(b"\n")?;
    let mut counts = DependencySymbolIndexCounts {
        source_files: u64::try_from(workspace.files.len()).unwrap_or(u64::MAX),
        definitions: 0,
        usages: 0,
        diagnostics: 0,
    };
    let mut diagnostics_seen = BTreeSet::new();

    let external_path = temporary.join("external.tsv");
    write_resolution_index(&external_path, external_resolution)?;
    let types_path = temporary.join("types.tsv");
    run_resolution_pass(
        WorkerPass::Types,
        workspace,
        None,
        temporary,
        &context_path,
        jdk_context_path.as_deref(),
        cancellation_token,
        &mut records,
        &types_path,
        &mut counts,
        &mut diagnostics_seen,
    )?;

    let member_input_path = temporary.join("member-input.tsv");
    combine_resolution_files(&[&types_path, &external_path], &member_input_path)?;
    let members_path = temporary.join("members.tsv");
    run_resolution_pass(
        WorkerPass::Members,
        workspace,
        Some(&member_input_path),
        temporary,
        &context_path,
        jdk_context_path.as_deref(),
        cancellation_token,
        &mut records,
        &members_path,
        &mut counts,
        &mut diagnostics_seen,
    )?;

    let definitions_path = temporary.join("definitions.tsv");
    combine_resolution_files(
        &[&types_path, &members_path, &external_path],
        &definitions_path,
    )?;
    if include_usages {
        run_pass(
            WorkerPass::Usages,
            workspace,
            Some(&definitions_path),
            temporary,
            &context_path,
            jdk_context_path.as_deref(),
            cancellation_token,
            &mut records,
            None,
            &mut counts,
            &mut diagnostics_seen,
        )?;
    }
    records.flush()?;
    Ok((records_path, counts))
}

#[expect(
    clippy::too_many_arguments,
    reason = "one resolution pass owns the worker paths, cancellation, and typed output sinks"
)]
fn run_resolution_pass(
    pass: WorkerPass,
    workspace: &JavaSourceWorkspace,
    resolution_body_path: Option<&Path>,
    temporary: &Path,
    context_path: &Path,
    jdk_context_path: Option<&Path>,
    cancellation_token: &CancellationToken,
    records: &mut BufWriter<File>,
    output_path: &Path,
    counts: &mut DependencySymbolIndexCounts,
    diagnostics_seen: &mut BTreeSet<String>,
) -> eyre::Result<()> {
    let mut resolution = BufWriter::new(File::create(output_path)?);
    writeln!(resolution, "{RESOLUTION_SCHEMA}")?;
    run_pass(
        pass,
        workspace,
        resolution_body_path,
        temporary,
        context_path,
        jdk_context_path,
        cancellation_token,
        records,
        Some(&mut resolution),
        counts,
        diagnostics_seen,
    )?;
    resolution.flush()?;
    Ok(())
}
