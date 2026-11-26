use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation_output::ExplorerOperationOutput;
use crate::client::ExplorerOperationInput;
use crate::client::execute_explorer_operation;
use crate::discovery::discover_instances;
use crate::discovery::select_instance;
use crate::explorer::EntitySelector;
use crate::explorer::SelectorDomain;
use crate::explorer::SfmPath;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use crate::protocol::SfmControlExplorerOperationResult;
use crate::protocol::SfmControlExplorerOperationStatus;
use crate::protocol::validate_explorer_projection_id;
use std::path::Path;

pub(super) async fn invoke_explorer_command(
    target: TargetArgs,
    operation: SfmControlExplorerOperation,
    explorer_selector: String,
    canonical_path: String,
    setting_value: String,
    if_no_match: SfmControlExplorerIfNoMatch,
) -> eyre::Result<CliOutput> {
    let explorer_selector = canonicalize_explorer_selector(&explorer_selector, if_no_match)?;
    let snapshot = discover_instances().await?;
    let selected = select_instance(
        &snapshot,
        target.instance_pid,
        target.instance_id.as_deref(),
    )?;
    let result = execute_explorer_operation(
        &selected,
        ExplorerOperationInput {
            operation,
            explorer_selector,
            canonical_path,
            setting_value,
            if_no_match,
        },
    )
    .await?;
    Ok(explorer_cli_output(result))
}

fn explorer_cli_output(result: SfmControlExplorerOperationResult) -> CliOutput {
    let exit_code = explorer_cli_exit_code(result.operation, result.status);
    CliOutput::facet_with_status(ExplorerOperationOutput::from(result), exit_code)
}

const fn explorer_cli_exit_code(
    operation: SfmControlExplorerOperation,
    status: SfmControlExplorerOperationStatus,
) -> u8 {
    if matches!(operation, SfmControlExplorerOperation::List)
        && matches!(status, SfmControlExplorerOperationStatus::NoMatch)
    {
        // An empty filtered listing is a successful query. Describe and every
        // mutating command retain the typed no-match exit status.
        0
    } else {
        status.cli_exit_code()
    }
}

fn canonicalize_explorer_selector(
    value: &str,
    if_no_match: SfmControlExplorerIfNoMatch,
) -> eyre::Result<String> {
    let selector = EntitySelector::parse(SelectorDomain::Explorer, value)?;
    if if_no_match == SfmControlExplorerIfNoMatch::OpenNew {
        eyre::ensure!(
            !selector.is_exact_identity(),
            "--if-no-match open-new cannot be combined with an exact explorer id"
        );
    }
    Ok(selector.canonical())
}

pub(super) fn canonicalize_cli_path(value: &str) -> eyre::Result<String> {
    let path = if value.contains("://") {
        SfmPath::parse(value)?
    } else {
        SfmPath::from_native(Path::new(value))?
    };
    Ok(path.canonical())
}

pub(super) async fn invoke_explorer_projection_setting(
    target: TargetArgs,
    operation: SfmControlExplorerOperation,
    selector: String,
    value: String,
) -> eyre::Result<CliOutput> {
    validate_explorer_projection_id(&value)?;
    invoke_explorer_command(
        target,
        operation,
        selector,
        String::new(),
        value,
        SfmControlExplorerIfNoMatch::Fail,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explorer_result(
        status: SfmControlExplorerOperationStatus,
    ) -> SfmControlExplorerOperationResult {
        SfmControlExplorerOperationResult {
            instance_id: "game-1".to_owned(),
            process_id: 42,
            request_id: "request-1".to_owned(),
            operation: SfmControlExplorerOperation::NodeRefresh,
            explorer_selector: "id(explorer-1)".to_owned(),
            canonical_path: "registry://minecraft/item/".to_owned(),
            setting_value: String::new(),
            if_no_match: SfmControlExplorerIfNoMatch::Fail,
            status,
            captured_target_count: 0,
            matched_target_count: 0,
            changed_target_count: 0,
            opened_target_count: 0,
            selection_revision_present: false,
            selection_revision: 0,
            child_relation_revision_present: false,
            child_relation_revision: 0,
            targets: Vec::new(),
            feedback: vec!["typed explorer outcome".to_owned()],
            resulting_screen_present: false,
            resulting_screen: String::new(),
            workspace_present: false,
            workspace_panel_count: 0,
        }
    }

    #[test]
    fn typed_explorer_failures_remain_structured_and_set_nonzero_status() {
        for (status, expected_exit_code) in [
            (SfmControlExplorerOperationStatus::NoMatch, 2),
            (SfmControlExplorerOperationStatus::Rejected, 1),
        ] {
            let mut result = explorer_result(status);
            if status == SfmControlExplorerOperationStatus::NoMatch {
                result.operation = SfmControlExplorerOperation::Describe;
            }
            let structured = ExplorerOperationOutput::from(result.clone());
            assert_eq!(structured.status, status);
            assert_eq!(structured.feedback, ["typed explorer outcome"]);
            assert_eq!(explorer_cli_output(result).exit_code(), expected_exit_code);
        }
        assert_eq!(
            explorer_cli_output(explorer_result(SfmControlExplorerOperationStatus::Applied))
                .exit_code(),
            0
        );

        let mut empty_list = explorer_result(SfmControlExplorerOperationStatus::NoMatch);
        empty_list.operation = SfmControlExplorerOperation::List;
        assert_eq!(explorer_cli_output(empty_list).exit_code(), 0);
    }

    #[test]
    fn root_paths_accept_canonical_and_absolute_native_forms() {
        assert_eq!(
            canonicalize_cli_path("registry://minecraft/item/").expect("canonical registry path"),
            "registry://minecraft/item/"
        );
        let directory = tempfile::tempdir().expect("temporary native root");
        let canonical = canonicalize_cli_path(
            directory
                .path()
                .to_str()
                .expect("temporary path should be Unicode"),
        )
        .expect("native path canonicalizes");
        assert!(canonical.starts_with("file:///"));
        assert_eq!(
            SfmPath::parse(&canonical)
                .expect("canonical path parses")
                .canonical(),
            canonical
        );
    }

    #[test]
    fn exact_id_open_new_is_rejected_before_instance_discovery() {
        let failure =
            canonicalize_explorer_selector("id(explorer-1)", SfmControlExplorerIfNoMatch::OpenNew)
                .expect_err("exact id must reject fallback");
        assert!(failure.to_string().contains("exact explorer id"));
        assert_eq!(
            canonicalize_explorer_selector("focused", SfmControlExplorerIfNoMatch::OpenNew)
                .expect("focused may create"),
            "focused"
        );
    }
}
