use super::catalog_release_provider::CatalogReleaseProvider;
use super::catalog_release_publish_outcome::CatalogReleasePublishOutcome;
use super::catalog_release_publish_report::CatalogReleasePublishReport;
use super::catalog_release_publish_request::CatalogReleasePublishRequest;
use super::catalog_release_publish_target_report::CatalogReleasePublishTargetReport;
use crate::cli::InvocationHomes;
use crate::cli::curseforge::fetch_game_versions;
use crate::cli::curseforge::upload_project_file_bytes;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use sfm_build::curseforge::CurseforgeApiSecret;
use sfm_build::curseforge::CurseforgeGameVersionId;
use sfm_build::curseforge::CurseforgeHttpClient;
use sfm_build::curseforge::CurseforgeProjectId;
use sfm_build::curseforge::UploadMetadata;
use sfm_build::modrinth::ModrinthApiSecret;
use sfm_build::modrinth::ModrinthCreateVersionPayload;
use sfm_build::modrinth::ModrinthHttpClient;
use sfm_build::modrinth::ModrinthVersionUpload;
use sfm_build::modrinth::create_version;
use sfm_build::source_projection::catalog_release::CatalogReleaseAction;
use sfm_build::source_projection::catalog_release::CatalogReleaseCompatibility;
use sfm_build::source_projection::catalog_release::CatalogReleasePlan;
use sfm_build::source_projection::catalog_release::CatalogReleasePreparation;
use sfm_build::source_projection::catalog_release::CatalogReleaseProviderRequest;
use sfm_build::source_projection::catalog_release::CatalogReleaseRequest;
use sfm_build::source_projection::catalog_release::CatalogReleaseTagPlan;
use sfm_build::source_projection::catalog_release::VerifiedCatalogReleaseArtifact;
use sfm_core::cancellation::CancellationToken;
use sfm_core::sfm_mod_name::SfmModName;
use sfm_core::terminal_output::stdout_prompt;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::fs::write;
use std::io::Read as _;
use std::io::stdin;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tempfile::tempdir;
use tracing::info;

const MAX_CURSEFORGE_CATALOG_BYTES: u64 = 8 * 1024 * 1024;
const PUBLISH_REPORT_SCHEMA: &str = "sfm:catalog_release_publish@1";

struct VerifiedTarget {
    artifact: VerifiedCatalogReleaseArtifact,
    compatibility: CatalogReleaseCompatibility,
    release_filename: String,
    curseforge_ids: Option<Vec<CurseforgeGameVersionId>>,
}

