use super::build_project_identity::BuildProjectIdentity;
use super::named_compile_options::NamedCompileOptions;
use super::selected_source_cache::SelectedSourceCache;
#[cfg(test)]
use super::selected_source_cache::select_source_cache;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::native_cache_root;
use crate::paths::CacheHome;
use std::collections::BTreeSet;
#[cfg(test)]
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

pub(in crate::jar_build::engine) const PROJECT_COMPILE_ANNOTATION_COORDINATES: [(&str, &str); 2] = [
    (
        "project-compile-annotations",
        "org.jetbrains:annotations:24.0.1",
    ),
    (
        "project-compile-jsr305",
        "com.google.code.findbugs:jsr305:3.0.2",
    ),
];

#[must_use]
pub fn resolve_native_cache_path(
    repository: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
) -> PathBuf {
    if let Some(explicit) = explicit {
        return explicit.to_path_buf();
    }
    if let Some(cache_home) = cache_home {
        let simplified = dunce::simplified(&cache_home.0);
        return if simplified.exists() {
            dunce::canonicalize(simplified).unwrap_or_else(|_| simplified.to_path_buf())
        } else {
            simplified.to_path_buf()
        };
    }
    dunce::simplified(repository).join("sfm-toolchain-data")
}

pub(crate) fn catalog_native_cache_path(repository: &Path, explicit: Option<&Path>) -> PathBuf {
    resolve_native_cache_path(repository, explicit, None)
}

/// # Errors
/// Returns an error if the requested cache root cannot be admitted for this project.
pub fn preflight_named_cache_root(
    path: &Path,
    repository: &Path,
    source: &Path,
    sdk: &Path,
) -> eyre::Result<PathBuf> {
    native_cache_root::NativeCacheRoot::preflight(
        path,
        dunce::simplified(repository),
        dunce::simplified(source),
        dunce::simplified(sdk),
    )
}

pub(in crate::jar_build::engine) fn selected_named_cache_owner(
    options: &NamedCompileOptions,
    identity: &BuildProjectIdentity,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<Arc<native_cache_root::NativeCacheRoot>>> {
    if let Some(selected) = &options.pinned_sdk {
        let root = options.cache_root.as_deref().ok_or_else(|| {
            eyre::eyre!("Pinned native SDK requires its selected guarded cache root")
        })?;
        let source_project = identity.minecraft_dir();
        eyre::ensure!(
            root == selected.cache_root()
                && options.java_home == selected.home()
                && dunce::canonicalize(identity.repository_root())?
                    == dunce::canonicalize(&selected.repository)?
                && dunce::canonicalize(&source_project)?
                    == dunce::canonicalize(&selected.source_project)?,
            "Pinned native SDK root, source or home differs from its selected owner"
        );
        selected.recheck(cancellation)?;
        return Ok(Some(Arc::clone(&selected.owner)));
    }
    options
        .cache_root
        .as_deref()
        .map(|path| {
            native_cache_root::NativeCacheRoot::acquire(
                path,
                identity.repository_root(),
                &identity.minecraft_dir(),
                &options.java_home,
                cancellation,
            )
        })
        .transpose()
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "Frozen grammar paths and role membership require exact case, not aliases."
)]
pub(in crate::jar_build::engine) fn select_project_compile_grammars<'a>(
    owned_paths: impl IntoIterator<Item = &'a str>,
) -> eyre::Result<Vec<&'a str>> {
    let paths = owned_paths
        .into_iter()
        .filter(|path| path.starts_with("src/") && path.ends_with(".g4"))
        .collect::<BTreeSet<_>>();
    let baseline = [
        "src/main/antlr/sfml/SFML.g4",
        "src/main/antlr/toml/TomlLexer.g4",
        "src/main/antlr/toml/TomlParser.g4",
    ];
    let pair = [
        "src/main/antlr/antlr4/ANTLRv4Lexer.g4",
        "src/main/antlr/antlr4/ANTLRv4Parser.g4",
    ];
    eyre::ensure!(
        baseline.iter().all(|path| paths.contains(path)),
        "project lacks required baseline grammars"
    );
    eyre::ensure!(
        paths.contains(pair[0]) == paths.contains(pair[1]),
        "project requires the complete optional ANTLRv4 pair"
    );
    eyre::ensure!(
        paths
            .iter()
            .all(|path| baseline.contains(path) || pair.contains(path)),
        "project contains an unsupported owned grammar"
    );
    let mut result = baseline.into_iter().collect::<Vec<_>>();
    if paths.contains(pair[0]) {
        result.extend(pair);
    }
    Ok(result)
}

