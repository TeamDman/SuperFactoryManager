mod ambient_git_path_witness;
pub mod artifact_lock;
pub mod branch_targets;
pub mod cancellation;
pub mod colour;
pub mod duration_watchdog;
pub mod file_identity;
mod git_domain_error;
mod git_path;
pub mod git_read;
pub mod github_issue_tracker_url;
pub mod github_username;
pub mod gradle_dot_properties_file_content;
pub mod gradle_inputs;
pub mod gradle_properties_key;
pub mod gradle_properties_value;
pub mod gradle_properties_version_edit;
pub mod java_identifier;
pub mod java_package_name;
pub mod jdk_preferences;
pub mod minecraft_date_version_pair_proxy;
pub mod minecraft_mapping_version;
pub mod minecraft_mapping_version_proxy;
pub mod mod_authors;
pub mod mod_authors_csv_proxy;
pub mod mod_description;
pub mod mod_group_id;
pub mod mod_id;
pub mod mod_issue_tracker;
pub mod mod_name;
pub mod mod_software_license;
pub mod mod_version;
pub mod one_password;
pub mod paths;
pub mod payload_fetcher;
pub mod raw_gradle_properties_document;
pub mod repo_root;
pub mod semver_version_bound;
pub mod semver_version_range;
pub mod sfm_gradle_dot_properties_file_content;
pub mod sfm_mod_authors;
pub mod sfm_mod_description;
pub mod sfm_mod_group_id;
pub mod sfm_mod_id;
pub mod sfm_mod_issue_tracker;
pub mod sfm_mod_name;
pub mod sfm_mod_software_license;
pub mod sfm_mod_version;
pub mod sfm_path;
pub mod sfm_template;
pub mod software_license;
pub mod software_license_declaration;
pub mod source_excludes;
pub mod syntax_highlight;
pub mod terminal_hyperlink;
pub mod terminal_output;
mod working_tree_change;
pub mod worktree;

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    expect(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "Shared fixture assertions are only used by workspace tests."
    )
)]
pub mod git_fixture;
