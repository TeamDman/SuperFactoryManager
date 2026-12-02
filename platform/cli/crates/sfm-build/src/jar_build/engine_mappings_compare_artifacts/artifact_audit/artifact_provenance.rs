use super::super::source_build::explicit_source_build_number;
use super::super::source_build::explicit_source_build_task;
use super::super::source_build::is_vox_java_cargo_source;
use crate::git_read::working_tree_dirty;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::ArtifactSource;
use crate::jar_build::engine::ArtifactPlan;
use crate::jar_build::engine::ArtifactProvenance;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::payload_fetcher;
use eyre::Context as _;
use eyre::Result;
use gix::remote::Direction;
use sfm_lockfile::SourceBuildProvenance;
use sfm_lockfile::SourceBuildSystem;
use sfm_lockfile::SourceGitProvenance;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tracing::instrument;

pub(in crate::jar_build::engine) fn plain_artifact(
    id: ArtifactId,
    url: &str,
    cache_path: PathBuf,
    required_for: ArtifactPurpose,
) -> eyre::Result<ArtifactPlan> {
    let hash = ContentHash::from_path(&cache_path, ContentHashAlgorithm::Blake3)?;
    Ok(ArtifactPlan {
        id,
        coordinate: None,
        repository: None,
        url: Some(url.to_string()),
        sha1: Some(hash),
        cache_path,
        downloaded: true,
        required_for,
        provenance: artifact_provenance(
            ArtifactSource::RemoteHttp,
            None,
            None,
            Some(url.to_string()),
            None,
            None,
            hash,
        ),
    })
}

pub(in crate::jar_build::engine) fn source_git_provenance(
    path: &Path,
) -> Option<SourceGitProvenance> {
    let working_dir = if path.is_dir() { path } else { path.parent()? };
    let repository = gix::discover(working_dir).ok()?;
    let root = repository.workdir()?.to_path_buf();
    let commit = repository.head_id().ok()?.to_string();
    let branch = repository
        .head_name()
        .ok()?
        .map_or_else(|| "HEAD".to_owned(), |name| name.shorten().to_string());
    let dirty = working_tree_dirty(&repository, None).ok()?;
    let remote_url = repository
        .try_find_remote("origin")
        .and_then(Result::ok)
        .and_then(|remote| {
            String::from_utf8(remote.url(Direction::Fetch)?.to_bstring().to_vec()).ok()
        });
    Some(SourceGitProvenance {
        root,
        commit,
        branch,
        dirty,
        remote_url,
    })
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "debug", skip_all, fields(source = ?source, coordinate, repository, url, original_path = ?original_path, source_git = ?source_git))]
pub(in crate::jar_build::engine) fn artifact_provenance(
    source: ArtifactSource,
    coordinate: Option<String>,
    repository: Option<String>,
    url: Option<String>,
    original_path: Option<PathBuf>,
    source_git: Option<SourceGitProvenance>,
    hash: ContentHash,
) -> ArtifactProvenance {
    let source_relative_path = source_relative_path(original_path.as_deref(), source_git.as_ref());
    let source_build = source_build_provenance(
        &source,
        coordinate.as_deref(),
        source_relative_path.as_deref(),
        source_git.as_ref(),
    );
    ArtifactProvenance {
        schema_version: 1,
        source,
        coordinate,
        repository,
        url,
        original_path,
        source_relative_path,
        source_git,
        source_build,
        hash,
    }
}

pub(in crate::jar_build::engine) fn source_build_provenance(
    source: &ArtifactSource,
    coordinate: Option<&str>,
    source_relative_path: Option<&Path>,
    source_git: Option<&SourceGitProvenance>,
) -> Option<SourceBuildProvenance> {
    if source != &ArtifactSource::ExplicitSource {
        return None;
    }
    let source_git = source_git?;
    let source_relative_path = source_relative_path?;
    let coordinate = coordinate.and_then(|coordinate| MavenCoordinate::parse(coordinate).ok())?;
    let has_gradle_wrapper =
        source_git.root.join("gradlew").is_file() || source_git.root.join("gradlew.bat").is_file();
    if !has_gradle_wrapper
        && is_vox_java_cargo_source(&source_git.root, &coordinate, source_relative_path)
    {
        return Some(SourceBuildProvenance {
            build_system: SourceBuildSystem::CargoCommand,
            tasks: vec![
                "run".to_string(),
                "--locked".to_string(),
                "--package".to_string(),
                "vox-xtask".to_string(),
                "--".to_string(),
                "package-java".to_string(),
            ],
            environment: BTreeMap::new(),
            output_path: source_relative_path.to_path_buf(),
        });
    }
    if !has_gradle_wrapper {
        return None;
    }
    let mut environment = BTreeMap::new();
    if let Some(build_number) = explicit_source_build_number(&coordinate) {
        environment.insert("BUILD_NUMBER".to_string(), build_number);
    }

    Some(SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec![explicit_source_build_task(&coordinate)],
        environment,
        output_path: source_relative_path.to_path_buf(),
    })
}

pub(in crate::jar_build::engine) fn artifact_provenance_path(path: &Path) -> eyre::Result<PathBuf> {
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| eyre::eyre!("Path has no filename: {}", path.display()))?;
    Ok(path.with_file_name(format!("{file_name}.sfm-provenance.json")))
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "debug", skip_all)]
pub(in crate::jar_build::engine) fn read_artifact_provenance(
    path: &Path,
) -> eyre::Result<Option<ArtifactProvenance>> {
    let provenance_path = artifact_provenance_path(path)?;
    if !provenance_path.is_file() {
        return Ok(None);
    }
    let content = fs::read_to_string(&provenance_path)
        .wrap_err_with(|| format!("Failed to read {}", provenance_path.display()))?;
    let provenance = facet_json::from_str(&content)
        .wrap_err_with(|| format!("Failed to parse {}", provenance_path.display()))?;
    Ok(Some(provenance))
}

pub(in crate::jar_build::engine) fn write_artifact_provenance(
    path: &Path,
    provenance: &ArtifactProvenance,
) -> eyre::Result<()> {
    let provenance_path = artifact_provenance_path(path)?;
    if let Some(parent) = provenance_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = facet_json::to_string_pretty(provenance)
        .wrap_err("Failed to encode artifact provenance")?;
    if fs::read(&provenance_path).is_ok_and(|existing| existing.as_slice() == content.as_bytes()) {
        return Ok(());
    }
    payload_fetcher::write_payload_atomically(&provenance_path, content.as_bytes())
        .wrap_err_with(|| format!("Failed to write {}", provenance_path.display()))
}

fn source_relative_path(
    original_path: Option<&Path>,
    source_git: Option<&SourceGitProvenance>,
) -> Option<PathBuf> {
    let original_path = original_path?;
    let source_root = &source_git?.root;
    let canonical_original = dunce::canonicalize(original_path).ok();
    let canonical_root = dunce::canonicalize(source_root).ok();
    if let (Some(canonical_original), Some(canonical_root)) = (&canonical_original, &canonical_root)
        && let Ok(relative) = canonical_original.strip_prefix(canonical_root)
    {
        return Some(relative.to_path_buf());
    }
    original_path
        .strip_prefix(source_root)
        .ok()
        .map(Path::to_path_buf)
}
