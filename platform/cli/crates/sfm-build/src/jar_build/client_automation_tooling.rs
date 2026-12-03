use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct ClientAutomationTooling {
    pub control_cli_source_root: Option<PathBuf>,
    pub inspection_workspace: Option<PathBuf>,
    pub inspection_javap: Option<PathBuf>,
}

impl ClientAutomationTooling {
    /// Select auxiliary tools when the invocation supplied at least one path.
    #[must_use]
    pub fn from_paths(
        control_cli_source_root: Option<PathBuf>,
        inspection_workspace: Option<PathBuf>,
        inspection_javap: Option<PathBuf>,
    ) -> Option<Self> {
        if control_cli_source_root.is_none()
            && inspection_workspace.is_none()
            && inspection_javap.is_none()
        {
            return None;
        }
        Some(Self {
            control_cli_source_root,
            inspection_workspace,
            inspection_javap,
        })
    }
}
