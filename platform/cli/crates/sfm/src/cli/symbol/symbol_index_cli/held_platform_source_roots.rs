use sfm_build::dependency_inventory::SourceStatus;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::source_provider::SourceProviderKind;
use sfm_projection::core_input_leases::DirectoryLeases;
use std::collections::BTreeSet;
use std::fs::read_dir;
use std::path::PathBuf;

/// Keep catalog-owned platform directory ancestry stable while the index reads
/// it. A final sealed-archive check below rejects changed leaf bytes before
/// publishing, including on Unix where an open directory cannot deny rename.
#[derive(Default)]
pub(super) struct HeldPlatformSourceRoots {
    leases: DirectoryLeases,
    directories: Vec<PathBuf>,
}

impl HeldPlatformSourceRoots {
    pub(super) fn recheck(&mut self) -> eyre::Result<()> {
        for directory in &self.directories {
            self.leases.prepare(directory, "__sfm_source_reader__")?;
        }
        Ok(())
    }
}

pub(super) fn hold_platform_source_roots(
    preflight: &SourcePreflight,
) -> eyre::Result<HeldPlatformSourceRoots> {
    let mut held = HeldPlatformSourceRoots::default();
    let mut pending = preflight
        .components
        .iter()
        .flat_map(|component| &component.providers)
        .filter(|provider| {
            provider.kind == SourceProviderKind::PlatformPipeline
                && provider.status == SourceStatus::Acquired
        })
        .flat_map(|provider| provider.searchable_roots.iter().cloned())
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(directory) = pending.pop() {
        if !seen.insert(directory.clone()) {
            continue;
        }
        held.leases.prepare(&directory, "__sfm_source_reader__")?;
        for entry in read_dir(&directory)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            eyre::ensure!(
                !kind.is_symlink(),
                "platform source tree contains a link: {}",
                entry.path().display()
            );
            if kind.is_dir() {
                pending.push(entry.path());
            }
        }
        held.directories.push(directory);
    }
    Ok(held)
}

pub(super) fn ensure_platform_sources_unchanged(
    original: &SourcePreflight,
    current: &SourcePreflight,
) -> eyre::Result<()> {
    for component in &original.components {
        for provider in component.providers.iter().filter(|provider| {
            provider.kind == SourceProviderKind::PlatformPipeline
                && provider.status == SourceStatus::Acquired
        }) {
            let still_ready = current.components.iter().any(|candidate| {
                candidate.target == component.target
                    && candidate.providers.iter().any(|now| {
                        now.id == provider.id
                            && now.kind == SourceProviderKind::PlatformPipeline
                            && now.status == SourceStatus::Acquired
                            && now.searchable_roots == provider.searchable_roots
                    })
            });
            eyre::ensure!(
                still_ready,
                "platform source changed while building the dependency index: {}/{}",
                component.target,
                provider.id
            );
        }
    }
    Ok(())
}
