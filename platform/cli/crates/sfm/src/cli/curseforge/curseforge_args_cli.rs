use super::CurseforgeAuthArgs;
use super::CurseforgeMinecraftArgs;
use super::CurseforgeModArgs;
use super::CurseforgePopularArgs;
use super::CurseforgeProjectArgs;
use super::CurseforgeReleaseArgs;
use crate::cli::InvocationHomes;
use facet::Facet;
use figue as args;

/// Arguments for `CurseForge` release and file related commands.
#[derive(Facet, Debug)]
pub struct CurseforgeArgs {
    /// `CurseForge` subcommand.
    #[facet(args::subcommand)]
    pub command: CurseforgeCommand,
}

impl CurseforgeArgs {
    pub(crate) fn inherits_discovery_key(&self) -> bool {
        use super::CurseforgeModCommand;
        use super::CurseforgePopularCommand;
        use super::CurseforgeProjectCommand;
        use super::CurseforgeProjectFileCommand;
        use super::CurseforgeReleaseCommand;
        match &self.command {
            CurseforgeCommand::Mod(args) => match &args.command {
                CurseforgeModCommand::Search(query) => query.api_key.is_none(),
                CurseforgeModCommand::Files(query) => query.api_key.is_none(),
            },
            CurseforgeCommand::Project(args) => match &args.command {
                CurseforgeProjectCommand::File(file) => match &file.command {
                    CurseforgeProjectFileCommand::List(query) => query.api_key.is_none(),
                },
                CurseforgeProjectCommand::Default(_) => false,
            },
            CurseforgeCommand::Popular(args) => {
                matches!(&args.command, CurseforgePopularCommand::Sync(query) if query.api_key.is_none())
            }
            CurseforgeCommand::Release(args) => match &args.command {
                CurseforgeReleaseCommand::Check(query) => query.api_key.is_none(),
                CurseforgeReleaseCommand::Validate(query) => query.api_key.is_none(),
                CurseforgeReleaseCommand::Amend(query) => query.api_key.is_none(),
                CurseforgeReleaseCommand::Now(_) => false,
            },
            CurseforgeCommand::Auth(_) | CurseforgeCommand::Minecraft(_) => false,
        }
    }

    /// # Errors
    ///
    /// Returns an error if the selected `CurseForge` command fails.
    pub fn invoke(self, homes: &InvocationHomes) -> eyre::Result<()> {
        self.command.invoke(homes)
    }
}

/// `CurseForge` release and file related commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum CurseforgeCommand {
    /// Explicit, expiring discovery authentication
    Auth(CurseforgeAuthArgs),
    /// Project-related operations
    Project(CurseforgeProjectArgs),
    /// Minecraft metadata operations
    Minecraft(CurseforgeMinecraftArgs),
    /// Read-only mod discovery operations
    Mod(CurseforgeModArgs),
    /// Locally cached popularity operations
    Popular(CurseforgePopularArgs),
    /// Release metadata validation and upload operations
    Release(CurseforgeReleaseArgs),
}

impl CurseforgeCommand {
    /// # Errors
    ///
    /// This function will return an error if the subcommand fails.
    pub fn invoke(self, homes: &InvocationHomes) -> eyre::Result<()> {
        match self {
            Self::Auth(args) => args.invoke(homes),
            Self::Project(args) => args.invoke(homes.app_home(), homes.discovery()),
            Self::Minecraft(args) => args.invoke(homes.app_home()),
            Self::Mod(args) => args.invoke(homes.discovery()),
            Self::Popular(args) => args.invoke(homes.app_home(), homes.discovery()),
            Self::Release(args) => args.invoke(homes.app_home(), homes.discovery()),
        }
    }
}
