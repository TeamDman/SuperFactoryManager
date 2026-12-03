use super::core_input_budget::MAX_CORE_FILE_BYTES;
use super::core_source_root::authored_input_path;
use super::discover_core_source_files::validate_core_file_directives;
use super::selected_core_input::SelectedCoreInput;
use super::snapshot_input::SnapshotInput;
use super::validate_output_path::validate_output_path;
use crate::sfm_template::Bindings;
use crate::source_projection::PreparedSource;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::directive_scanner::contains_directive;
use crate::source_projection::inputs::java_with_banner;
use crate::source_projection::provenance::sha256;
use crate::source_projection::reference_annotations::from_prepared;
use crate::source_projection::sync::ProjectedArtifact;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::borrow::Cow;
use std::path::Path;
use std::str::from_utf8;
use std::sync::Arc;

/// The shared single-input renderer. Incremental comparisons must use this
/// implementation rather than a second rendering pipeline.
/// Callers still own complete selection, project and aggregate-budget checks.
///
/// # Errors
/// Fails when the input cannot be rendered for the supplied context.
pub fn render_core_input(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
) -> Result<ProjectedArtifact> {
    render_core_input_with(
        output,
        selected,
        bytes,
        context,
        &context.bindings()?,
        &sha256(facet_json::to_string(context)?.as_bytes()),
    )
}

pub(super) fn render_core_input_with(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: Vec<u8>,
    context: &ProjectionContext,
    bindings: &Bindings,
    context_identity: &str,
) -> Result<ProjectedArtifact> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&bytes)
        && !text.contains('\0')
    {
        ensure!(
            !contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &bytes, |source| {
        PreparedSource::parse(source).map(Arc::new)
    })?;
    let output_bytes = render_output_bytes(
        output,
        selected,
        &bytes,
        prepared.as_deref(),
        bindings,
        None,
    )?
    .into_owned();
    let source_path = authored_input_path(&selected.input);
    let related_references = if let Some(prepared) = prepared {
        let source_identity = sha256(&bytes);
        Some(from_prepared(
            &prepared,
            &source_path,
            &source_identity,
            context,
            bindings,
            context_identity,
        )?)
    } else {
        None
    };
    Ok(ProjectedArtifact {
        related_references,
        source_path,
        source_bytes: bytes,
        output_bytes,
        overlay: None,
    })
}

pub(super) fn render_core_input_from_snapshot(
    output: &str,
    selected: &SelectedCoreInput,
    file: &SnapshotInput,
    context: &ProjectionContext,
    bindings: &Bindings,
    context_identity: &str,
    source_identity: Option<&str>,
) -> Result<ProjectedArtifact> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        file.bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&file.bytes)
        && !text.contains('\0')
    {
        ensure!(
            !contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &file.bytes, |s| file.prepare(s))?;
    let output_bytes = render_output_bytes(
        output,
        selected,
        &file.bytes,
        prepared.as_deref(),
        bindings,
        Some(file),
    )?
    .into_owned();
    let source_path = authored_input_path(&selected.input);
    let related_references = if let Some(prepared) = prepared {
        let source_identity = match source_identity {
            Some(identity) => Cow::Borrowed(identity),
            None => Cow::Owned(sha256(&file.bytes)),
        };
        Some(from_prepared(
            &prepared,
            &source_path,
            &source_identity,
            context,
            bindings,
            context_identity,
        )?)
    } else {
        None
    };
    Ok(ProjectedArtifact {
        related_references,
        source_path,
        source_bytes: file.bytes.clone(),
        output_bytes,
        overlay: None,
    })
}

