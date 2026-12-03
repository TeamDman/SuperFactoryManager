#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ConsolidationStats {
    pub input_contexts: usize,
    pub present_contexts: usize,
    pub distinct_sources: usize,
    pub shared_lines: usize,
    pub conditional_regions: usize,
}
