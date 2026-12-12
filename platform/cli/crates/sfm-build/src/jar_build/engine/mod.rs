mod artifact_audit;
#[cfg(test)]
#[path = "authenticated_library_cache_tests.rs"]
mod authenticated_library_batch_cache_tests;
#[cfg(test)]
#[path = "authenticated_library_batch_tests.rs"]
mod authenticated_library_batch_integration_tests;
mod catalog_release;
mod compare;
mod compile;
#[path = "../consumed_maven_pom.rs"]
mod consumed_maven_pom;
#[path = "../dependency_deobf_producer.rs"]
mod dependency_deobf_producer;
#[cfg(test)]
#[path = "../dependency_deobf_producer_tests.rs"]
mod dependency_deobf_producer_tests;
#[cfg(windows)]
#[path = "../dependency_remap_cache.rs"]
mod dependency_remap_cache;
#[cfg(test)]
#[path = "../dependency_remap_mapping_tests.rs"]
mod dependency_remap_mapping_tests;
mod diagnostics;
mod download_retry_attempts;
#[path = "../engine_execute/mod.rs"]
mod engine_execute;
#[path = "../engine_mappings_compare_artifacts/mod.rs"]
mod engine_mappings_compare_artifacts;
#[path = "../engine_plan/mod.rs"]
mod engine_plan;
#[path = "../engine_run/mod.rs"]
mod engine_run;
#[path = "../engine_sources/mod.rs"]
mod engine_sources;
#[cfg(windows)]
#[path = "../forge_cache_migration.rs"]
mod forge_cache_migration;
#[cfg(windows)]
#[path = "../forge_preparation_cache.rs"]
mod forge_preparation_cache;
#[path = "../fresh_jar_output.rs"]
mod fresh_jar_output;
mod jar;
#[path = "../junit_fixture.rs"]
mod junit_fixture;
#[path = "../junit_inputs.rs"]
pub mod junit_inputs;
#[path = "../junit_logging.rs"]
mod junit_logging;
#[path = "../junit_runner_compile.rs"]
mod junit_runner_compile;
#[cfg(target_os = "linux")]
#[path = "../linux_forge_cache.rs"]
mod linux_forge_cache;
#[path = "../maven_metadata_catalog.rs"]
mod maven_metadata_catalog;
#[path = "../maven_metadata_pin.rs"]
mod maven_metadata_pin;
#[path = "../maven_metadata_trace.rs"]
mod maven_metadata_trace;
#[path = "../maven_pom_dependency.rs"]
mod maven_pom_dependency;
#[path = "../maven_pom_model.rs"]
mod maven_pom_model;
mod model;
#[path = "../native_cache_root.rs"]
mod native_cache_root;
#[path = "../project_compilation_cache.rs"]
mod project_compilation_cache;
#[path = "../project_compile_identity.rs"]
mod project_compile_identity;
mod projection;
#[path = "../resolve/mod.rs"]
mod resolve;
#[path = "../source_build_checkout.rs"]
mod source_build_checkout;
#[path = "../source_build_output.rs"]
mod source_build_output;
mod targets;
mod test_maven_metadata;
#[cfg(test)]
mod test_maven_metadata_tests;
#[cfg(test)]
mod tests;
#[path = "../xml_node.rs"]
mod xml_node;

