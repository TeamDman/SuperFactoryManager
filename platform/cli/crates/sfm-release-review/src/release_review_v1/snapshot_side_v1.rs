use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum SnapshotSideV1 {
    Before,
    After,
}

pub(super) const fn snapshot_side_name(side: SnapshotSideV1) -> &'static str {
    match side {
        SnapshotSideV1::Before => "BEFORE",
        SnapshotSideV1::After => "AFTER",
    }
}
