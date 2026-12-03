use super::session_target_args::SessionTargetArgs;
use facet::Facet;
use figue as args;
use sfm_container::container_build::SessionRequest;
use sfm_container::container_build::SessionRunTestRequest;
use std::path::Path;
#[derive(Debug, Facet)]
pub struct SessionRunTestArgs {
    #[facet(flatten)]
    pub target: SessionTargetArgs,
    #[facet(args::named)]
    pub game_test: String,
}
impl SessionRunTestArgs {
    pub(crate) fn into_request(self, _invocation: &Path) -> eyre::Result<SessionRequest> {
        Ok(SessionRequest::RunTest(SessionRunTestRequest {
            target: self.target.into_request()?,
            game_test: self.game_test,
        }))
    }
}