#[cfg(test)]
use self::resolve::Resolver;
use self::resolve::maven_cache_path_for;
#[cfg(test)]
use super::ArtifactAuditOptions;
use super::ArtifactId;
use super::ArtifactPurpose;
#[cfg(test)]
use super::BuildMode;
#[cfg(test)]
use super::RunKind;
#[cfg(test)]
use super::RunTestOptions;
use super::authenticated_minecraft_inputs;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
#[cfg(test)]
use crate::paths::CacheHomeRequired;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
pub(super) use artifact_audit::ArtifactAuditIssueKind;
pub(super) use artifact_audit::ArtifactAuditReport;
pub(super) use artifact_audit::ArtifactAuditSeverity;
pub(super) use artifact_audit::TargetArtifactAuditReport;
#[cfg(test)]
use artifact_audit::audit_artifact_lockfile;
#[cfg(test)]
use artifact_audit::audit_artifacts_for_target;
pub(crate) use artifact_audit::invoke_artifact_audit;
use artifact_audit::resolve_locked_artifact_path;
use artifact_audit::validate_locked_artifact_content;
use catalog_release::checked_catalog_release_packaging_policy;
pub(crate) use catalog_release::expand_catalog_release_metadata;
use catalog_release::native_packaging_properties;
use catalog_release::project_manifest_implementation_title;
use catalog_release::publish_catalog_release_receipt;
use catalog_release::stage_synthesized_antlr_grammar_resources;
pub(crate) use catalog_release::verify_catalog_release_main_class;
use catalog_release::verify_existing_catalog_release_jar;
use compare::ComparePaths;
use compare::TargetJarCompareReport;
pub(crate) use compare::invoke_compare;
pub use compare::release_jar_comparison_json;
use compile::BuildProjectIdentity;
pub use compile::DevelopmentBuildReport;
use compile::NEOFORM_RUNTIME_COORDINATE;
pub use compile::NamedCompileOptions;
pub use compile::NamedPinnedSdk;
use compile::NativePlanningOptions;
use compile::PROJECT_COMPILE_ANNOTATION_COORDINATES;
pub use compile::SdkAvailability;
pub use compile::SelectedSourceCache;
#[cfg(windows)]
use compile::acquire_authenticated_child;
use compile::acquire_authenticated_child_bytes;
use compile::acquire_named_frozen_download;
#[cfg(all(test, windows))]
use compile::acquire_named_frozen_download_verified;
#[cfg(windows)]
pub use compile::audit_managed_remaps;
pub(crate) use compile::catalog_native_cache_path;
#[cfg(windows)]
pub use compile::check_named_forge_cache;
use compile::download_compile_child;
use compile::ensure_projection_client_plan;
use compile::execute_named_neoform_compile;
pub use compile::invoke_development_project;
use compile::java_plan_from_resolution;
use compile::named_sdk_identity;
pub use compile::preflight_named_cache_root;
#[cfg(test)]
use compile::prepare_catalog_identity;
use compile::read_named_authenticated_file;
use compile::require_named_regular_file;
use compile::resolve_catalog_minecraft_plan;
use compile::resolve_checked_java_home;
use compile::resolve_development_minecraft_plan;
pub use compile::resolve_native_cache_path;
pub use compile::select_branch_source_cache_with_home;
pub use compile::select_named_pinned_sdk;
use compile::select_project_compile_grammars;
pub use compile::select_project_source_cache;
pub use compile::select_project_source_cache_with_home;
pub use compile::select_source_cache;
pub(crate) use compile::select_source_cache_with_home;
use compile::verify_named_download_bytes;
#[cfg(windows)]
use compile::verify_named_sdk_identity;
use dependency_deobf_producer::DependencyDeobfProducer;
use diagnostics::ENGINE_TRACE_TARGET;
#[cfg(test)]
use diagnostics::diagnostic_counts_from_log_text;
use download_retry_attempts::DOWNLOAD_RETRY_ATTEMPTS;
use engine_execute::NodeOutputState;
use engine_execute::NodeState;
#[cfg(test)]
use engine_execute::PendingDependencyJar;
#[cfg(test)]
use engine_execute::add_loader_jarjar_entries;
#[cfg(test)]
use engine_execute::build_project_manifest;
use engine_execute::cache_state_matches;
use engine_execute::collect_files_under;
use engine_execute::compile_optional_java_source_set;
use engine_execute::copied_neogradle_dependency_output_path;
use engine_execute::encoded_java_argfile;
use engine_execute::execute_dependency_deobf;
use engine_execute::execute_forge_userdev;
#[cfg(target_os = "linux")]
use engine_execute::execute_forge_userdev_uncached;
use engine_execute::execute_mcp_config_joined;
#[cfg(target_os = "linux")]
use engine_execute::execute_mcp_config_joined_uncached;
use engine_execute::execute_neoform_userdev;
use engine_execute::execute_package_and_reobfuscate;
use engine_execute::execute_project_compile;
use engine_execute::input_fingerprint;
use engine_execute::java_tool_argfile_argument;
use engine_execute::java_tool_argfile_transport;
use engine_execute::java_tool_launch_cwd;
use engine_execute::java_tool_option_host;
use engine_execute::loader_dev_compile_jar;
#[cfg(test)]
use engine_execute::main_compilation_cache_matches;
#[cfg(test)]
use engine_execute::package_cache_matches;
#[cfg(any(test, target_os = "linux"))]
use engine_execute::parse_unique_srg_member_mappings;
#[cfg(test)]
use engine_execute::project_java_cache_reuse_allowed;
#[cfg(test)]
use engine_execute::read_unique_srg_member_mappings;
use engine_execute::remapped_dependency_output_path;
#[cfg(test)]
use engine_execute::required_main_class_output;
use engine_execute::requires_forge_dependency_deobf;
use engine_execute::reset_cache_directory;
use engine_execute::resolved_artifact_hash;
#[cfg(target_os = "linux")]
use engine_execute::rewrite_srg_member_constants_in_jar;
pub(super) use engine_execute::should_package_project_entry;
use engine_execute::specialsource_dependency_output_path;
use engine_execute::stage_optional_resource_source_set;
#[cfg(test)]
use engine_execute::stage_project_resources;
use engine_execute::verified_java_cache_matches;
#[cfg(test)]
use engine_execute::verify_complete_dependency_jar;
use engine_execute::write_cache_state;
use engine_execute::write_java_tool_argument_file;
#[cfg(test)]
use engine_execute::write_package_cache_state;
#[cfg(test)]
use engine_execute::write_project_development_jar;
use engine_execute::write_project_java_cache;
use engine_mappings_compare_artifacts::GuardedArtifactReadLock;
#[cfg(test)]
use engine_mappings_compare_artifacts::VerifiedProducerToolchain;
use engine_mappings_compare_artifacts::acquire_artifact_path_lock_cancellable;
use engine_mappings_compare_artifacts::acquire_artifact_path_read_lock_cancellable;
#[cfg(test)]
use engine_mappings_compare_artifacts::artifact_lock_path;
use engine_mappings_compare_artifacts::artifact_provenance;
use engine_mappings_compare_artifacts::artifact_provenance_path;
#[cfg(test)]
use engine_mappings_compare_artifacts::build_artifact_lockfile;
use engine_mappings_compare_artifacts::canonicalize_lenient;
#[cfg(test)]
use engine_mappings_compare_artifacts::cargo_source_build_target_dir;
use engine_mappings_compare_artifacts::compare_version_text;
#[cfg(test)]
use engine_mappings_compare_artifacts::copy_file_to_path_checked;
use engine_mappings_compare_artifacts::copy_file_to_path_checked_locked;
use engine_mappings_compare_artifacts::download_text_optional;
use engine_mappings_compare_artifacts::download_to_path;
use engine_mappings_compare_artifacts::download_to_path_overwrite_locked;
use engine_mappings_compare_artifacts::download_to_path_overwrite_with_expected_hash;
use engine_mappings_compare_artifacts::existing_file_matches_hash;
use engine_mappings_compare_artifacts::javac_executable;
#[cfg(test)]
use engine_mappings_compare_artifacts::materialize_gradle_wrapper_source_build;
use engine_mappings_compare_artifacts::materialize_source_build;
#[cfg(test)]
use engine_mappings_compare_artifacts::normalize_manifest_bytes;
use engine_mappings_compare_artifacts::parse_maven_versions;
#[cfg(test)]
use engine_mappings_compare_artifacts::portable_cache_path;
use engine_mappings_compare_artifacts::prepare_existing_artifact_for_reuse;
#[cfg(test)]
use engine_mappings_compare_artifacts::project_current_lockfile_for_audit;
use engine_mappings_compare_artifacts::read_artifact_provenance;
use engine_mappings_compare_artifacts::read_json_file;
#[cfg(test)]
use engine_mappings_compare_artifacts::read_optional_artifact_lockfile;
use engine_mappings_compare_artifacts::read_zip_json_entry;
#[cfg(test)]
use engine_mappings_compare_artifacts::refresh_maintained_lockfile_document;
use engine_mappings_compare_artifacts::remote_exists;
#[cfg(test)]
use engine_mappings_compare_artifacts::replace_artifact_file;
use engine_mappings_compare_artifacts::required_property;
#[cfg(test)]
use engine_mappings_compare_artifacts::resolve_compare_paths;
#[cfg(test)]
use engine_mappings_compare_artifacts::run_verified_gradle_source_build;
#[cfg(test)]
use engine_mappings_compare_artifacts::rust_output_jar_path;
#[cfg(test)]
use engine_mappings_compare_artifacts::source_build_provenance;
use engine_mappings_compare_artifacts::source_git_provenance;
use engine_mappings_compare_artifacts::write_artifact_lockfile_with_extra_cache_paths;
use engine_mappings_compare_artifacts::write_artifact_provenance;
#[cfg(test)]
use engine_mappings_compare_artifacts::write_compare_reports;
use engine_mappings_compare_artifacts::write_runtime_mcp_csv_mappings;
use engine_mappings_compare_artifacts::write_srg_to_named_mapping_file;
#[cfg(test)]
use engine_mappings_compare_artifacts::write_unique_temp_file;
use engine_plan::ParsedDependency;
#[cfg(test)]
use engine_plan::add_project_tool_coordinates;
#[cfg(test)]
use engine_plan::add_transitive_runtime_dependency_plans;
#[cfg(test)]
use engine_plan::artifact_portability_audit;
use engine_plan::common_toolchain_cache_dir;
#[cfg(windows)]
use engine_plan::core_coordinates;
#[cfg(test)]
use engine_plan::create_plan_for_project;
#[cfg(any(windows, target_os = "linux"))]
pub(super) use engine_plan::development_nfrt_dependency_rows;
#[cfg(test)]
use engine_plan::enforce_portable_artifacts;
#[cfg(test)]
use engine_plan::parchment_coordinate;
#[cfg(test)]
use engine_plan::project_v3_artifact_lockfile;
use engine_plan::project_v3_dependencies;
#[cfg(windows)]
use engine_plan::read_forge_userdev;
#[cfg(windows)]
use engine_plan::read_mcp_config;
#[cfg(any(windows, test))]
use engine_plan::resolve_loader_toolchain;
#[cfg(windows)]
use engine_plan::resolve_mapping_settings;
#[cfg(any(windows, test))]
use engine_plan::should_plan_project_dependency;
use engine_run::CancellableOutput;
use engine_run::ExecutionContext;
#[cfg(test)]
use engine_run::ForgeBuildHolds;
pub(crate) use engine_run::GamePuppetPreviewCamera;
pub use engine_run::GamePuppetPreviewCaptureProfile;
pub use engine_run::GamePuppetPreviewManifest;
pub(crate) use engine_run::GamePuppetPreviewManifestArtifact;
pub use engine_run::GamePuppetPreviewManifestCapture;
pub(crate) use engine_run::GamePuppetPreviewManifestTerminalArtifact;
pub(crate) use engine_run::GamePuppetPreviewSourceIdentity;
pub use engine_run::GamePuppetPreviewVariantObservation;
pub(crate) use engine_run::GamePuppetPreviewViewport;
pub use engine_run::GamePuppetPreviewViewportCrop;
#[cfg(test)]
use engine_run::apply_client_automation_timing_properties;
#[cfg(test)]
use engine_run::apply_client_projection_key_property;
#[cfg(test)]
use engine_run::apply_client_title_screen_property;
#[cfg(test)]
use engine_run::apply_game_puppet_filter_property;
#[cfg(test)]
use engine_run::apply_game_puppet_game_test_property;
#[cfg(test)]
use engine_run::apply_game_test_filter_property;
#[cfg(test)]
use engine_run::build_junit_runtime_classpath;
#[cfg(all(test, windows))]
use engine_run::cache_path_in_launch_value;
#[cfg(test)]
use engine_run::capture_mutable_launch_input;
#[cfg(test)]
use engine_run::clean_gametest_server_world;
#[cfg(test)]
use engine_run::dependency_selected_for_run;
#[cfg(test)]
use engine_run::extract_client_puppet_failure;
#[cfg(test)]
use engine_run::extract_client_puppet_pass_count;
#[cfg(test)]
use engine_run::extract_failed_gametest_names;
#[cfg(test)]
use engine_run::extract_sfm_game_test_names;
#[cfg(test)]
use engine_run::game_puppet_preview_source_identity;
#[cfg(test)]
use engine_run::is_api_classifier;
pub use engine_run::junit_summary_from_log;
#[cfg(test)]
use engine_run::launch_authority_matches;
#[cfg(test)]
use engine_run::neogradle_has_mod_descriptor;
#[cfg(test)]
use engine_run::partition_game_test_candidates;
pub use engine_run::png_dimensions;
#[cfg(test)]
use engine_run::prepare_client_automation_options;
#[cfg(test)]
use engine_run::prepare_gametest_loader_config;
#[cfg(test)]
use engine_run::preview_program_args;
#[cfg(test)]
use engine_run::preview_runtime_owns_capture_options;
#[cfg(test)]
use engine_run::publish_owned_preview_console;
#[cfg(test)]
use engine_run::read_owned_game_test_bisect_log;
#[cfg(test)]
use engine_run::release_launch_preparation_lock;
#[cfg(test)]
use engine_run::replace_launch_path;
#[cfg(test)]
use engine_run::rewrite_captured_launch_value;
#[cfg(all(test, windows))]
use engine_run::rewrite_owned_launch_values;
#[cfg(test)]
use engine_run::rewrite_owned_launch_values_with_shared_roots;
#[cfg(test)]
use engine_run::run_dependency_configurations;
use engine_run::run_launch_policy;
use engine_run::run_launch_state;
use engine_run::run_launch_state::RunLaunchState;
#[cfg(test)]
use engine_run::run_max_launch_attempts;
#[cfg(test)]
use engine_run::set_minecraft_option;
pub(super) use engine_run::should_include_plain_run_dependencies;
pub(super) use engine_run::should_include_project_run_dependencies;
#[cfg(test)]
use engine_run::trace_subprocess_line;
#[cfg(test)]
use engine_run::validate_game_puppet_completion;
#[cfg(test)]
use engine_run::write_junit_runner_argfile;
use engine_sources::MojangClassMapping;
use engine_sources::apply_mcp_joined_patches;
use engine_sources::atomic_write_file_in_parent;
use engine_sources::collect_jars;
#[cfg(test)]
use engine_sources::collect_java_sources_under;
use engine_sources::collect_project_java_sources;
use engine_sources::collect_source_set_java_sources;
use engine_sources::compilation_argfile_fingerprint_path;
use engine_sources::copy_filtered_jar;
use engine_sources::dedup_paths_preserve_order;
use engine_sources::escape_argfile_arg;
use engine_sources::extract_zip_entry_to_path;
use engine_sources::inject_mcp_sources;
#[cfg(target_os = "linux")]
use engine_sources::is_signature_file;
use engine_sources::join_classpath;
use engine_sources::merge_zip_archives;
#[cfg(test)]
use engine_sources::minecraft_library_jars_from_version_json;
use engine_sources::neoforge_requires_split_runtime;
use engine_sources::no_ap_javac_arguments;
use engine_sources::project_main_java_source_roots;
use engine_sources::read_main_class;
#[cfg(test)]
use engine_sources::read_source_excludes;
use engine_sources::read_tsrg_original_classes;
use engine_sources::read_u16;
use engine_sources::resolve_antlr_classpath;
use engine_sources::resolve_current_minecraft_libraries;
use engine_sources::resolve_forge_userdev_libraries;
use engine_sources::resolve_forge_userdev_test_libraries;
use engine_sources::resolve_project_compile_classpath;
use engine_sources::run_antlr;
use engine_sources::safe_path_segment;
#[cfg(test)]
use engine_sources::should_keep_split_minecraft_runtime_entry;
use engine_sources::source_exclusion_fingerprint_path;
use engine_sources::source_set_java_source_roots;
use engine_sources::write_client_extra_jar;
use engine_sources::write_compilation_arguments;
use engine_sources::write_javac_argfile;
use engine_sources::write_javac_no_ap_argfile;
use engine_sources::write_minecraft_libraries_cfg;
use engine_sources::write_run_forge_dev_jar;
use engine_sources::write_run_neoforge_dev_jar;
use engine_sources::write_run_neoforge_minecraft_dev_jar;
use engine_sources::zip_entry_has_extension;
#[cfg(windows)]
pub use forge_cache_migration::migrate_forge_cache;
#[cfg(windows)]
pub use forge_preparation_cache::audit_forge_cache;
#[cfg(windows)]
pub use forge_preparation_cache::invalidate_forge_cache;
use jar::NAMED_JAR_MAIN;
use jar::NAMED_JAR_MAX_ARGFILE_BYTES;
use jar::NAMED_JAR_MAX_CLASSPATH;
use jar::NAMED_JAR_MAX_HELD_BYTES;
use jar::NAMED_JAR_TOOL_COORDINATE;
use jar::NAMED_JAR_TOOL_HASH;
use jar::NamedPackageAdmission;
use jar::NamedPackageDiagnosticFile;
use jar::NamedPackageHeldFile;
use jar::NamedPackageLaunchReceipt;
pub(crate) use jar::NamedSourceOrigin;
pub use jar::NamedSourceOutputReport;
#[cfg(any(not(target_os = "linux"), target_os = "linux"))]
#[cfg(target_os = "linux")]
use jar::OwnedDependencyRemapOutput;
use jar::ProjectPackageInputPaths;
use jar::RetainedSpecialSourceScratch;
use jar::ReviewedSpecialSourceFile;
#[cfg(test)]
use jar::SPECIALSOURCE_LAUNCH_CWD_LIMIT;
use jar::SPECIALSOURCE_REVIEWED_COORDINATE;
use jar::SPECIALSOURCE_REVIEWED_MAIN;
#[cfg(target_os = "linux")]
use jar::SpecialSourceOutput;
use jar::capture_named_mixin_hash;
use jar::capture_named_package_hash;
use jar::copy_named_neoform_package;
use jar::create_specialsource_diagnostic_directory;
use jar::existing_named_candidate;
use jar::insert_named_jar_pin;
pub use jar::invoke_named_source_outputs;
use jar::named_package_cache_reuse_allowed;
use jar::named_package_previous_output_removal_allowed;
pub use jar::preflight_named_jar_output_name;
pub use jar::preflight_named_source_output_target;
use jar::prepare_fresh_jar_output;
use jar::project_package_input_paths;
use jar::project_package_writer_output;
use jar::refuse_specialsource_jvm_overrides;
use jar::require_named_generated_jar;
use jar::require_named_jar_cache_tree;
use jar::require_named_jar_invocation;
use jar::require_named_jar_output_absent;
use jar::require_named_jar_output_path;
use jar::require_named_jar_path;
use jar::require_named_package_work_tree;
use jar::require_named_package_writer_absent;
#[cfg(test)]
use jar::require_specialsource_normal_absolute_path;
use jar::selected_project_jar_output;
#[cfg(any(test, target_os = "linux"))]
use jar::specialsource_dependency_arguments;
use jar::specialsource_path_utf16_units;
use jar::validate_named_native_build_target;
pub use jar::validate_named_source_output_project;
pub use junit_inputs::JunitAuthority;
#[cfg(target_os = "linux")]
pub(crate) use linux_forge_cache::doctor_linux_forge_cache;
#[cfg(target_os = "linux")]
pub(crate) use linux_forge_cache::invalidate_linux_forge_cache;
use model::ArtifactPlan;
use model::ArtifactPortabilityAudit;
use model::ArtifactPortabilityInput;
use model::ArtifactPortabilityIssue;
use model::ArtifactProvenance;
use model::BuildPlan;
use model::ChangedEntry;
use model::DependencyPlan;
use model::ForgeUserdevConfig;
use model::ForgeUserdevPlan;
use model::GraphNode;
use model::JarCompareReport;
use model::JarJarIdentifier;
use model::JarJarMetadata;
use model::JarJarMetadataEntry;
use model::JarJarVersion;
use model::JavaPlan;
use model::LoaderToolchainKind;
use model::LoaderToolchainPlan;
use model::ManifestCompare;
use model::MavenCoordinate;
use model::McpConfigJson;
use model::McpConfigPlan;
use model::McpPatchData;
use model::MinecraftAssetIndex;
use model::MinecraftAssetIndexJson;
use model::MinecraftAssetObject;
pub(super) use model::MinecraftPlan;
use model::MinecraftVersionJson;
use model::MojangVersionManifest;
use model::NodeStatus;
use model::NormalizedJar;
use model::StringList;
use model::VERSION_MANIFEST_URL;
use model::frozen_asset_index_name;
#[cfg(test)]
use model::frozen_version_metadata_path;
#[cfg(test)]
pub(super) use model::original_minecraft_library_paths;
pub use projection::CompiledProjection;
use projection::NamedSdkLaunchSpelling;
pub use projection::PreparedProjection;
pub use projection::ProjectionOperation;
#[cfg(test)]
use projection::execute_prepared_projection_operation;
pub(crate) use projection::invoke_catalog_platform_source_output;
pub(crate) use projection::invoke_project_source_catalog;
pub(crate) use projection::invoke_source_catalog;
pub(crate) use projection::invoke_source_outputs;
use projection::refuse_named_sdk_jvm_overrides;
#[cfg(test)]
use sfm_core::source_excludes::is_excluded_java_source as is_excluded_source;
pub(crate) use sfm_lockfile::ArtifactLockEntry;
pub(crate) use sfm_lockfile::ArtifactLockfile;
pub(crate) use sfm_lockfile::ArtifactSource;
pub(crate) use sfm_lockfile::DependencyLockEntry;
pub(crate) use sfm_lockfile::DependencySource;
pub(crate) use sfm_lockfile::Repository;
pub use sfm_lockfile::SourceBuildProvenance;
pub(crate) use sfm_lockfile::SourceBuildSystem;
pub use sfm_lockfile::SourceGitProvenance;
pub(crate) use sfm_lockfile::WeakArtifactValidation;
use source_build_checkout::SourceBuildCheckout;
#[cfg(test)]
use targets::acquire_build_cache_lock;
use targets::build_cache_lock_path;
#[cfg(test)]
use targets::execute_prepared_run_target;
#[cfg(test)]
use targets::execute_targets;
#[cfg(test)]
use targets::execute_targets_parallel;
#[cfg(test)]
use targets::execute_targets_parallel_with_cancellation;
pub(crate) use targets::invoke_build;
pub(crate) use targets::invoke_run;
pub(crate) use targets::invoke_run_test;
use targets::releases_build_cache_lock_before_launch;
pub use test_maven_metadata::snapshot_test_maven_metadata;
