//! Native Explorer evidence: comparisons are roots, pairs have representation children.

use crate::cli::output::CliOutput;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use gix::diff::blob::Algorithm;
use gix::diff::blob::InternedInput;
use gix::diff::blob::diff_with_slider_heuristics;
use gix::diff::blob::unified_diff::ContextSize;
use sfm_core::cancellation::CancellationToken;
use sfm_java_analysis::java_analysis::validate_method_descriptor;
use sfm_projection::provenance::sha256;
use sfm_projection::reference_associations::ReferenceAssociations;
use sfm_release_review::release_report::archive_tree::entries_for_inspection;
use sfm_release_review::release_report::class_entry::ClassEntry;
use sfm_release_review::release_report::class_evidence::ClassEvidence;
use sfm_release_review::release_report::whitespace_review::basis as whitespace_review_basis;
use sfm_release_review::release_review_java_diff::produce_java_structured_diff;
use sfm_release_review::release_review_surface_v1::ReviewFilePairV1;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceKindV1;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceLimitsV1;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceRequestV1;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceSourceV1;
use sfm_release_review::release_review_text_diff::produce_text_diff;
use sfm_release_review::release_review_v1::ChangeOperationV1;
use sfm_release_review::source_comparison::DirectoryLimits;
use sfm_release_review::source_comparison::compare_with_limits;
use sfm_release_review::source_comparison::file::ComparisonFile;
use sfm_release_review::source_comparison::input::ComparisonInput;
use sfm_release_review::source_comparison::report::ComparisonReport;
use sfm_release_review::source_comparison::request::ComparisonRequest;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::env;
use std::fs::File;
use std::fs::symlink_metadata;
use std::io::BufWriter;
use std::io::Error as IoError;
use std::io::Read as _;
use std::io::Result as IoResult;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
#[cfg(test)]
mod admission_tests;
mod javap;
mod process;
use process::run_jdk;
fn jdk_tool(home: &Path, name: &str) -> PathBuf {
    home.join("bin")
        .join(format!("{name}{}", env::consts::EXE_SUFFIX))
}
mod release;
mod report;
pub(super) use report::InspectionReportClassesArgs;
mod qualify;
mod workspace_port;
pub(super) use qualify::InspectionQualifyArgs;
pub(super) use release::InspectionReleaseArgs;
pub(super) use workspace_port::InspectionWorkspaceTestsArgs;

