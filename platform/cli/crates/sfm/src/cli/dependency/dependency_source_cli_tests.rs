use super::*;
use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::dependency::DependencyArgs;
use crate::cli::dependency::DependencyCommand;
use crate::cli::dependency::DependencySourceSelection;
use sfm_build::branch_selector::BranchSelector;

const PROJECTION: &str = "sfm-4.35.0/mc-1.21.1";
const BRANCH: &str = "1.21.1";
const SOURCE_LEAVES: &[&[&str]] = &[
    &["acquire", "--all"],
    &["configure", "minecraft", "--platform-pipeline"],
    &["search", "Block"],
    &["provider", "list"],
    &["cache", "audit"],
    &["cache", "cleanup"],
];

#[test]
fn every_dependency_source_leaf_accepts_each_selection() {
    let valid = [
        (
            &["--branch", BRANCH][..],
            DependencySourceSelection::Branch(BranchSelector(BRANCH.to_owned())),
        ),
        (
            &["--project-root", "catalogued project"][..],
            DependencySourceSelection::ProjectRoot(PathBuf::from("catalogued project")),
        ),
        (
            &["--projection", PROJECTION][..],
            DependencySourceSelection::Projection {
                key: PROJECTION.to_owned(),
                repo_root: None,
            },
        ),
        (
            &["--projection", PROJECTION, "--repo-root", "checkout"][..],
            DependencySourceSelection::Projection {
                key: PROJECTION.to_owned(),
                repo_root: Some(PathBuf::from("checkout")),
            },
        ),
    ];

    for leaf in SOURCE_LEAVES {
        for (flags, expected) in &valid {
            let command = parse_source_command(leaf, flags);
            let actual = command
                .selection_args()
                .selection()
                .expect("valid selection");
            assert_eq!(&actual, expected, "{leaf:?} {flags:?}");
        }
    }
}

#[test]
fn every_dependency_source_leaf_rejects_missing_or_conflicting_selections() {
    let invalid = [
        &[][..],
        &["--branch", BRANCH, "--projection", PROJECTION],
        &["--branch", BRANCH, "--project-root", "project"],
        &["--project-root", "project", "--projection", PROJECTION],
    ];
    let invalid_repo_root = [
        &["--repo-root", "checkout"][..],
        &["--repo-root", "checkout", "--branch", BRANCH],
        &["--repo-root", "checkout", "--project-root", "project"],
    ];
    for leaf in SOURCE_LEAVES {
        for flags in invalid {
            let command = parse_source_command(leaf, flags);
            let error = command
                .selection_args()
                .selection()
                .expect_err("invalid selection");
            assert!(
                error
                    .to_string()
                    .contains("exactly one of --projection, --project-root, or --branch"),
                "{leaf:?} {flags:?}: {error}"
            );
        }
        for flags in invalid_repo_root {
            let command = parse_source_command(leaf, flags);
            let error = command
                .selection_args()
                .selection()
                .expect_err("invalid checkout");
            assert!(
                error
                    .to_string()
                    .contains("--repo-root requires --projection"),
                "{leaf:?} {flags:?}: {error}"
            );
        }
    }
}

fn parse_source_command(leaf: &[&str], flags: &[&str]) -> DependencySourceCommand {
    let mut arguments = vec!["dependency", "source"];
    arguments.extend_from_slice(leaf);
    arguments.extend_from_slice(flags);
    let cli = figue::from_slice::<Cli>(&arguments)
        .into_result()
        .expect("source leaf parses")
        .get_silent();
    let Command::Dependency(DependencyArgs {
        command: DependencyCommand::Source(source),
    }) = cli.command
    else {
        panic!("expected dependency source command");
    };
    source.command
}
