pub(super) const CLIENT_SMOKE_RUN_HARNESS_CLASS: &str =
    "ca/teamdman/sfm/client/handler/SFMClientSmokeRunHarness.class";

pub(in crate::jar_build) fn should_package_project_entry(name: &str) -> bool {
    !matches!(
        name,
        "META-INF/org/apache/logging/log4j/core/config/plugins/Log4j2Plugins.dat"
            | CLIENT_SMOKE_RUN_HARNESS_CLASS
    )
}