#[derive(Debug, Facet)]
pub struct InspectionArgs {
    /// Explicit old/new inputs. No checkout or implicit build is performed.
    #[facet(args::named)]
    pub request: PathBuf,
    /// Installed JDK disassembler for JAR pairs without imported class evidence.
    #[facet(default, args::named)]
    pub javap: Option<PathBuf>,
    /// New workspace JSON file. Existing evidence is never overwritten.
    #[facet(args::named)]
    pub output: PathBuf,
}
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
struct Request {
    schema: String,
    comparisons: Vec<Input>,
}
#[derive(Debug, Facet)]
#[repr(u8)]
#[facet(deny_unknown_fields)]
enum Input {
    Source {
        label: String,
        request: ComparisonRequest,
    },
    Jar {
        label: String,
        old: String,
        new: String,
        class_evidence: Option<String>,
    },
}
#[derive(Debug, Facet)]
struct Workspace {
    schema: String,
    roots: Vec<Root>,
}
#[derive(Debug, Facet)]
struct Root {
    label: String,
    identity: String,
    provenance: String,
    error: Option<String>,
    pairs: Vec<Pair>,
}
#[derive(Debug, Facet)]
struct Pair {
    path: String,
    classification: String,
    representations: Vec<Representation>,
}
#[derive(Debug, Facet)]
struct Representation {
    label: String,
    filename: String,
    text: String,
    surface_request_json: Option<String>,
    surface_json: Option<String>,
}
#[derive(Debug, Facet)]
struct OriginalFile {
    encoding: String,
    bytes_base64: String,
    byte_length: usize,
    sha256: String,
    mode: Option<u32>,
    git_oid: Option<String>,
    source_path: Option<String>,
    source_sha256: Option<String>,
    related_references: Option<ReferenceAssociations>,
}
fn original(file: Option<&ComparisonFile>) -> Result<Option<OriginalFile>> {
    file.map(|f| {
        ensure!(
            f.bytes.len() <= 4 * 1024 * 1024,
            "Inspection source exceeds 4 MiB: {:?}",
            f.source_path
        );
        Ok(OriginalFile {
            encoding: "base64".into(),
            bytes_base64: STANDARD.encode(&f.bytes),
            byte_length: f.bytes.len(),
            sha256: f.sha256.clone(),
            mode: f.mode,
            git_oid: f.git_oid.clone(),
            source_path: f.source_path.clone(),
            source_sha256: f.source_sha256.clone(),
            related_references: f.related_references.clone(),
        })
    })
    .transpose()
}
fn account_views(views: &[Representation], retained: &mut usize) -> Result<()> {
    for v in views {
        for value in [
            Some(v.text.as_str()),
            v.surface_request_json.as_deref(),
            v.surface_json.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            ensure!(
                value.len() <= 8 * 1024 * 1024,
                "Inspection representation exceeds 8 MiB"
            );
            *retained = retained
                .checked_add(value.len())
                .ok_or_else(|| eyre::eyre!("Inspection budget overflow"))?;
        }
    }
    ensure!(
        *retained <= 64 * 1024 * 1024,
        "Inspection retained text exceeds 64 MiB"
    );
    Ok(())
}
impl Representation {
    fn new(label: &str, filename: &str, text: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            filename: filename.into(),
            text: text.into(),
            surface_request_json: None,
            surface_json: None,
        }
    }
}
impl InspectionArgs {
    pub(super) fn invoke(
        mut self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
    ) -> Result<CliOutput> {
        let base = sfm_core::paths::InvocationDirectory::new(invocation_dir)?;
        self.request = base.resolve(&self.request)?;
        self.output = base.resolve(&self.output)?;
        ensure!(
            !self.output.try_exists()?,
            "Workspace output already exists: {}",
            self.output.display()
        );
        self.javap = self.javap.as_deref().map(|p| base.resolve(p)).transpose()?;
        let mut request: Request = facet_json::from_slice(&read(&self.request, 1024 * 1024)?)?;
        for input in &mut request.comparisons {
            match input {
                Input::Jar {
                    old,
                    new,
                    class_evidence,
                    ..
                } => {
                    for path in [old, new].into_iter().chain(class_evidence.iter_mut()) {
                        if !path.is_empty() {
                            *path = base
                                .resolve(Path::new(path))?
                                .to_string_lossy()
                                .into_owned();
                        }
                    }
                }
                Input::Source { request, .. } => {
                    request.left.resolve_root(&base)?;
                    request.right.resolve_root(&base)?;
                }
            }
        }
        let workspace = prepare(&request, self.javap.as_deref(), cancellation)?;
        write_workspace(&self.output, &workspace)
    }
}

