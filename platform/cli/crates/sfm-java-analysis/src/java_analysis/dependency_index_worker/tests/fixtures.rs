use super::super::super::DependencyJavaSymbolIndexBody;
use super::super::super::JavaAnalysisContextOutput;
use super::super::super::JavaDependencyResolutionDefinition;
use super::super::super::JavaSymbolDefinitionOutput;
use super::super::resolution_index::RESOLUTION_SCHEMA;
use super::super::resolution_index::read_resolution_body_filtered;
use super::super::symbol_route::split_worker_symbol_route;
use super::super::symbol_route::write_symbol_route;
use super::super::worker_output::WORKER_OUTPUT_SCHEMA;
use crate::java_analysis::JavaClasspathMode;
use std::fs;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;

pub(super) fn read_legacy_body(
    path: impl AsRef<Path>,
) -> eyre::Result<DependencyJavaSymbolIndexBody> {
    Ok(facet_json::from_str(&fs::read_to_string(path)?)?)
}

pub(super) fn context() -> JavaAnalysisContextOutput {
    JavaAnalysisContextOutput {
        branch: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        java_release: "17".to_owned(),
        jdk: "java-17".to_owned(),
        source_roots: Vec::new(),
        source_sets: Vec::new(),
        source_exclusions: Vec::new(),
        classpath_mode: JavaClasspathMode::Isolated,
        classpath_fingerprint: "blake3:isolated".to_owned(),
        parser_fingerprint: String::new(),
        index_fingerprint: String::new(),
    }
}

pub(super) fn read_body(path: impl AsRef<Path>) -> eyre::Result<DependencyJavaSymbolIndexBody> {
    let file = File::open(path)?;
    let mut lines = BufReader::new(file).lines();
    let schema = lines
        .next()
        .transpose()?
        .ok_or_else(|| eyre::eyre!("dependency symbol worker output is empty"))?;
    if schema != WORKER_OUTPUT_SCHEMA {
        eyre::bail!("unsupported dependency symbol worker output schema");
    }
    let mut definitions = Vec::new();
    let mut usages = Vec::new();
    let mut diagnostics = Vec::new();
    for (line_index, line) in lines.enumerate() {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let (record_kind, record) = line.split_once('\t').ok_or_else(|| {
            eyre::eyre!(
                "dependency symbol worker output line {} has no record tag",
                line_index + 2
            )
        })?;
        match record_kind {
            "definition" => {
                let (_, json) = split_worker_symbol_route(record, true)?;
                definitions.push(facet_json::from_str(json)?);
            }
            "usage" => {
                let (_, json) = split_worker_symbol_route(record, false)?;
                usages.push(facet_json::from_str(json)?);
            }
            "diagnostic" => diagnostics.push(facet_json::from_str(record)?),
            _ => {
                eyre::bail!(
                    "dependency symbol worker output line {} has unknown record tag `{record_kind}`",
                    line_index + 2
                );
            }
        }
    }
    Ok(DependencyJavaSymbolIndexBody::new(
        definitions,
        usages,
        diagnostics,
    ))
}

pub(super) fn read_resolution_body(
    path: impl AsRef<Path>,
) -> eyre::Result<Vec<JavaDependencyResolutionDefinition>> {
    read_resolution_body_filtered(path, None)
}

pub(super) fn write_resolution_body(
    path: &Path,
    definitions: &[JavaSymbolDefinitionOutput],
) -> eyre::Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    writeln!(writer, "{RESOLUTION_SCHEMA}")?;
    for definition in definitions {
        write_resolution_definition(&mut writer, definition)?;
    }
    writer.flush()?;
    Ok(())
}

fn write_resolution_definition(
    writer: &mut impl Write,
    definition: &JavaSymbolDefinitionOutput,
) -> eyre::Result<()> {
    write_symbol_route(
        writer,
        &definition.symbol,
        &definition.identifier_span.source_set,
    )?;
    writer.write_all(b"\n")?;
    Ok(())
}