/// Verify all selected catalog release projections and either emit a dry-run report
/// or publish the single release tag and artifacts to the requested providers.
///
/// # Errors
/// Returns an error if verification, tag validation, provider authentication, or upload fails.
#[expect(
    clippy::too_many_lines,
    reason = "release publishing keeps preflight verification, confirmation, and provider steps linear and auditable"
)]
pub fn publish_catalog_release(
    request: &CatalogReleasePublishRequest,
    cancellation: &CancellationToken,
    homes: &InvocationHomes,
) -> Result<CatalogReleasePublishReport> {
    cancellation.bail_if_cancelled()?;
    let offline_catalog = request
        .curseforge_game_versions
        .as_deref()
        .map(load_offline_curseforge_catalog)
        .transpose()?;

    let mut verified_targets = Vec::with_capacity(request.projections.len());
    let mut seen_target_ids = BTreeSet::new();

    for projection in &request.projections {
        cancellation.bail_if_cancelled()?;
        let single_request = CatalogReleaseRequest::new(
            &request.repo_root,
            projection.clone(),
            request.expected_mod_version.clone(),
        )?;
        let plan = CatalogReleasePlan::prepare(&single_request, cancellation)?;
        ensure!(
            seen_target_ids.insert(plan.target_id().to_owned()),
            "duplicate Minecraft target '{}' selected across release projections",
            plan.target_id()
        );
        let release_filename = format!(
            "{}-MC{}-{}.jar",
            SfmModName::VALUE,
            plan.minecraft_version(),
            plan.mod_version()
        );
        let jar_basename = if let Some(explicit) = &request.jar_name {
            validate_jar_basename(explicit)?;
            explicit.clone()
        } else {
            let libs_dir = request
                .repo_root
                .join(plan.project_dir())
                .join("build/libs");
            let rust_filename = format!(
                "{}-MC{}-{}-rust.jar",
                SfmModName::VALUE,
                plan.minecraft_version(),
                plan.mod_version()
            );
            if libs_dir.join(&release_filename).exists() {
                release_filename.clone()
            } else if libs_dir.join(&rust_filename).exists() {
                rust_filename
            } else {
                release_filename.clone()
            }
        };
        let jar_relative = format!("build/libs/{jar_basename}");
        let artifact =
            VerifiedCatalogReleaseArtifact::verify(&single_request, &jar_relative, cancellation)?;
        let compatibility = CatalogReleaseCompatibility::for_metadata(artifact.metadata())?;
        let curseforge_ids = offline_catalog
            .as_ref()
            .map(|catalog| catalog.resolve_names(&compatibility.curseforge_names))
            .transpose()?;
        verified_targets.push(VerifiedTarget {
            artifact,
            compatibility,
            release_filename,
            curseforge_ids,
        });
    }

    let changelog = combine_release_changelogs(&verified_targets)?;
    let mod_version = request.expected_mod_version.as_str().to_owned();
    let github_release_title = format!("v{mod_version}");
    let mut tag = CatalogReleasePreparation::observe_release_tag(&request.repo_root, &mod_version)?;

    if request.dry_run {
        return Ok(build_report(
            request,
            CatalogReleasePublishOutcome::DryRun,
            tag,
            &github_release_title,
            changelog,
            &verified_targets,
            false,
            false,
            &vec![None; verified_targets.len()],
            &vec![None; verified_targets.len()],
        ));
    }

    ensure!(
        tag.working_tree_clean || request.allow_dirty,
        "refusing live release publish from a dirty working tree; commit or clean changes first (or pass --allow-dirty)"
    );
    if tag.existing_object_id.is_some() {
        ensure_existing_tag_matches_head(&request.repo_root, &tag.name, &tag.commit)?;
    }

    let modrinth_client = if request.includes_provider(CatalogReleaseProvider::Modrinth) {
        let secret = ModrinthApiSecret::resolve(
            request.modrinth_token.clone(),
            request.modrinth_op_secret.clone(),
        )?;
        Some(ModrinthHttpClient::new(Some(&secret))?)
    } else {
        None
    };

    let curseforge_client = if request.includes_provider(CatalogReleaseProvider::Curseforge) {
        let secret = CurseforgeApiSecret::resolve(
            request.curseforge_token.clone(),
            request.curseforge_op_secret.clone(),
        )?;
        let client = CurseforgeHttpClient::new(&secret)?;
        if verified_targets
            .iter()
            .any(|target| target.curseforge_ids.is_none())
        {
            let game_versions = fetch_game_versions(&client)?;
            let index = CurseforgeGameVersionId::build_index(&game_versions);
            for target in &mut verified_targets {
                if target.curseforge_ids.is_none() {
                    let ids = CurseforgeGameVersionId::resolve_game_version_ids(
                        &index,
                        &target.compatibility.curseforge_names,
                    )?;
                    target.curseforge_ids = Some(ids);
                }
            }
        }
        Some(client)
    } else {
        None
    };

    if !request.yes {
        let provider_names = request
            .providers
            .iter()
            .map(|provider| format!("{provider:?}").to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(", ");
        let prompt = format!(
            "Publish SFM v{mod_version} (tag '{}' @ {}, {} targets) to [{provider_names}]? (y/N)",
            tag.name,
            &tag.commit[..tag.commit.len().min(12)],
            verified_targets.len()
        );
        if !prompt_yes_no(&prompt)? {
            info!("Aborted catalog release publish.");
            return Ok(build_report(
                request,
                CatalogReleasePublishOutcome::Aborted,
                tag,
                &github_release_title,
                changelog,
                &verified_targets,
                false,
                false,
                &vec![None; verified_targets.len()],
                &vec![None; verified_targets.len()],
            ));
        }
    }

    for target in &verified_targets {
        cancellation.bail_if_cancelled()?;
        target.artifact.recheck()?;
    }

    let mut tag_pushed = false;
    let mut github_release_published = false;

    if request.includes_provider(CatalogReleaseProvider::Github) {
        if tag.existing_object_id.is_none() {
            create_annotated_tag(&request.repo_root, &tag.name, &tag.commit)?;
            tag.created = true;
        }
        push_tag(&request.repo_root, &tag.name)?;
        tag_pushed = true;
        publish_github_release(
            &request.github_repo,
            &tag.name,
            &github_release_title,
            &changelog,
            &verified_targets,
            homes.github_notes_directory().ok(),
        )?;
        github_release_published = true;
    }

    let mut modrinth_ids = vec![None; verified_targets.len()];
    if let Some(client) = &modrinth_client {
        for (index, target) in verified_targets.iter().enumerate() {
            cancellation.bail_if_cancelled()?;
            let metadata = target.artifact.metadata();
            let target_changelog = format!("```\n{}\n```", metadata.changelog().content().trim());
            let display_name = release_display_name(metadata);
            let payload = ModrinthCreateVersionPayload::for_release(
                &display_name,
                metadata.mod_version(),
                &target_changelog,
                &[metadata.minecraft_version().to_owned()],
                &target.compatibility.loader_slugs,
                &request.modrinth_project,
            );
            let payload_json = facet_json::to_string(&payload)
                .wrap_err("failed to encode Modrinth upload metadata JSON")?;
            let upload = ModrinthVersionUpload::new(
                payload_json,
                target.release_filename.clone(),
                target.artifact.jar_bytes().to_vec(),
            )?;
            let version_id = create_version(&client.0, upload).wrap_err_with(|| {
                format!(
                    "failed to publish Modrinth version for {}",
                    metadata.projection_key()
                )
            })?;
            info!(
                projection = metadata.projection_key(),
                modrinth_version_id = %version_id,
                "Published Modrinth release version"
            );
            modrinth_ids[index] = Some(version_id);
        }
    }

    let mut curseforge_file_ids = vec![None; verified_targets.len()];
    if let Some(client) = &curseforge_client {
        let project_id = CurseforgeProjectId(request.curseforge_project);
        for (index, target) in verified_targets.iter().enumerate() {
            cancellation.bail_if_cancelled()?;
            let metadata = target.artifact.metadata();
            let target_changelog = format!("```\n{}\n```", metadata.changelog().content().trim());
            let game_versions = target.curseforge_ids.clone().ok_or_else(|| {
                eyre::eyre!(
                    "missing resolved CurseForge game version IDs for {}",
                    metadata.projection_key()
                )
            })?;
            let display_name = release_display_name(metadata);
            let upload_metadata = UploadMetadata {
                changelog: target_changelog,
                changelog_type: "markdown".to_owned(),
                display_name,
                game_versions,
                release_type: "release".to_owned(),
            };
            let file_id = upload_project_file_bytes(
                client,
                project_id,
                &target.release_filename,
                target.artifact.jar_bytes().to_vec(),
                &upload_metadata,
            )
            .wrap_err_with(|| {
                format!(
                    "failed to publish CurseForge file for {}",
                    metadata.projection_key()
                )
            })?;
            info!(
                projection = metadata.projection_key(),
                curseforge_file_id = file_id.0,
                "Published CurseForge release file"
            );
            curseforge_file_ids[index] = Some(file_id.0);
        }
    }

    Ok(build_report(
        request,
        CatalogReleasePublishOutcome::Published,
        tag,
        &github_release_title,
        changelog,
        &verified_targets,
        tag_pushed,
        github_release_published,
        &modrinth_ids,
        &curseforge_file_ids,
    ))
}

#[expect(
    clippy::too_many_arguments,
    reason = "single report constructor keeps explicit verified fields without introducing a parameter bag"
)]
fn build_report(
    request: &CatalogReleasePublishRequest,
    outcome: CatalogReleasePublishOutcome,
    tag: CatalogReleaseTagPlan,
    github_release_title: &str,
    changelog: String,
    verified_targets: &[VerifiedTarget],
    tag_pushed: bool,
    github_release_published: bool,
    modrinth_ids: &[Option<String>],
    curseforge_file_ids: &[Option<u64>],
) -> CatalogReleasePublishReport {
    let targets = verified_targets
        .iter()
        .enumerate()
        .map(|(index, target)| {
            let metadata = target.artifact.metadata();
            CatalogReleasePublishTargetReport {
                projection_key: metadata.projection_key().to_owned(),
                target_id: metadata.target_id().to_owned(),
                minecraft_version: metadata.minecraft_version().to_owned(),
                package_loader: metadata.package_loader().to_owned(),
                source_jar: format!(
                    "{}/{}",
                    metadata.project_dir(),
                    target.artifact.relative_path()
                ),
                release_filename: target.release_filename.clone(),
                display_name: release_display_name(metadata),
                sha256: target.artifact.sha256().to_owned(),
                bytes: target.artifact.bytes(),
                artifact_receipt_sha256: target.artifact.receipt_sha256().to_owned(),
                modrinth_loaders: target.compatibility.loader_slugs.clone(),
                curseforge_version_names: target.compatibility.curseforge_names.clone(),
                curseforge_game_version_ids: target
                    .curseforge_ids
                    .as_ref()
                    .map(|ids| ids.iter().map(|id| id.0).collect()),
                modrinth_version_id: modrinth_ids.get(index).cloned().flatten(),
                curseforge_file_id: curseforge_file_ids.get(index).copied().flatten(),
            }
        })
        .collect();

    CatalogReleasePublishReport {
        schema: PUBLISH_REPORT_SCHEMA.to_owned(),
        outcome,
        mod_version: request.expected_mod_version.as_str().to_owned(),
        repo_root: request.repo_root.display().to_string(),
        tag,
        tag_pushed,
        providers: request.providers.clone(),
        github_repository: request.github_repo.clone(),
        github_release_title: github_release_title.to_owned(),
        github_release_published,
        modrinth_project: request.modrinth_project.clone(),
        curseforge_project: request.curseforge_project,
        changelog,
        targets,
    }
}

