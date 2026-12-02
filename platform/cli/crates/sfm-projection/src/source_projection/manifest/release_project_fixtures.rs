use super::validate_manifest_values::validate_lower_hex;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct ReleaseProjectFixtures {
    /// Exact Git tree object at `examples/` in `tag_commit`.
    pub examples_tree_oid: String,
    pub file_count: usize,
}

pub(super) fn validate_release_project_fixtures(
    fixtures: Option<&ReleaseProjectFixtures>,
) -> Result<()> {
    if let Some(fixtures) = fixtures {
        validate_lower_hex(&fixtures.examples_tree_oid, 40, "release examples tree OID")?;
        ensure!(
            (1..=1024).contains(&fixtures.file_count),
            "release examples file count must be between 1 and 1024"
        );
    }
    Ok(())
}
