// Bounded engine-namespace helper for exact admitted package recipes.
// Only a checked catalog release using an already-admitted exact Jar recipe
// receives released packaging; legacy and named development retain their policy.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::jar_build::engine) struct CatalogReleasePackagingPolicy {
    pub(in crate::jar_build::engine) implementation_title: &'static str,
}
