use super::super::catalog_owned_file_receipt::CatalogOwnedFileReceipt;
use super::super::catalog_owned_project::CatalogOwnedProject;
use super::super::catalog_owned_project_receipt::CatalogOwnedProjectReceipt;
use super::super::catalog_owned_project_receipt::RECEIPT_SCHEMA;
use super::super::generated_source_inventory::inventory_digest;
use super::super::generated_source_inventory::portable_path;
use super::super::selected_template_mode::selected_template_mode;
use super::CollectedCatalogProject;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::provenance::sha256;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

impl CollectedCatalogProject {
    pub(super) fn finish_ownership(
        self,
        project_root: &Path,
        source_inventory: &BTreeSet<String>,
        scope: &str,
    ) -> Result<CatalogOwnedProject> {
        let entries: Vec<(&String, &ProjectedArtifact)> = self.artifacts.iter().collect();
        let files = entries
            .par_iter()
            .map(|(output, artifact)| {
                let source_sha256 = sha256(&artifact.source_bytes);
                let output_sha256 = if artifact.source_bytes == artifact.output_bytes {
                    source_sha256.clone()
                } else {
                    sha256(&artifact.output_bytes)
                };
                Ok((
                    (*output).clone(),
                    CatalogOwnedFileReceipt {
                        related_references: artifact.related_references.clone(),
                        authored_input: artifact.source_path.clone(),
                        declared_template: selected_template_mode(&self.selection, output)?,
                        source_sha256,
                        source_bytes: artifact.source_bytes.len() as u64,
                        output_sha256,
                        output_bytes: artifact.output_bytes.len() as u64,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let receipt = CatalogOwnedProjectReceipt {
            schema: RECEIPT_SCHEMA.to_owned(),
            scope: scope.to_owned(),
            projection_key: self.identity.projection_key.clone(),
            environment: self.identity.environment,
            target_id: self.identity.target_id.clone(),
            minecraft_version: self.identity.minecraft_version.clone(),
            java_major: self.selection.build_target.java_major,
            loader: self.selection.build_target.loader.clone(),
            context_identity: self.identity.context_identity.clone(),
            project_dir: portable_path(
                &self
                    .loaded
                    .catalog
                    .project_dir(&self.identity.projection_key)?,
            )?,
            catalog_sha256: self.loaded.catalog_sha256().to_owned(),
            feature_definitions_sha256: self.loaded.feature_definitions_sha256().to_owned(),
            legacy_project_inputs_sha256: None,
            authored_source_inventory_sha256: self.source_inventory.identity()?,
            generated_source_inventory_sha256: inventory_digest(source_inventory)?,
            files,
        };
        let project_root = checked_directory(project_root)?;
        Ok(CatalogOwnedProject {
            collected: self,
            project_root,
            receipt,
            ownership_identity: OnceLock::new(),
            invocation_checks: None,
            #[cfg(any(windows, target_os = "linux"))]
            release_observation: None,
        })
    }
}
