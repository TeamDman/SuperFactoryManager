use super::super::collect_core_artifacts::collect_core_artifacts;
#[cfg(test)]
use super::super::collect_core_artifacts_with_snapshot;
use super::super::core_input_budget::MAX_CORE_PROJECTION_BYTES;
use super::super::core_input_snapshot::CoreInputSnapshot;
use super::super::discover_core_source_files::discover_core_source_files;
use super::super::open_core_file::read_selected_input;
use super::super::select_core_inputs::select_core_inputs;
use super::super::selected_core_input::SelectedCoreInput;
use super::Fixture;
use super::context;
use super::fixture::metadata;
use super::fixture::registry;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_network_layout::NETWORK_REGISTRATION_PATH;
use crate::source_projection::provenance::sha256;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn selection_rejects_unreviewed_network_layout_before_source_io() {
    let mut resolved = context("1.19.2", false);
    for name in [
        "packet_transport_private",
        "client_inbox",
        "client_program_signing",
        "multiplayer_packets",
        "manager_operator_queries",
    ] {
        resolved.features.insert(name.to_owned(), false);
    }
    resolved
        .features
        .insert("packet_transport_private".to_owned(), true);
    let inventory = CoreFileInventory::from_paths([NETWORK_REGISTRATION_PATH.to_owned()]);
    let error = select_core_inputs(&metadata(), &resolved, &inventory).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unreviewed partial network layout")
    );

    resolved.features.remove("client_program_signing");
    let error = select_core_inputs(&metadata(), &resolved, &inventory).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("explicitly resolve `client_program_signing`")
    );
}

#[test]
fn synthetic_baseline_registry_can_still_collect_a_network_source() {
    let fixture = Fixture::new();
    fixture.write(NETWORK_REGISTRATION_PATH, b"class SFMPackets {}\n");
    let artifacts = fixture.prepare(&context("1.19.2", false)).unwrap();
    assert!(artifacts.contains_key(NETWORK_REGISTRATION_PATH));
}

