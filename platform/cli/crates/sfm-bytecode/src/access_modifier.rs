const ACC_PUBLIC: u16 = 0x0001;
const ACC_PRIVATE: u16 = 0x0002;
const ACC_PROTECTED: u16 = 0x0004;
const ACC_FINAL: u16 = 0x0010;
const VISIBILITY_MASK: u16 = ACC_PUBLIC | ACC_PRIVATE | ACC_PROTECTED;

/// JVM access visibility target ordered from widest (`Public`) to narrowest (`Private`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessModifier {
    Public = 0,
    Protected = 1,
    Default = 2,
    Private = 3,
}

impl AccessModifier {
    #[must_use]
    pub const fn from_access_flags(flags: u16) -> Self {
        match flags & VISIBILITY_MASK {
            ACC_PUBLIC => Self::Public,
            ACC_PROTECTED => Self::Protected,
            ACC_PRIVATE => Self::Private,
            _ => Self::Default,
        }
    }

    #[must_use]
    pub const fn to_access_flag(self) -> u16 {
        match self {
            Self::Public => ACC_PUBLIC,
            Self::Protected => ACC_PROTECTED,
            Self::Default => 0,
            Self::Private => ACC_PRIVATE,
        }
    }
}

/// `final` modifier change requested by an `AccessTransformer` directive (`+f` / `-f`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalState {
    Leave = 0,
    MakeFinal = 1,
    RemoveFinal = 2,
    Conflict = 3,
}

impl FinalState {
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        match (self as u8) | (other as u8) {
            0 => Self::Leave,
            1 => Self::MakeFinal,
            2 => Self::RemoveFinal,
            _ => Self::Conflict,
        }
    }
}

/// Combined visibility + `final` state transformation for a single AT target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessTransformation {
    pub modifier: AccessModifier,
    pub final_state: FinalState,
}

impl AccessTransformation {
    /// Merges two AT rules targeting the same symbol (widest visibility wins; `+f` + `-f` => `Conflict`).
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        let modifier = if (self.modifier as u8) <= (other.modifier as u8) {
            self.modifier
        } else {
            other.modifier
        };
        Self {
            modifier,
            final_state: self.final_state.merge(other.final_state),
        }
    }

    /// Applies this transformation to existing JVM `access_flags` (never narrows visibility).
    #[must_use]
    pub const fn apply_to_flags(self, access: u16) -> u16 {
        let existing = AccessModifier::from_access_flags(access);
        let widened = if (existing as u8) <= (self.modifier as u8) {
            existing
        } else {
            self.modifier
        };
        let with_vis = (access & !VISIBILITY_MASK) | widened.to_access_flag();
        match self.final_state {
            FinalState::Leave | FinalState::Conflict => with_vis,
            FinalState::MakeFinal => with_vis | ACC_FINAL,
            FinalState::RemoveFinal => with_vis & !ACC_FINAL,
        }
    }
}
