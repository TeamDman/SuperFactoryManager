/// Entity domain that gives selector syntax its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelectorDomain {
    /// Live game processes.
    Game,
    /// Visible split leaves; resolution remains unavailable until X-10.
    Pane,
    /// Stacked panel entries.
    PanelEntry,
    /// Generic explorer sessions.
    Explorer,
    /// Named/versioned selections.
    Selection,
}

impl SelectorDomain {
    pub(super) fn focus_capable(self) -> bool {
        !matches!(self, Self::Selection)
    }

    pub(super) fn name_capable(self) -> bool {
        matches!(self, Self::Selection)
    }
}