fn write_workspace(output_path: &Path, workspace: &Workspace) -> Result<CliOutput> {
    let parent = output_path
        .parent()
        .ok_or_else(|| eyre::eyre!("Invalid workspace output"))?;
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = BoundedJson {
            inner: BufWriter::new(output.as_file_mut()),
            written: 0,
        };
        facet_json::to_writer_std(&mut writer, workspace)?;
        writer.flush()?;
    };
    output.as_file().sync_all()?;
    output.persist_noclobber(output_path)?;
    Ok(CliOutput::facet((
        "sfm:explorer-inspection-prepared@1",
        output_path.to_string_lossy().into_owned(),
        workspace.roots.len(),
        workspace.roots.iter().filter(|r| r.error.is_some()).count(),
    )))
}
struct BoundedJson<W> {
    inner: W,
    written: usize,
}
impl<W: Write> Write for BoundedJson<W> {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        if self.written.saturating_add(buf.len()) > 128 * 1024 * 1024 {
            return Err(IoError::other("Explorer evidence exceeds 128 MiB"));
        }
        let n = self.inner.write(buf)?;
        self.written += n;
        Ok(n)
    }
    fn flush(&mut self) -> IoResult<()> {
        self.inner.flush()
    }
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let metadata = symlink_metadata(path)?;
    ensure!(
        metadata.file_type().is_file() && metadata.len() <= limit as u64,
        "Input must be a regular file within {limit} bytes: {}",
        path.display()
    );
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= limit,
        "Input exceeds {limit} bytes: {}",
        path.display()
    );
    Ok(bytes)
}
fn prepare(
    request: &Request,
    javap: Option<&Path>,
    cancellation: &CancellationToken,
) -> Result<Workspace> {
    ensure!(
        request.schema == "sfm:explorer-inspection-request@1",
        "Unsupported inspection request"
    );
    ensure!(
        !request.comparisons.is_empty() && request.comparisons.len() <= 8,
        "Select one to eight comparisons"
    );
    let mut roots = Vec::new();
    let mut retained = 0;
    for input in &request.comparisons {
        cancellation.bail_if_cancelled()?;
        let label = match input {
            Input::Source { label, .. } | Input::Jar { label, .. } => label,
        };
        let provenance = facet_json::to_string(input)?;
        let result = match input {
            Input::Source { request, .. } => source(label, request, retained, cancellation),
            Input::Jar {
                old,
                new,
                class_evidence,
                ..
            } => jar(
                label,
                old,
                new,
                class_evidence.as_deref(),
                javap,
                retained,
                cancellation,
            ),
        }
        .map(|(root, bytes)| {
            retained = bytes;
            root
        });
        cancellation.bail_if_cancelled()?;
        roots.push(result.unwrap_or_else(|error| Root {
            label: label.clone(),
            identity: sha256(provenance.as_bytes()),
            provenance,
            error: Some(format!("{error:#}")),
            pairs: vec![],
        }));
    }
    Ok(Workspace {
        schema: "sfm:explorer-inspection@1".into(),
        roots,
    })
}
fn validate_source_inspection_limits(report: &ComparisonReport) -> Result<()> {
    ensure!(
        report.differences.len() <= 20000,
        "Inspection exceeds 20000 pairs"
    );
    for snapshot in [&report.left, &report.right] {
        ensure!(
            snapshot
                .files
                .values()
                .map(|f| f.bytes.len())
                .sum::<usize>()
                <= 32 * 1024 * 1024,
            "Inspection source side exceeds 32 MiB"
        );
    }
    Ok(())
}

