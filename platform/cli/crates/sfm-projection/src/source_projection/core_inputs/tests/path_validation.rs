use super::super::build_target_metadata::expected_build_target;
use super::super::collect_core_artifacts::collect_core_artifacts;
use super::super::core_input_budget::MAX_CORE_FILE_BYTES;
use super::super::core_input_budget::MAX_CORE_PROJECTION_BYTES;
use super::super::core_input_budget::add_to_budget;
use super::super::discover_core_source_files::discover_core_source_files;
use super::super::open_core_file::read_selected_input;
use super::super::select_core_inputs::select_core_inputs;
use super::super::validate_output_path::validate_output_path;
use super::super::validate_output_path::validate_path_collisions;
use super::Fixture;
use super::context;
use super::fixture::metadata;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::sync::MANIFEST_FILE;
use std::collections::BTreeMap;
use std::fs;
use std::iter;
#[cfg(unix)]
use std::os::unix::fs::symlink;

#[test]
fn ordered_collision_scan_matches_independent_prefix_model() {
    fn reference(paths: &[&str]) -> bool {
        let mut files = BTreeMap::new();
        let mut prefixes = BTreeMap::new();
        for path in paths {
            if ProjectionName::validate(path).is_err() {
                return false;
            }
            if let Some(other) = files.insert(path.to_ascii_lowercase(), *path)
                && other != *path
            {
                return false;
            }
            for index in path
                .match_indices('/')
                .map(|(index, _)| index)
                .chain(iter::once(path.len()))
            {
                let prefix = &path[..index];
                if let Some(other) = prefixes.insert(prefix.to_ascii_lowercase(), prefix)
                    && other != prefix
                {
                    return false;
                }
            }
        }
        for folded in files.keys() {
            for (index, _) in folded.match_indices('/') {
                if files.contains_key(&folded[..index]) {
                    return false;
                }
            }
        }
        true
    }
    let corpus = [
        "src/a.java",
        "SRC/b.java",
        "src/dir/A.java",
        "src/Dir/B.java",
        "src/dir/a.java",
        "src/dir/A",
        "src/dir/A/B.java",
        "src/dir/A.txt",
        "src/dir/A-/C.java",
        "src/dir/a!/C.java",
        "src/file",
        "src/file.txt",
        "src/file/Child.java",
        "../bad",
        "src\\bad",
        "src/日本語/A.java",
    ];
    for first in corpus {
        for second in corpus {
            for third in corpus {
                let paths = [first, second, third];
                assert_eq!(
                    validate_path_collisions(paths, "fixture").is_ok(),
                    reference(&paths),
                    "{paths:?}"
                );
            }
        }
    }
    let paths = ["src/dir/a", "src/Dir/b", "src/dir/a/Child.java"];
    let expected = validate_path_collisions(paths, "fixture")
        .unwrap_err()
        .to_string();
    for _ in 0..20 {
        assert_eq!(
            validate_path_collisions(paths, "fixture")
                .unwrap_err()
                .to_string(),
            expected
        );
    }
}

#[test]
fn unsafe_paths_case_aliases_and_file_directory_collisions_are_rejected() {
    for bad in [
        "../escape.java",
        "C:/outside.java",
        "src\\bad.java",
        "src/CON.java",
        "src/name.",
        ".git/config",
        "run/options.txt",
    ] {
        assert!(validate_output_path(bad).is_err(), "accepted {bad}");
    }
    for outputs in [
        ["src/main/java/A.java", "src/main/java/a.java"],
        ["src/main/java/A", "src/main/java/A/B.java"],
        ["src/Main/java/A.java", "src/main/java/B.java"],
    ] {
        assert!(
            validate_path_collisions(outputs.into_iter(), "output").is_err(),
            "accepted {outputs:?}"
        );
    }
    assert!(validate_output_path(MANIFEST_FILE).is_err());
    validate_output_path("src/main/java/example/run/target/Build.java").unwrap();
    validate_output_path("src/main/java/example/build/run/Target.java").unwrap();
}

#[test]
fn build_target_and_context_boolean_boundaries_are_exact_for_all_ten_versions() {
    let declared = metadata();
    for (_, version) in SUPPORTED_TARGETS {
        let selected = select_core_inputs(
            &declared,
            &context(version, false),
            &CoreFileInventory::default(),
        )
        .unwrap();
        assert_eq!(
            selected.build_target.java_major,
            expected_build_target(&selected.target_id).1
        );
    }
    let mut bad = declared.clone();
    bad.targets.get_mut("1.20.1").unwrap().loader = "forge".to_owned();
    assert!(bad.validate().is_err());
    bad = declared.clone();
    bad.targets.get_mut("26.1.2").unwrap().java_major = 21;
    assert!(bad.validate().is_err());
    let mut wrong = context("1.19.2", false);
    wrong.targets.insert("mc_26_1_2".to_owned(), true);
    drop(select_core_inputs(&declared, &wrong, &CoreFileInventory::default()).unwrap_err());
}

#[test]
fn collection_rejects_changed_context_missing_wrappers_and_wrong_project_version() {
    let fixture = Fixture::new();
    let initial = context("1.19.2", false);
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let selection = select_core_inputs(&fixture.metadata, &initial, &inventory).unwrap();
    drop(collect_core_artifacts(&fixture.core, &selection, &context("1.19.2", true)).unwrap_err());
    fs::remove_file(fixture.core.join("gradlew.bat")).unwrap();
    drop(fixture.prepare(&initial).unwrap_err());
    fixture.write("gradlew.bat", b"fixture\n");
    fixture.write("gradle.properties", b"minecraft_version=26.1.2\n");
    drop(fixture.prepare(&initial).unwrap_err());
    fixture.write("gradle.properties", b"minecraft_version=1.19.2\n");
    fixture.write("settings.gradle", b"rootProject.name = 'wrong-name'\n");
    drop(fixture.prepare(&initial).unwrap_err());
}

#[test]
fn reads_and_aggregate_byte_budget_are_bounded_without_large_allocations() {
    let fixture = Fixture::new();
    let path = fixture.core.join("oversized.bin");
    let file = fs::File::create(&path).unwrap();
    file.set_len(MAX_CORE_FILE_BYTES + 1).unwrap();
    drop(read_selected_input(&fixture.core, "oversized.bin").unwrap_err());
    drop(add_to_budget(MAX_CORE_PROJECTION_BYTES, 1).unwrap_err());
    drop(add_to_budget(u64::MAX, 1).unwrap_err());
    assert_eq!(
        add_to_budget(MAX_CORE_PROJECTION_BYTES - 1, 1).unwrap(),
        MAX_CORE_PROJECTION_BYTES
    );
}

#[cfg(unix)]
#[test]
fn core_and_selected_inputs_refuse_symlinks() {
    let fixture = Fixture::new();
    let external = fixture._temp.path().join("external.java");
    fs::write(&external, b"class External {}\n").unwrap();
    let local = fixture.core.join("src/main/java/Shared.java");
    fs::remove_file(&local).unwrap();
    symlink(&external, &local).unwrap();
    assert!(discover_core_source_files(&fixture.core).is_err());
    fs::remove_file(&local).unwrap();
    fs::write(local, b"class Shared {}\n").unwrap();
    fs::create_dir_all(fixture.core.join("fragments")).unwrap();
    symlink(&external, fixture.core.join("fragments/External.java")).unwrap();
    assert!(read_selected_input(&fixture.core, "fragments/External.java").is_err());
}
