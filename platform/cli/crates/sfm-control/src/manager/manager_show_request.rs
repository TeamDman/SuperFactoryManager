use crate::InstanceTarget;
use crate::StructuredJsonReport;
use crate::dimension_resource_location::validate_dimension_resource_location;
use crate::protocol::validate_action_tokens;
use crate::structured_action::invoke_structured_action;
use eyre::WrapErr;

/// The exact dimension and block coordinates of a manager to observe.
#[derive(Debug)]
pub struct ManagerShowRequest {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub target: InstanceTarget,
}

impl ManagerShowRequest {
    fn action_tokens(&self) -> eyre::Result<Vec<String>> {
        validate_dimension_resource_location(&self.dimension)
            .wrap_err("manager dimension must be an explicit valid resource location")?;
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

    /// Query the exact loaded manager against the selected game.
    ///
    /// # Errors
    ///
    /// Returns an error if the address, discovery, or query fails.
    pub async fn execute(self) -> eyre::Result<StructuredJsonReport> {
        let tokens = self.action_tokens()?;
        invoke_structured_action(&self.target, tokens, "sfm.manager.show/1", "manager show")
            .await
            .map(StructuredJsonReport::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_show_builds_an_exact_address_query() {
        let mut show = ManagerShowRequest {
            dimension: "minecraft:overworld".to_owned(),
            x: -12,
            y: 64,
            z: 7,
            target: InstanceTarget::default(),
        };
        assert_eq!(
            show.action_tokens().expect("exact manager query tokens"),
            ["sfm:manager/show", "minecraft:overworld", "-12", "64", "7"]
        );

        show.dimension = "Overworld".to_owned();
        drop(show.action_tokens().unwrap_err());
    }
}
