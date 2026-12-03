use super::super::DependencyJavaSymbolIndexBody;
use super::super::JavaAnalysisContextOutput;
use super::super::JavaDependencyResolutionDefinition;
use super::super::JavaFileFactDetail;
use super::super::JavaFileFactsInput;
use super::super::JdkSourceDomainState;
use super::super::extract_java_file_facts_from_text_with_detail;
use super::super::jdk_resolution_definitions;
use super::resolution_index::read_resolution_body_relevant;
use super::resolution_vocabulary::java_identifier_tokens;
use super::resolution_vocabulary::java_member_access_tokens;
use super::worker_output::WORKER_DIAGNOSTIC_LIMIT;
use super::worker_output::append_worker_file_output;
use super::worker_output::limit_worker_diagnostics;
use super::worker_output::write_body;
use super::worker_pass::WorkerPass;
use super::worker_pass_execution::WORKER_CHUNK_SIZE;
use super::worker_process::WORKER_ENV;
use super::worker_request::WorkerRequest;
use super::worker_request::read_worker_request;
use super::worker_source_file::WorkerSourceFile;
use crate::cancellation::CancellationToken;
use std::collections::BTreeSet;
use std::env::var_os;
use std::fs;
use std::io::Result as IoResult;
use std::path::Path;

/// Handle the private worker environment before public CLI parsing.
///
/// # Errors
///
/// Returns an error when the request or output cannot be read, indexed, or written.
pub fn run_dependency_index_worker_from_env() -> eyre::Result<bool> {
    let Some(request_path) = var_os(WORKER_ENV) else {
        return Ok(false);
    };
    let request = read_worker_request(Path::new(&request_path))?;
    run_worker_request(request)?;
    Ok(true)
}

pub(super) fn run_worker_request(request: WorkerRequest) -> eyre::Result<()> {
    if request.files.len() > WORKER_CHUNK_SIZE {
        eyre::bail!(
            "dependency symbol index worker received {} files; maximum is {}",
            request.files.len(),
            WORKER_CHUNK_SIZE
        );
    }
    let source_texts = request
        .files
        .iter()
        .map(|file| fs::read_to_string(&file.path))
        .collect::<IoResult<Vec<_>>>()?;
    let jdk_sources = if request.pass == WorkerPass::Types {
        JdkSourceDomainState::Disabled
    } else {
        request
            .jdk_context_path
            .as_deref()
            .map(Path::new)
            .map(JdkSourceDomainState::read_worker_context)
            .transpose()?
            .unwrap_or(JdkSourceDomainState::Disabled)
    };
    let resolution_identifiers = source_texts
        .iter()
        .flat_map(|source| java_identifier_tokens(source))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let resolution_member_accesses = source_texts
        .iter()
        .flat_map(|source| java_member_access_tokens(source))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let mut dependencies = request
        .resolution_body_path
        .as_deref()
        .map(|path| {
            read_resolution_body_relevant(
                path,
                &resolution_identifiers,
                &resolution_member_accesses,
            )
        })
        .transpose()?
        .unwrap_or_default();
    dependencies.extend(worker_jdk_resolution_definitions(
        &request.context,
        &request.files,
        &source_texts,
        &jdk_sources,
    )?);
    dependencies.sort();
    dependencies.dedup();
    let mut body = DependencyJavaSymbolIndexBody::new(Vec::new(), Vec::new(), Vec::new());
    for (file, source) in request.files.into_iter().zip(source_texts) {
        append_worker_file_output(
            &request.context,
            request.pass,
            file,
            &source,
            &dependencies,
            &mut body,
        )?;
    }
    limit_worker_diagnostics(&mut body.diagnostics);
    let body = DependencyJavaSymbolIndexBody::new(body.definitions, body.usages, body.diagnostics);
    write_body(Path::new(&request.output_path), &body)?;
    Ok(())
}

fn worker_jdk_resolution_definitions(
    context: &JavaAnalysisContextOutput,
    files: &[WorkerSourceFile],
    source_texts: &[String],
    jdk_sources: &JdkSourceDomainState,
) -> eyre::Result<Vec<JavaDependencyResolutionDefinition>> {
    if !matches!(jdk_sources, JdkSourceDomainState::Ready(_)) {
        return Ok(Vec::new());
    }
    let mut project_facts = Vec::with_capacity(files.len());
    for (sequence, (file, source)) in files.iter().zip(source_texts).enumerate() {
        let visible_source_sets = context
            .source_sets
            .iter()
            .find(|source_set| source_set.id == file.source_set)
            .map_or_else(
                || vec![file.source_set.clone()],
                |source_set| source_set.visible_source_sets.clone(),
            );
        let mut facts = extract_java_file_facts_from_text_with_detail(
            JavaFileFactsInput {
                sequence: u64::try_from(sequence).unwrap_or(u64::MAX),
                report_path: &file.report_path,
                source_set: &file.source_set,
                visible_source_sets: &visible_source_sets,
            },
            source.clone(),
            Some(WORKER_DIAGNOSTIC_LIMIT),
            JavaFileFactDetail::Declarations,
        )?;
        // JDK candidate discovery needs imports and referenced type names, not
        // retained project declarations. Release those owned collections before
        // the worker materializes the small set of selected JDK source facts.
        facts.types.clear();
        facts.fields.clear();
        facts.callables.clear();
        facts.diagnostics.clear();
        project_facts.push(facts);
    }
    let visible_source_sets = context
        .source_sets
        .iter()
        .map(|source_set| source_set.id.clone())
        .collect::<Vec<_>>();
    let jdk_facts = jdk_sources.facts_for_project(
        &project_facts,
        u64::try_from(project_facts.len()).unwrap_or(u64::MAX),
        &visible_source_sets,
        &CancellationToken::new(),
    )?;
    Ok(jdk_resolution_definitions(&jdk_facts))
}
