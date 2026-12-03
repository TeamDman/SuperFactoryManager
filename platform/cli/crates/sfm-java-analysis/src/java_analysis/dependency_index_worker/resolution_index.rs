use super::super::JavaDependencyResolutionDefinition;
use super::super::JavaSymbolIdentityOutput;
use super::ndjson_line::trim_line_ending;
use super::resolution_vocabulary::resolution_definition_is_relevant;
use super::symbol_route::parse_resolution_kind;
use super::symbol_route::write_symbol_route;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::str::from_utf8;

pub(super) const RESOLUTION_SCHEMA: &str = "sfm.dependency-symbol-resolution-index/3";

pub(super) fn write_resolution_index(
    path: &Path,
    definitions: &[JavaDependencyResolutionDefinition],
) -> eyre::Result<()> {
    let mut writer = BufWriter::new(File::create(path)?);
    writeln!(writer, "{RESOLUTION_SCHEMA}")?;
    for definition in definitions {
        write_symbol_route(&mut writer, &definition.symbol, &definition.source_set)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}

pub(super) fn combine_resolution_files(inputs: &[&Path], output: &Path) -> eyre::Result<()> {
    let mut writer = BufWriter::new(File::create(output)?);
    writeln!(writer, "{RESOLUTION_SCHEMA}")?;
    for input in inputs {
        copy_resolution_rows(input, &mut writer)?;
    }
    writer.flush()?;
    Ok(())
}

fn copy_resolution_rows(path: &Path, writer: &mut impl Write) -> eyre::Result<()> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 {
        eyre::bail!("dependency symbol resolution index is empty");
    }
    trim_line_ending(&mut line);
    if line != RESOLUTION_SCHEMA.as_bytes() {
        eyre::bail!("unsupported dependency symbol resolution index schema");
    }
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        writer.write_all(&line)?;
        if line.last() != Some(&b'\n') {
            writer.write_all(b"\n")?;
        }
    }
    Ok(())
}

pub(super) fn read_resolution_body_relevant(
    path: impl AsRef<Path>,
    identifiers: &BTreeSet<String>,
    member_accesses: &BTreeSet<String>,
) -> eyre::Result<Vec<JavaDependencyResolutionDefinition>> {
    read_resolution_body_filtered(path, Some((identifiers, member_accesses)))
}

pub(super) fn read_resolution_body_filtered(
    path: impl AsRef<Path>,
    vocabulary: Option<(&BTreeSet<String>, &BTreeSet<String>)>,
) -> eyre::Result<Vec<JavaDependencyResolutionDefinition>> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line)? == 0 {
        eyre::bail!("dependency symbol resolution index is empty");
    }
    trim_line_ending(&mut line);
    if line != RESOLUTION_SCHEMA.as_bytes() {
        eyre::bail!("unsupported dependency symbol resolution index schema");
    }
    let mut definitions = Vec::new();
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
        let record = from_utf8(&line)?;
        let mut fields = record.split('\t');
        let kind = fields.next().unwrap_or_default();
        let owner = fields.next().unwrap_or_default();
        let name = fields.next().unwrap_or_default();
        let descriptor = fields.next().unwrap_or_default();
        let qualified_name = fields.next().unwrap_or_default();
        let source_set = fields.next().unwrap_or_default();
        if fields.next().is_some() {
            eyre::bail!(
                "dependency symbol resolution index line {line_index} has more than 6 fields"
            );
        }
        let kind = parse_resolution_kind(kind)?;
        if owner.is_empty() || name.is_empty() || qualified_name.is_empty() || source_set.is_empty()
        {
            eyre::bail!(
                "dependency symbol resolution index line {} contains an empty required field",
                line_index
            );
        }
        if vocabulary.is_some_and(|(identifiers, member_accesses)| {
            !resolution_definition_is_relevant(kind, owner, name, identifiers, member_accesses)
        }) {
            continue;
        }
        definitions.push(JavaDependencyResolutionDefinition {
            symbol: JavaSymbolIdentityOutput {
                kind,
                owner: owner.to_owned(),
                name: name.to_owned(),
                descriptor: (!descriptor.is_empty()).then(|| descriptor.to_owned()),
                qualified_name: qualified_name.to_owned(),
            },
            source_set: source_set.to_owned(),
        });
    }
    Ok(definitions)
}
