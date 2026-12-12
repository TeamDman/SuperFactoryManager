use super::super::build_execution::execution_context::ExecutionContext;
use crate::artifact_lock::ArtifactLock;
use crate::file_identity;
use crate::jar_build::RunKind;
use crate::jar_build::build_snapshot_receipt::checked_descendant;
use crate::jar_build::build_snapshot_receipt::ensure_owned_directory;
use crate::jar_build::build_snapshot_receipt::same_path_spelling;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::build_cache_lock_path;
use crate::jar_build::engine::releases_build_cache_lock_before_launch;
use crate::source_projection;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Read;
use std::io::Seek as _;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

// Launch-only inputs live beside the session, never in mutable compile staging.
pub(super) fn retain_launch_preparation_lock(
    context: &ExecutionContext<'_>,
    lock: &mut Option<ArtifactLock>,
) -> eyre::Result<()> {
    let path = build_cache_lock_path(context.plan);
    if let Some(held) = lock {
        eyre::ensure!(
            held.path() == path,
            "launch preparation holds the wrong producer lock"
        );
    } else {
        *lock = Some(ArtifactLock::acquire_with_cancellation(
            path,
            "prepare immutable runtime inputs",
            context.cancellation_token.clone(),
        )?);
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn release_launch_preparation_lock(
    kind: RunKind,
    lock: &mut Option<ArtifactLock>,
) {
    if releases_build_cache_lock_before_launch(kind) {
        drop(lock.take());
        tracing::info!(target: ENGINE_TRACE_TARGET,
            kind = kind.command_name(),
            "released producer lock after capturing owned launch inputs"
        );
    }
}

fn checked_launch_input(path: &Path) -> eyre::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("launch input has no parent"))?;
    source_projection::checked_path::checked_directory(parent)?;
    let metadata = fs::symlink_metadata(path)?;
    eyre::ensure!(
        !source_projection::checked_path::is_reparse(&metadata)
            && (metadata.is_dir() || metadata.is_file()),
        "launch input is a link or nonregular path"
    );
    Ok(dunce::canonicalize(path)?)
}

pub(in crate::jar_build::engine) fn capture_mutable_launch_input(
    context: &ExecutionContext<'_>,
    session: &Path,
    source: &Path,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    force: bool,
    budget: &mut (usize, u64),
) -> eyre::Result<PathBuf> {
    context.bail_if_cancelled()?;
    context.assert_allowed_input(source)?;
    let source = checked_launch_input(source)?;
    let cache = dunce::canonicalize(&context.plan.cache_dir)?;
    if !force && checked_descendant(&cache, &source).is_err() {
        let pinned_file_roots = [
            &context.plan.maven_cache_dir,
            &context.plan.minecraft_libraries_dir,
            &context.plan.minecraft_version_cache_dir,
        ];
        let shared_data_root = context
            .plan
            .derived_cache_root
            .as_deref()
            .or_else(|| context.plan.common_cache_dir.parent());
        let mut shared_runtime_roots = vec![
            context.plan.common_cache_dir.join("forge-runtime"),
            context.plan.common_cache_dir.join("neoforge-runtime"),
            context.plan.common_cache_dir.join("local-dependencies-v1"),
            context
                .plan
                .common_cache_dir
                .join("local-dependencies-binary-v1"),
        ];
        if let Some(root) = shared_data_root {
            shared_runtime_roots.push(root.join("forge-preparation-v1"));
            shared_runtime_roots.push(root.join("nfrt"));
            shared_runtime_roots.push(root.join("local-dependencies-v1"));
            shared_runtime_roots.push(root.join("local-dependencies-binary-v1"));
        }
        let shared = (source.is_file()
            && pinned_file_roots.iter().any(|root| {
                dunce::canonicalize(root)
                    .is_ok_and(|root| checked_descendant(&root, &source).is_ok())
            }))
            || ((source.is_file() || source.is_dir())
                && shared_runtime_roots.iter().any(|root| {
                    dunce::canonicalize(root)
                        .is_ok_and(|root| checked_descendant(&root, &source).is_ok())
                }));
        eyre::ensure!(
            shared,
            "launch input outside owned staging or pinned artifact caches: {}",
            source.display()
        );
        return Ok(source);
    }
    eyre::ensure!(
        !same_path_spelling(&source, &cache),
        "cannot capture the entire producer cache as a launch input"
    );
    if let Some(existing) = captured.get(&source) {
        return Ok(existing.clone());
    }
    eyre::ensure!(captured.len() < 4096, "launch input count exceeds limit");
    let name = source
        .file_name()
        .ok_or_else(|| eyre::eyre!("launch input has no filename"))?;
    let owner = session
        .join("launch-inputs")
        .join(captured.len().to_string());
    ensure_owned_directory(session, &owner)?;
    let target = owner.join(name);
    if source.is_dir() {
        capture_launch_directory(context, session, &source, &target, budget)?;
    } else {
        copy_launch_file(context, &source, &target, budget)?;
    }
    captured.insert(source, target.clone());
    Ok(target)
}

