use super::super::JavaAnalysisContextOutput;
use super::worker_pass::WorkerPass;
use super::worker_pass::parse_worker_pass;
use super::worker_source_file::WorkerSourceFile;
use facet::Facet;
use std::fs;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Result as IoResult;
use std::path::Path;

pub(super) const WORKER_SCHEMA: &str = "sfm.dependency-symbol-index-worker/5";

#[derive(Facet, Clone, Debug)]
pub(super) struct WorkerRequest {
    pub(super) schema: String,
    pub(super) pass: WorkerPass,
    pub(super) context: JavaAnalysisContextOutput,
    pub(super) files: Vec<WorkerSourceFile>,
    pub(super) jdk_context_path: Option<String>,
    pub(super) resolution_body_path: Option<String>,
    pub(super) output_path: String,
}

pub(super) fn read_worker_request(path: &Path) -> eyre::Result<WorkerRequest> {
    let file = File::open(path)?;
    let mut lines = BufReader::new(file).lines();
    let schema = next_worker_request_field(&mut lines, "schema")?;
    if schema != WORKER_SCHEMA {
        eyre::bail!("unsupported dependency symbol index worker schema");
    }
    let pass = parse_worker_pass(&next_worker_request_field(&mut lines, "pass")?)?;
    let context_path = next_worker_request_field(&mut lines, "context")?;
    let context: JavaAnalysisContextOutput =
        facet_json::from_str(&fs::read_to_string(context_path)?)?;
    let jdk_context = next_worker_request_field(&mut lines, "jdk-context")?;
    let resolution = next_worker_request_field(&mut lines, "resolution")?;
    let output_path = next_worker_request_field(&mut lines, "output")?;
    let mut files = Vec::new();
    for (line_index, line) in lines.enumerate() {
        let line = line?;
        let mut fields = line.split('\t');
        if fields.next() != Some("file") {
            eyre::bail!(
                "dependency symbol worker request line {} is not a file record",
                line_index + 7
            );
        }
        let Some(path) = fields.next() else {
            eyre::bail!("dependency symbol worker file record is missing its path");
        };
        let Some(report_path) = fields.next() else {
            eyre::bail!("dependency symbol worker file record is missing its report path");
        };
        let Some(source_set) = fields.next() else {
            eyre::bail!("dependency symbol worker file record is missing its source set");
        };
        if fields.next().is_some() {
            eyre::bail!("dependency symbol worker file record has extra fields");
        }
        files.push(WorkerSourceFile {
            path: path.to_owned(),
            report_path: report_path.to_owned(),
            source_set: source_set.to_owned(),
        });
    }
    Ok(WorkerRequest {
        schema,
        pass,
        context,
        files,
        jdk_context_path: (!jdk_context.is_empty()).then_some(jdk_context),
        resolution_body_path: (!resolution.is_empty()).then_some(resolution),
        output_path,
    })
}

fn next_worker_request_field(
    lines: &mut impl Iterator<Item = IoResult<String>>,
    expected: &str,
) -> eyre::Result<String> {
    let line = lines
        .next()
        .transpose()?
        .ok_or_else(|| eyre::eyre!("dependency symbol worker request is missing `{expected}`"))?;
    if expected == "schema" {
        return Ok(line);
    }
    let (name, value) = line.split_once('\t').ok_or_else(|| {
        eyre::eyre!("dependency symbol worker request field `{expected}` is malformed")
    })?;
    if name != expected {
        eyre::bail!("dependency symbol worker request expected `{expected}`, found `{name}`");
    }
    Ok(value.to_owned())
}
