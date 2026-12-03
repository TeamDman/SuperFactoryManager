use crate::cli::control::TargetArgs;
use crate::cli::output::CliOutput;
use sfm_control::explorer::ExplorerOperation;
use sfm_control::explorer::ExplorerOperationRequest;
use sfm_control::explorer::SfmPath;
use std::path::Path;

pub(super) async fn invoke_explorer_command(
    target: TargetArgs,
    operation: ExplorerOperation,
    selector: &str,
) -> eyre::Result<CliOutput> {
    let output = ExplorerOperationRequest::parse_selector(target.into(), operation, selector)?
        .execute()
        .await?;
    let exit_code = output.exit_code();
    Ok(CliOutput::facet_with_status(output, exit_code))
}

pub(super) fn parse_cli_path(value: &str) -> eyre::Result<SfmPath> {
    if value.contains("://") {
        Ok(SfmPath::parse(value)?)
    } else {
        Ok(SfmPath::from_native(Path::new(value))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_paths_accept_canonical_and_absolute_native_forms() {
        assert_eq!(
            parse_cli_path("registry://minecraft/item/")
                .expect("canonical registry path")
                .canonical(),
            "registry://minecraft/item/"
        );
        let directory = tempfile::tempdir().expect("temporary native root");
        let canonical = parse_cli_path(
            directory
                .path()
                .to_str()
                .expect("temporary path should be Unicode"),
        )
        .expect("native path canonicalizes")
        .canonical();
        assert!(canonical.starts_with("file:///"));
        assert_eq!(
            SfmPath::parse(&canonical)
                .expect("canonical path parses")
                .canonical(),
            canonical
        );
    }
}
