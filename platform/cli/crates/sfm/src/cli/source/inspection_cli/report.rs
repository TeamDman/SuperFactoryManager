use super::*;
use sfm_core::paths::InvocationDirectory;
use sfm_projection::checked_path::validate_relative_path;
use sfm_release_review::release_report::archive_tree::unpack_entries;
use sfm_release_review::release_report::document::ReleaseReportDocument;
use std::fs;
use std::process;
use std::time::Duration;

#[derive(Debug, Facet)]
pub struct InspectionReportClassesArgs {
    #[facet(args::named)]
    pub manifest: PathBuf,
    /// Existing directory containing release-report assets.
    #[facet(args::named)]
    pub asset_root: PathBuf,
    /// A new subdirectory immediately below the asset root, for example "classes".
    #[facet(args::named)]
    pub asset_prefix: String,
    #[facet(args::named)]
    pub output_manifest: PathBuf,
    #[facet(args::named)]
    pub javap: PathBuf,
}

fn validate_jar_ids(document: &ReleaseReportDocument) -> Result<()> {
    let mut ids = BTreeSet::new();
    for pair in &document.jars {
        ensure!(
            pair.id.len() <= 128
                && !pair.id.is_empty()
                && pair
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                && ids.insert(&pair.id),
            "Unsafe or duplicate report JAR ID: {}",
            pair.id
        );
    }
    Ok(())
}

fn publish_evidence(
    document: &ReleaseReportDocument,
    scratch: &Path,
    assets: &Path,
    output: &Path,
) -> Result<()> {
    let mut manifest = tempfile::NamedTempFile::new_in(
        output
            .parent()
            .ok_or_else(|| eyre::eyre!("Invalid manifest path"))?,
    )?;
    facet_json::to_writer_std(&mut manifest, document)?;
    fs::create_dir(assets)?;
    // Keep the completed asset set if a competing writer claims the manifest.
    for entry in fs::read_dir(scratch)? {
        let entry = entry?;
        fs::rename(entry.path(), assets.join(entry.file_name()))?;
    }
    manifest.persist_noclobber(output)?;
    Ok(())
}

impl InspectionReportClassesArgs {
    pub(in super::super) fn invoke(
        self,
        cancel: &CancellationToken,
        invocation_dir: &Path,
    ) -> Result<CliOutput> {
        let base = InvocationDirectory::new(invocation_dir)?;
        validate_relative_path(&self.asset_prefix)?;
        ensure!(
            !self.asset_prefix.contains('/'),
            "Choose a directory immediately below the asset root"
        );
        let asset_root = base.resolve(&self.asset_root)?;
        let assets = asset_root.join(&self.asset_prefix);
        let javap = base.resolve(&self.javap)?;
        let output = base.resolve(&self.output_manifest)?;
        ensure!(
            !output.try_exists()? && !assets.try_exists()?,
            "Choose a fresh manifest and evidence directory"
        );
        let mut document: ReleaseReportDocument =
            facet_json::from_slice(&read(&base.resolve(&self.manifest)?, 32 * 1024 * 1024)?)?;
        ensure!(
            document.schema == "sfm:release-report-input@1",
            "Unsupported report input"
        );
        validate_jar_ids(&document)?;
        let version = run_jdk(
            process::Command::new(&javap).arg("-version"),
            cancel,
            Duration::from_secs(30),
        )?;
        let version = from_utf8(&version)?.trim();
        let scratch = tempfile::tempdir_in(&asset_root)?;
        for pair in &mut document.jars {
            cancel.bail_if_cancelled()?;
            let admit = |path: &str| -> Result<_> {
                let bytes = read(&base.resolve(Path::new(path))?, 128 * 1024 * 1024)?;
                let mut metadata = BTreeMap::new();
                let classes = unpack_entries(
                    &bytes,
                    16 * 1024 * 1024,
                    512 * 1024 * 1024,
                    Some(&mut metadata),
                )?
                .into_iter()
                .filter(|(name, _)| is_class_entry(name))
                .collect::<BTreeMap<_, _>>();
                Ok((sha256(&bytes), classes, metadata))
            };
            let (old_hash, a, old_meta) = admit(&pair.baseline_path)?;
            let (new_hash, b, new_meta) = admit(&pair.candidate_path)?;
            let mut evidence = javap::capture(&javap, &old_hash, &new_hash, &a, &b, cancel)?;
            for row in &mut evidence.classes {
                if row.before != row.after {
                    let input = InternedInput::new(row.before.as_str(), row.after.as_str());
                    let diff = diff_with_slider_heuristics(Algorithm::Histogram, &input);
                    (row.added, row.removed) = diff
                        .hunks()
                        .fold((0, 0), |(a, r), h| (a + h.after.len(), r + h.before.len()));
                }
            }
            evidence.projection.clone_from(&pair.id);
            evidence.tool = format!("javap {version} -c -p -s -l; SFM Histogram line counts");
            for (path, old) in &a {
                if Some(old) == b.get(path) {
                    let status = if old_meta[path] == new_meta[path] {
                        "unchanged"
                    } else {
                        "zip-metadata"
                    };
                    let digest = sha256(old).trim_start_matches("sha256:").to_owned();
                    evidence.classes.push(ClassEntry {
                        path: path.clone(),
                        status: status.into(),
                        added: 0,
                        removed: 0,
                        before: String::new(),
                        after: String::new(),
                        debug_before: String::new(),
                        debug_after: String::new(),
                        before_sha256: digest.clone(),
                        after_sha256: digest,
                    });
                }
            }
            evidence.classes.sort_by(|a, b| a.path.cmp(&b.path));
            let file = format!("{}.json", pair.id);
            let bytes = facet_json::to_string(&evidence)?;
            ensure!(
                bytes.len() <= 32 * 1024 * 1024,
                "Class evidence exceeds report input limit"
            );
            pair.class_evidence_sha256 = Some(sha256(bytes.as_bytes()));
            pair.class_evidence_path = Some(format!("{}/{file}", self.asset_prefix));
            fs::write(scratch.path().join(file), bytes)?;
        }
        publish_evidence(&document, scratch.path(), &assets, &output)?;
        Ok(CliOutput::facet((
            "class evidence prepared",
            document.jars.len(),
            output.to_string_lossy().into_owned(),
        )))
    }
}
