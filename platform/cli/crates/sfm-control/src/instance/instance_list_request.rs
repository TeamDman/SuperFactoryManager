use super::InstanceListOutput;
use super::descriptor_directory;
use crate::discovery::InstanceHealth;
use crate::discovery::discover_instances_in;
use crate::discovery::mark_default;
use crate::discovery::select_instance;
use std::path::PathBuf;

/// Discover instances in the supplied or standard descriptor directory.
#[derive(Debug)]
pub struct InstanceListRequest {
    /// Read descriptors from this directory. Defaults to the local SFM instance directory.
    pub descriptor_dir: Option<PathBuf>,
}

impl InstanceListRequest {
    /// Execute the request against the selected control instance.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the operation fails.
    pub async fn execute(self) -> eyre::Result<InstanceListOutput> {
        let directory = descriptor_directory(self.descriptor_dir)?;
        let mut snapshot = discover_instances_in(&directory).await?;
        let default = select_instance(&snapshot, None, None).ok();
        mark_default(&mut snapshot, default.as_ref());
        let default_instance_id = default.as_ref().map_or_else(String::new, |instance| {
            instance.descriptor.instance_id.clone()
        });
        let selection_reason = if default.is_some() {
            let responsive_count = snapshot
                .records
                .iter()
                .filter(|record| {
                    matches!(
                        record.output.health,
                        InstanceHealth::Live | InstanceHealth::Incompatible
                    )
                })
                .count();
            if responsive_count == 1 {
                "only-responsive-compatible-instance"
            } else {
                "unique-most-recent-focus"
            }
        } else if snapshot.records.iter().any(|record| record.live.is_some()) {
            "ambiguous-live-instances"
        } else {
            "no-compatible-live-instance"
        }
        .to_owned();
        let live_count = snapshot
            .records
            .iter()
            .filter(|record| record.live.is_some())
            .count();
        Ok(InstanceListOutput {
            schema: "sfm.instance-list/1".to_owned(),
            descriptor_dir: directory.display().to_string(),
            default_instance_present: default.is_some(),
            default_instance_id,
            selection_reason,
            live_count,
            instances: snapshot
                .records
                .into_iter()
                .map(|record| record.output)
                .collect(),
        })
    }
}