fn capture_launch_directory(
    context: &ExecutionContext<'_>,
    session: &Path,
    source: &Path,
    target: &Path,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    ensure_owned_directory(session, target)?;
    let mut entries = 0;
    for entry in walkdir::WalkDir::new(source)
        .min_depth(1)
        .max_depth(129)
        .follow_links(false)
    {
        context.bail_if_cancelled()?;
        let entry = entry?;
        entries += 1;
        eyre::ensure!(
            entries <= 100_000 && entry.depth() <= 128,
            "launch directory exceeds entry/depth limit"
        );
        let input = checked_launch_input(entry.path())?;
        let relative = checked_descendant(source, &input)
            .wrap_err("launch directory entry escaped its owner")?;
        let output = target.join(relative);
        if input.is_dir() {
            budget.0 += 1;
            eyre::ensure!(budget.0 <= 100_000, "launch entry count exceeds limit");
            ensure_owned_directory(session, &output)?;
        } else {
            let parent = output
                .parent()
                .ok_or_else(|| eyre::eyre!("launch output has no parent"))?;
            ensure_owned_directory(session, parent)?;
            copy_launch_file(context, &input, &output, budget)?;
        }
    }
    Ok(())
}

fn open_launch_input(source: &Path) -> eyre::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(0x0020_0000);
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000);
    };
    let file = options.open(source)?;
    let metadata = file.metadata()?;
    eyre::ensure!(
        metadata.is_file() && !source_projection::checked_path::is_reparse(&metadata),
        "launch input is not a regular non-reparse file"
    );
    Ok(file)
}

fn copy_launch_file(
    context: &ExecutionContext<'_>,
    source: &Path,
    target: &Path,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    let mut input = open_launch_input(source)?;
    let before = input.metadata()?;
    let identity = file_identity::file_identity(&input)?;
    eyre::ensure!(
        before.len() <= 1024 * 1024 * 1024,
        "launch file exceeds byte limit"
    );
    budget.0 += 1;
    budget.1 = budget
        .1
        .checked_add(before.len())
        .ok_or_else(|| eyre::eyre!("launch byte count overflow"))?;
    eyre::ensure!(
        budget.0 <= 100_000 && budget.1 <= 8 * 1024 * 1024 * 1024,
        "launch inputs exceed file/byte limit"
    );
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        use std::os::unix::fs::PermissionsExt as _;
        options.mode(before.permissions().mode() & 0o777);
    };
    let mut output = options.open(target)?;
    let copied = io::copy(
        &mut Read::by_ref(&mut input).take(before.len() + 1),
        &mut output,
    )?;
    eyre::ensure!(
        copied == before.len(),
        "launch input changed during bounded copy"
    );
    output.flush()?;
    input.rewind()?;
    output.rewind()?;
    compare_launch_copy(context, &mut input, &mut output, before.len())?;
    let after = input.metadata()?;
    eyre::ensure!(
        before.len() == after.len() && before.modified()? == after.modified()?,
        "launch input changed during capture"
    );
    eyre::ensure!(
        file_identity::file_identity(&open_launch_input(&checked_launch_input(source)?)?)?
            == identity,
        "launch input path was replaced during capture"
    );
    Ok(())
}

fn compare_launch_copy(
    context: &ExecutionContext<'_>,
    input: &mut File,
    output: &mut File,
    expected: u64,
) -> eyre::Result<()> {
    // Direct bytes verify a final pair; no additional digest is computed for equality.
    let mut first = vec![0_u8; 65_536].into_boxed_slice();
    let mut second = vec![0_u8; 65_536].into_boxed_slice();
    let mut remaining = expected;
    while remaining != 0 {
        context.bail_if_cancelled()?;
        let count = usize::try_from(remaining.min(65_536))?;
        input.read_exact(&mut first[..count])?;
        output.read_exact(&mut second[..count])?;
        eyre::ensure!(
            first[..count] == second[..count],
            "launch input changed while verifying copy"
        );
        remaining -= u64::try_from(count)?;
    }
    eyre::ensure!(
        input.read(&mut first[..1])? == 0 && output.read(&mut second[..1])? == 0,
        "launch input grew during capture"
    );
    Ok(())
}
