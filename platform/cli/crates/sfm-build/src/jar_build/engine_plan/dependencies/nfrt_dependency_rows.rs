use super::projected_dependencies::project_v3_dependencies;
use crate::jar_build::nfrt_launch_contract::NfrtBundlePolicy;
use crate::jar_build::nfrt_launch_contract::NfrtDependencyRow;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use eyre::Result;

/// Native transfer roles from the actual effective schema-4 profile.
#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build) fn development_nfrt_dependency_rows(
    lock: &ArtifactLockfileV3,
) -> Result<Vec<NfrtDependencyRow>> {
    use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
    use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;

    project_v3_dependencies(lock)?
        .into_iter()
        // Loader archives are selected separately by their actual userdev pin.
        .filter(|row| row.configuration != "minecraft")
        .map(|row| {
            let coordinate = row.coordinate.to_string();
            let matches = lock
                .artifacts
                .iter()
                .enumerate()
                .filter(|(_, pin)| pin.coordinate.as_deref() == Some(coordinate.as_str()))
                .collect::<Vec<_>>();
            eyre::ensure!(
                matches.len() == 1,
                "dependency role requires one exact artifact: {coordinate}"
            );
            let (index, pin) = matches[0];
            Ok(NfrtDependencyRow {
                original_dependency_index: None,
                configuration: row.configuration,
                requested_coordinate: coordinate.clone(),
                resolved_coordinate: coordinate,
                artifact_index: index,
                artifact_hash: pin.hash.to_string(),
                artifact_treatment: match row.artifact_treatment {
                    ArtifactTreatmentV3::Plain => "plain",
                    ArtifactTreatmentV3::LoaderManagedMod => "loader_managed_mod",
                }
                .to_owned(),
                data_run_policy: match row.data_run_policy {
                    DataRunPolicyV3::Include => "include",
                    DataRunPolicyV3::Exclude => "exclude",
                }
                .to_owned(),
                bundle: row.bundle.map(|bundle| NfrtBundlePolicy {
                    accepted_version_range: bundle.accepted_version_range,
                    artifact_version: bundle.artifact_version,
                    is_obfuscated: bundle.is_obfuscated,
                }),
            })
        })
        .collect()
}
