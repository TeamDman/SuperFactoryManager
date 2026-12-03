use crate::cli::jar::JarBuildOptionsArgs;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use sfm_build::jar_build::ErrorAction;
use std::fs::File;
use std::fs::{self};
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

pub(super) const BINARY: &str = "/opt/sfm/cargo/bin/sfm-propagate-changes";
pub(super) const WORK: &str = "/work";
pub(super) const TARGET: &str = "sfm-dev/mc-1.19.2";

pub(super) fn portable_options(
    work: &Path,
    projection: &str,
    java: PathBuf,
) -> JarBuildOptionsArgs {
    JarBuildOptionsArgs {
        projection: projection.into(),
        repo_root: Some(work.into()),
        cache_root: None,
        refresh: false,
        skip_source_checks: false,
        explain_rebuild: false,
        plan_json: None,
        java_home: Some(java),
        dry_run: false,
        allow_local_artifact_cache: false,
        artifact_sources: Vec::new(),
        require_portable_artifacts: true,
        error_action: ErrorAction::default(),
        parallel: None,
        wait_for_build_lock: false,
    }
}

pub(super) fn read(path: &Path, max: usize) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= max as u64,
        "invalid or oversized file {}",
        path.display()
    );
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "file grew: {}", path.display());
    Ok(bytes)
}
pub(super) fn json<T: Facet<'static>>(path: &Path, max: usize) -> Result<T> {
    Ok(facet_json::from_slice(&read(path, max)?)?)
}
pub(super) fn write<T: Facet<'static>>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().ok_or_else(|| eyre!("missing parent"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(&facet_json::to_vec(value)?)?;
    file.persist(path)?;
    Ok(())
}
pub(super) fn create<T: Facet<'static>>(path: &Path, value: &T) -> Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(&facet_json::to_vec(value)?)?;
    Ok(())
}
pub(super) fn field<'a>(text: &'a str, key: &str) -> Result<&'a str> {
    text.lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| *name == key)
        .map(|(_, v)| v.trim())
        .ok_or_else(|| eyre!("missing {key}"))
}
#[derive(Facet)]
pub(super) struct WorkerSecurity {
    pub uid: u64,
    #[facet(rename = "NoNewPrivs")]
    pub no_new_privileges: u64,
    #[facet(rename = "CapEff")]
    pub effective_caps: String,
    #[facet(rename = "Seccomp")]
    pub seccomp: u64,
}
impl WorkerSecurity {
    pub fn parse(status: &str) -> Result<Self> {
        Ok(Self {
            uid: field(status, "Uid")?
                .split_whitespace()
                .nth(1)
                .ok_or_else(|| eyre!("missing effective uid"))?
                .parse()?,
            no_new_privileges: field(status, "NoNewPrivs")?.parse()?,
            effective_caps: field(status, "CapEff")?.to_owned(),
            seccomp: field(status, "Seccomp")?.parse()?,
        })
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.uid == 10001
                && self.no_new_privileges == 1
                && u64::from_str_radix(&self.effective_caps, 16)? == 0
                && self.seccomp == 2,
            "unexpected container worker privileges"
        );
        Ok(())
    }
}
