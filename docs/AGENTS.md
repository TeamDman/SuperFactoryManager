# Super Factory Manager (SFM)

The other branches' `AGENTS.md` files point to this one. Do not read those copies.

## Current source workflow

This checkout uses one authored
[`core-liquid-template`](../platform/minecraft/core-liquid-template/) tree and an
explicit [`projections.json`](../platform/minecraft/projections.json) catalog of
30 projections (`sfm-4.34.0/*`, `sfm-4.35.0/*`, and `sfm-dev/*` across 10
Minecraft targets: `1.19.2`, `1.19.4`, `1.20`, `1.20.1`, `1.20.2`, `1.20.3`,
`1.20.4`, `1.21.0`, `1.21.1`, `26.1.2`).

Generated Java and resources belong to a selected projection under
`platform/minecraft/projections/<projection-key>/`. Edit the core templates and
their in-file directives, then synchronize and verify the affected projections.
Do not create or restore a flat `platform/minecraft/src` tree.

- Tracked release projections (`sfm-4.34.0/*`, `sfm-4.35.0/*`) live in Git; keep
  `sfm-4.34.0/*` unchanged and edit `sfm-4.35.0/*` only when intentionally
  targeting that release.
- Development projections (`sfm-dev/*`) are gitignored and rebased onto the
  current release baseline; build new features there first.

### Unified `sfm` CLI

The unified CLI binary is **`sfm`** (the legacy `sfm-propagate-changes` binary
has been retired). If you have configured a default repository root with
`sfm repo-root set <path>`, commands work from any directory without `--repo-root`
(precedence: explicit `--repo-root` → current SFM Git checkout → configured
`sfm repo-root`).

```powershell
sfm repo-root show
sfm source list
sfm source show --projection sfm-dev/mc-1.21.1
sfm sync --projection sfm-dev/mc-1.21.1
sfm source project verify
```

Choose the projection for the task explicitly; a Minecraft version alone does
not identify a projection's features or release environment. Follow the
[contributor guide](source-projection-contributor-guide.md) for authoring,
template directives, and projection selection.

Before creating a worktree or changing shared cache roots, read the
[worktree cache decision guide](worktree-toolchain-cache.md). Creating a worktree
or cache link requires Teamy's approval.

## Native builds, testing, and runtime commands

Do not execute Gradle for automated repository work. Use the unified `sfm` CLI
with an explicit `--projection`:

```powershell
sfm build --projection sfm-dev/mc-1.21.1
sfm jar build --projection sfm-dev/mc-1.21.1
sfm test run --projection sfm-dev/mc-1.21.1
sfm game-test run-server --projection sfm-dev/mc-1.21.1 --filter 'sfm:*'
sfm run client --projection sfm-dev/mc-1.21.1
sfm run data --projection sfm-dev/mc-1.21.1
sfm matrix --projection 'sfm-4.35.0/*' --stage compile --stage jar --stage junit --stage headless-gametest
```

Build, test, and launch are separate operations. Run only the operations
authorized for the task. Successful rendering or compilation does not prove
gameplay or publication readiness. **Never publish, upload, push, or tag without
explicit user authorization.**

### Release inspection & publishing

```powershell
sfm source release plan --projection sfm-4.35.0/mc-1.21.1 --expected-mod-version 4.35.0
sfm source release jar-distance --projection sfm-4.35.0/mc-1.21.1 --expected-mod-version 4.35.0 --jar build/libs/<jar>
sfm source release prepare --projection sfm-4.35.0/mc-1.21.1 --expected-mod-version 4.35.0 --jar build/libs/<jar> --curseforge-game-versions <path>
sfm source release publish --projection 'sfm-4.35.0/*' --expected-mod-version 4.35.0 --dry-run
```

To cross-check Rust-built release JARs against the legacy Gradle projects retained inside each projection directory (pinned JDK matching, Forge `reobfJar`, `26.1.2` bootstrap flags, and `sfm jar compare`), see [gradle-rust-jar-parity-verification.md](gradle-rust-jar-parity-verification.md).

