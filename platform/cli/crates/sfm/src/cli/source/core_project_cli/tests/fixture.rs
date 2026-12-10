use super::super::CoreProjectSelectionArgs;
use super::super::core_project_report::CoreProjectReport;
use super::super::core_project_report::project_report;
use super::super::generation_policy::GenerationPolicy;
use eyre::Result;
use sfm_core::cancellation::CancellationToken;
use sfm_core::git_fixture;
use sfm_projection::core_inputs::CORE_ROOT;
use sfm_projection::projection_definitions::CATALOG_PATH;
use sfm_projection::sync::SyncMode;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn fixture() -> (tempfile::TempDir, CoreProjectSelectionArgs) {
    let temp = tempfile::tempdir().unwrap();
    git_fixture::init(temp.path());
    fs::write(
        temp.path().join(".gitignore"),
        "/platform/minecraft/projections/ignored/\n",
    )
    .unwrap();
    let core = temp.path().join(CORE_ROOT);
    fs::create_dir_all(core.join("src/main/java")).unwrap();
    fs::write(
            temp.path()
                .join(CATALOG_PATH),
            r#"{"schema_version":1,"features":{},"projections":{
            "released/nested":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"release","features":[]},
            "ignored/nested":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]}
        }}"#,
        )
        .unwrap();
    fs::write(core.join("src/main/java/Shared.java"), b"class Shared {}\n").unwrap();
    for (output, bytes) in [
        ("build.gradle", &b"// fixture\n"[..]),
        ("settings.gradle", &b"rootProject.name = 'sfm-1.19.2'\n"[..]),
        (
            "gradle.properties",
            &b"minecraft_version=1.19.2\nmod_version=4.34.0\n"[..],
        ),
        ("gradlew", &b"fixture\n"[..]),
        ("gradlew.bat", &b"fixture\n"[..]),
        ("sfm-toolchain.lock.json", &b"{}\n"[..]),
        (
            "gradle/wrapper/gradle-wrapper.properties",
            &b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"[..],
        ),
        ("gradle/wrapper/gradle-wrapper.jar", &b"\x00\xffwrapper"[..]),
    ] {
        let path = core.join(output);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let args = CoreProjectSelectionArgs {
        repo_root: Some(PathBuf::from(".")),
        projection: "released/nested".to_owned(),
    };
    (temp, args)
}

pub(super) fn invoke(
    args: &CoreProjectSelectionArgs,
    mode: SyncMode,
    root: &Path,
) -> Result<CoreProjectReport> {
    project_report(
        args,
        match mode {
            SyncMode::Check => GenerationPolicy::CheckSnapshot,
            other => GenerationPolicy::Requested(other),
        },
        "test",
        &None,
        &CancellationToken::new(),
        root,
    )
}