fn release_display_name(metadata: &CatalogReleasePlan) -> String {
    format!(
        "{} MC{} v{}",
        SfmModName::VALUE,
        metadata.minecraft_version(),
        metadata.mod_version()
    )
}

fn load_offline_curseforge_catalog(path: &Path) -> Result<CatalogReleaseProviderRequest> {
    let mut file = File::open(path)
        .wrap_err_with(|| format!("cannot open CurseForge game versions '{}'", path.display()))?
        .take(MAX_CURSEFORGE_CATALOG_BYTES + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    ensure!(
        u64::try_from(bytes.len())? <= MAX_CURSEFORGE_CATALOG_BYTES,
        "offline game-version catalog exceeds 8 MiB"
    );
    CatalogReleaseProviderRequest::from_bytes(CatalogReleaseAction::Create, &bytes)
}

fn validate_jar_basename(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !name.contains(['/', '\\', '\0'])
            && name != "."
            && name != ".."
            && Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jar")),
        "--jar-name must be a plain .jar filename without path separators: '{name}'"
    );
    Ok(())
}

fn ensure_existing_tag_matches_head(
    repo_root: &Path,
    tag_name: &str,
    head_commit: &str,
) -> Result<()> {
    let peeled = run_git(
        repo_root,
        [
            "rev-parse",
            "--verify",
            &format!("refs/tags/{tag_name}^{{commit}}"),
        ],
    )?;
    ensure!(
        peeled.trim() == head_commit,
        "existing local tag '{tag_name}' points to {}, not HEAD ({head_commit})",
        peeled.trim()
    );
    Ok(())
}

