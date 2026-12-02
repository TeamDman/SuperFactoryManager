use crate::jar_build::engine::MavenCoordinate;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::BundlePolicyV3;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) struct ParsedDependency {
    pub(in crate::jar_build::engine) configuration: String,
    pub(in crate::jar_build::engine) coordinate: MavenCoordinate,
    pub(in crate::jar_build::engine) bundle: Option<BundlePolicyV3>,
    pub(in crate::jar_build::engine) artifact_treatment: ArtifactTreatmentV3,
    pub(in crate::jar_build::engine) data_run_policy: DataRunPolicyV3,
}

impl ParsedDependency {
    pub(in crate::jar_build::engine) fn loader_managed(&self) -> bool {
        self.artifact_treatment == ArtifactTreatmentV3::LoaderManagedMod
    }
}
