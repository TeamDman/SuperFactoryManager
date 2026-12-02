use std::collections::BTreeMap;

pub(super) type ParchmentParameters =
    BTreeMap<String, BTreeMap<(String, String), BTreeMap<usize, String>>>;
