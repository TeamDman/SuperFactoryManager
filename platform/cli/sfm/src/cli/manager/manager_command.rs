use crate::cli::manager::show::ManagerShowArgs;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ManagerCommand {
    /// Read the program and labels of one loaded manager in the exact dimension and position.
    Show(ManagerShowArgs),
}
