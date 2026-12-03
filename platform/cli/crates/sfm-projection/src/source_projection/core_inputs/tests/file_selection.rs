use super::super::core_source_root::authored_input_path;
use super::super::discover_core_source_files::discover_core_source_files;
use super::super::render_core_input::render_core_input;
use super::super::select_core_inputs::select_core_inputs;
use super::super::selected_core_input::SelectedCoreInput;
use super::Fixture;
use super::context;
use std::str::from_utf8;

#[test]
fn conditional_file_paths_keep_provenance_and_omit_unused_destinations() {
    let fixture = Fixture::new();
    let author = "resources/recipe/reset.json";
    let old = "resources/old recipes/reset.json";
    let custom = "resources/custom/reset.json";
    let source = b"\xef\xbb\xbf{% project_file_path_if features.alpha 'resources/custom/reset.json' %}\r\n{% project_file_if targets.mc_1_19_2 or targets.mc_1_20_1 %}\r\n{% project_file_path_unless features.alpha or targets.mc_1_19_2 \"resources/old recipes/reset.json\" %}\r\n{\r\n}";
    fixture.write(author, source);
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    assert_eq!(inventory.path_rule_owner(old), Some(author));
    for (version, alpha, output) in [
        ("1.19.2", true, Some(custom)),
        ("1.19.2", false, Some(author)),
        ("1.20.1", false, Some(old)),
        ("1.19.4", true, None),
    ] {
        let context = context(version, alpha);
        let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
        for path in [author, old, custom] {
            assert_eq!(selection.inputs.contains_key(path), output == Some(path));
            assert_eq!(selection.omitted_paths.contains(path), output != Some(path));
        }
        if let Some(output) = output {
            let selected = &selection.inputs[output];
            assert_eq!(selected.input, author);
            let artifact = render_core_input(output, selected, source.to_vec(), &context).unwrap();
            assert_eq!(artifact.source_path, authored_input_path(author));
            assert_eq!(artifact.source_bytes, source);
            assert_eq!(artifact.output_bytes, b"\xef\xbb\xbf{\r\n}");
        }
    }
}

