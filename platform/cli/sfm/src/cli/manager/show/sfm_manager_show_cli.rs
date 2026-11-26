use crate::cli::TargetArgs;
use crate::cli::dimension_resource_location::validate_dimension_resource_location;
use crate::cli::structured_action::invoke_structured_action;
use crate::output::CliOutput;
use crate::protocol::validate_action_tokens;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ManagerShowArgs {
    /// Exact dimension resource location, such as minecraft:overworld.
    #[facet(args::positional)]
    pub dimension: String,
    #[facet(args::positional)]
    pub x: i32,
    #[facet(args::positional)]
    pub y: i32,
    #[facet(args::positional)]
    pub z: i32,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ManagerShowArgs {
    fn action_tokens(&self) -> eyre::Result<Vec<String>> {
        validate_dimension_resource_location(&self.dimension).map_err(|_| {
            eyre::eyre!("manager dimension must be an explicit valid resource location")
        })?;
        let tokens = vec![
            "sfm:manager/show".to_owned(),
            self.dimension.clone(),
            self.x.to_string(),
            self.y.to_string(),
            self.z.to_string(),
        ];
        validate_action_tokens(&tokens)?;
        Ok(tokens)
    }

    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let tokens = self.action_tokens()?;
        invoke_structured_action(self.target, tokens, "sfm.manager.show/1", "manager show").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_show_builds_an_exact_address_query() {
        let mut show = ManagerShowArgs {
            dimension: "minecraft:overworld".to_owned(),
            x: -12,
            y: 64,
            z: 7,
            target: TargetArgs::default(),
        };
        assert_eq!(
            show.action_tokens().expect("exact manager query tokens"),
            ["sfm:manager/show", "minecraft:overworld", "-12", "64", "7"]
        );

        show.dimension = "Overworld".to_owned();
        assert!(show.action_tokens().is_err());
    }
}
