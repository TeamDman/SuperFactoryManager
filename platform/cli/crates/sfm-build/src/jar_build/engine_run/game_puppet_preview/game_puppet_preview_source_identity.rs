use crate::git_read;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::collect_files_under;
use eyre::Context as _;
use facet::Facet;
use gix::status::UntrackedFiles;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::path::Path;

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewSourceIdentity {
    #[facet(rename = "gitRevision")]
    pub(crate) git_revision: String,
    #[facet(rename = "workingTreeDirty")]
    pub(crate) working_tree_dirty: bool,
    #[facet(rename = "sourceFingerprint")]
    pub(crate) source_fingerprint: ContentHash,
}

// The named project keeps a canonical Windows root while Java paths use
// Win32 spelling. `dunce::simplified` preserves `\\?\` when a path exceeds
// `MAX_PATH`, so strip plain drive-letter verbatim prefixes on both sides
// without weakening containment.
fn strip_verbatim_drive_prefix(path: &Path) -> &Path {
    let simplified = dunce::simplified(path);
    if let Some(rest) = simplified.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\'
        {
            return Path::new(rest);
        }
    }
    simplified
}

fn game_puppet_preview_relative_source_path<'a>(
    root: &Path,
    file: &'a Path,
) -> eyre::Result<&'a Path> {
    strip_verbatim_drive_prefix(file)
        .strip_prefix(strip_verbatim_drive_prefix(root))
        .wrap_err_with(|| format!("Preview source escaped worktree: {}", file.display()))
}

pub(in crate::jar_build::engine) fn game_puppet_preview_source_identity(
    plan: &BuildPlan,
) -> eyre::Result<GamePuppetPreviewSourceIdentity> {
    plan.recheck_named_inputs()?;
    let repository = gix::discover(plan.repository_root()).ok();
    let git_revision = repository
        .as_ref()
        .and_then(|repo| repo.head_id().ok())
        .map_or_else(|| "unavailable".to_owned(), |id| id.to_string());
    let working_tree_dirty = repository.as_ref().is_none_or(|repo| {
        git_read::working_tree_dirty(repo, Some(UntrackedFiles::Files)).unwrap_or(true)
    });

    let mut source_inputs = vec![plan.lockfile_path.clone()];
    let workspace = plan.repository_root().join("platform/cli");
    if workspace.join("Cargo.toml").is_file() {
        source_inputs.extend([
            workspace.join("Cargo.toml"),
            workspace.join("Cargo.lock"),
            workspace.join("crates"),
        ]);
    }
    let mut fingerprint_input = b"sfm-game-puppet-source-identity-v2\n".to_vec();
    let selected_project = match &plan.identity {
        BuildProjectIdentity::Worktree { root, .. } => {
            source_inputs.push(root.join("platform/minecraft/src"));
            None
        }
        BuildProjectIdentity::Catalog { project, .. } => Some(project.as_ref()),
    };
    if let Some(project) = selected_project {
        // The checked receipt binds selected authored and rendered bytes to this
        // projection's context. Unselected templates and the retired flat tree
        // cannot become evidence for a catalog runtime.
        fingerprint_input.extend_from_slice(project.ownership_identity()?.as_bytes());
        fingerprint_input.push(b'\n');
    }
    let mut files = Vec::new();
    for input in source_inputs {
        if input.is_file() {
            files.push(input);
        } else if input.is_dir() {
            files.extend(collect_files_under(&input)?);
        }
    }
    files.sort();
    files.dedup();
    for file in files {
        let relative = game_puppet_preview_relative_source_path(plan.repository_root(), &file)?;
        fingerprint_input
            .extend_from_slice(relative.to_string_lossy().replace('\\', "/").as_bytes());
        fingerprint_input.push(b'\n');
        fingerprint_input.extend_from_slice(
            ContentHash::from_path(&file, ContentHashAlgorithm::Blake3)?
                .to_string()
                .as_bytes(),
        );
        fingerprint_input.push(b'\n');
    }
    Ok(GamePuppetPreviewSourceIdentity {
        git_revision,
        working_tree_dirty,
        source_fingerprint: ContentHash::from_bytes(
            &fingerprint_input,
            ContentHashAlgorithm::Blake3,
        ),
    })
}

#[cfg(all(test, windows))]
mod preview_source_prefix_tests {
    use super::game_puppet_preview_relative_source_path;
    use std::path::Path;

    #[test]
    fn mixed_windows_prefix_spellings_preserve_the_same_relative_identity() {
        let relative = Path::new(r"platform\minecraft\sfm-toolchain.lock.json");
        let normal_root = Path::new(r"D:\SFM");
        let verbatim_root = Path::new(r"\\?\D:\SFM");
        let normal_file = normal_root.join(relative);
        let verbatim_file = verbatim_root.join(relative);
        for root in [normal_root, verbatim_root] {
            for file in [&normal_file, &verbatim_file] {
                assert_eq!(
                    game_puppet_preview_relative_source_path(root, file).unwrap(),
                    relative
                );
            }
        }
    }

    #[test]
    fn long_verbatim_windows_paths_exceeding_max_path_strip_cleanly() {
        let normal_root = Path::new(r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection");
        let relative = Path::new(
            r"platform\cli\crates\sfm-build\src\jar_build\fixtures\maven\com\google\guava\listenablefuture\9999.0-empty-to-avoid-conflict-with-guava\listenablefuture-9999.0-empty-to-avoid-conflict-with-guava.pom",
        );
        let long_verbatim_file =
            Path::new(r"\\?\D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection")
                .join(relative);
        assert!(long_verbatim_file.as_os_str().len() > 260);
        assert_eq!(
            game_puppet_preview_relative_source_path(normal_root, &long_verbatim_file).unwrap(),
            relative
        );
    }

    #[test]
    fn normalization_keeps_outside_and_relative_source_paths_rejected() {
        let root = Path::new(r"\\?\D:\SFM");
        for file in [
            Path::new(r"D:\Other\sfm-toolchain.lock.json"),
            Path::new("sfm-toolchain.lock.json"),
        ] {
            drop(game_puppet_preview_relative_source_path(root, file).unwrap_err());
        }
    }
}
