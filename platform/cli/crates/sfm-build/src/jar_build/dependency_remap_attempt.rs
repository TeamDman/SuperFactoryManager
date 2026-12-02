//! Fresh remap workspace; it never imports prior project-local existence hits.
use super::forge_preparation_cache::make_held_directory;
use crate::source_projection::core_input_leases::DirectoryLeases;
use std::path::Path;
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) struct DependencyRemapAttempt {
    pub(super) outputs: Vec<(&'static str, PathBuf)>,
    _ancestry: DirectoryLeases,
    // Drop directory handles before TempDir removes only this attempt's scratch.
    _scratch: TempDir,
}

impl DependencyRemapAttempt {
    pub(super) fn create(base: &Path, key: &str) -> eyre::Result<Option<Self>> {
        let work = base.join("work");
        let Some((_verified_work, _work_ancestry)) = make_held_directory(&work)? else {
            return Ok(None);
        };
        // This diagnostic/output path is not the Java cwd: the existing launch
        // adapter transports it through its bounded short retained scratch.
        let scratch = tempfile::Builder::new()
            .prefix(&format!("remap-{key}-"))
            .tempdir_in(&work)?;
        let path = scratch.path();
        let Some((_verified_path, ancestry)) = make_held_directory(path)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            outputs: vec![
                ("specialsource.jar", path.join("specialsource.jar")),
                ("remapped.jar", path.join("remapped.jar")),
            ],
            _ancestry: ancestry,
            _scratch: scratch,
        }))
    }
}

#[cfg(test)]
mod tests {
    use crate::jar_build::engine::RetainedSpecialSourceScratch;
    use crate::jar_build::engine::SPECIALSOURCE_LAUNCH_CWD_LIMIT;
    use crate::jar_build::engine::require_specialsource_normal_absolute_path;
    use crate::jar_build::engine::specialsource_dependency_arguments;
    use crate::jar_build::engine::specialsource_path_utf16_units;
    use std::env;
    use super::*;
    use std::fs;

    #[test]
    fn dependency_remap_workspace_keeps_normal_spelling_and_full_key_identity() -> eyre::Result<()>
    {
        let root = tempfile::tempdir()?;
        let key = "a".repeat(64);
        let base = root.path().join("selected-store");
        let (_verified_base, _base_ancestry) = make_held_directory(&base)?.unwrap();
        let attempt = DependencyRemapAttempt::create(&base, &key)?.unwrap();
        for (_, path) in &attempt.outputs {
            require_specialsource_normal_absolute_path(path)?;
            assert!(
                path.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .contains(&key)
            );
        }
        let input = root.path().join("input.jar");
        let mapping = root.path().join("mapping.tsrg");
        let args = specialsource_dependency_arguments(
            &input,
            &attempt.outputs[0].1,
            &mapping,
        )?;
        assert_eq!(args[3], attempt.outputs[0].1.to_str().unwrap());
        let scratch =
            RetainedSpecialSourceScratch::create(&env::temp_dir())?;
        assert!(
            specialsource_path_utf16_units(&scratch.path)?
                < SPECIALSOURCE_LAUNCH_CWD_LIMIT
        );
        assert_ne!(scratch.path, attempt.outputs[0].1.parent().unwrap());
        assert!(!attempt.outputs.iter().any(|(_, path)| path.exists()));
        let scratch_path = attempt.outputs[0].1.parent().unwrap().to_path_buf();
        fs::write(&attempt.outputs[0].1, b"attempt-owned output")?;
        drop(attempt);
        assert!(!scratch_path.exists());
        Ok(())
    }
}
