use std::collections::BTreeSet;

pub(super) fn set_union(left: &BTreeSet<String>, right: &BTreeSet<String>) -> BTreeSet<String> {
    left.union(right).cloned().collect()
}

pub(super) fn set_intersection(
    left: &BTreeSet<String>,
    right: &BTreeSet<String>,
) -> BTreeSet<String> {
    left.intersection(right).cloned().collect()
}

pub(super) fn set_difference(
    left: &BTreeSet<String>,
    right: &BTreeSet<String>,
) -> BTreeSet<String> {
    left.difference(right).cloned().collect()
}
