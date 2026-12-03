use super::EntitySelector;
use super::ExplorerOperation;
use super::ExplorerOperationOutput;
use super::SelectorDomain;
use crate::InstanceTarget;
use crate::client::ExplorerOperationInput;
use crate::client::execute_explorer_operation;
use crate::protocol::SfmControlExplorerIfNoMatch;

/// A validated explorer operation and the live game and explorer set it targets.
#[derive(Debug)]
pub struct ExplorerOperationRequest {
    target: InstanceTarget,
    operation: ExplorerOperation,
    selector: EntitySelector,
}

impl ExplorerOperationRequest {
    /// Build a request with an existing typed selector.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid setting, selector domain, or fallback policy.
    pub fn new(
        target: InstanceTarget,
        operation: ExplorerOperation,
        selector: EntitySelector,
    ) -> eyre::Result<Self> {
        operation.validate()?;
        Self::with_selector(target, operation, selector)
    }

    /// Parse a canonical explorer selector and build a validated request.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid settings, selector syntax, or fallback policy.
    pub fn parse_selector(
        target: InstanceTarget,
        operation: ExplorerOperation,
        selector: &str,
    ) -> eyre::Result<Self> {
        operation.validate()?;
        let selector = EntitySelector::parse(SelectorDomain::Explorer, selector)?;
        Self::with_selector(target, operation, selector)
    }

    fn with_selector(
        target: InstanceTarget,
        operation: ExplorerOperation,
        selector: EntitySelector,
    ) -> eyre::Result<Self> {
        eyre::ensure!(
            selector.domain() == SelectorDomain::Explorer,
            "expected an explorer selector"
        );
        if operation.if_no_match() == SfmControlExplorerIfNoMatch::OpenNew {
            eyre::ensure!(
                !selector.is_exact_identity(),
                "--if-no-match open-new cannot be combined with an exact explorer id"
            );
        }
        Ok(Self {
            target,
            operation,
            selector,
        })
    }

    /// Execute the request on the selected game's authenticated control connection.
    ///
    /// # Errors
    ///
    /// Returns an error if discovery, transport, or response validation fails.
    pub async fn execute(self) -> eyre::Result<ExplorerOperationOutput> {
        let selected = self.target.discover().await?;
        let result = execute_explorer_operation(
            &selected,
            ExplorerOperationInput {
                operation: self.operation.wire_operation(),
                explorer_selector: self.selector.canonical(),
                canonical_path: self.operation.canonical_path(),
                if_no_match: self.operation.if_no_match(),
                setting_value: self.operation.into_setting_value(),
            },
        )
        .await?;
        Ok(ExplorerOperationOutput::from(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::SfmPath;

    #[test]
    fn exact_id_open_new_is_rejected_before_instance_discovery() {
        let root_add = || ExplorerOperation::RootAdd {
            path: SfmPath::parse("registry://minecraft/item/").expect("root path"),
            if_no_match: SfmControlExplorerIfNoMatch::OpenNew,
        };
        let failure = ExplorerOperationRequest::parse_selector(
            InstanceTarget::default(),
            root_add(),
            "id(explorer-1)",
        )
        .expect_err("exact id must reject fallback");
        assert!(failure.to_string().contains("exact explorer id"));
        let request = ExplorerOperationRequest::parse_selector(
            InstanceTarget::default(),
            root_add(),
            "focused",
        )
        .expect("focused may create");
        assert_eq!(request.selector.canonical(), "focused");
    }
}
