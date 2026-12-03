use super::SymbolIndexArgs;
use super::SymbolIndexCommand;
use super::index_commands::render_refresh_command;
use crate::cli::InvocationHomes;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_projection::core_catalog::write_project_catalog_fixture;
use std::fs;

#[test]
fn index_paths_resolve_against_the_supplied_invocation_directory() -> eyre::Result<()> {
    let invocation = tempfile::tempdir()?;
    let app_home = AppHome(invocation.path().join("unused-app-home"));
    for operation in ["show", "refresh"] {
        let mut arguments = vec![
            "--cache-root",
            "managed cache",
            operation,
            "--project-root",
            "selected projection",
        ];
        if operation == "refresh" {
            arguments.extend(["--java-home", "exact jdk"]);
        }
        let mut parsed = figue::from_slice::<SymbolIndexArgs>(&arguments)
            .into_result()?
            .get_silent();
        parsed.resolve_paths_in(invocation.path(), &app_home)?;
        assert_eq!(
            parsed.cache_root,
            Some(invocation.path().join("managed cache"))
        );
        let project_root = match parsed.command {
            SymbolIndexCommand::Refresh(refresh) => {
                assert_eq!(refresh.java_home, Some(invocation.path().join("exact jdk")));
                refresh.project_root
            }
            SymbolIndexCommand::Show(show) => show.project_root,
        };
        assert_eq!(
            project_root,
            Some(invocation.path().join("selected projection"))
        );
    }
    Ok(())
}

#[test]
fn index_commands_resolve_projection_and_render_project_refresh() -> eyre::Result<()> {
    let invocation = tempfile::tempdir()?;
    let app_home = AppHome(invocation.path().join("unused-app-home"));
    let projection = "sfm-4.35.0/mc-1.19.2";
    let project_root =
        write_project_catalog_fixture(&invocation.path().join("checkout"), projection, "1.19.2")?;
    let expected_root = fs::canonicalize(project_root)?;
    for operation in ["show", "refresh"] {
        let mut parsed = figue::from_slice::<SymbolIndexArgs>(&[
            "--cache-root",
            "managed cache",
            operation,
            "--projection",
            projection,
            "--repo-root",
            "checkout",
        ])
        .into_result()?
        .get_silent();
        parsed.resolve_paths_in(invocation.path(), &app_home)?;
        let (branch, project_root) = match &parsed.command {
            SymbolIndexCommand::Refresh(args) => (&args.branch, &args.project_root),
            SymbolIndexCommand::Show(args) => (&args.branch, &args.project_root),
        };
        assert!(branch.is_none());
        assert_eq!(project_root.as_deref(), Some(expected_root.as_path()));

        let command = render_refresh_command(
            &BranchSelector(format!("project:{projection}")),
            project_root.as_deref(),
            parsed.cache_root.as_deref(),
        )?;
        assert!(command.contains("--project-root"));
        assert!(command.contains("mc-1.19.2"));
        assert!(command.contains("--cache-root"));
        assert!(command.contains("managed cache"));
        assert!(!command.contains("--branch"));
        assert!(!command.contains("--projection"));
    }
    Ok(())
}

#[test]
fn index_commands_require_one_workspace_selector() -> eyre::Result<()> {
    let invocation = tempfile::tempdir()?;
    let app_home = AppHome(invocation.path().join("unused-app-home"));
    let ambiguous_message =
        "symbol index requires exactly one of --branch, --project-root, or --projection";
    for operation in ["show", "refresh"] {
        for (selectors, expected) in [
            ([].as_slice(), ambiguous_message),
            (
                ["--branch", "1.19.2", "--projection", "example"].as_slice(),
                ambiguous_message,
            ),
            (
                ["--project-root", "root", "--projection", "example"].as_slice(),
                ambiguous_message,
            ),
            (
                ["--repo-root", "checkout", "--project-root", "root"].as_slice(),
                "--repo-root requires --projection",
            ),
        ] {
            let mut arguments = vec![operation];
            arguments.extend_from_slice(selectors);
            let mut parsed = figue::from_slice::<SymbolIndexArgs>(&arguments)
                .into_result()?
                .get_silent();
            let error = parsed
                .resolve_paths_in(invocation.path(), &app_home)
                .unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
    }
    Ok(())
}

#[test]
fn relative_index_cache_preserves_guarded_ownership_admission() -> eyre::Result<()> {
    let invocation = tempfile::tempdir()?;
    write_project_catalog_fixture(invocation.path(), "fixture", "1.19.2")?;
    let cache = invocation.path().join("unowned cache");
    fs::create_dir(&cache)?;
    let sentinel = cache.join("existing-input");
    fs::write(&sentinel, b"preserve me")?;
    let parsed = figue::from_slice::<SymbolIndexArgs>(&[
        "--cache-root",
        "unowned cache",
        "show",
        "--project-root",
        "platform/minecraft/projections/fixture",
    ])
    .into_result()?
    .get_silent();
    let error = parsed
        .invoke_in(
            &CancellationToken::new(),
            invocation.path(),
            &InvocationHomes::new(
                AppHome(invocation.path().join("app-home")),
                Ok(CacheHome(invocation.path().join("cache-home"))),
            ),
        )
        .err()
        .ok_or_else(|| eyre::eyre!("unowned index cache was accepted"))?;
    assert!(
        error.to_string().contains("no valid tool-owned marker"),
        "{error:#}"
    );
    assert_eq!(fs::read(&sentinel)?, b"preserve me");
    assert_eq!(fs::read_dir(&cache)?.count(), 1);
    Ok(())
}