fn create_annotated_tag(repo_root: &Path, tag_name: &str, commit: &str) -> Result<()> {
    let message = format!("Release v{tag_name}");
    let _ = run_git(repo_root, ["tag", "-a", tag_name, "-m", &message, commit])?;
    info!(tag = tag_name, commit, "Created annotated release tag");
    Ok(())
}

fn push_tag(repo_root: &Path, tag_name: &str) -> Result<()> {
    let refspec = format!("refs/tags/{tag_name}");
    let _ = run_git(repo_root, ["push", "origin", &refspec])?;
    info!(tag = tag_name, "Pushed release tag to origin");
    Ok(())
}

fn publish_github_release(
    github_repo: &str,
    tag_name: &str,
    release_title: &str,
    changelog: &str,
    targets: &[VerifiedTarget],
    notes_dir: Option<&Path>,
) -> Result<()> {
    let staging = tempdir().wrap_err("failed to create temporary GitHub release staging dir")?;
    let mut staged_assets: Vec<(PathBuf, String)> = Vec::with_capacity(targets.len());
    for target in targets {
        let path = staging.path().join(&target.release_filename);
        write(&path, target.artifact.jar_bytes())
            .wrap_err_with(|| format!("failed to stage GitHub asset '{}'", path.display()))?;
        staged_assets.push((path, target.release_filename.clone()));
    }

    let notes_path = match notes_dir {
        Some(dir) => dir.join(format!("sfm-release-{tag_name}-notes.md")),
        None => staging
            .path()
            .join(format!("sfm-release-{tag_name}-notes.md")),
    };
    write(&notes_path, changelog).wrap_err_with(|| {
        format!(
            "failed to write GitHub release notes '{}'",
            notes_path.display()
        )
    })?;

    let exists = Command::new("gh")
        .args(["release", "view", tag_name, "--repo", github_repo])
        .output()
        .wrap_err("failed to run GitHub CLI (`gh`)")?
        .status
        .success();

    if exists {
        run_gh([
            "release",
            "edit",
            tag_name,
            "--repo",
            github_repo,
            "--title",
            release_title,
            "--notes-file",
            &notes_path.to_string_lossy(),
        ])?;
        let mut upload_args = vec![
            "release".to_owned(),
            "upload".to_owned(),
            tag_name.to_owned(),
        ];
        upload_args.extend(
            staged_assets
                .iter()
                .map(|(path, name)| format!("{}#{name}", path.display())),
        );
        upload_args.extend([
            "--repo".to_owned(),
            github_repo.to_owned(),
            "--clobber".to_owned(),
        ]);
        run_gh(upload_args)?;
    } else {
        let mut create_args = vec![
            "release".to_owned(),
            "create".to_owned(),
            tag_name.to_owned(),
        ];
        create_args.extend(
            staged_assets
                .iter()
                .map(|(path, name)| format!("{}#{name}", path.display())),
        );
        create_args.extend([
            "--repo".to_owned(),
            github_repo.to_owned(),
            "--title".to_owned(),
            release_title.to_owned(),
            "--notes-file".to_owned(),
            notes_path.to_string_lossy().into_owned(),
        ]);
        run_gh(create_args)?;
    }

    info!(
        repo = github_repo,
        tag = tag_name,
        assets = staged_assets.len(),
        "Published GitHub release"
    );
    Ok(())
}

