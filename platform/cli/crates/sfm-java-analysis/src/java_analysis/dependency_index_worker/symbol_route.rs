use super::super::JavaSymbolIdentityOutput;
use super::super::JavaSymbolKind;
use std::io::Write;

pub(super) fn split_worker_symbol_route(
    record: &str,
    require_source_set: bool,
) -> eyre::Result<(&str, &str)> {
    let (route, json) = record
        .rsplit_once('\t')
        .ok_or_else(|| eyre::eyre!("dependency symbol routed record is missing its JSON body"))?;
    validate_symbol_route(route, require_source_set)?;
    if json.is_empty() {
        eyre::bail!("dependency symbol routed record has an empty JSON body");
    }
    Ok((route, json))
}

fn validate_symbol_route(record: &str, require_source_set: bool) -> eyre::Result<()> {
    let mut fields = record.split('\t');
    let Some(kind) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is empty");
    };
    let Some(owner) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is missing owner");
    };
    let Some(name) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is missing name");
    };
    let Some(_descriptor) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is missing descriptor");
    };
    let Some(qualified_name) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is missing qualified name");
    };
    let Some(source_set) = fields.next() else {
        eyre::bail!("dependency symbol resolution record is missing source set");
    };
    if fields.next().is_some() {
        eyre::bail!("dependency symbol resolution record has extra fields");
    }
    parse_resolution_kind(kind)?;
    if owner.is_empty() || name.is_empty() || qualified_name.is_empty() {
        eyre::bail!("dependency symbol resolution record contains an empty required field");
    }
    if require_source_set == source_set.is_empty() {
        eyre::bail!("dependency symbol routed record has an invalid source-set field");
    }
    Ok(())
}

pub(super) fn write_symbol_route(
    writer: &mut impl Write,
    symbol: &JavaSymbolIdentityOutput,
    source_set: &str,
) -> eyre::Result<()> {
    let fields = [
        resolution_kind(symbol.kind),
        &symbol.owner,
        &symbol.name,
        symbol.descriptor.as_deref().unwrap_or_default(),
        &symbol.qualified_name,
        source_set,
    ];
    if fields
        .iter()
        .any(|field| field.contains(['\t', '\r', '\n']))
    {
        eyre::bail!("dependency symbol resolution field contains a tab or newline");
    }
    write!(writer, "{}", fields.join("\t"))?;
    Ok(())
}

const fn resolution_kind(kind: JavaSymbolKind) -> &'static str {
    match kind {
        JavaSymbolKind::Class => "class",
        JavaSymbolKind::Interface => "interface",
        JavaSymbolKind::Enum => "enum",
        JavaSymbolKind::Record => "record",
        JavaSymbolKind::Annotation => "annotation",
        JavaSymbolKind::Field => "field",
        JavaSymbolKind::Method => "method",
        JavaSymbolKind::Constructor => "constructor",
        JavaSymbolKind::LocalVariable => "local-variable",
        JavaSymbolKind::Parameter => "parameter",
    }
}

pub(super) fn parse_resolution_kind(value: &str) -> eyre::Result<JavaSymbolKind> {
    match value {
        "class" => Ok(JavaSymbolKind::Class),
        "interface" => Ok(JavaSymbolKind::Interface),
        "enum" => Ok(JavaSymbolKind::Enum),
        "record" => Ok(JavaSymbolKind::Record),
        "annotation" => Ok(JavaSymbolKind::Annotation),
        "field" => Ok(JavaSymbolKind::Field),
        "method" => Ok(JavaSymbolKind::Method),
        "constructor" => Ok(JavaSymbolKind::Constructor),
        "local-variable" => Ok(JavaSymbolKind::LocalVariable),
        "parameter" => Ok(JavaSymbolKind::Parameter),
        _ => {
            eyre::bail!("unknown dependency symbol resolution kind `{value}`");
        }
    }
}

pub(super) const fn is_type(kind: JavaSymbolKind) -> bool {
    matches!(
        kind,
        JavaSymbolKind::Class
            | JavaSymbolKind::Interface
            | JavaSymbolKind::Enum
            | JavaSymbolKind::Record
            | JavaSymbolKind::Annotation
    )
}
