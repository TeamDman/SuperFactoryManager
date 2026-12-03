use facet::Facet;
use figue as args;
use sfm_control::InstanceTarget;

#[derive(Clone, Debug, Default, Facet)]
pub struct TargetArgs {
    /// Target the live game whose process id exactly matches this value.
    #[facet(default, args::named)]
    pub instance_pid: Option<u32>,
    /// Target the live game whose opaque start-scoped id exactly matches.
    #[facet(default, args::named)]
    pub instance_id: Option<String>,
}

impl From<TargetArgs> for InstanceTarget {
    fn from(args: TargetArgs) -> Self {
        Self {
            instance_pid: args.instance_pid,
            instance_id: args.instance_id,
        }
    }
}
