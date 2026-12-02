use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum ChangeOperationV1 {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
    TypeChanged,
}

pub(super) const fn operation_name(operation: ChangeOperationV1) -> &'static str {
    match operation {
        ChangeOperationV1::Added => "ADDED",
        ChangeOperationV1::Copied => "COPIED",
        ChangeOperationV1::Deleted => "DELETED",
        ChangeOperationV1::Modified => "MODIFIED",
        ChangeOperationV1::Renamed => "RENAMED",
        ChangeOperationV1::TypeChanged => "TYPE_CHANGED",
    }
}
