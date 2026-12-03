use super::ModrinthReleaseArgs;
use facet::Facet;
use figue as args;
use sfm_core::paths::AppHome;
use std::ffi::OsString;

/// Arguments for Modrinth release-related commands.
#[derive(Facet, Debug)]
pub struct ModrinthArgs {
    /// Modrinth subcommand.
    #[facet(args::subcommand)]
    pub command: ModrinthCommand,
}

impl ModrinthArgs {
    pub(crate) fn supply_token(&mut self, inherited: impl FnOnce() -> Option<OsString>) {
        let ModrinthCommand::Release(release) = &mut self.command;
        let token = match &mut release.command {
            super::ModrinthReleaseCommand::Now(args) => &mut args.token,
            super::ModrinthReleaseCommand::Amend(args) => &mut args.token,
            _ => return,
        };
        if token.is_none() {
            *token = inherited()
                .and_then(|value| value.into_string().ok())
                .filter(|value| !value.trim().is_empty());
        }
    }

    /// # Errors
    ///
    /// Returns an error if the selected Modrinth command fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        self.command.invoke(app_home)
    }
}

/// Modrinth release-related commands.
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ModrinthCommand {
    /// Release metadata validation and upload operations
    Release(ModrinthReleaseArgs),
}

impl ModrinthCommand {
    /// # Errors
    ///
    /// This function will return an error if the subcommand fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        match self {
            Self::Release(args) => args.invoke(app_home),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_build::branch_selector::BranchSelector;

    fn publication(token: Option<String>) -> ModrinthArgs {
        ModrinthArgs {
            command: ModrinthCommand::Release(ModrinthReleaseArgs {
                command: super::super::ModrinthReleaseCommand::Now(
                    super::super::ModrinthReleaseNowArgs {
                        branch: BranchSelector::from("1.20.1".to_owned()),
                        project: None,
                        token,
                        op_secret: None,
                        dry_run: true,
                    },
                ),
            }),
        }
    }

    fn token(args: &ModrinthArgs) -> Option<&str> {
        let ModrinthCommand::Release(release) = &args.command;
        let super::super::ModrinthReleaseCommand::Now(now) = &release.command else {
            unreachable!()
        };
        now.token.as_deref()
    }

    #[test]
    fn explicit_token_wins_and_inherited_token_is_private() {
        let mut args = publication(Some("explicit".to_owned()));
        args.supply_token(|| panic!("explicit credential already supplied"));
        assert_eq!(token(&args), Some("explicit"));
        let mut args = publication(None);
        args.supply_token(|| Some("private-inherited-token".into()));
        assert_eq!(token(&args), Some("private-inherited-token"));
        assert!(!format!("{args:?}").contains("private-inherited-token"));
        let mut blank = publication(None);
        blank.supply_token(|| Some(" ".into()));
        assert_eq!(token(&blank), None);
    }
}