fn source(
    label: &str,
    request: &ComparisonRequest,
    mut retained: usize,
    cancellation: &CancellationToken,
) -> Result<(Root, usize)> {
    let report = compare_with_limits(
        request,
        cancellation,
        DirectoryLimits {
            file_bytes: 4 * 1024 * 1024,
            total_bytes: 32 * 1024 * 1024,
            entries: 20000,
        },
    )?;
    let mut pairs = Vec::new();
    validate_source_inspection_limits(&report)?;
    for diff in &report.differences {
        cancellation.bail_if_cancelled()?;
        let old = diff
            .old_path
            .as_ref()
            .and_then(|p| report.left.files.get(p));
        let new = diff
            .new_path
            .as_ref()
            .and_then(|p| report.right.files.get(p));
        // Raw originals, modes, object IDs, references and renderer provenance remain independent of views.
        let mut views = vec![Representation::new(
            "Provenance and original bytes",
            "evidence.json",
            facet_json::to_string(&(diff, original(old)?, original(new)?))?,
        )];
        let mut classification = diff.status.clone();
        if let (Some(before), Some(after)) = (&diff.before, &diff.after)
            && let Some(basis) = whitespace_review_basis(&diff.path, before, after)
        {
            if diff.status == "changed" {
                classification = "source-whitespace".into();
            }
            views.push(Representation::new(
                "Whitespace classification basis",
                "classification.txt",
                basis,
            ));
        }
        if diff.status == "exact" {
            if let Some(source) = &diff.before {
                let name = Path::new(&diff.path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("source.txt");
                views.push(Representation::new(
                    "Both sources · exact bytes",
                    name,
                    source,
                ));
            }
        } else if old.is_some() && diff.before.is_none() || new.is_some() && diff.after.is_none() {
            views.push(Representation::new("Text diff unavailable", "unavailable.txt",
                "At least one present source is binary or unsupported text. It is not an absent side. Original bytes remain above."));
        } else {
            text_views(
                &mut views,
                &diff.path,
                diff.before.as_deref(),
                diff.after.as_deref(),
            )?;
        }
        account_views(&views, &mut retained)?;
        pairs.push(Pair {
            path: match (&diff.old_path, &diff.new_path) {
                (Some(a), Some(b)) if a != b => format!("{a} → {b}"),
                _ => diff.path.clone(),
            },
            classification,
            representations: views,
        });
    }
    Ok((
        Root {
            label: label.into(),
            identity: report.comparison_identity,
            provenance: facet_json::to_string(&(
                report.request,
                report.left.identity,
                report.right.identity,
                report.limitations,
            ))?,
            error: None,
            pairs,
        },
        retained,
    ))
}
fn text(bytes: &[u8]) -> Option<&str> {
    from_utf8(bytes).ok().filter(|s| {
        !s.chars()
            .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    })
}
fn is_java_source(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("java"))
}
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "JAR member names and class-evidence paths are case-sensitive; only lowercase .class is a Java class entry"
)]
fn is_class_entry(path: &str) -> bool {
    path.ends_with(".class")
}
fn text_views(
    views: &mut Vec<Representation>,
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<()> {
    let filename = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("source.txt");
    if let (Some(old), Some(new)) = (before, after)
        && old == new
    {
        views.push(Representation::new("Identical text", filename, old));
        return Ok(());
    }
    if let Some(s) = before {
        views.push(Representation::new(
            "Old source",
            &format!("old-{filename}"),
            s,
        ));
    }
    if let Some(s) = after {
        views.push(Representation::new(
            "New source",
            &format!("new-{filename}"),
            s,
        ));
    }
    if before.is_none() && after.is_none() {
        views.push(Representation::new("Text diff unavailable", "unavailable.txt",
            "Binary or unsupported encoding. Inspect original bytes and hashes; no textual or semantic equivalence is inferred."));
        return Ok(());
    }
    let language = if is_java_source(path) { "java" } else { "text" };
    let operation = if before.is_none() {
        ChangeOperationV1::Added
    } else if after.is_none() {
        ChangeOperationV1::Deleted
    } else {
        ChangeOperationV1::Modified
    };
    let pair = ReviewFilePairV1::new(
        "inspection-pair",
        "inspection",
        operation,
        vec!["inspection-unit".into()],
        before.map(|s| ReviewSurfaceSourceV1::new("old", path, language, s)),
        after.map(|s| ReviewSurfaceSourceV1::new("new", path, language, s)),
    );
    let limits = ReviewSurfaceLimitsV1::default();
    for kind in [
        ReviewSurfaceKindV1::TextPatch,
        ReviewSurfaceKindV1::JavaStructuredDiff,
    ] {
        if kind == ReviewSurfaceKindV1::JavaStructuredDiff && language != "java" {
            continue;
        }
        let request = ReviewSurfaceRequestV1::new(1, 1, pair.clone(), kind, limits);
        let result = if kind == ReviewSurfaceKindV1::JavaStructuredDiff {
            produce_java_structured_diff(&request, limits)
        } else {
            produce_text_diff(&request, limits)
        };
        match result {
            Ok(surface) => {
                let name = if kind == ReviewSurfaceKindV1::TextPatch {
                    "Text diff · Histogram"
                } else {
                    "Java structured diff"
                };
                let mut view = Representation::new(name, "view.diff", surface.text.clone());
                view.surface_request_json = Some(facet_json::to_string(&request)?);
                view.surface_json = Some(facet_json::to_string(&surface)?);
                views.push(view);
            }
            Err(error) => views.push(Representation::new(
                "Diff unavailable",
                "unavailable.txt",
                error.to_string(),
            )),
        }
    }
    Ok(())
}
fn instruction_lines(view: &str) -> Option<Vec<&str>> {
    let lines: Vec<_> = view
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if !lines.first()?.starts_with("Compiled from \"")
        || !lines.first()?.ends_with('"')
        || !lines.get(1)?.ends_with('{')
        || lines.last()? != &"}"
        || !lines[1]
            .split_whitespace()
            .any(|word| matches!(word, "class" | "interface"))
    {
        return None;
    }
    Some(lines)
}

fn instruction_descriptor(value: &str, is_method: bool) -> Option<String> {
    if value.len() > 4096 || value.bytes().filter(|b| *b == b'[').count() > 255 {
        return None;
    }
    let checked = if is_method {
        value.to_owned()
    } else {
        if value == "V" {
            return None;
        }
        format!("(){value}")
    };
    if validate_method_descriptor(&checked).is_err() {
        return None;
    }
    Some(value.to_owned())
}

/// Narrow the report's instruction/signature view to printed Code bodies. Keep
/// offsets, operands, symbolic comments and switch targets. Declarations, source
/// filenames, descriptors and exception tables remain in the full class view.
/// This is evidence of printed instruction changes, never behavioral equivalence.
fn instruction_bodies(view: &str) -> Option<BTreeMap<String, String>> {
    let lines = instruction_lines(view)?;
    let mut output = BTreeMap::new();
    let mut in_code = false;
    let mut in_switch = false;
    let mut in_exceptions = false;
    let mut method: Option<String> = None;
    let mut descriptor: Option<String> = None;
    let mut awaiting_descriptor = false;
    let mut key = String::new();
    for line in &lines[2..lines.len() - 1] {
        if in_code {
            let offset = line.split_once(':').is_some_and(|(offset, _)| {
                !offset.is_empty()
                    && offset
                        .chars()
                        .all(|c| c.is_ascii_digit() || in_switch && c == '-')
            });
            if offset || in_switch && (line.starts_with("default:") || *line == "}") {
                let body: &mut String = output.get_mut(&key)?;
                body.push_str(line);
                body.push('\n');
                if line
                    .split_once(':')
                    .and_then(|(_, tail)| tail.split_whitespace().next())
                    .is_some_and(|opcode| matches!(opcode, "lookupswitch" | "tableswitch"))
                {
                    in_switch = true;
                }
                if *line == "}" {
                    in_switch = false;
                }
                continue;
            }
            if in_switch {
                return None;
            }
            in_code = false;
        }
        if *line == "Exception table:" {
            in_exceptions = true;
            continue;
        }
        if in_exceptions {
            let words: Vec<_> = line.split_whitespace().collect();
            if words == ["from", "to", "target", "type"] {
                continue;
            }
            if words.len() >= 4
                && words[..3]
                    .iter()
                    .all(|v| v.chars().all(|c| c.is_ascii_digit()))
            {
                continue;
            }
            in_exceptions = false;
        }
        if *line == "static {};" {
            if awaiting_descriptor {
                return None;
            }
            method = Some("<clinit>".into());
            descriptor = None;
            awaiting_descriptor = true;
        } else if line.ends_with(';') && !line.starts_with("descriptor:") {
            if awaiting_descriptor {
                return None;
            }
            method = line
                .split_once('(')
                .and_then(|(prefix, _)| prefix.split_whitespace().last())
                .map(str::to_owned);
            descriptor = None;
            awaiting_descriptor = true;
        } else if let Some(value) = line.strip_prefix("descriptor:") {
            if !awaiting_descriptor {
                return None;
            }
            awaiting_descriptor = false;
            let value = value.trim();
            descriptor = Some(instruction_descriptor(value, method.is_some())?);
        } else if *line == "Code:" {
            let descriptor = instruction_descriptor(descriptor.as_ref()?, true)?;
            key = format!("{} {}", method.as_ref()?, descriptor);
            if output.insert(key.clone(), String::new()).is_some() {
                return None;
            }
            in_code = true;
        } else {
            return None;
        }
    }
    if in_switch || awaiting_descriptor || output.values().any(String::is_empty) {
        return None;
    }
    Some(output)
}
fn instruction_view(bodies: &BTreeMap<String, String>) -> String {
    let mut text = String::new();
    for (method, body) in bodies {
        text.push_str(method);
        text.push('\n');
        text.push_str(body);
        text.push('\n');
    }
    text
}
fn instructions_changed(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> bool {
    if a.iter()
        .any(|(method, body)| b.get(method).is_some_and(|other| other != body))
    {
        return true;
    }
    // A renamed/re-described method with identical printed code is a declaration
    // change. Added/deleted bodies still count; matching names cannot hide swaps.
    let mut removed: Vec<_> = a
        .iter()
        .filter(|(method, _)| !b.contains_key(*method))
        .map(|(_, body)| body)
        .collect();
    let mut added: Vec<_> = b
        .iter()
        .filter(|(method, _)| !a.contains_key(*method))
        .map(|(_, body)| body)
        .collect();
    removed.sort();
    added.sort();
    removed != added
}
fn checked_class_evidence(
    bytes: &[u8],
    old_hash: &str,
    new_hash: &str,
    a: &BTreeMap<String, Vec<u8>>,
    b: &BTreeMap<String, Vec<u8>>,
) -> Result<ClassEvidence> {
    let e: ClassEvidence = facet_json::from_slice(bytes)?;
    ensure!(
        e.schema == "sfm:jar-class-evidence@1"
            && e.baseline_sha256 == old_hash
            && e.candidate_sha256 == new_hash,
        "Class evidence belongs to different JAR bytes or schema"
    );
    let mut seen = BTreeSet::new();
    for row in &e.classes {
        ensure!(
            is_class_entry(&row.path) && seen.insert(&row.path),
            "Invalid or duplicate class evidence path"
        );
        let before = a.get(&row.path);
        let after = b.get(&row.path);
        let membership_valid = match row.status.as_str() {
            "added" => before.is_none() && after.is_some(),
            "deleted" => before.is_some() && after.is_none(),
            "unchanged" | "zip-metadata" => before.is_some() && before == after,
            "representation" | "debug-view" | "unrepresented-bytes" => {
                before.is_some() && after.is_some() && before != after
            }
            _ => false,
        };
        ensure!(
            membership_valid,
            "Class evidence status contradicts raw member membership/equality: {}",
            row.path
        );
        match row.status.as_str() {
            "representation" => ensure!(
                row.before != row.after,
                "Instruction classification lacks differing printed views"
            ),
            "debug-view" => ensure!(
                row.before == row.after && row.debug_before != row.debug_after,
                "Debug-only classification contradicts printed views"
            ),
            "unrepresented-bytes" => ensure!(
                row.before == row.after && row.debug_before == row.debug_after,
                "Unrepresented classification contradicts printed views"
            ),
            "added" | "deleted" | "unchanged" | "zip-metadata" => {}
            _ => {
                eyre::bail!("Unsupported class evidence classification");
            }
        }
        for (files, digest) in [(a, &row.before_sha256), (b, &row.after_sha256)] {
            let actual = files
                .get(&row.path)
                .map_or_default(|bytes| sha256(bytes).trim_start_matches("sha256:").to_owned());
            ensure!(
                actual == *digest,
                "Class member evidence mismatch: {}",
                row.path
            );
        }
    }
    Ok(e)
}

fn class_evidence_views(
    views: &mut Vec<Representation>,
    row: &ClassEntry,
    old_present: bool,
    new_present: bool,
) -> Result<&'static str> {
    let mut classification = match row.status.as_str() {
        "debug-view" => "printed-debug-only",
        "unrepresented-bytes" => "unrepresented-byte-change",
        _ => "changed",
    };
    if row.status == "representation" {
        let mut representations = Vec::new();
        if let (Some(a), Some(b)) = (
            instruction_bodies(&row.before),
            instruction_bodies(&row.after),
        ) {
            classification = if instructions_changed(&a, &b) {
                "instruction-view-changed"
            } else {
                "class-view-changed"
            };
            text_views(
                &mut representations,
                "instructions.txt",
                Some(&instruction_view(&a)),
                Some(&instruction_view(&b)),
            )?;
        } else {
            representations.push(Representation::new("Unavailable", "unavailable.txt", "Printed method identity or descriptor could not be parsed. Instruction classification remains unknown."));
        }
        for mut view in representations {
            view.label = format!("Instruction bodies · {}", view.label);
            views.push(view);
        }
    }
    for (name, x, y) in [
        ("Instruction/signature", &row.before, &row.after),
        ("Debug tables", &row.debug_before, &row.debug_after),
    ] {
        let mut representations = Vec::new();
        if x.is_empty() && y.is_empty() {
            views.push(Representation::new(&format!("{name} · equal printed view"), "equal.txt",
                "The retained producer records equal printed views and omits their repeated text. This does not establish raw class or semantic equality."));
        } else {
            // These are javap listings. The source-mapped instruction bodies and Java
            // sources are separate views; a debug table can contain thousands of rows.
            if old_present {
                representations.push(Representation::new(
                    "Old listing",
                    "old-class.txt",
                    x.as_str(),
                ));
            }
            if new_present {
                representations.push(Representation::new(
                    "New listing",
                    "new-class.txt",
                    y.as_str(),
                ));
            }
            let input = InternedInput::new(x.as_str(), y.as_str());
            let diff = diff_with_slider_heuristics(Algorithm::Histogram, &input);
            let writer = gix::diff::blob::unified_diff::ConsumeBinaryHunk::new(String::new(), "\n");
            let patch =
                gix::diff::blob::UnifiedDiff::new(&diff, &input, writer, ContextSize::default())
                    .consume()?;
            representations.push(Representation::new(
                "Text diff · Histogram",
                "view.diff",
                patch,
            ));
            for mut view in representations {
                view.label = format!("{name} · {}", view.label);
                views.push(view);
            }
        }
    }
    Ok(classification)
}

fn member_classification(before: Option<&[u8]>, after: Option<&[u8]>) -> &'static str {
    if before.is_none() {
        "added"
    } else if after.is_none() {
        "removed"
    } else if before == after {
        "exact"
    } else {
        "changed"
    }
}

