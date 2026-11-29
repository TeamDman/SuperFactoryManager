//! Local package review. Publisher size and SHA-512 identify the baseline download.
use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::release_report::archive_tree::unpack_entries;
use crate::release_report::read_bounded;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_inputs::expected_build_target;
use crate::source_projection::projection_definition::ProjectionDefinition;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use figue as args;
use rayon::prelude::*;
use sha2::Digest;
use sha2::Sha512;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct JarDistanceArgs {
    #[facet(args::named)]
    pub repo_root: PathBuf,
    /// Catalog family containing the ten plain release projections.
    #[facet(args::named)]
    pub family: String,
    /// A JSON array of published downloads with minecraft, loader, local, size, sha512 and source.
    /// Relative download paths resolve against the inventory's parent.
    #[facet(args::named)]
    pub published_inventory: PathBuf,
    /// Candidate filename under each target's build/libs, as supplied to matrix --output-name.
    #[facet(args::named)]
    pub output_name: String,
    /// Maximum number of JAR pairs to keep expanded at once.
    #[facet(default = 2, args::named)]
    pub jobs: usize,
}

pub(crate) struct PublishedInventory {
    directory: PathBuf,
    downloads: Vec<Published>,
}

#[derive(Facet)]
struct Published {
    minecraft: Vec<String>,
    loader: Vec<String>,
    local: String,
    size: u64,
    sha512: String,
    source: String,
}
#[derive(Facet)]
struct Receipt {
    schema: String,
    projection_key: String,
    target_id: String,
    mod_version: String,
    jar_relative: String,
    jar_bytes: u64,
    jar_sha256: String,
}
#[derive(Clone, Debug, Facet)]
struct Distance {
    published: String,
    exact: usize,
    added: Vec<String>,
    removed: Vec<String>,
    changed: Vec<String>,
}
#[derive(Clone, Debug, Facet)]
pub(crate) struct DistanceReport {
    targets: BTreeMap<String, Distance>,
    pub(crate) failures: BTreeMap<String, String>,
}
const ARCHIVE_LIMIT: u64 = 128 * 1024 * 1024;

impl JarDistanceArgs {
    #[tracing::instrument(skip_all, name = "release_jar_distance")]
    pub(super) fn invoke(
        &self,
        invocation: &Path,
        cancel: &CancellationToken,
    ) -> Result<CliOutput> {
        let catalog = CoreCatalog::load(&self.repo_root, invocation)?;
        let baseline = self.read_inventory(invocation)?;
        let report = self.compare(&catalog, &baseline, None, cancel)?;
        let status = u8::from(!report.failures.is_empty());
        Ok(CliOutput::facet_with_status(report, status))
    }

    pub(crate) fn read_inventory(&self, invocation: &Path) -> Result<PublishedInventory> {
        let path = invocation.join(&self.published_inventory);
        let contents = read_bounded(&path, 8 * 1024 * 1024)
            .wrap_err_with(|| format!("reading publisher inventory {}", path.display()))?;
        let downloads = facet_json::from_slice(&contents)
            .wrap_err_with(|| format!("parsing publisher inventory {}", path.display()))?;
        let directory = path
            .parent()
            .ok_or_else(|| eyre::eyre!("inventory needs a parent"))?
            .to_owned();
        Ok(PublishedInventory {
            directory,
            downloads,
        })
    }

