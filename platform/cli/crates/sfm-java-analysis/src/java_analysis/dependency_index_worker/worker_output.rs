use super::super::DependencyJavaSymbolIndexBody;
use super::super::DiagnosticSeverity;
use super::super::JavaAnalysisContextOutput;
use super::super::JavaAnalysisDiagnosticOutput;
use super::super::JavaDependencyResolutionDefinition;
use super::super::JavaSourceFile;
use super::super::JavaSourceWorkspace;
use super::super::JavaSymbolIndex;
use super::super::JdkSourceDomainState;
use super::resolution_vocabulary::relevant_resolution_definitions;
use super::symbol_route::is_type;
use super::symbol_route::write_symbol_route;
use super::worker_pass::WorkerPass;
use super::worker_source_file::WorkerSourceFile;
use facet::Facet;
use std::fs::File;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

pub(super) const WORKER_OUTPUT_SCHEMA: &str = "sfm.dependency-symbol-index-worker-output/2";

pub(super) const WORKER_DIAGNOSTIC_LIMIT: usize = 8;

pub(super) fn append_worker_file_output(
    context: &JavaAnalysisContextOutput,
    pass: WorkerPass,
    file: WorkerSourceFile,
    source: &str,
    dependencies: &[JavaDependencyResolutionDefinition],
    body: &mut DependencyJavaSymbolIndexBody,
) -> eyre::Result<()> {
    let report_path = file.report_path.clone();
    let resolution_dependencies =
        (!dependencies.is_empty()).then(|| relevant_resolution_definitions(dependencies, source));
    let workspace = JavaSourceWorkspace {
        context: context.clone(),
        root_authorities: Vec::new(),
        files: vec![JavaSourceFile {
            absolute_path: PathBuf::from(file.path),
            root_id: "worker-shard".to_owned(),
            root_relative_path: file.report_path.clone(),
            report_path: file.report_path,
            source_set: file.source_set,
            source_override: None,
        }],
        diagnostics: Vec::new(),
        classpath_entries: Vec::new(),
        jdk_sources: JdkSourceDomainState::Disabled,
    };
    let index = JavaSymbolIndex::build_dependency_worker(
        &workspace,
        resolution_dependencies.as_deref(),
        pass == WorkerPass::Usages,
        if pass == WorkerPass::Types { 8 } else { 0 },
    )?;
    let mut file_body = index.dependency_body(&[]);
    file_body.definitions.retain(|definition| {
        definition.identifier_span.path == report_path
            && match pass {
                WorkerPass::Types => is_type(definition.symbol.kind),
                WorkerPass::Members => !is_type(definition.symbol.kind),
                WorkerPass::Usages => false,
            }
    });
    file_body
        .usages
        .retain(|usage| pass == WorkerPass::Usages && usage.span.path == report_path);
    // Type shards run before the cross-shard type table exists. The shared
    // analyzer also inspects members, so only its syntax diagnostics are
    // authoritative in this pass; member diagnostics belong to the later
    // member pass, which resolves against the completed type table.
    file_body.diagnostics.retain(|diagnostic| {
        diagnostic
            .span
            .as_ref()
            .is_none_or(|span| span.path == report_path)
            && (pass != WorkerPass::Types || diagnostic.code.starts_with("java.parse-"))
    });
    body.definitions.append(&mut file_body.definitions);
    body.usages.append(&mut file_body.usages);
    body.diagnostics.append(&mut file_body.diagnostics);
    Ok(())
}

pub(super) fn limit_worker_diagnostics(diagnostics: &mut Vec<JavaAnalysisDiagnosticOutput>) {
    diagnostics.sort();
    diagnostics.dedup();
    let suppressed = diagnostics.len().saturating_sub(WORKER_DIAGNOSTIC_LIMIT);
    diagnostics.truncate(WORKER_DIAGNOSTIC_LIMIT);
    if suppressed > 0 {
        diagnostics.push(JavaAnalysisDiagnosticOutput {
            code: "java.dependency-worker-diagnostics-suppressed".to_owned(),
            severity: DiagnosticSeverity::Warning,
            message: format!(
                "Suppressed {suppressed} additional dependency diagnostics in this worker shard"
            ),
            span: None,
        });
    }
}

pub(super) fn write_body(path: &Path, body: &DependencyJavaSymbolIndexBody) -> eyre::Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    writeln!(writer, "{WORKER_OUTPUT_SCHEMA}")?;
    for definition in &body.definitions {
        write!(writer, "definition\t")?;
        write_symbol_route(
            &mut writer,
            &definition.symbol,
            &definition.identifier_span.source_set,
        )?;
        writer.write_all(b"\t")?;
        facet_json::to_writer_std(&mut writer, definition)?;
        writer.write_all(b"\n")?;
    }
    for usage in &body.usages {
        write!(writer, "usage\t")?;
        write_symbol_route(&mut writer, &usage.target, "")?;
        writer.write_all(b"\t")?;
        facet_json::to_writer_std(&mut writer, usage)?;
        writer.write_all(b"\n")?;
    }
    write_json_records(&mut writer, "diagnostic", &body.diagnostics)?;
    writer.flush()?;
    Ok(())
}

fn write_json_records<T: Facet<'static>>(
    writer: &mut impl Write,
    record_kind: &str,
    records: &[T],
) -> eyre::Result<()> {
    for record in records {
        write!(writer, "{record_kind}\t")?;
        facet_json::to_writer_std(&mut *writer, record)?;
        writer.write_all(b"\n")?;
    }
    Ok(())
}
