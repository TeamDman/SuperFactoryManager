use super::incremental_source_entry::IncrementalSourceEntry;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use tempfile::NamedTempFile;

pub(super) const INCREMENTAL_MANIFEST_SCHEMA_VERSION: u32 = 2;

/// Persistent disk manifest enabling classfile-ABI incremental `javac` per source set.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub(super) struct IncrementalJavacManifest {
    pub(super) schema_version: u32,
    pub(super) environment_fingerprint: String,
    /// Snapshot of upstream (`main`) class ABIs observed when this source set was last compiled.
    pub(super) upstream_class_abis: BTreeMap<String, String>,
    /// Snapshot of upstream (`main`) class compile-time constant hashes observed when last compiled.
    pub(super) upstream_constant_hashes: BTreeMap<String, String>,
    /// Keyed by package-relative normalized path (e.g. `ca/teamdman/sfm/SFM.java`).
    pub(super) sources: BTreeMap<String, IncrementalSourceEntry>,
}

impl IncrementalJavacManifest {
    pub(super) fn has_current_schema(path: &Path) -> bool {
        let Ok(mut file) = fs::File::open(path) else {
            return false;
        };
        let expected = format!("{{\"schema_version\":{INCREMENTAL_MANIFEST_SCHEMA_VERSION},");
        let mut prefix = [0_u8; 48];
        let Ok(count) = file.read(&mut prefix) else {
            return false;
        };
        prefix[..count].starts_with(expected.as_bytes())
    }

    pub(super) fn load(path: &Path) -> Option<Self> {
        let raw = fs::read_to_string(path).ok()?;
        let parsed: Self = facet_json::from_str(&raw).ok()?;
        if parsed.schema_version != INCREMENTAL_MANIFEST_SCHEMA_VERSION {
            return None;
        }
        Some(parsed)
    }

    pub(super) fn save_atomic(&self, path: &Path) -> Result<()> {
        let Some(parent) = path.parent() else {
            eyre::bail!(
                "Incremental javac manifest has no parent: {}",
                path.display()
            );
        };
        fs::create_dir_all(parent)?;
        let encoded = facet_json::to_string(self)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        temp.write_all(encoded.as_bytes())?;
        temp.flush()?;
        temp.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    /// Collects all `internal_name -> abi_hash` entries across every source in this manifest.
    pub(super) fn all_class_abis(&self) -> BTreeMap<String, String> {
        let mut abis = BTreeMap::new();
        for entry in self.sources.values() {
            for (class_name, abi_hash) in &entry.class_abis {
                abis.insert(class_name.clone(), abi_hash.clone());
            }
        }
        abis
    }

    /// Collects all `internal_name -> constant_values_hash` entries across every source.
    pub(super) fn all_class_constant_hashes(&self) -> BTreeMap<String, String> {
        let mut hashes = BTreeMap::new();
        for entry in self.sources.values() {
            for (class_name, const_hash) in &entry.class_constant_hashes {
                hashes.insert(class_name.clone(), const_hash.clone());
            }
        }
        hashes
    }

    /// Collects all `internal_name -> supertypes` edges across every source in this manifest.
    pub(super) fn all_class_supertypes(&self) -> BTreeMap<String, Vec<String>> {
        let mut supertypes = BTreeMap::new();
        for entry in self.sources.values() {
            for (class_name, parents) in &entry.class_supertypes {
                supertypes.insert(class_name.clone(), parents.clone());
            }
        }
        supertypes
    }

    /// Expands a set of ABI-changed internal class names down inheritance edges
    /// (`extends` / `implements`) so callers referencing a subclass whose inherited
    /// member changed are also recompiled.
    pub(super) fn expand_changed_subtypes(
        &self,
        initial_changed: &BTreeSet<String>,
        extra_supertypes: Option<&BTreeMap<String, Vec<String>>>,
    ) -> BTreeSet<String> {
        if initial_changed.is_empty() {
            return BTreeSet::new();
        }
        let mut subtypes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for entry in self.sources.values() {
            for (child, parents) in &entry.class_supertypes {
                for parent in parents {
                    subtypes
                        .entry(parent.as_str())
                        .or_default()
                        .push(child.as_str());
                }
            }
        }
        if let Some(extra) = extra_supertypes {
            for (child, parents) in extra {
                for parent in parents {
                    subtypes
                        .entry(parent.as_str())
                        .or_default()
                        .push(child.as_str());
                }
            }
        }

        let mut expanded = initial_changed.clone();
        let mut frontier: Vec<String> = initial_changed.iter().cloned().collect();
        while let Some(current) = frontier.pop() {
            if let Some(children) = subtypes.get(current.as_str()) {
                for &child in children {
                    if expanded.insert(child.to_owned()) {
                        frontier.push(child.to_owned());
                    }
                }
            }
        }
        expanded
    }

    /// Returns all relative source keys whose compiled classes reference any class
    /// in `changed_classes` (excluding sources already present in `already_compiled`).
    pub(super) fn dependent_sources(
        &self,
        changed_classes: &BTreeSet<String>,
        already_compiled: &BTreeSet<String>,
    ) -> Vec<String> {
        if changed_classes.is_empty() {
            return Vec::new();
        }
        let mut dependents = Vec::new();
        for (source_key, entry) in &self.sources {
            if already_compiled.contains(source_key) {
                continue;
            }
            if entry
                .referenced_classes
                .iter()
                .any(|referenced| changed_classes.contains(referenced))
            {
                dependents.push(source_key.clone());
            }
        }
        dependents
    }
}
