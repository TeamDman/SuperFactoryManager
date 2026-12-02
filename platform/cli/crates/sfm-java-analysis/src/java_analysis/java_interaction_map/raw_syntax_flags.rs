use tree_sitter_patched_arborium::Node;

#[derive(Clone, Copy)]
pub(super) struct RawSyntaxFlags(u8);

impl RawSyntaxFlags {
    pub(super) const NAMED: u8 = 1 << 0;
    pub(super) const ERROR: u8 = 1 << 1;
    pub(super) const MISSING: u8 = 1 << 2;
    pub(super) const LEAF: u8 = 1 << 3;

    pub(super) fn from_node(node: &Node<'_>) -> Self {
        let mut flags = 0;
        if node.is_named() {
            flags |= Self::NAMED;
        }
        if node.is_error() {
            flags |= Self::ERROR;
        }
        if node.is_missing() {
            flags |= Self::MISSING;
        }
        if node.child_count() == 0 {
            flags |= Self::LEAF;
        }
        Self(flags)
    }

    pub(super) const fn contains(self, flag: u8) -> bool {
        self.0 & flag != 0
    }
}
