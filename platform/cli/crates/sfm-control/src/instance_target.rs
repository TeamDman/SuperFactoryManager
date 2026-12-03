use crate::discovery::DiscoverySnapshot;
use crate::discovery::LiveInstance;
use crate::discovery::discover_instances;
use crate::discovery::select_instance;

/// Exact process and start-scoped identity filters for selecting a live game.
#[derive(Clone, Debug, Default)]
pub struct InstanceTarget {
    pub instance_pid: Option<u32>,
    pub instance_id: Option<String>,
}

impl InstanceTarget {
    pub(crate) async fn discover(&self) -> eyre::Result<LiveInstance> {
        self.select(&discover_instances().await?)
    }

    pub(crate) fn select(&self, snapshot: &DiscoverySnapshot) -> eyre::Result<LiveInstance> {
        select_instance(snapshot, self.instance_pid, self.instance_id.as_deref())
    }
}