#[test]
fn invocation_snapshot_preserves_renderer_results_across_contexts() {
    let fixture = Fixture::new();
    fixture.write("gradle.properties", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nminecraft_version=1.19.2\n{% else %}\nminecraft_version=1.19.4\n{% endcase %}\nmod_version=4.34.0\n");
    fixture.write("settings.gradle", b"{% case minecraft_version %}\n{% when \"1.19.2\" %}\nrootProject.name = 'sfm-1.19.2'\n{% else %}\nrootProject.name = 'sfm-1.19.4'\n{% endcase %}\n");
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let mut snapshot = CoreInputSnapshot::default();
    for target in ["1.19.2", "1.19.4"] {
        for enabled in [false, true] {
            let context = context(target, enabled);
            let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
            let fresh = collect_core_artifacts(&fixture.core, &selection, &context).unwrap();
            let reused = collect_core_artifacts_with_snapshot(
                &fixture.core,
                &selection,
                &context,
                &mut snapshot,
            )
            .unwrap();
            assert_eq!(fresh.len(), reused.len());
            for (path, expected) in fresh {
                assert_eq!(expected.source_bytes, reused[&path].source_bytes);
                assert_eq!(expected.output_bytes, reused[&path].output_bytes);
                assert_eq!(expected.source_path, reused[&path].source_path);
            }
        }
    }
}

#[test]
fn snapshot_is_root_bound_and_a_new_invocation_observes_content_changes() {
    let fixture = Fixture::new();
    let mut snapshot = CoreInputSnapshot::default();
    let path = "src/main/java/Shared.java";
    let original = snapshot.read(&fixture.core, path).unwrap();
    assert_eq!(
        snapshot.read_with_identity(&fixture.core, path).unwrap().1,
        sha256(&original)
    );
    fixture.write(path, b"class Changed {}\n");
    assert_eq!(snapshot.read(&fixture.core, path).unwrap(), original);
    assert_eq!(
        snapshot.read_with_identity(&fixture.core, path).unwrap().1,
        sha256(&original)
    );
    assert_eq!(
        CoreInputSnapshot::default()
            .read_with_identity(&fixture.core, path)
            .unwrap()
            .1,
        sha256(b"class Changed {}\n")
    );
    assert_eq!(
        CoreInputSnapshot::default()
            .read(&fixture.core, path)
            .unwrap(),
        b"class Changed {}\n"
    );
    let other = Fixture::new();
    drop(snapshot.read(&other.core, path).unwrap_err());
    drop(
        CoreInputSnapshot::default()
            .read(&fixture.core, "../escape")
            .unwrap_err(),
    );
}

#[test]
fn bounded_parallel_snapshot_preserves_bytes_identity_root_budget_and_error_order() {
    let fixture = Fixture::new();
    let context = context("1.19.2", false);
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let mut selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
    let mut snapshot = CoreInputSnapshot::default();
    snapshot.preload(&fixture.core, &selection).unwrap();
    // Cross several bounded windows while the first invocation's directory
    // leases remain held. Creating and deleting ordinary children stays valid.
    for index in 0..33 {
        let path = format!("src/main/java/Batch{index:02}.java");
        fs::write(
            fixture.core.join(&path),
            format!("class Batch{index} {{}}\n"),
        )
        .unwrap();
        selection.inputs.insert(
            path.clone(),
            SelectedCoreInput {
                redirected: false,
                input: path,
                template: true,
            },
        );
    }
    snapshot.preload(&fixture.core, &selection).unwrap();
    for input in selection.inputs.values() {
        let expected = read_selected_input(&fixture.core, &input.input).unwrap();
        let (bytes, identity) = snapshot
            .read_with_identity(&fixture.core, &input.input)
            .unwrap();
        assert_eq!(bytes, expected);
        assert_eq!(identity, sha256(&expected));
    }
    let other = Fixture::new();
    assert!(snapshot.preload(&other.core, &selection).is_err());
    selection
        .inputs
        .retain(|path, _| path == "src/main/java/Shared.java");
    let mut bounded = CoreInputSnapshot {
        total_bytes: MAX_CORE_PROJECTION_BYTES - 1,
        ..CoreInputSnapshot::default()
    };
    assert!(bounded.preload(&fixture.core, &selection).is_err());
    assert!(bounded.files.is_empty());
    selection.inputs = BTreeMap::from([
        (
            "src/01Missing.java".into(),
            SelectedCoreInput {
                redirected: false,
                input: "fragments/z-first-missing.java".into(),
                template: true,
            },
        ),
        (
            "src/02Missing.java".into(),
            SelectedCoreInput {
                redirected: false,
                input: "fragments/a-second-missing.java".into(),
                template: true,
            },
        ),
    ]);
    let error = CoreInputSnapshot::default()
        .preload(&fixture.core, &selection)
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("z-first-missing"));
}

#[test]
fn borrowed_validated_selector_matches_fresh_selection_and_rejects_registry_changes() {
    let fixture = Fixture::new();
    let registered = registry();
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let selector = fixture
        .metadata
        .validated_selector(&registered, &inventory)
        .unwrap();
    for target in ["1.19.2", "1.19.4"] {
        for enabled in [false, true] {
            let context = context(target, enabled);
            assert_eq!(
                selector.select(&context).unwrap(),
                select_core_inputs(&fixture.metadata, &context, &inventory).unwrap()
            );
        }
    }
    for bad in [
        "src/.git/config",
        "target/temporary.txt",
        "src/CON.java",
        "src\\bad.java",
    ] {
        let mut changed = inventory.clone();
        changed.paths.insert(bad.to_owned());
        assert!(
            fixture
                .metadata
                .validated_selector(&registered, &changed)
                .is_err()
        );
    }
    let mut changed = context("1.19.2", false);
    changed
        .features
        .insert("unexpected_registry_change".into(), true);
    drop(selector.select(&changed).unwrap_err());
}
