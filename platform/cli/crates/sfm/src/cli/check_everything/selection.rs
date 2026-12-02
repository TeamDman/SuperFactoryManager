use super::run_mode::RunMode;
use super::stage::Stage;
use crate::source_projection::projection_definition::ProjectionDefinition;
use crate::source_projection::projection_definitions::ProjectionDefinitions;
use eyre::Result;
use eyre::ensure;
use glob::Pattern;
use std::collections::BTreeMap;

pub(super) fn select_keys(
    catalog: &BTreeMap<String, ProjectionDefinition>,
    selector: &str,
) -> Result<Vec<String>> {
    let pattern = Pattern::new(selector)?;
    let keys = catalog
        .iter()
        .filter(|(key, entry)| {
            pattern.matches(key)
                || key
                    .split_once('/')
                    .is_some_and(|(family, _)| family == selector)
                || (!selector.contains('/')
                    && (pattern.matches(&entry.minecraft_version)
                        || key
                            .rsplit_once("/mc-")
                            .is_some_and(|(_, version)| pattern.matches(version))))
        })
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    ensure!(
        !keys.is_empty(),
        "no catalog projection or Minecraft version matches {selector:?}\n\nAvailable projections:\n{}",
        ProjectionDefinitions::format_available_keys(catalog.keys().map(String::as_str))
    );
    Ok(keys)
}

pub(super) fn selection_pattern(projection: &str, mode: RunMode) -> Result<&str> {
    if projection.is_empty() {
        ensure!(
            mode == RunMode::Matrix,
            "sync and build require an explicit --projection selector"
        );
        Ok("*")
    } else {
        Ok(projection)
    }
}

pub(super) fn selected_stages(values: &[String], mode: RunMode) -> Result<Vec<Stage>> {
    let requested = if values.is_empty() {
        match mode {
            RunMode::Sync => vec!["sync"],
            RunMode::Build => vec!["check", "compile", "jar"],
            RunMode::Matrix => vec!["check", "compile", "jar", "headless"],
        }
    } else {
        values.iter().map(String::as_str).collect()
    };
    let mut stages = Vec::new();
    for stage in [
        Stage::Sync,
        Stage::Check,
        Stage::Compile,
        Stage::Jar,
        Stage::Junit,
        Stage::Headless,
    ] {
        if requested
            .iter()
            .any(|value| Stage::parse(value).ok() == Some(stage))
        {
            stages.push(stage);
        }
    }
    for value in requested {
        Stage::parse(value)?;
    }
    ensure!(
        mode == RunMode::Sync || !stages.contains(&Stage::Sync),
        "use the top-level sync command for source generation"
    );
    ensure!(
        mode != RunMode::Sync || stages == [Stage::Sync],
        "sync performs only guarded source generation"
    );
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::super::run_mode::RunMode;
    use super::super::stage::Stage;
    use super::select_keys;
    use super::selected_stages;
    use super::selection_pattern;
    use crate::mod_version::ModVersion;
    use crate::source_projection::projection_definition::ProjectionDefinition;
    use crate::source_projection::projection_environment::ProjectionEnvironment;
    use glob::Pattern;
    use std::collections::BTreeMap;
    #[test]
    fn selects_project_or_version_patterns() {
        let _type_check: Option<ProjectionDefinition> = None;
        let pattern = Pattern::new("sfm-dev/*").unwrap();
        assert!(pattern.matches("sfm-dev/mc-1.21.1"));
        assert!(!pattern.matches("sfm-4.35.0/mc-1.21.1"));
    }

    #[test]
    fn everyday_commands_require_an_explicit_projection() {
        drop(selection_pattern("", RunMode::Sync).unwrap_err());
        drop(selection_pattern("", RunMode::Build).unwrap_err());
        assert_eq!(selection_pattern("", RunMode::Matrix).unwrap(), "*");
        assert_eq!(selection_pattern("*", RunMode::Build).unwrap(), "*");
    }

    #[test]
    fn stage_selection_is_ordered_and_rejects_unknown() {
        assert_eq!(
            selected_stages(
                &["headless".to_owned(), "check".to_owned()],
                RunMode::Matrix,
            )
            .unwrap(),
            vec![Stage::Check, Stage::Headless]
        );
        assert_eq!(
            selected_stages(&["junit".to_owned()], RunMode::Matrix).unwrap(),
            [Stage::Junit]
        );
        drop(selected_stages(&["graphics".to_owned()], RunMode::Matrix).unwrap_err());
        assert_eq!(
            selected_stages(&[], RunMode::Sync).unwrap(),
            vec![Stage::Sync]
        );
        drop(selected_stages(&["check".to_owned()], RunMode::Sync).unwrap_err());
        drop(selected_stages(&["sync".to_owned()], RunMode::Matrix).unwrap_err());
        assert_eq!(
            selected_stages(&[], RunMode::Build).unwrap(),
            vec![Stage::Check, Stage::Compile, Stage::Jar]
        );
    }

    #[test]
    fn version_selection_uses_checked_catalog_entries() {
        let entries = BTreeMap::from([
            (
                "sfm-dev/mc-1.21.1".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.21.1".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
            (
                "sfm-dev/mc-1.20.4".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.20.4".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
            (
                "sfm-dev/mc-1.21.0".to_owned(),
                ProjectionDefinition {
                    oracle: None,
                    mod_version: ModVersion::parse("4.34.0").unwrap(),
                    minecraft_version: "1.21".to_owned(),
                    environment: ProjectionEnvironment::Dev,
                    features: Vec::new(),
                },
            ),
        ]);
        assert_eq!(
            select_keys(&entries, "1.21.*").unwrap(),
            ["sfm-dev/mc-1.21.0", "sfm-dev/mc-1.21.1"]
        );
        assert_eq!(
            select_keys(&entries, "sfm-dev/mc-1.20.*").unwrap(),
            ["sfm-dev/mc-1.20.4"]
        );
        assert_eq!(
            select_keys(&entries, "1.21.0").unwrap(),
            ["sfm-dev/mc-1.21.0"]
        );
        assert_eq!(select_keys(&entries, "sfm-dev").unwrap().len(), 3);
        let missing = select_keys(&entries, "../*")
            .expect_err("unmatched selector should fail")
            .to_string();
        assert!(missing.contains("Available projections:"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.20.4"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.21.0"), "{missing}");
        assert!(missing.contains("  sfm-dev/mc-1.21.1"), "{missing}");
    }
}
