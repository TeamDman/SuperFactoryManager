use super::super::DefinitionDependencySourceRoot;
use super::super::JavaSourceRootKind;
use super::super::JavaSourceWorkspace;
use super::symbol_server_dependency_source_root_output::SymbolServerDependencySourceRootOutput;
use super::symbol_server_managed_source_root_output::SymbolServerManagedSourceRootOutput;
use super::symbol_server_workspace_root_output::SymbolServerWorkspaceRootOutput;
use std::collections::BTreeMap;
use std::env::temp_dir;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn project_workspace_roots(
    workspace: &JavaSourceWorkspace,
) -> eyre::Result<(
    Vec<SymbolServerWorkspaceRootOutput>,
    Vec<SymbolServerManagedSourceRootOutput>,
)> {
    let mut authorities = BTreeMap::new();
    for authority in &workspace.root_authorities {
        if authorities
            .insert(authority.root_id.as_str(), authority)
            .is_some()
        {
            eyre::bail!(
                "workspace filesystem authority id is duplicated: {}",
                authority.root_id
            );
        }
    }
    let mut roots = Vec::with_capacity(workspace.context.source_roots.len());
    let mut managed = Vec::new();
    for root in &workspace.context.source_roots {
        if let Some(authority) = authorities.remove(root.id.as_str()) {
            if root.source_set != authority.source_set || root.path != authority.report_root_path {
                eyre::bail!(
                    "workspace source-root projection `{}` does not match its filesystem authority",
                    root.id
                );
            }
            let canonical_absolute_path = authority
                .canonical_absolute_path
                .to_str()
                .ok_or_else(|| {
                    eyre::eyre!(
                        "workspace source root `{}` has a non-UTF-8 canonical path",
                        root.id
                    )
                })?
                .to_owned();
            roots.push(SymbolServerWorkspaceRootOutput {
                canonical_absolute_path,
                root_id: root.id.clone(),
                source_set: root.source_set.clone(),
                report_root_path: root.path.clone(),
            });
            continue;
        }
        if root.kind != JavaSourceRootKind::Jdk {
            eyre::bail!(
                "workspace source-root projection `{}` has no filesystem or managed-source authority",
                root.id
            );
        }
        let canonical = if let Some(tree) = workspace.jdk_sources.canonical_tree_for_root(&root.id)
        {
            dunce::canonicalize(tree)?
        } else {
            managed_source_path(&root.path, &root.id, root.exists)?
        };
        let canonical_absolute_path = canonical
            .to_str()
            .ok_or_else(|| {
                eyre::eyre!(
                    "JDK source root `{}` has a non-UTF-8 canonical path",
                    root.id
                )
            })?
            .to_owned();
        roots.push(SymbolServerWorkspaceRootOutput {
            canonical_absolute_path: canonical_absolute_path.clone(),
            root_id: root.id.clone(),
            source_set: root.source_set.clone(),
            report_root_path: root.path.clone(),
        });
        if root.exists {
            managed.push(SymbolServerManagedSourceRootOutput {
                resolver_id: "jdk-source".to_owned(),
                address_scheme: "jdk-source".to_owned(),
                root_address: format!("jdk-source://{}/", root.id),
                resolver_identity: root.path.clone(),
                canonical_absolute_path,
                root_id: root.id.clone(),
                source_set: root.source_set.clone(),
                portable_root_path: Some(root.path.clone()),
                report_prefix: workspace
                    .jdk_sources
                    .report_prefix_for_root(&root.id)
                    .map(str::to_owned),
            });
        }
    }
    if let Some((_, authority)) = authorities.into_iter().next() {
        eyre::bail!(
            "workspace filesystem authority `{}` has no source-root projection",
            authority.root_id
        );
    }
    Ok((roots, managed))
}

pub(super) fn project_dependency_source_roots(
    roots: &[DefinitionDependencySourceRoot],
) -> eyre::Result<Vec<SymbolServerDependencySourceRootOutput>> {
    let mut outputs = roots
        .iter()
        .map(|root| {
            Ok(SymbolServerDependencySourceRootOutput {
                canonical_absolute_path: root
                    .canonical_absolute_path
                    .to_str()
                    .ok_or_else(|| {
                        eyre::eyre!(
                            "dependency source root `{}` has a non-UTF-8 canonical path",
                            root.root_id
                        )
                    })?
                    .to_owned(),
                root_id: root.root_id.clone(),
                source_set: root.source_set.clone(),
                report_prefix: root.report_prefix.clone(),
            })
        })
        .collect::<eyre::Result<Vec<_>>>()?;
    outputs.sort_by(|left, right| {
        (&left.root_id, &left.source_set, &left.report_prefix).cmp(&(
            &right.root_id,
            &right.source_set,
            &right.report_prefix,
        ))
    });
    Ok(outputs)
}

fn managed_source_path(
    portable: &str,
    root_id: &str,
    require_existing: bool,
) -> eyre::Result<PathBuf> {
    let portable = Path::new(portable);
    let local = if portable.is_absolute() {
        portable.to_path_buf()
    } else if !require_existing {
        temp_dir()
            .join("sfm-unavailable-managed-source")
            .join("jdk")
            .join(root_id)
    } else {
        eyre::bail!("managed source root `{root_id}` has no canonical domain path");
    };
    if require_existing {
        dunce::canonicalize(&local).map_err(|error| {
            eyre::eyre!(
                "failed to canonicalize managed source root `{root_id}` at {}: {error}",
                local.display()
            )
        })
    } else {
        eyre::ensure!(
            local.is_absolute(),
            "unavailable managed source root `{root_id}` requires an absolute temporary directory"
        );
        Ok(local)
    }
}
