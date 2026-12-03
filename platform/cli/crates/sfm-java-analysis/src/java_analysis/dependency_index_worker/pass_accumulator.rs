use super::super::DependencySymbolIndexCounts;
use super::ndjson_line::trim_line_ending;
use super::pass_output_measurements::PassOutputMeasurements;
use super::symbol_route::split_worker_symbol_route;
use super::worker_output::WORKER_OUTPUT_SCHEMA;
use eyre::WrapErr;
use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::str::from_utf8;

pub(super) struct PassAccumulator<'a> {
    pub(super) records: &'a mut BufWriter<File>,
    pub(super) resolution: Option<&'a mut BufWriter<File>>,
    pub(super) counts: &'a mut DependencySymbolIndexCounts,
    pub(super) diagnostics_seen: &'a mut BTreeSet<String>,
    pub(super) output: PassOutputMeasurements,
}

fn append_worker_output(path: &Path, accumulator: &mut PassAccumulator<'_>) -> eyre::Result<()> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 {
        eyre::bail!("dependency symbol worker output is empty");
    }
    trim_line_ending(&mut line);
    if line != WORKER_OUTPUT_SCHEMA.as_bytes() {
        eyre::bail!("unsupported dependency symbol worker output schema");
    }
    let mut line_index = 1_usize;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        line_index += 1;
        trim_line_ending(&mut line);
        if line.is_empty() {
            continue;
        }
        let Some(separator) = line.iter().position(|byte| *byte == b'\t') else {
            eyre::bail!("dependency symbol worker output line {line_index} has no record tag");
        };
        let record_kind = &line[..separator];
        let record = &line[separator + 1..];
        let emit = match record_kind {
            b"definition" => {
                let record = from_utf8(record)?;
                let (route, _) = split_worker_symbol_route(record, true)?;
                accumulator.counts.definitions = accumulator.counts.definitions.saturating_add(1);
                if let Some(writer) = accumulator.resolution.as_mut() {
                    writer.write_all(route.as_bytes())?;
                    writer.write_all(b"\n")?;
                }
                true
            }
            b"usage" => {
                let record = from_utf8(record)?;
                split_worker_symbol_route(record, false)?;
                accumulator.counts.usages = accumulator.counts.usages.saturating_add(1);
                true
            }
            b"diagnostic" => {
                let record = from_utf8(record)?;
                if accumulator.diagnostics_seen.insert(record.to_owned()) {
                    accumulator.counts.diagnostics =
                        accumulator.counts.diagnostics.saturating_add(1);
                    true
                } else {
                    false
                }
            }
            _ => {
                let record_kind = String::from_utf8_lossy(record_kind);
                eyre::bail!(
                    "dependency symbol worker output line {line_index} has unknown record tag `{record_kind}`"
                );
            }
        };
        if emit {
            accumulator.records.write_all(&line)?;
            accumulator.records.write_all(b"\n")?;
        }
    }
    Ok(())
}

pub(super) fn consume_worker_output(
    path: &Path,
    accumulator: &mut PassAccumulator<'_>,
) -> eyre::Result<u64> {
    let output_bytes = fs::metadata(path)
        .wrap_err_with(|| format!("Failed to measure worker spool {}", path.display()))?
        .len();
    accumulator.output.observe_worker_output(output_bytes)?;
    append_worker_output(path, accumulator)?;
    fs::remove_file(path).wrap_err_with(|| {
        format!(
            "Failed to remove consumed dependency symbol worker spool {}",
            path.display()
        )
    })?;
    accumulator.output.successful_workers += 1;
    Ok(output_bytes)
}