fn run_git<I, S>(repo_root: &Path, args: I) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .wrap_err("failed to execute git")?;
    if !output.status.success() {
        bail!(
            "git command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_gh<I, S>(args: I) -> Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let output = Command::new("gh")
        .args(args)
        .output()
        .wrap_err("failed to run GitHub CLI (`gh`)")?;
    if !output.status.success() {
        bail!(
            "GitHub CLI command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stdout.trim().is_empty() {
        info!("{}", stdout.trim());
    }
    Ok(())
}

fn combine_release_changelogs(targets: &[VerifiedTarget]) -> Result<String> {
    let entries: Vec<(&str, &str)> = targets
        .iter()
        .map(|target| {
            let metadata = target.artifact.metadata();
            (metadata.minecraft_version(), metadata.changelog().content())
        })
        .collect();
    combine_target_changelogs(&entries)
}

fn combine_target_changelogs(entries: &[(&str, &str)]) -> Result<String> {
    let Some((_, first)) = entries.first() else {
        bail!("no verified catalog release projections were prepared");
    };
    let first_trimmed = first.trim();
    if entries
        .iter()
        .all(|(_, content)| content.trim() == first_trimmed)
    {
        return Ok(format!("{}\n", first_trimmed.replace("\r\n", "\n")));
    }

    let parsed: Vec<(&str, Vec<&str>)> = entries
        .iter()
        .map(|(target_id, content)| {
            let lines: Vec<&str> = content.trim().lines().map(str::trim_end).collect();
            (*target_id, lines)
        })
        .collect();

    // Seed from the target with the most non-empty lines so optional features stay in
    // their authored position instead of being appended after trailing thank-you lines.
    let seed_index = parsed
        .iter()
        .enumerate()
        .max_by_key(|(_, (_, lines))| lines.iter().filter(|line| !line.is_empty()).count())
        .map_or(0, |(index, _)| index);

    let mut ordered_lines: Vec<String> = Vec::new();
    for line in &parsed[seed_index].1 {
        if line.is_empty() {
            if ordered_lines.last().is_some_and(|prev| !prev.is_empty()) {
                ordered_lines.push(String::new());
            }
            continue;
        }
        if !ordered_lines.iter().any(|existing| existing == line) {
            ordered_lines.push((*line).to_owned());
        }
    }

    for (index, (_, lines)) in parsed.iter().enumerate() {
        if index == seed_index {
            continue;
        }
        let mut last_anchor: Option<usize> = None;
        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some(position) = ordered_lines.iter().position(|existing| existing == line) {
                last_anchor = Some(position);
            } else {
                let insert_at = last_anchor.map_or(ordered_lines.len(), |anchor| anchor + 1);
                ordered_lines.insert(insert_at, (*line).to_owned());
                last_anchor = Some(insert_at);
            }
        }
    }

    let total_targets = parsed.len();
    let mut combined = String::new();
    for line in ordered_lines {
        if line.is_empty() {
            combined.push('\n');
            continue;
        }
        let targets_for_line: Vec<&str> = parsed
            .iter()
            .filter_map(|(target_id, lines)| lines.contains(&line.as_str()).then_some(*target_id))
            .collect();
        combined.push_str(&line);
        if targets_for_line.len() < total_targets {
            combined.push_str(" [MC ");
            combined.push_str(&targets_for_line.join(", "));
            combined.push(']');
        }
        combined.push('\n');
    }
    Ok(combined)
}

fn prompt_yes_no(message: &str) -> Result<bool> {
    stdout_prompt(format!("{message} "))?;
    let mut input = String::new();
    stdin()
        .read_line(&mut input)
        .wrap_err("failed to read confirmation response")?;
    Ok(matches!(
        input.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

#[cfg(test)]
mod tests {
    use super::CatalogReleaseProvider;
    use super::CatalogReleasePublishOutcome;
    use super::CatalogReleasePublishRequest;
    use super::publish_catalog_release;
    use crate::cli::InvocationHomes;
    use eyre::Result;
    use sfm_build::source_projection::catalog_release::CatalogReleaseVersion;
    use sfm_build::source_projection::catalog_release::catalog_release_artifact_fixture::write_fixture_artifact;
    use sfm_build::source_projection::catalog_release::catalog_release_fixture::CatalogReleaseFixture;
    use sfm_build::source_projection::catalog_release::catalog_release_fixture::inventory;
    use sfm_core::cancellation::CancellationToken;
    use sfm_core::git_fixture;
    use sfm_core::paths::AppHome;
    use sfm_core::paths::CacheHome;
    use std::fs;

    #[test]
    fn dry_run_verifies_single_tag_and_artifacts_without_mutations() -> Result<()> {
        let fixture = CatalogReleaseFixture::new("1.20.1")?;
        fixture.publish();
        git_fixture::stage(fixture.repository(), ".");
        git_fixture::commit(fixture.repository(), "Fixture commit");
        let jar_name = "Super Factory Manager (SFM)-MC1.20.1-4.35.0.jar";
        write_fixture_artifact(&fixture, &format!("build/libs/{jar_name}"))?;
        let before = inventory(fixture.repository())?;

        let app_dir = tempfile::tempdir()?;
        let homes = InvocationHomes::new(
            AppHome(app_dir.path().join("home")),
            Ok(CacheHome(app_dir.path().join("cache"))),
        );
        let request = CatalogReleasePublishRequest {
            repo_root: fixture.repository().to_path_buf(),
            projections: vec![fixture.key.clone()],
            expected_mod_version: CatalogReleaseVersion::parse("4.35.0")?,
            jar_name: None,
            providers: CatalogReleaseProvider::all().to_vec(),
            github_repo: "TeamDman/SuperFactoryManager".to_owned(),
            modrinth_project: "aecUorJQ".to_owned(),
            modrinth_token: None,
            modrinth_op_secret: None,
            curseforge_project: 306_935,
            curseforge_token: None,
            curseforge_op_secret: None,
            curseforge_game_versions: None,
            dry_run: true,
            yes: false,
            allow_dirty: false,
        };

        let report = publish_catalog_release(&request, &CancellationToken::new(), &homes)?;
        assert_eq!(report.outcome, CatalogReleasePublishOutcome::DryRun);
        assert_eq!(report.tag.name, "4.35.0");
        assert_eq!(report.github_release_title, "v4.35.0");
        assert!(!report.tag.created);
        assert!(!report.tag_pushed);
        assert!(!report.github_release_published);
        assert_eq!(report.targets.len(), 1);
        assert_eq!(report.targets[0].release_filename, jar_name);
        assert_eq!(
            report.targets[0].display_name,
            "Super Factory Manager (SFM) MC1.20.1 v4.35.0"
        );
        assert_eq!(
            report.targets[0].modrinth_loaders,
            vec!["forge".to_owned(), "neoforge".to_owned()]
        );
        assert_eq!(before, inventory(fixture.repository())?);
        Ok(())
    }

    #[test]
    fn live_publish_rejects_dirty_working_tree_by_default() -> Result<()> {
        let fixture = CatalogReleaseFixture::new("1.19.2")?;
        fixture.publish();
        git_fixture::stage(fixture.repository(), ".");
        git_fixture::commit(fixture.repository(), "Fixture commit");
        let jar_name = "Super Factory Manager (SFM)-MC1.19.2-4.35.0.jar";
        write_fixture_artifact(&fixture, &format!("build/libs/{jar_name}"))?;
        fs::write(fixture.repository().join("untracked-dirty.txt"), "dirty")?;

        let app_dir = tempfile::tempdir()?;
        let homes = InvocationHomes::new(
            AppHome(app_dir.path().join("home")),
            Ok(CacheHome(app_dir.path().join("cache"))),
        );
        let request = CatalogReleasePublishRequest {
            repo_root: fixture.repository().to_path_buf(),
            projections: vec![fixture.key.clone()],
            expected_mod_version: CatalogReleaseVersion::parse("4.35.0")?,
            jar_name: None,
            providers: vec![CatalogReleaseProvider::Github],
            github_repo: "TeamDman/SuperFactoryManager".to_owned(),
            modrinth_project: "aecUorJQ".to_owned(),
            modrinth_token: None,
            modrinth_op_secret: None,
            curseforge_project: 306_935,
            curseforge_token: None,
            curseforge_op_secret: None,
            curseforge_game_versions: None,
            dry_run: false,
            yes: true,
            allow_dirty: false,
        };

        let error = publish_catalog_release(&request, &CancellationToken::new(), &homes)
            .unwrap_err()
            .to_string();
        assert!(error.contains("dirty working tree"), "{error}");
        Ok(())
    }

    #[test]
    fn combine_target_changelogs_preserves_shared_and_annotates_target_specific_lines() -> Result<()>
    {
        let identical = super::combine_target_changelogs(&[
            ("1.19.2", "---- 4.35.0 ----\n-- Shared fix\n"),
            ("1.20.1", "---- 4.35.0 ----\n-- Shared fix\n"),
        ])?;
        assert_eq!(identical, "---- 4.35.0 ----\n-- Shared fix\n");

        let merged = super::combine_target_changelogs(&[
            (
                "1.19.2",
                "NAME \"Changelog\"\n-- Links\n\n---- 4.35.0 ----\n-- Shared fix\n-- Thank you!\n",
            ),
            (
                "1.20.3",
                "NAME \"Changelog\"\n-- Links\n\n---- 4.35.0 ----\n-- Shared fix\n-- NeoForge capability fix (#620)\n-- Thank you!\n",
            ),
            (
                "1.21.1",
                "NAME \"Changelog\"\n-- Links\n\n---- 4.35.0 ----\n-- Shared fix\n-- NeoForge capability fix (#620)\n-- Thank you!\n",
            ),
        ])?;
        assert_eq!(
            merged,
            "NAME \"Changelog\"\n-- Links\n\n---- 4.35.0 ----\n-- Shared fix\n-- NeoForge capability fix (#620) [MC 1.20.3, 1.21.1]\n-- Thank you!\n"
        );
        Ok(())
    }
}