pub(crate) fn select_source_cache_with_home(
    repository: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    // Branch selectors obtain their worktree path from Git, which may use '/' on
    // Windows. The native cache guard requires the actual canonical spelling.
    let repository = dunce::canonicalize(repository)?;
    let path = resolve_native_cache_path(&repository, explicit, cache_home);
    let owner = native_cache_root::NativeCacheRoot::acquire_for_source(
        &path,
        &repository,
        &repository.join("platform/minecraft"),
        cancellation,
    )?;
    Ok(SelectedSourceCache {
        home: CacheHome(owner.path().to_path_buf()),
        _owner: owner,
    })
}

#[cfg(test)]
mod catalog_native_cache_path_tests {
    use super::*;

    #[test]
    fn catalog_cache_defaults_to_the_selected_checkout_and_preserves_override() {
        let repository = Path::new("D:/selected/repository");
        assert_eq!(
            catalog_native_cache_path(repository, None),
            repository.join("sfm-toolchain-data")
        );
        let override_path = Path::new("D:/selected/shared-cache");
        assert_eq!(
            catalog_native_cache_path(repository, Some(override_path)),
            override_path
        );
    }

    #[cfg(windows)]
    #[test]
    fn catalog_cache_simplifies_verbatim_selected_checkout_without_simplifying_override() {
        let repository = Path::new(r"\\?\D:\selected\repository");
        assert_eq!(
            catalog_native_cache_path(repository, None),
            PathBuf::from(r"D:\selected\repository\sfm-toolchain-data")
        );
        let override_path = Path::new(r"\\?\D:\selected\shared-cache");
        assert_eq!(
            catalog_native_cache_path(repository, Some(override_path)),
            override_path
        );
    }

    #[test]
    fn source_cache_uses_selected_checkout_and_guarded_explicit_override() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let cancel = CancellationToken::new();
        let selected = select_source_cache(&repository, None, &cancel)?;
        assert_eq!(selected.home().0, repository.join("sfm-toolchain-data"));

        let override_path = temporary.path().join("shared");
        let overridden = select_source_cache(&repository, Some(&override_path), &cancel)?;
        assert_eq!(overridden.home().0, override_path);
        assert!(override_path.join(".sfm-native-cache-root.json").is_file());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn source_cache_accepts_git_style_slashes_for_selected_worktree() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let git_spelling = PathBuf::from(repository.to_string_lossy().replace('\\', "/"));
        let selected = select_source_cache(&git_spelling, None, &CancellationToken::new())?;
        assert_eq!(selected.home().0, repository.join("sfm-toolchain-data"));
        Ok(())
    }

    #[test]
    fn source_cache_rejects_existing_unmarked_or_mismatched_roots() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = temporary.path().join("checkout");
        fs::create_dir_all(repository.join("platform/minecraft"))?;
        let repository = dunce::canonicalize(repository)?;
        let unmarked = temporary.path().join("unmarked");
        fs::create_dir(&unmarked)?;
        let cancel = CancellationToken::new();
        assert!(select_source_cache(&repository, Some(&unmarked), &cancel).is_err());
        let mismatched = temporary.path().join("mismatched");
        fs::create_dir(&mismatched)?;
        fs::write(
            mismatched.join(".sfm-native-cache-root.json"),
            b"wrong owner",
        )?;
        assert!(select_source_cache(&repository, Some(&mismatched), &cancel).is_err());
        assert_eq!(
            fs::read(mismatched.join(".sfm-native-cache-root.json"))?,
            b"wrong owner"
        );
        Ok(())
    }
}
