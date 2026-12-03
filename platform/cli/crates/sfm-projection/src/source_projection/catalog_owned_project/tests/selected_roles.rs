use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::INACTIVE_ROLE;
use crate::source_projection::catalog_owned_project::test_fixture::JAVA;
use crate::source_projection::catalog_owned_project::test_fixture::RENDERED_OUTPUT;
use crate::source_projection::catalog_owned_project::test_fixture::RENDERED_ROLE;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_BYTES;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_INPUT;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_OUTPUT;
use crate::source_projection::core_inputs::authored_input_path;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use std::fs;

#[test]
fn selected_role_inputs_refuse_unselected_equal_hash_and_rendered_sources() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    fixture.publish(&key);
    let checked = fixture.collect(&key)?.check_current()?;
    let source_path = authored_input_path(ROLE_INPUT);
    let role = checked.exact_authored_input(&source_path)?;
    assert_eq!(role.output_path(), ROLE_OUTPUT);
    assert_eq!(role.source_path(), source_path);
    assert_eq!(role.require_exact_copy()?, ROLE_BYTES);
    assert!(!role.declared_template());
    assert!(!checked.receipt().files[ROLE_OUTPUT].declared_template);
    assert_eq!(role.source_bytes(), role.output_bytes());
    let inactive = ROLE_BYTES;
    assert_eq!(sha256(inactive), sha256(role.source_bytes()));
    drop(
        checked
            .exact_authored_input(&authored_input_path(INACTIVE_ROLE))
            .unwrap_err(),
    );
    drop(
        checked
            .exact_authored_input(&authored_input_path(RENDERED_ROLE))
            .unwrap_err(),
    );
    drop(
        checked
            .selected_input(RENDERED_OUTPUT)?
            .require_exact_copy()
            .unwrap_err(),
    );
    drop(checked.exact_authored_input("../escaped").unwrap_err());
    drop(
        checked
            .selected_input("src/main/java/Unselected.java")
            .unwrap_err(),
    );
    drop(
        checked
            .exact_authored_input("platform/minecraft/release-baselines/fixture.gradle")
            .unwrap_err(),
    );
    Ok(())
}

#[test]
fn unchanged_template_enabled_role_is_not_an_exact_copy_contract() -> Result<()> {
    let mut fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "release");
    let output = "gradle/unchanged-template.gradle";
    let input = output;
    let bytes = b"{% project_file_if targets.mc_1_19_2 %}\n// selected role\n";
    fixture.set_project_file_for("1.19.2", output, input, bytes, true)?;
    fixture.publish(&key);
    let checked = fixture.collect(&key)?.check_current()?;
    let view = checked.selected_input(output)?;
    assert_eq!(view.source_bytes(), bytes);
    assert_eq!(view.output_bytes(), b"// selected role\n");
    assert!(view.declared_template());
    assert!(checked.receipt().files[output].declared_template);
    let error = view.require_exact_copy().unwrap_err();
    assert!(error.to_string().contains("declares template rendering"));
    drop(
        checked
            .exact_authored_input(&authored_input_path(input))
            .unwrap_err(),
    );
    checked.recheck()?;
    Ok(())
}

#[test]
fn selected_roles_refuse_ambiguous_authored_aliases_without_new_reads() -> Result<()> {
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "release");
    fixture.publish(&key);
    let mut checked = fixture.collect(&key)?.check_current()?;
    // Only this child test can access the private storage. Public callers
    // cannot forge this handle or construct an owned-input view.
    let artifact = checked.collected.artifacts[ROLE_OUTPUT].clone();
    checked
        .collected
        .artifacts
        .insert("gradle/forged-alias.gradle".to_owned(), artifact);
    drop(
        checked
            .exact_authored_input(&authored_input_path(ROLE_INPUT))
            .unwrap_err(),
    );
    Ok(())
}

#[test]
fn every_generated_source_file_requires_manifest_ownership_before_scan() -> Result<()> {
    for extra in [
        "src/main/java/Injected.java",
        "src/main/resources/extra.bin",
        "src/main/antlr/fixture/Extra.g4",
        "src/unregistered/source.input",
        "src/gametest/resources/extra.txt",
    ] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "release");
        let root = fixture.publish(&key);
        let path = root.join(extra);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&path, b"unowned input")?;
        let before = fs::read(root.join(JAVA))?;
        let error = fixture.collect(&key)?.check_current().unwrap_err();
        assert!(
            error.to_string().contains("extra unowned source inputs"),
            "{error:?}"
        );
        assert_eq!(fs::read(path)?, b"unowned input");
        assert_eq!(fs::read(root.join(JAVA))?, before);
        assert!(!root.join("build").exists());
    }
    Ok(())
}