#[test]
fn conditional_file_paths_refuse_ambiguous_or_unsafe_destinations() {
    let fixture = Fixture::new();
    let author = "relocatable.txt";
    let context = context("1.19.2", true);
    fixture.write(author, b"{% project_file_path_if features.alpha 'two.txt' %}\n{% project_file_path_if targets.mc_1_19_2 'three.txt' %}\n");
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
    assert!(format!("{error:#}").contains("more than one project file path"));
    for output in ["../escape", "build/unsafe.txt", "aux/file"] {
        fixture.write(
            author,
            format!("{{% project_file_path_if features.beta '{output}' %}}").as_bytes(),
        );
        assert!(
            discover_core_source_files(&fixture.core).is_err(),
            "{output}"
        );
    }
    fixture.write(
        author,
        b"{% project_file_path_if features.beta 'settings.gradle' %}",
    );
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
    assert!(format!("{error:#}").contains("claims an existing output"));
    for (other, expected) in [
        ("EXISTING/file", "collide by case"),
        ("existing", "conflicts with an ancestor file"),
        ("existing/file", "claims an existing output"),
    ] {
        fixture.write(
            author,
            format!("{{% project_file_path_if features.beta '{other}' %}}").as_bytes(),
        );
        fixture.write("existing/file", b"unrelated");
        let inventory = discover_core_source_files(&fixture.core).unwrap();
        let error = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap_err();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
    fixture.write(
        author,
        b"{% project_file_path_if features.alpha 'shared.txt' %}",
    );
    fixture.write(
        "second.txt",
        b"{% project_file_path_unless features.alpha 'shared.txt' %}",
    );
    let error = discover_core_source_files(&fixture.core).unwrap_err();
    assert!(format!("{error:#}").contains("both claim output"));
}

#[test]
fn conditional_file_paths_recheck_source_at_render_and_refuse_private_variants() {
    let fixture = Fixture::new();
    let context = context("1.19.2", true);
    let author = "canonical.txt";
    let target = "alternate.txt";
    let original = b"{% project_file_path_if features.alpha 'alternate.txt' %}\noriginal";
    fixture.write(author, original);
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let selection = select_core_inputs(&fixture.metadata, &context, &inventory).unwrap();
    for changed in [
        b"ordinary".as_slice(),
        b"{% if features.alpha %}\nordinary\n{% endif %}",
        b"{% project_file_path_if features.beta 'alternate.txt' %}\ndifferent",
        b"{% project_file_path_if features.alpha 'elsewhere.txt' %}\ndifferent",
    ] {
        drop(
            render_core_input(
                target,
                &selection.inputs[target],
                changed.to_vec(),
                &context,
            )
            .unwrap_err(),
        );
    }
    for template in [true, false] {
        let private = SelectedCoreInput {
            redirected: false,
            input: "build/one.txt".into(),
            template,
        };
        drop(render_core_input(target, &private, original.to_vec(), &context).unwrap_err());
    }
}

#[test]
fn an_inactive_file_guard_still_validates_every_condition_name() {
    let fixture = Fixture::new();
    fixture.write(
        "guarded.txt",
        b"{% project_file_if features.alpha %}\n{% project_file_unless features.beta or features.unknown %}\n",
    );
    let inventory = discover_core_source_files(&fixture.core).unwrap();
    let error =
        select_core_inputs(&fixture.metadata, &context("1.19.2", false), &inventory).unwrap_err();
    assert!(format!("{error:#}").contains("features.unknown"));
}

#[test]
fn java_and_opted_in_text_preserve_bom_without_hiding_initial_directives() {
    let fixture = Fixture::new();
    let source = "\u{feff}{% if features.alpha %}\nclass Enabled {}\n{% else %}\nclass Disabled {}\n{% endif %}\n";
    fixture.write("src/main/java/Shared.java", source.as_bytes());
    fixture.write("bom.txt", source.as_bytes());
    let files = fixture.prepare(&context("1.19.2", true)).unwrap();
    let java = from_utf8(&files["src/main/java/Shared.java"].output_bytes).unwrap();
    assert!(java.starts_with("\u{feff}// GENERATED"));
    assert!(java.contains("class Enabled {}") && !java.contains("class Disabled {}"));
    assert_eq!(
        files["bom.txt"].output_bytes,
        "\u{feff}class Enabled {}\n".as_bytes()
    );
}

#[test]
fn projection_metadata_only_changes_files_that_select_it() {
    let fixture = Fixture::new();
    let mut release = context("1.19.2", false);
    release.environment = "release".to_owned();
    release.preset = "sfm-dev/misleading-name".to_owned();
    release.projection_key = "sfm-dev/misleading-name".to_owned();
    let dev = context("1.19.2", false);
    let release_files = fixture.prepare(&release).unwrap();
    let dev_files = fixture.prepare(&dev).unwrap();
    assert_eq!(
        release_files.keys().collect::<Vec<_>>(),
        dev_files.keys().collect::<Vec<_>>()
    );
    for (path, release_file) in release_files {
        let mut dev_file = dev_files[&path].clone();
        let mut release_file = release_file;
        if let Some(references) = &release_file.related_references {
            assert_eq!(references.projection_key, release.projection_key);
            let dev_references = dev_file.related_references.as_ref().unwrap();
            assert_eq!(dev_references.projection_key, dev.projection_key);
            assert_ne!(references.context_sha256, dev_references.context_sha256);
            assert_eq!(references.references, dev_references.references);
        }
        release_file.related_references = None;
        dev_file.related_references = None;
        assert_eq!(
            release_file, dev_file,
            "production bytes changed for {path}"
        );
    }
    for (selector, value) in [
        ("environment", dev.environment.as_str()),
        ("preset", dev.preset.as_str()),
        ("projection_key", dev.projection_key.as_str()),
        ("projection.mod_version", "4.34.0"),
        ("registry.label_gun.registry_id", "labelgun"),
    ] {
        let source = format!(
            "{{% case {selector} %}}\n{{% when '{value}' %}}\nclass Selected {{}}\n{{% else %}}\nclass Other {{}}\n{{% endcase %}}\n"
        );
        fixture.write("src/main/java/Shared.java", source.as_bytes());
        let files = fixture.prepare(&dev).unwrap();
        let actual = from_utf8(&files["src/main/java/Shared.java"].output_bytes).unwrap();
        assert!(actual.contains("class Selected {}"), "{selector}: {actual}");
    }
}