pub(in crate::source_projection) fn render_snapshot_output_bytes<'a>(
    output: &str,
    selected: &SelectedCoreInput,
    file: &'a SnapshotInput,
    bindings: &Bindings,
) -> Result<Cow<'a, [u8]>> {
    validate_output_path(output)?;
    validate_output_path(&selected.input)?;
    ensure!(
        file.bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input exceeds byte limit"
    );
    if !is_java(output)
        && !selected.template
        && let Ok(text) = from_utf8(&file.bytes)
        && !text.contains('\0')
    {
        ensure!(
            !contains_directive(text),
            "template directives appeared after file selection: {}",
            selected.input
        );
    }
    let prepared = prepare_core_template(output, selected, &file.bytes, |s| file.prepare(s))?;
    render_output_bytes(
        output,
        selected,
        &file.bytes,
        prepared.as_deref(),
        bindings,
        Some(file),
    )
}

pub(super) fn prepare_core_template(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: &[u8],
    prepare: impl FnOnce(&str) -> Result<Arc<PreparedSource>>,
) -> Result<Option<Arc<PreparedSource>>> {
    if !is_java(output) && !selected.template {
        return Ok(None);
    }
    let source = from_utf8(bytes)
        .wrap_err_with(|| format!("core template `{}` is not UTF-8", selected.input))?;
    prepare(source.strip_prefix('\u{feff}').unwrap_or(source)).map(Some)
}

pub(super) fn render_output_bytes<'a>(
    output: &str,
    selected: &SelectedCoreInput,
    bytes: &'a [u8],
    prepared: Option<&PreparedSource>,
    bindings: &Bindings,
    snapshot_cache: Option<&'a SnapshotInput>,
) -> Result<Cow<'a, [u8]>> {
    let Some(prepared) = prepared else {
        return Ok(Cow::Borrowed(bytes));
    };
    let base64_output = validate_core_file_directives(prepared, selected, output, bindings)?;
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") {
        &bytes[..3]
    } else {
        &bytes[..0]
    };
    let java = is_java(output);
    if let Some(cache) = snapshot_cache {
        if java {
            if let Some(cached) = cache.plain_java_output.get_or_init(|| {
                prepared
                    .static_body()
                    .map(|body| java_with_banner(bom, &body))
            }) {
                return Ok(Cow::Borrowed(cached));
            }
        } else if !base64_output
            && let Some(cached) = cache.static_text_output.get_or_init(|| {
                prepared.static_body().map(|body| {
                    if bom.is_empty() {
                        body.into_owned().into_bytes()
                    } else {
                        [bom, body.as_bytes()].concat()
                    }
                })
            })
        {
            return Ok(Cow::Borrowed(cached));
        }

        if !base64_output && let Some(mut memo_key) = prepared.body_memoization_key(bindings) {
            memo_key.push(u8::from(java));
            if let Ok(variants) = cache.rendered_variants.read()
                && let Some(cached) = variants.get(&memo_key)
            {
                return Ok(Cow::Owned(cached.to_vec()));
            }
            let rendered = prepared
                .render(bindings)
                .wrap_err_with(|| format!("cannot render core text `{}`", selected.input))?;
            let rendered_bytes = if java {
                java_with_banner(bom, &rendered)
            } else if bom.is_empty() {
                rendered.into_bytes()
            } else {
                [bom, rendered.as_bytes()].concat()
            };
            if let Ok(mut variants) = cache.rendered_variants.write() {
                variants
                    .entry(memo_key)
                    .or_insert_with(|| Arc::from(rendered_bytes.as_slice()));
            }
            return Ok(Cow::Owned(rendered_bytes));
        }
    }
    let rendered = prepared
        .render(bindings)
        .wrap_err_with(|| format!("cannot render core text `{}`", selected.input))?;
    let rendered = if java {
        java_with_banner(bom, &rendered)
    } else if base64_output {
        let encoded = rendered
            .bytes()
            .filter(|b| !b.is_ascii_whitespace())
            .collect::<Vec<_>>();
        BASE64
            .decode(encoded)
            .wrap_err_with(|| format!("invalid base64 output in {}", selected.input))?
    } else if bom.is_empty() {
        rendered.into_bytes()
    } else {
        [bom, rendered.as_bytes()].concat()
    };
    Ok(Cow::Owned(rendered))
}

pub(super) fn is_java(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("java"))
}