fn load_class_evidence(
    evidence_bytes: Option<&[u8]>,
    javap: Option<&Path>,
    old_hash: &str,
    new_hash: &str,
    a: &BTreeMap<String, Vec<u8>>,
    b: &BTreeMap<String, Vec<u8>>,
    cancellation: &CancellationToken,
) -> Result<Option<ClassEvidence>> {
    let evidence = match (evidence_bytes, javap) {
        (Some(bytes), _) => Some(checked_class_evidence(bytes, old_hash, new_hash, a, b)?),
        (None, Some(tool)) => Some(javap::capture(
            tool,
            old_hash,
            new_hash,
            a,
            b,
            cancellation,
        )?),
        (None, None) => None,
    };
    Ok(evidence)
}

fn jar(
    label: &str,
    old: &str,
    new: &str,
    evidence_path: Option<&str>,
    javap: Option<&Path>,
    mut retained: usize,
    cancellation: &CancellationToken,
) -> Result<(Root, usize)> {
    ensure!(
        !old.is_empty() && !new.is_empty(),
        "Select both release JAR paths; no release artifacts were inferred or built"
    );
    let admit = |path: &str| -> Result<_> {
        let bytes = read(Path::new(path), 128 * 1024 * 1024)?;
        Ok((sha256(&bytes), entries_for_inspection(&bytes)?))
    };
    let (old_hash, a) = admit(old)?;
    let (new_hash, b) = admit(new)?;
    let evidence_bytes = evidence_path
        .map(|p| read(Path::new(p), 32 * 1024 * 1024))
        .transpose()?;
    let evidence_hash = evidence_bytes.as_ref().map(|bytes| sha256(bytes));
    let evidence = load_class_evidence(
        evidence_bytes.as_deref(),
        javap,
        &old_hash,
        &new_hash,
        &a,
        &b,
        cancellation,
    )?;
    let class_rows: BTreeMap<_, _> = evidence
        .as_ref()
        .map_or_default(|e| e.classes.iter().map(|r| (r.path.as_str(), r)).collect());
    let mut pairs = Vec::new();
    let paths: BTreeSet<_> = a.keys().chain(b.keys()).collect();
    for path in paths {
        cancellation.bail_if_cancelled()?;
        let before = a.get(path).map(Vec::as_slice);
        let after = b.get(path).map(Vec::as_slice);
        let classification = member_classification(before, after);
        let class_row = class_rows.get(path.as_str()).copied();
        let original = |bytes: &[u8], digest: Option<&String>| {
            let hash = digest.map_or_else(|| sha256(bytes), |s| format!("sha256:{s}"));
            ("base64", hash, STANDARD.encode(bytes))
        };
        let mut views = vec![Representation::new(
            "Original member bytes and hashes",
            "evidence.json",
            facet_json::to_string(&(
                (old, &old_hash),
                (new, &new_hash),
                path,
                (
                    before.map(|v| original(v, class_row.map(|r| &r.before_sha256))),
                    after.map(|v| original(v, class_row.map(|r| &r.after_sha256))),
                ),
            ))?,
        )];
        let mut classification = classification.to_owned();
        if let Some(row) = class_row {
            let class_status =
                class_evidence_views(&mut views, row, before.is_some(), after.is_some())?;
            if classification == "changed" {
                classification = class_status.into();
            }
        } else if is_class_entry(path) && classification != "exact" {
            views.push(Representation::new("Instruction view unavailable", "unavailable.txt",
                "No printed class evidence is available. Supply --javap to classify changed classes."));
        }
        if before.is_some_and(|v| text(v).is_none()) || after.is_some_and(|v| text(v).is_none()) {
            views.push(Representation::new("Text diff unavailable", "unavailable.txt", "At least one present member is binary or unsupported text. It is not an absent side. Original bytes remain above."));
        } else {
            text_views(
                &mut views,
                path,
                before.and_then(|v| text(v)),
                after.and_then(|v| text(v)),
            )?;
        }
        account_views(&views, &mut retained)
            .map_err(|e| eyre::eyre!("{e} at JAR member {path}"))?;
        pairs.push(Pair {
            path: path.clone(),
            classification,
            representations: views,
        });
    }
    let provenance = facet_json::to_string(&(
        (old, &old_hash),
        (new, &new_hash),
        (
            evidence_path,
            evidence_hash,
            evidence.as_ref().map(|e| &e.tool),
        ),
        "Printed debug-only means instruction/signature view equal while printed debug differs. Other attributes are not exhausted. No whitespace cause or behavioral equivalence is inferred.",
    ))?;
    Ok((
        Root {
            label: label.into(),
            identity: sha256(provenance.as_bytes()),
            provenance,
            error: None,
            pairs,
        },
        retained,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_extensions_ignore_case_but_jar_class_entries_do_not() {
        let mut views = Vec::new();
        text_views(
            &mut views,
            "example/Fixture.JAVA",
            Some("class Fixture { int x; }\n"),
            Some("class Fixture { int y; }\n"),
        )
        .unwrap();
        assert!(
            views
                .iter()
                .any(|view| view.label == "Java structured diff")
        );
        assert!(is_class_entry("example/Fixture.class"));
        assert!(!is_class_entry("example/Fixture.CLASS"));
    }
    #[test]
    fn instruction_strategy_excludes_declarations_but_keeps_switch_targets() {
        let a = "Compiled from \"A.java\"\npublic class A {\n  public void f();\n    descriptor: ()V\n    Code:\n       0: return\n}\n";
        assert_eq!(
            instruction_bodies(a),
            instruction_bodies(&a.replace("public", "private"))
        );
        assert_eq!(
            instruction_bodies(a),
            instruction_bodies(&a.replace(
                "\n}",
                "\n  public abstract void added();\n    descriptor: ()V\n}"
            ))
        );
        assert_ne!(
            instruction_bodies(a),
            instruction_bodies(&a.replace("return", "nop"))
        );
        assert!(instruction_bodies("garbage").is_none());
        assert!(instruction_bodies(&a.replace("()V", "(garbage")).is_none());
        assert!(instruction_bodies(&a.replace("       0: return\n", "")).is_none());
        let switch = "Compiled from \"A.java\"\nclass A {\nvoid f();\ndescriptor: ()V\nCode:\n0: lookupswitch { // 1\n-1: 20\ndefault: 30\n}\n20: return\nException table:\nfrom to target type\n}\n";
        assert!(instruction_view(&instruction_bodies(switch).unwrap()).contains("default: 30"));
        assert!(instruction_view(&instruction_bodies(switch).unwrap()).contains("-1: 20"));
        assert!(!instruction_view(&instruction_bodies(switch).unwrap()).contains("Exception"));
    }
    #[test]
    fn missing_inputs_are_error_roots_never_equal_empty_trees() {
        let request = Request {
            schema: "sfm:explorer-inspection-request@1".into(),
            comparisons: vec![Input::Jar {
                label: "release".into(),
                old: "/nonexistent/old.jar".into(),
                new: "/nonexistent/new.jar".into(),
                class_evidence: None,
            }],
        };
        let w = prepare(&request, None, &CancellationToken::new()).unwrap();
        assert!(w.roots[0].error.is_some());
        assert!(w.roots[0].pairs.is_empty());
    }
    #[test]
    fn text_and_structured_representations_retain_added_removed_and_unicode() {
        let mut views = vec![];
        text_views(
            &mut views,
            "A.java",
            Some("class A { String s = \"old\"; }\n"),
            Some("class A { String s = \"😀\"; }\n"),
        )
        .unwrap();
        assert!(
            views
                .iter()
                .any(|v| v.label == "Java structured diff" && v.text.contains("😀"))
        );
        assert!(
            views
                .iter()
                .any(|v| v.label == "Text diff · Histogram" && v.text.contains("old"))
        );
        for (a, b) in [(None, Some("added\n")), (Some("removed\n"), None)] {
            let mut views = vec![];
            text_views(&mut views, "x.txt", a, b).unwrap();
            assert!(views.iter().any(|v| v.filename == "view.diff"));
        }
    }
}