    pub(crate) fn compare(
        &self,
        catalog: &CoreCatalog,
        inventory: &PublishedInventory,
        packaged: Option<&BTreeSet<&str>>,
        cancel: &CancellationToken,
    ) -> Result<DistanceReport> {
        ProjectionName::validate(&self.family)?;
        ProjectionName::validate(&self.output_name)?;
        ensure!(
            !self.family.contains('/')
                && !self.output_name.contains('/')
                && self.output_name.strip_suffix(".jar").is_some(),
            "expected a projection family and a JAR basename"
        );

        ensure!(
            (1..=SUPPORTED_TARGETS.len()).contains(&self.jobs),
            "--jobs must be between one and the number of supported targets"
        );
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(self.jobs)
            .build()?;
        let rows = pool.install(|| {
            SUPPORTED_TARGETS
                .par_iter()
                .map(|(target, version)| {
                    let key = format!("{}/mc-{target}", self.family);
                    let _span =
                        tracing::info_span!("compare_release_jar",projection=%key).entered();
                    let result = (|| {
                        cancel.bail_if_cancelled()?;
                        ensure!(
                            packaged.is_none_or(|keys| keys.contains(key.as_str())),
                            "no successful package in this invocation"
                        );
                        let entry = catalog.catalog.entry(&key)?;
                        ensure!(
                            entry.environment == ProjectionEnvironment::Release
                                && entry.minecraft_version == *version,
                            "unexpected release target"
                        );
                        let (loader, _) = expected_build_target(target);
                        let mut matching = inventory.downloads.iter().filter(|download| {
                            download.minecraft.iter().any(|v| v == version)
                                && download.loader.iter().any(|l| l == loader)
                        });
                        let published = matching.next().ok_or_else(|| {
                            eyre::eyre!("no published {loader} download for {version}")
                        })?;
                        ensure!(
                            matching.next().is_none(),
                            "ambiguous published {loader} download for {version}"
                        );
                        self.compare_target(catalog, &key, entry, published, &inventory.directory)
                    })()
                    .wrap_err_with(|| format!("package comparison for {key}"));
                    (key, result)
                })
                .collect::<Vec<_>>()
        });
        let mut report = DistanceReport {
            targets: BTreeMap::new(),
            failures: BTreeMap::new(),
        };
        for (key, result) in rows {
            match result {
                Ok(distance) => {
                    report.targets.insert(key, distance);
                }
                Err(error) => {
                    report.failures.insert(key, format!("{error:#}"));
                }
            }
        }
        Ok(report)
    }

    fn compare_target(
        &self,
        catalog: &CoreCatalog,
        key: &str,
        entry: &ProjectionDefinition,
        published: &Published,
        base: &Path,
    ) -> Result<Distance> {
        let target = entry.target_id()?;
        let baseline = read_bounded(&base.join(&published.local), ARCHIVE_LIMIT)?;
        ensure!(
            baseline.len() as u64 == published.size
                && published
                    .sha512
                    .eq_ignore_ascii_case(&format!("{:x}", Sha512::digest(&baseline))),
            "published size or SHA-512 differs from the supplied record"
        );
        let dir = catalog
            .repo_root
            .join(catalog.catalog.project_dir(key)?)
            .join("build/libs");
        let receipt: Receipt = facet_json::from_slice(&read_bounded(
            &dir.join(format!("{}.sfm-release.json", self.output_name)),
            1024 * 1024,
        )?)?;
        let candidate = read_bounded(&dir.join(&self.output_name), ARCHIVE_LIMIT)?;
        ensure!(
            matches!(
                receipt.schema.as_str(),
                "sfm:catalog_release_artifact@1"
                    | "sfm:catalog_release_artifact@2"
                    | "sfm:catalog_release_artifact@3"
            ) && receipt.projection_key == key
                && receipt.target_id == target
                && receipt.mod_version == entry.mod_version.to_string()
                && receipt.jar_relative == format!("build/libs/{}", self.output_name)
                && receipt.jar_bytes == candidate.len() as u64
                && receipt.jar_sha256 == sha256(&candidate),
            "candidate bytes or target differ from the native packaging receipt"
        );
        let before = unpack_entries(&baseline, 16 * 1024 * 1024, 512 * 1024 * 1024, None)?;
        let after = unpack_entries(&candidate, 16 * 1024 * 1024, 512 * 1024 * 1024, None)?;
        let mut diff = Distance {
            published: published.source.clone(),
            exact: 0,
            added: Vec::new(),
            removed: Vec::new(),
            changed: Vec::new(),
        };
        for path in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
            match (before.get(path), after.get(path)) {
                (Some(a), Some(b)) if a == b => diff.exact += 1,
                (Some(_), Some(_)) => diff.changed.push(path.clone()),
                (None, Some(_)) => diff.added.push(path.clone()),
                (Some(_), None) => diff.removed.push(path.clone()),
                (None, None) => unreachable!("key present in union"),
            }
        }
        Ok(diff)
    }
}
