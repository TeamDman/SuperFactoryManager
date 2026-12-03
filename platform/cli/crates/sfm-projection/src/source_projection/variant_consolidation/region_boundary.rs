#[derive(Clone, Copy)]
pub(super) struct RegionBoundary<'a> {
    pub(super) starts: &'a [usize],
    pub(super) ends: &'a [usize],
    pub(super) before_anchor: Option<&'a str>,
    pub(super) after_anchor: Option<&'a str>,
}
