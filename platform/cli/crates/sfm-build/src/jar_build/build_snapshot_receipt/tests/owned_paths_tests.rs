use super::super::owned_paths::canonical_directory;
use super::super::owned_paths::checked_descendant;
use super::super::owned_paths::ensure_owned_directory;
use super::super::owned_paths::same_path_spelling;
use eyre::Result;
use std::fs;
use std::path::Path;

#[cfg(windows)]
#[test]
fn long_windows_owner_accepts_equivalent_prefix_but_rejects_aliases() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let owner = dunce::canonicalize(temporary.path())?
        .join("OwnedCase")
        .join("a".repeat(128))
        .join("b".repeat(128));
    fs::create_dir_all(&owner)?;
    let verbatim = canonical_directory(&owner)?;
    assert_ne!(owner, verbatim);
    let child = owner.join("NestedCase/Child");
    ensure_owned_directory(&verbatim, &child)?;
    assert_eq!(
        checked_descendant(&verbatim, &child)?,
        Path::new("NestedCase/Child")
    );
    assert!(ensure_owned_directory(&verbatim, &owner.join("nestedcase/Child")).is_err());
    drop(checked_descendant(&verbatim, &owner.join("../escape")).unwrap_err());
    drop(checked_descendant(&verbatim, &owner.join("CON.txt")).unwrap_err());
    drop(checked_descendant(&verbatim, &owner.join("trailing.")).unwrap_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_prefix_equivalence_preserves_exact_component_spelling() {
    for (normal, verbatim) in [
        (r"C:\Owned\Nested", r"\\?\C:\Owned\Nested"),
        (
            r"\\server\share\Owned\Nested",
            r"\\?\UNC\server\share\Owned\Nested",
        ),
    ] {
        assert!(same_path_spelling(Path::new(normal), Path::new(verbatim)));
        assert!(same_path_spelling(Path::new(verbatim), Path::new(normal)));
    }
    for other in [
        r"\\?\C:\owned\Nested",
        r"\\.\C:\Owned\Nested",
        r"\\?\D:\Owned\Nested",
    ] {
        assert!(!same_path_spelling(
            Path::new(r"C:\Owned\Nested"),
            Path::new(other)
        ));
    }
    assert!(!same_path_spelling(
        Path::new(r"\\server\share\Owned"),
        Path::new(r"\\?\UNC\SERVER\share\Owned"),
    ));
}
