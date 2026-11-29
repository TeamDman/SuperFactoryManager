use super::super::guest_io::TARGET;
use super::super::guest_io::WORK;
use super::super::guest_io::WorkerSecurity;
use super::super::guest_io::read;
use super::super::guest_io::write;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::run::RunTestArgs;
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

#[derive(Debug, Facet)]
pub struct JunitJob {
    #[facet(args::positional)]
    pub projection: String,
}

#[derive(Facet)]
struct Verification {
    files: usize,
    #[facet(rename = "manifestSha256")]
    manifest_sha256: String,
    verified: bool,
}
#[derive(Facet)]
struct Verifications {
    before: Verification,
    after: Verification,
}
#[derive(Facet)]
struct Run {
    exit_code: i32,
    projection: String,
    network: String,
    gradle: bool,
}

fn verify(
    work: &Path,
    inputs: &BTreeMap<String, String>,
    manifest: &str,
    receipts: &Path,
) -> Result<Verification> {
    let security =
        WorkerSecurity::parse(from_utf8(&read(Path::new("/proc/self/status"), 65536)?)?)?;
    security.validate()?;
    write(&receipts.join("job-security.json"), &security)?;
    for (relative, digest) in inputs {
        let input = checked_file(work, relative)?;
        ensure!(
            sha256(&read(&input, 16 * 1024 * 1024)?) == *digest,
            "container input changed: {relative}"
        );
    }
    Ok(Verification {
        files: inputs.len(),
        manifest_sha256: manifest.into(),
        verified: true,
    })
}

impl JunitJob {
    pub(crate) fn invoke(&self, token: &CancellationToken, homes: &InvocationHomes) -> Result<()> {
        ensure!(
            self.projection == TARGET,
            "unsupported container JUnit projection"
        );
        let work = Path::new(WORK);
        let receipts = work.join("test-receipts");
        fs::create_dir_all(&receipts)?;
        let raw = read(&work.join("container-inputs.json"), 4 * 1024 * 1024)?;
        let inputs: BTreeMap<String, String> = facet_json::from_slice(&raw)?;
        ensure!(
            !inputs.is_empty() && inputs.len() <= 10000,
            "invalid container input count"
        );
        let manifest = sha256(&raw);
        let before = verify(work, &inputs, &manifest, &receipts)?;
        let java = homes
            .host()
            .value("JAVA_HOME")
            .map(PathBuf::from)
            .ok_or_else(|| eyre::eyre!("container JUnit needs JAVA_HOME"))?;
        let options = super::super::guest_io::portable_options(work, &self.projection, java);
        let result = RunTestArgs {
            options,
            no_capture: true,
            filter: None,
            icon_coverage_run: None,
            command: None,
        }
        .invoke(token.clone(), work, homes);
        let after = verify(work, &inputs, &manifest, &receipts)?;
        write(
            &receipts.join("input-verification.json"),
            &Verifications { before, after },
        )?;
        let logs = work
            .join("platform/minecraft/projections")
            .join(TARGET)
            .join("build/sfm-native");
        let mut found = Vec::new();
        let direct = logs.join("run/runTest/console.log");
        if direct.is_file() {
            found.push(direct);
        } else {
            for entry in fs::read_dir(logs)? {
                let path = entry?.path().join("run/runTest/console.log");
                if path.is_file() {
                    found.push(path);
                }
            }
        }
        ensure!(
            found.len() == 1,
            "expected exactly one JUnit event log; found {}",
            found.len()
        );
        let events = read(&found[0], 16 * 1024 * 1024)?;
        fs::write(receipts.join("junit-events.log"), &events)?;
        match &result {
            Ok(()) => fs::write(receipts.join("junit-run.log"), &events)?,
            Err(error) => fs::write(receipts.join("junit-run.log"), format!("{error:#}"))?,
        }
        write(
            &receipts.join("junit-run.json"),
            &Run {
                exit_code: i32::from(result.is_err()),
                projection: self.projection.clone(),
                network: "none".into(),
                gradle: false,
            },
        )?;
        result
    }
}
