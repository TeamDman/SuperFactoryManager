use super::RunAction;
use super::RuntimeLaunchOptions;

/// A Minecraft launch and its shared runtime controls.
#[derive(Clone, Debug)]
pub struct RunRequest {
    pub action: RunAction,
    pub launch: RuntimeLaunchOptions,
}

impl RunRequest {
    #[must_use]
    pub fn new(action: RunAction) -> Self {
        Self {
            action,
            launch: RuntimeLaunchOptions::default(),
        }
    }
}
