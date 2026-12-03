use super::super::DefinitionDependencySourceRoot;
use super::super::DefinitionWorkspaceIdentityInput;
use super::super::JavaSourceRootKind;
use super::super::JavaSourceWorkspace;
use super::super::definition_workspace_fingerprint;
use super::symbol_server_dependency_source_root_output::SymbolServerDependencySourceRootOutput;
use super::symbol_server_managed_source_root_output::SymbolServerManagedSourceRootOutput;
use super::symbol_server_workspace_root_output::SymbolServerWorkspaceRootOutput;
use super::workspace_root_projection::project_dependency_source_roots;
use super::workspace_root_projection::project_workspace_roots;
use facet::Facet;
use std::collections::BTreeSet;
use std::path::Path;

/// Exact workspace value Java must copy into subsequent requests, plus the
/// ordered filesystem mapping needed to derive document identity without
/// guessing from display paths.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerWorkspaceOutput {
    pub request_workspace: DefinitionWorkspaceIdentityInput,
    pub roots: Vec<SymbolServerWorkspaceRootOutput>,
    #[facet(default)]
    pub dependency_source_roots: Vec<SymbolServerDependencySourceRootOutput>,
    #[facet(default)]
    pub managed_source_roots: Vec<SymbolServerManagedSourceRootOutput>,
}

impl SymbolServerWorkspaceOutput {
    /// Validate the exact ordered request-root mappings and additive managed
    /// resolver mappings advertised to clients.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid request identity, missing/duplicate root
    /// authority, non-absolute filesystem paths, or blank mapping fields.
    pub fn validate(&self) -> eyre::Result<()> {
        self.request_workspace.validate()?;
        self.validate_workspace_roots()?;
        self.validate_managed_source_roots()?;
        self.validate_dependency_source_roots()
    }

    fn validate_workspace_roots(&self) -> eyre::Result<()> {
        if self.request_workspace.source_roots.len() != self.roots.len() {
            eyre::bail!(
                "served workspace has {} source roots but {} ordered root mappings",
                self.request_workspace.source_roots.len(),
                self.roots.len()
            );
        }
        let mut mapped_root_ids = BTreeSet::new();
        for (root, mapping) in self.request_workspace.source_roots.iter().zip(&self.roots) {
            if mapping.root_id.trim().is_empty()
                || mapping.source_set.trim().is_empty()
                || mapping.report_root_path.trim().is_empty()
            {
                eyre::bail!("served workspace root mapping contains a blank identity field");
            }
            if !mapped_root_ids.insert(mapping.root_id.as_str()) {
                eyre::bail!(
                    "served workspace root mapping id is duplicated: {}",
                    mapping.root_id
                );
            }
            if root.id != mapping.root_id
                || root.source_set != mapping.source_set
                || root.path != mapping.report_root_path
            {
                eyre::bail!(
                    "served workspace root mapping `{}` does not match the ordered request root",
                    mapping.root_id
                );
            }
            if !Path::new(&mapping.canonical_absolute_path).is_absolute() {
                eyre::bail!(
                    "served workspace root `{}` path is not absolute",
                    mapping.root_id
                );
            }
        }
        for root in &self.request_workspace.source_roots {
            if !mapped_root_ids.contains(root.id.as_str()) {
                eyre::bail!(
                    "served source root `{}` has no ordered root mapping",
                    root.id
                );
            }
        }
        Ok(())
    }

