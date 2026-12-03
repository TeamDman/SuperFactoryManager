use super::worker_pass::WorkerPass;
use super::worker_pass::worker_pass_name;
use super::worker_request::WORKER_SCHEMA;
use super::worker_source_file::WorkerSourceFile;
use std::fs::File;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;

pub(super) struct WorkerInvocation {
    pub(super) pass: WorkerPass,
    pub(super) files: Vec<WorkerSourceFile>,
    pub(super) jdk_context_path: Option<String>,
    pub(super) resolution_body_path: Option<String>,
    pub(super) output_path: String,
}

pub(super) fn write_worker_request(
    path: &Path,
    request: &WorkerInvocation,
    context_path: &Path,
) -> eyre::Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    writeln!(writer, "{WORKER_SCHEMA}")?;
    write_worker_request_field(&mut writer, "pass", worker_pass_name(request.pass))?;
    write_worker_request_field(&mut writer, "context", &context_path.display().to_string())?;
    write_worker_request_field(
        &mut writer,
        "jdk-context",
        request.jdk_context_path.as_deref().unwrap_or_default(),
    )?;
    write_worker_request_field(
        &mut writer,
        "resolution",
        request.resolution_body_path.as_deref().unwrap_or_default(),
    )?;
    write_worker_request_field(&mut writer, "output", &request.output_path)?;
    for source in &request.files {
        for value in [&source.path, &source.report_path, &source.source_set] {
            validate_worker_request_value(value)?;
        }
        writeln!(
            writer,
            "file\t{}\t{}\t{}",
            source.path, source.report_path, source.source_set
        )?;
    }
    writer.flush()?;
    Ok(())
}

fn write_worker_request_field(
    writer: &mut impl Write,
    name: &str,
    value: &str,
) -> eyre::Result<()> {
    validate_worker_request_value(value)?;
    writeln!(writer, "{name}\t{value}")?;
    Ok(())
}

fn validate_worker_request_value(value: &str) -> eyre::Result<()> {
    if value.contains(['\t', '\r', '\n']) {
        eyre::bail!("dependency symbol worker request value contains a tab or newline");
    }
    Ok(())
}
