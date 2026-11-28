//! Compile-time source projection for Minecraft version and feature variants.
//!
//! SFM directives select source lines and files from the projection's declared
//! context. Ordinary source text retains its bytes and line endings.

pub mod candidate_lock;
pub mod catalog_owned_project;
pub(crate) mod catalog_project_metadata;
pub mod catalog_release;
pub mod context;
pub mod core_catalog;
pub mod core_features;
pub mod core_file_inventory;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "core_input_leases_unix.rs")]
pub(crate) mod core_input_leases;
pub mod core_inputs;
pub mod core_network_layout;
pub mod development_baseline;
pub mod development_fixtures;
pub mod development_gradle;
pub(crate) mod development_nfrt_dependencies;
mod directive_scanner;
mod feature_definitions_document;
pub mod frozen_authoring;
pub mod frozen_release;
pub mod inputs;
mod json_patch;
pub mod localization_audit;
pub mod manifest;
pub(crate) mod manifestation;
pub mod named_root;
pub mod native_project_target;
pub mod nfrt_child_identity_supplement;
#[cfg(any(windows, target_os = "linux"))]
mod nfrt_file_open;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_held_producer;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_input_store;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_producer_output_receipt;
pub(crate) mod nfrt_project_owner;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_tool_sdk;
pub mod oracle;
pub mod oracle_checkout;
pub mod oracle_compare;
pub mod oracle_draft;
pub mod oracle_git;
pub mod oracle_index;
pub mod oracle_seed;
pub(crate) mod preparation_progress;
pub mod project_layout;
pub(crate) mod projection_check_result;
pub mod projection_definition;
pub mod projection_definitions;
mod projection_disk_check;
#[cfg(test)]
mod projection_document_tests;
pub mod projection_environment;
pub(crate) mod projection_name;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod release_input_observation;
mod strict_json;
mod template_render;
pub(crate) mod verify_matrix;
pub use projection_name::ProjectionName;
pub(crate) mod projection_pattern;
pub(crate) mod projections_document;
pub mod promotion;
pub mod provenance;
#[cfg(test)]
mod reference_annotation_tests;
pub mod reference_annotations;
pub mod reference_associations;
pub mod registry_metadata;
pub mod release_apply;
pub mod release_baseline;
pub mod release_jar_absence;
pub mod release_resources;
pub mod release_version;
pub mod selection;
pub mod sfm_projection_feature_registry;
pub mod sfm_repo_path;
pub(crate) mod simplify;
mod simplify_flexible_constructor;
pub mod source_reference;
pub mod source_reference_kind;
pub mod sync;
pub mod variant_consolidation;

#[cfg(test)]
pub(crate) mod legacy_test_fixture;

#[cfg(test)]
pub(crate) mod core_release_project_role_fixtures;
#[cfg(test)]
mod core_slice_test_support;

use crate::sfm_template::Bindings;
pub(crate) mod action_services;
use context::ProjectionContext;
use directive_scanner::ScannedSource;
use directive_scanner::ScannedTemplate;
use directive_scanner::scan;
use eyre::Result;
use eyre::ensure;
#[cfg(test)]
use std::collections::BTreeMap;

/// Render one primary Java source file for a validated target and preset.
///
/// # Errors
///
/// Fails for malformed directives, unknown feature/target identifiers, absent
/// or invalid metadata references. Callers add the authored path to the error.
pub fn render_java_source(source: &str, context: &ProjectionContext) -> Result<String> {
    if !directive_scanner::contains_directive(source) {
        return Ok(source.to_owned());
    }
    render_bound_source(source, &context.bindings()?)
}

fn render_bound_source(source: &str, bindings: &Bindings) -> Result<String> {
    PreparedSource::parse(source)?.render(bindings)
}

enum PreparedSource {
    Identity(String),
    Template(ScannedTemplate),
}

impl PreparedSource {
    fn parse(source: &str) -> Result<Self> {
        Ok(Self::from_scan(scan(source)?))
    }

    fn from_scan(scanned: ScannedSource<'_>) -> Self {
        match scanned {
            ScannedSource::Identity(text) => Self::Identity(text.to_owned()),
            ScannedSource::Template(scanned) => Self::Template(scanned),
        }
    }