    fn validate_managed_source_roots(&self) -> eyre::Result<()> {
        let mut managed_root_keys = BTreeSet::new();
        for root in &self.managed_source_roots {
            if root.resolver_id.trim().is_empty()
                || root.address_scheme.trim().is_empty()
                || root.root_address.trim().is_empty()
                || root.resolver_identity.trim().is_empty()
                || root.root_id.trim().is_empty()
                || root.source_set.trim().is_empty()
                || root
                    .portable_root_path
                    .as_deref()
                    .is_some_and(|path| path.trim().is_empty())
                || root
                    .report_prefix
                    .as_deref()
                    .is_some_and(|path| path.trim().is_empty())
            {
                eyre::bail!("served managed source root contains an invalid identity field");
            }
            if !managed_root_keys.insert((root.resolver_id.as_str(), root.root_id.as_str())) {
                eyre::bail!(
                    "served managed source root is duplicated: {}://{}",
                    root.resolver_id,
                    root.root_id
                );
            }
            if !Path::new(&root.canonical_absolute_path).is_absolute() {
                eyre::bail!(
                    "served managed source root `{}://{}` path is not absolute",
                    root.resolver_id,
                    root.root_id
                );
            }
            let expected_root_address = format!("{}://{}/", root.address_scheme, root.root_id);
            if root.root_address != expected_root_address {
                eyre::bail!(
                    "served managed source root `{}://{}` has non-canonical root address `{}`",
                    root.resolver_id,
                    root.root_id,
                    root.root_address
                );
            }
            let Some(request_root) = self
                .request_workspace
                .source_roots
                .iter()
                .find(|candidate| {
                    candidate.id == root.root_id && candidate.source_set == root.source_set
                })
            else {
                eyre::bail!(
                    "served managed source root `{}://{}` has no matching request root",
                    root.resolver_id,
                    root.root_id
                );
            };
            if request_root.kind == JavaSourceRootKind::Jdk
                && (root.resolver_id != "jdk-source" || root.address_scheme != "jdk-source")
            {
                eyre::bail!(
                    "served JDK source root `{}` does not use the jdk-source resolver",
                    root.root_id
                );
            }
        }
        for root in &self.request_workspace.source_roots {
            if root.exists
                && root.kind == JavaSourceRootKind::Jdk
                && !self.managed_source_roots.iter().any(|mapping| {
                    mapping.root_id == root.id
                        && mapping.resolver_id == "jdk-source"
                        && mapping.address_scheme == "jdk-source"
                })
            {
                eyre::bail!(
                    "served JDK source root `{}` has no canonical jdk-source resolver mapping",
                    root.id
                );
            }
        }
        Ok(())
    }

    fn validate_dependency_source_roots(&self) -> eyre::Result<()> {
        let mut dependency_root_ids = BTreeSet::new();
        for root in &self.dependency_source_roots {
            if root.root_id.trim().is_empty()
                || root.source_set.trim().is_empty()
                || root.report_prefix.trim().is_empty()
                || !root.report_prefix.starts_with("dependency/")
            {
                eyre::bail!("served dependency source root contains an invalid identity field");
            }
            if !dependency_root_ids.insert(root.root_id.as_str()) {
                eyre::bail!(
                    "served dependency source root id is duplicated: {}",
                    root.root_id
                );
            }
            if !Path::new(&root.canonical_absolute_path).is_absolute() {
                eyre::bail!(
                    "served dependency source root `{}` path is not absolute",
                    root.root_id
                );
            }
        }
        Ok(())
    }

    /// Project one resolved workspace into the authoritative worker handshake.
    ///
    /// # Errors
    ///
    /// Returns an error when internal root projections disagree or an absolute
    /// path cannot be represented as UTF-8 for the cross-language protocol.
    pub fn from_workspace(
        workspace: &JavaSourceWorkspace,
        dependency_index_identity: Option<String>,
        workspace_generation: u64,
    ) -> eyre::Result<Self> {
        Self::from_workspace_with_dependency_sources(
            workspace,
            dependency_index_identity,
            workspace_generation,
            &[],
        )
    }

    /// Project a workspace plus already-acquired dependency roots into one
    /// validated local handshake without adding dependencies to live parsing.
    ///
    /// # Errors
    ///
    /// Returns an error when workspace/root projections disagree, a path is
    /// non-absolute or non-UTF-8, or dependency-root identities are invalid.
    pub fn from_workspace_with_dependency_sources(
        workspace: &JavaSourceWorkspace,
        dependency_index_identity: Option<String>,
        workspace_generation: u64,
        dependency_source_roots: &[DefinitionDependencySourceRoot],
    ) -> eyre::Result<Self> {
        let (roots, mut managed_source_roots) = project_workspace_roots(workspace)?;
        let workspace_fingerprint = definition_workspace_fingerprint(
            &workspace.context,
            dependency_index_identity.as_deref(),
        )?;
        let dependency_source_root_outputs =
            project_dependency_source_roots(dependency_source_roots)?;
        managed_source_roots.sort_by(|left, right| {
            (&left.resolver_id, &left.root_id, &left.source_set).cmp(&(
                &right.resolver_id,
                &right.root_id,
                &right.source_set,
            ))
        });
        let output = Self {
            request_workspace: DefinitionWorkspaceIdentityInput {
                branch: workspace.context.branch.clone(),
                classpath_mode: workspace.context.classpath_mode,
                source_roots: workspace.context.source_roots.clone(),
                classpath_fingerprint: workspace.context.classpath_fingerprint.clone(),
                dependency_index_identity,
                workspace_fingerprint,
                workspace_generation,
            },
            roots,
            dependency_source_roots: dependency_source_root_outputs,
            managed_source_roots,
        };
        output.validate()?;
        Ok(output)
    }
}