## Rust CLI workspace (`platform/cli`)

The Rust CLI lives in the 9-crate Cargo workspace at
[`platform/cli/Cargo.toml`](../platform/cli/Cargo.toml):

- `sfm-core` — paths, Git helpers, cancellation, metadata types, lock/domain primitives
- `sfm-lockfile` — unified schema-4 `sfm-toolchain.lock.json` model and resolution
- `sfm-projection` — template directives, catalog verification, sync/manifest
- `sfm-build` — native Forge/NeoForm build engine, shared cache, JUnit/GameTest/run, catalog release preparation
- `sfm-container` — Linux Podman container builder and guest runtime
- `sfm-control` — live Minecraft instance control over Vox
- `sfm-java-analysis` — Java symbol index, definition, and usage queries
- `sfm-release-review` — release diff reports and review sessions
- `sfm` — thin unified CLI entrypoint ([`cli.rs`](../platform/cli/crates/sfm/src/cli/cli.rs))

Install or update `sfm` on `PATH` with
[`platform/cli/install.ps1`](../platform/cli/install.ps1) (uses `--locked --offline --force`).
Do not assume an installed binary includes current uncommitted source.

After Rust changes, run:

```powershell
sfm dev check --repo-root .
```

or run the underlying gates directly against `platform/cli/Cargo.toml`:

```powershell
rustup run nightly -- cargo fmt --manifest-path platform/cli/Cargo.toml --all -- --check
cargo clippy --manifest-path platform/cli/Cargo.toml --workspace --all-targets --all-features --offline -- -D warnings
cargo test --manifest-path platform/cli/Cargo.toml --workspace --lib --tests --offline
```

Follow TeamyStyle conventions for new and refactored Rust code:
- Keep one production type per discoverable `snake_case` file; keep `mod.rs` to declarations and re-exports.
- Preserve clear `CLI (*Args) → typed request → domain operation → typed CliOutput` boundaries; never leak process stdout into library operations or introduce `serde` in first-party Rust code.
- Never weaken `[workspace.lints]` or `clippy.toml`; keep exceptions narrow with `#[expect(..., reason = "...")]`.

## Logs, cache, and sandbox diagnostics

- Automatic NDJSON run logs live under `<CacheHome>/logs/` (configured via
  `sfm cache root show` or `SFM_PROPAGATE_CHANGES_CACHE`), with `latest.json`
  pointing to the latest run.
- Settings (`repo_root.txt`, `cache_root.txt`) live under `<AppHome>`
  (`%APPDATA%\teamdman\sfm-propagate-changes\config` on Windows, or
  `SFM_PROPAGATE_CHANGES_HOME`).
- If a CLI command appears buffered or quiet, pass `--log-file <path> --log-filter info`.
- When the CLI reports `os_error=5` opening a cache lock or `latest.json`, check
  for a Windows sandbox boundary before assuming the lock is stale.

## Changelog

The authored changelog is
[`core-liquid-template/src/main/resources/assets/sfm/template_programs/changelog.sfml`](../platform/minecraft/core-liquid-template/src/main/resources/assets/sfm/template_programs/changelog.sfml).
Update it for gameplay-observable changes under the appropriate SFM template
conditions, synchronize the affected projections, and inspect the rendered
changelogs.

## Writing Java & exploring dependency sources

Express Minecraft API differences with SFM target/feature conditions in the
core template tree, preferring small version adapters over copy-pasted classes.
Verify both enabled and disabled contexts affected by a condition.

Discover vanilla Minecraft, Forge/NeoForge, and mod dependency sources (such as
Mekanism) and find cross-project Java symbol usages through the CLI:

```powershell
sfm dependency source search --projection sfm-dev/mc-1.21.1 --query FurnaceBlock
sfm symbol usages --projection sfm-dev/mc-1.21.1 --query Item
```

## Goal execution and testing readiness

Read the repository-wide
[goal execution and testing readiness guidelines](tasks/goal%20execution%20and%20testing%20readiness%20guidelines.md)
before starting or completing an autonomous implementation goal.
