use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::contributed_address;
use crate::java_analysis::definition_workspace_fingerprint;
use eyre::Result;
use eyre::bail;

pub(crate) fn validate_definition_request_workspace(
    workspace: &JavaSourceWorkspace,
    request: &DefinitionAtPositionRequest,
) -> Result<()> {
    validate_definition_request_workspace_identity(workspace, request)?;
    let matches = workspace
        .files
        .iter()
        .filter(|file| {
            file.root_id == request.document.root_id
                && file.root_relative_path == request.document.root_relative_path
        })
        .collect::<Vec<_>>();
    let [file] = matches.as_slice() else {
        bail!(
            "definition document `{}`:`{}` matched {} workspace files",
            request.document.root_id,
            request.document.root_relative_path,
            matches.len()
        );
    };
    validate_definition_document_projection(file, request, "workspace")
}

pub(crate) fn validate_definition_request_workspace_identity(
    workspace: &JavaSourceWorkspace,
    request: &DefinitionAtPositionRequest,
) -> Result<()> {
    request.validate()?;
    let requested = &request.workspace;
    let actual = &workspace.context;
    if requested.branch != actual.branch {
        bail!(
            "definition request branch `{}` does not match workspace branch `{}`",
            requested.branch,
            actual.branch
        );
    }
    if requested.classpath_mode != actual.classpath_mode {
        bail!("definition request classpath mode does not match the workspace");
    }
    if requested.classpath_fingerprint != actual.classpath_fingerprint {
        bail!("definition request classpath fingerprint does not match the workspace");
    }
    if requested.source_roots != actual.source_roots {
        bail!("definition request source-root projection does not match the workspace");
    }
    let expected_workspace_fingerprint =
        definition_workspace_fingerprint(actual, requested.dependency_index_identity.as_deref())?;
    if requested.workspace_fingerprint != expected_workspace_fingerprint {
        bail!("definition request workspace fingerprint does not match the workspace");
    }
    Ok(())
}

pub(crate) fn validate_definition_document_projection(
    file: &JavaSourceFile,
    request: &DefinitionAtPositionRequest,
    resolver_id: &str,
) -> Result<()> {
    if file.report_path != request.document.report_path {
        bail!("definition document report path does not match the resolved source file");
    }
    if file.source_set != request.document.source_set {
        bail!("definition document source set does not match the resolved source file");
    }
    if resolver_id != "workspace" {
        let expected_address =
            contributed_address(resolver_id, &file.root_id, &file.root_relative_path);
        if request.document.address != expected_address {
            bail!(
                "definition document address does not match the resolved `{resolver_id}` source file"
            );
        }
    }
    Ok(())
}