    fn static_body(&self) -> Option<std::borrow::Cow<'_, str>> {
        match self {
            Self::Identity(text) if !text.contains(crate::sfm_template::INTERPOLATION_PREFIX) => {
                Some(std::borrow::Cow::Borrowed(text))
            }
            Self::Template(template) => template.static_body_text().map(std::borrow::Cow::Owned),
            Self::Identity(_) => None,
        }
    }

    fn body_memoization_key(&self, bindings: &Bindings) -> Option<Vec<u8>> {
        match self {
            Self::Template(template) => template.body_memoization_key(bindings),
            Self::Identity(_) => None,
        }
    }

    fn render(&self, bindings: &Bindings) -> Result<String> {
        match self {
            Self::Identity(text) => bindings.interpolate(text),
            Self::Template(template) => {
                ensure!(
                    core_file_inventory::evaluate_file_directives(
                        &template.file_directives,
                        bindings
                    )?
                    .included,
                    "file omitted by its membership directives for this projection"
                );
                template.render(bindings)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_cache_reuses_templates_but_not_context_values_or_validation() {
        let source = "{% if features.touch_display %}\nyes\n{% else %}\nno\n{% endif %}\n";
        let file = core_inputs::SnapshotInput::new(source.as_bytes().to_vec());
        let prepared = file.prepare(source).unwrap();
        let mut context = context();
        context.features.insert("touch_display".into(), true);
        assert_eq!(
            prepared.render(&context.bindings().unwrap()).unwrap(),
            "yes\n"
        );
        context.features.insert("touch_display".into(), false);
        assert_eq!(
            prepared.render(&context.bindings().unwrap()).unwrap(),
            "no\n"
        );
        assert!(std::sync::Arc::ptr_eq(
            &prepared,
            &file.prepare(source).unwrap()
        ));
        context.features.remove("touch_display");
        assert!(prepared.render(&context.bindings().unwrap()).is_err());
    }

    #[test]
    fn registered_boolean_alternatives_render_all_masks_and_validate_inactive_names() {
        let source = "{% if features.touch_display or features.client_manager %}\nyes();\n{% else %}\nno();\n{% endif %}\n";
        for mask in 0_u8..4 {
            let mut context = context();
            context
                .features
                .insert("touch_display".to_owned(), mask & 1 != 0);
            context
                .features
                .insert("client_manager".to_owned(), mask & 2 != 0);
            assert_eq!(
                render_java_source(source, &context).unwrap(),
                if mask == 0 { "no();\n" } else { "yes();\n" }
            );
        }
        let unknown =
            "{% if features.touch_display or features.unregistered %}\nyes();\n{% endif %}\n";
        let error = render_java_source(unknown, &context())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 1: unknown projection condition 'features.unregistered'"),
            "{error}"
        );
        let inactive = "{% if features.client_manager %}\n{% if features.touch_display or features.unregistered %}\nyes();\n{% endif %}\n{% endif %}\n";
        let error = render_java_source(inactive, &context())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 2: unknown projection condition 'features.unregistered'"),
            "{error}"
        );
        let elsif = "{% if features.client_manager %}\nfirst();\n{% elsif features.client_manager or features.touch_display %}\nsecond();\n{% endif %}\n";
        assert_eq!(
            render_java_source(elsif, &context()).unwrap(),
            "second();\n"
        );
    }

    #[test]
    fn registered_conjunctions_render_all_masks_and_validate_inactive_names() {
        let source = "{% if features.touch_display and features.client_manager %}\nyes();\n{% else %}\nno();\n{% endif %}\n";
        for mask in 0_u8..4 {
            let mut context = context();
            context
                .features
                .insert("touch_display".to_owned(), mask & 1 != 0);
            context
                .features
                .insert("client_manager".to_owned(), mask & 2 != 0);
            assert_eq!(
                render_java_source(source, &context).unwrap(),
                if mask == 3 { "yes();\n" } else { "no();\n" }
            );
        }
        let unknown =
            "{% if features.client_manager and features.unregistered %}\nyes();\n{% endif %}\n";
        let error = render_java_source(unknown, &context())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 1: unknown projection condition 'features.unregistered'"),
            "{error}"
        );
        let inactive = "{% if features.client_manager %}\n{% if features.touch_display and features.unregistered %}\nyes();\n{% endif %}\n{% endif %}\n";
        let error = render_java_source(inactive, &context())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 2: unknown projection condition 'features.unregistered'"),
            "{error}"
        );
    }

    fn context() -> ProjectionContext {
        ProjectionContext {
            mod_version: Some("4.34.0".to_owned()),
            minecraft_version: "1.19.2".to_owned(),
            preset: "released-4.34.0".to_owned(),
            environment: "release".to_owned(),
            projection_key: "sfm-4.34.0/mc-1.19.2".to_owned(),
            features: BTreeMap::from([
                ("touch_display".to_owned(), true),
                ("client_manager".to_owned(), false),
            ]),
            targets: BTreeMap::from([
                ("mc_1_19_2".to_owned(), true),
                ("mc_26_1_2".to_owned(), false),
            ]),
        }
    }

    #[test]
    fn json_patch_applies_only_active_sections_and_preserves_unpatched_bytes() {
        let template = concat!(
            "{\"z\":1,\"a\":4}\n",
            "{% if features.touch_display %}\n",
            "{% no_final_newline %}\n",
            "{% json_patch %}\n",
            "[{\"op\":\"replace\",\"path\":\"/z\",\"value\":2}]\n",
            "{% json_patch %}\n",
            "[{\"op\":\"add\",\"path\":\"/b\",\"value\":3}]\n",
            "{% endif %}\n",
        );
        let mut context = context();
        assert_eq!(
            render_java_source(template, &context).unwrap(),
            "{\n  \"z\": 2,\n  \"a\": 4,\n  \"b\": 3\n}"
        );
        context.features.insert("touch_display".into(), false);
        assert_eq!(
            render_java_source(template, &context).unwrap(),
            "{\"z\":1,\"a\":4}\n"
        );
    }

    #[test]
    fn leading_json_patch_renders_the_feature_selected_operation_array() {
        let template = r#"{% json_patch %}
[
{"op":"add","path":"","value":{"items":[],"enabled":false}}
{% if features.touch_display %}
,{"op":"add","path":"/items/-","value":42}
,{"op":"replace","path":"/enabled","value":true}
{% endif %}
]
{% no_final_newline %}
"#;
        let mut context = context();
        assert_eq!(
            render_java_source(template, &context).unwrap(),
            "{\n  \"items\": [\n    42\n  ],\n  \"enabled\": true\n}"
        );
        context.features.insert("touch_display".into(), false);
        assert_eq!(
            render_java_source(template, &context).unwrap(),
            "{\n  \"items\": [],\n  \"enabled\": false\n}"
        );
    }

    #[test]
    fn original_java_bytes_are_preserved_without_directives() {
        let source = "String[][] array = {{\"a\", \"b\"}};\r\n";
        assert_eq!(render_java_source(source, &context()).unwrap(), source);
    }

    #[test]
    fn feature_and_version_directives_do_not_parse_java_delimiters() {
        let source = "before\r\n{% if features.touch_display %}\r\nint[][] array = {{1, 2}};\r\n{% if targets.mc_1_19_2 %}\r\nlegacy();\r\n{% else %}\r\nmodern();\r\n{% endif %}\r\n{% endif %}\r\n{% if features.client_manager %}\r\nclient();\r\n{% endif %}\r\nafter\r\n";
        assert_eq!(
            render_java_source(source, &context()).unwrap(),
            "before\r\nint[][] array = {{1, 2}};\r\nlegacy();\r\nafter\r\n"
        );
    }

    #[test]
    fn missing_flag_does_not_silently_render_as_disabled() {
        let source = "{% if features.unregistered %}\nmissing();\n{% endif %}\n";
        assert!(
            render_java_source(source, &context())
                .unwrap_err()
                .to_string()
                .contains("unknown projection condition 'features.unregistered'")
        );
    }

    #[test]
    fn grouped_version_imports_render_for_each_declared_alternative() {
        let source = "import common.Type;\r\n{% case minecraft_version %}\r\n{% when \"1.19.2\", \"1.19.4\", \"1.20\", \"1.20.1\" %}\r\nimport net.minecraftforge.items.IItemHandler;\r\n{% else %}\r\nimport net.neoforged.neoforge.items.IItemHandler;\r\n{% endcase %}\r\npublic class Example {}";
        for version in ["1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "26.1.2"] {
            let mut context = context();
            context.minecraft_version = version.to_owned();
            let namespace = if matches!(version, "1.19.2" | "1.19.4" | "1.20" | "1.20.1") {
                "net.minecraftforge"
            } else {
                "net.neoforged.neoforge"
            };
            let expected = format!(
                "import common.Type;\r\nimport {namespace}.items.IItemHandler;\r\npublic class Example {{}}"
            );
            let rendered = render_java_source(source, &context).unwrap();
            assert_eq!(rendered, expected, "wrong version branch for {version}");
            assert_eq!(render_java_source(source, &context).unwrap(), rendered);
        }
    }

    #[test]
    fn case_and_feature_blocks_nest_without_interpreting_java_chunks() {
        let source = "{% if features.touch_display %}\n{% case minecraft_version %}\n{% when '1.19.2' or '1.19.4' %}\n{% if features.client_manager %}\nclient();\n{% else %}\nint[][] values = {{1, 2}};\nString literal = \"{% endcase %}\";\n\\{% when 'literal' %}\n{% endif %}\n{% case preset %}\n{% when 'released-4.34.0' %}\nreleased();\n{% else %}\ndev();\n{% endcase %}\n{% else %}\nmodern();\n{% endcase %}\n{% endif %}\n";
        assert_eq!(
            render_java_source(source, &context()).unwrap(),
            "int[][] values = {{1, 2}};\nString literal = \"{% endcase %}\";\n{% when 'literal' %}\nreleased();\n"
        );
    }

    #[test]
    fn unknown_condition_in_unselected_case_still_fails_with_source_line() {
        let source = "{% case minecraft_version %}\n{% when '26.1.2' %}\n{% if features.typo %}\nnever();\n{% endif %}\n{% endcase %}\n";
        assert!(
            render_java_source(source, &context())
                .unwrap_err()
                .to_string()
                .contains("line 3: unknown projection condition 'features.typo'")
        );
    }

    #[test]
    fn case_without_matching_alternative_emits_no_branch() {
        let source = "before\n{% case minecraft_version %}\n{% when '26.1.2' %}\nnewer();\n{% endcase %}\nafter\n";
        assert_eq!(
            render_java_source(source, &context()).unwrap(),
            "before\nafter\n"
        );
    }

    #[test]
    fn environment_and_projection_identity_are_explicit_string_selectors() {
        let source = "{% case environment %}\n{% when 'release' %}\n{% case projection_key %}\n{% when 'sfm-4.34.0/mc-1.19.2' %}\nreleased();\n{% else %}\nother_release();\n{% endcase %}\n{% when 'dev' %}\ndev();\n{% endcase %}\n";
        assert_eq!(
            render_java_source(source, &context()).unwrap(),
            "released();\n"
        );
        let mut development = context();
        development.environment = "dev".to_owned();
        development.projection_key = "sfm-dev/mc-1.19.2".to_owned();
        assert_eq!(
            render_java_source(source, &development).unwrap(),
            "dev();\n"
        );
    }

    #[test]
    fn cases_select_the_first_matching_reflected_value() {
        for selector in ["mod_version", "projection.mod_version"] {
            let source = format!(
                "{{% case {selector} %}}\n{{% when '4.34.0' %}}\n@@sfm.projection.mod_version@@\n{{% when '4.34.0' %}}\nsecond\n{{% else %}}\nother\n{{% endcase %}}\n"
            );
            assert_eq!(render_java_source(&source, &context()).unwrap(), "4.34.0\n");
        }
    }

    #[test]
    fn case_selectors_require_present_string_metadata_even_in_inactive_branches() {
        let mut context = context();
        context.mod_version = None;
        for selector in ["missing", "features.client_manager", "mod_version"] {
            let source = format!(
                "{{% if features.client_manager %}}\n{{% case {selector} %}}\n{{% when 'release' %}}\nrelease();\n{{% endcase %}}\n{{% endif %}}\n"
            );
            let error = render_java_source(&source, &context)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(&format!(
                    "line 2: projection case selector '{selector}' is absent or not a string"
                )),
                "{error}"
            );
        }
    }
}
