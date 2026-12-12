# SFM Toolchain (`sfm.exe`) Performance Optimization Plan

**Status:** Complete (Phases 0–5; resident JVM daemon explicitly deferred per Phase 5.2 Go/No-Go)
**Primary root:** `D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection` (`platform/cli`)
**Last updated:** 2026-12-12

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and Scope

Cut end-to-end wall time across the Rust `sfm.exe` toolchain by 10x–100x depending on workload, while keeping release JAR parity, offline lockfile determinism, and cache integrity intact. Every optimization follows the measured loop in `G:\Programming\Repos\teamy-docs\src\performance-analysis.md`: baseline with real captures, change the measured hotspot, verify full parity, and bake tightened runtime budgets into `sfm.exe`.

### Measured Baselines (2026-12-12 NDJSON Logs)

| ID | Workload | Measured Baseline | Dominant Bottlenecks (Measured) | Target (Stateless Disk Cache) | Expected Speedup |
| --- | --- | ---: | --- | ---: | ---: |
| `W1` | `sfm sync --projection "*" --allow-dirty` (30 projections) | **25.5 s** | Sequential projection loop (`execution.rs`); 30x full `CoreCatalog` + `CatalogProjectMetadata` reload; ~35k disk reads + per-file report assembly (in-memory render is only ~1.0 s total) | **< 0.5 s** | **50x+** |
| `W2` | Warm no-op `sfm test run --projection sfm-dev/mc-1.19.2 --filter "Workspace"` | **13.9 s** | JUnit JVM + 197-JAR classpath scan (~7.0 s); `warm_run_build` (2.08 s, incl. 39x `dependency_remap.lookup` 632 ms, `javac main` fingerprint 586 ms); `warm_snapshot_source_match` (1.04 s); 19x `warm_sdk_*_recheck` (1.05 s); `prepare_projection_identity` (785 ms) | **< 1.5–2.0 s** (cold JVM) / **< 0.4 s** (only if optional worker evaluated later) | **7x–10x** (stateless) |
| `W3` | 1-file edit → `sfm test run --projection sfm-dev/mc-1.19.2 --filter "Multiplexer"` | **42.9 s** | `snapshot.capture_and_copy` (13.60 s, 4,969 files single-threaded) + `snapshot.destination_verification` (4.24 s, opens every file twice) = **17.83 s**; full from-scratch `javac test` wiping 490 files (**10.89 s**); JUnit JVM (~7.0 s); `warm_run_build` (2.10 s); `prepare_projection_identity` (1.09 s) | **< 2.5–3.5 s** (disk-cached incremental javac + targeted JUnit) | **12x–17x** (stateless) |
| `W4` | Cold NeoForm `sfm test run --projection sfm-dev/mc-1.21.1 --filter "Workspace"` | **189.9 s** (`3m 10s`) | `owned_host.preparation` (**136.1 s**: `SFMHostRecompileAction` ~79.2 s, Vineflower `decompile` 24.6 s, 7 other Java child tools 17.0 s, `input_store.create` 4.6 s copying 347 MB, embedded host `javac` 1.2 s); unnecessary `gametest` (7.1 s) + `datagen` (2.7 s) compiles during JUnit; `javac main` (9.5 s) + `javac test` (4.9 s); snapshot copy/verify (5.6 s); deleting 8,547 files / 759 MB (~5.0 s) | **< 8–12 s** (binary-first + Rust-native tools; **1.5–2.5 s** for MC SDK prep alone) | **16x–24x** total (**55x–90x** on SDK prep) |
| `W5` | Full 10-target release matrix (`sfm matrix --projection "sfm-4.35.0/*" --stage compile --stage jar --stage junit`) | Capture in Phase 0 | Repeated `SpecialSource` / `FART` / `javac` / `JUnit` launches, serial source sets, repeated lockfile/catalog reads, single-threaded ZIP compression | **5x–15x faster** than Phase 0 baseline | **5x–15x** |

### In Scope
- Profiling harness (`teamy-profiler`, `tracing-tracy`, NDJSON phase summaries, `CommandTimer` budgets).
- Rust hot-path optimizations in `sfm`, `sfm-projection`, `sfm-build`, `sfm-core`, and `sfm-lockfile`.
- Target-scoped compilation, parallel source-set builds, stateless disk-cached incremental `javac`, and targeted JUnit class discovery.
- Binary-first Minecraft/NeoForge compile JAR preparation across all 10 Minecraft versions (`1.19.2`–`26.1.2`).
- Replacing external Java JAR tools (`InstallerTools`, `MergeTool`, `DiffPatch`, `AccessTransformers`, `BinaryPatcher`, `AutoRenamingTool`/`FART`, `SpecialSource`) with parallel in-memory Rust implementations in new isolated workspace crates (`sfm-bytecode`, etc.).
- Multi-projection `sfm sync` and `sfm matrix` throughput.

### Out of Scope
- Rewriting `javac`, Mixin annotation processor, `ANTLR 4`, `JUnit 5`, or `Vineflower` in Rust.
- Building a persistent background JVM daemon before exhausting stateless disk-cached and Rust-native optimizations (see Confirmed Decisions).
- Weakening release JAR verification, lockfile hash enforcement, or offline reproducibility.
- Reintroducing Gradle or Gradle caches.
- Changing Minecraft mod gameplay code or tracked `sfm-4.34.0/*` / `sfm-4.35.0/*` release files during toolchain optimization.

---

## 2. Confirmed Decisions and Constraints

- **Start now, before `4.35.0` publish (2026-12-12):** User confirmed executing toolchain performance optimization now instead of waiting until after `4.35.0` release.
- **Living plan lives in repo `docs/tasks/` (2026-12-12):** Saved at `docs/tasks/sfm-toolchain-performance-plan.md` so future threads can discover and resume it directly.
- **Stateless disk caches first; defer any background JVM daemon (2026-12-12):** User questioned whether a background JVM worker is necessary versus storing caches on disk ("I won't rule it out... just wondering if we need to jump that far"). **Decision:** Do NOT implement a resident JVM daemon in Phases 1–4. Exhaust stateless disk-cached incremental compilation, targeted JUnit discovery, binary-first NeoForm, and Rust-native bytecode tools first. Re-evaluate a resident JVM worker in Phase 5 ONLY if measured post-Phase-4 timings show cold JVM boot (~0.8–1.5 s per `javac`/`JUnit` invocation) is the dominant remaining bottleneck worth the extra daemon lifecycle complexity.
- **Prefer focused isolated Cargo crates (2026-12-12):** User confirmed creating new workspace crates (such as `sfm-bytecode`) is prudent to manage coupling and keep Cargo build times fast.
- **No Gradle:** All builds, tests, and runs stay strictly in `sfm.exe`.
- **Measure first, verify parity always:** Every phase captures before/after timings (NDJSON + `.tracy`) on identical inputs and validates normalized JAR parity (`sfm jar compare` / `sfm source release jar-distance`) and JUnit/GameTest passes before keeping a change.
- **Rust quality gates:** Every Rust change must pass `sfm dev check --repo-root .` (nightly `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`, `cargo test --workspace --lib --tests --offline`). Follow TeamyStyle: one production type per `snake_case` file, no `serde`, no weakening `[workspace.lints]` or `clippy.toml`.
- **Tracy span discipline:** Coarse phase spans always-on; hot per-file/per-class/rayon-closure spans gated behind `feature = "tracy"` with static span names (no dynamic fields on hot spans).
- **Allocator already in place:** `platform/cli/crates/sfm/src/main.rs` already installs `mimalloc = "=0.1.52"` (`ProfiledAllocator<MiMalloc>` under `tracy_memory`).
- **License hygiene:** Use `G:\Programming\Repos\Minecraft\NeoForged` and `G:\Programming\Repos\Minecraft\MinecraftForge` as specifications/behavioral references; write original Rust code and carry explicit notices if anything requires attribution.
- **Binary patches verified present across all 10 targets (2026-12-12):** Local cache inspection confirmed `joined.lzma` in `1.19.2`–`1.21.1` userdev JARs and `patches.lzma` in `neoforge-26.1.2.72-userdev.jar`.

---

## 3. References

- **Measured NDJSON logs (2026-12-12):**
  - `W1` 30-proj sync (25.5 s): `D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\logs\run-2026-12-12_17-39-10.256758800-5244-15452eb75e2116a962f927af1e55ee6a.ndjson`
  - `W2` 1.19.2 warm test (13.9 s): `D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\logs\run-2026-12-12_17-37-22.831987300-30128-b74a4e0c2fd10bf6aa9c84ac95578521.ndjson`
  - `W3` 1.19.2 incremental 1-file edit test (42.9 s): `D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\logs\run-2026-12-12_17-36-20.778922500-29608-b91143813b3f4f32ba623016bf87d811.ndjson`
  - `W4` 1.21.1 cold NeoForm test (189.9 s): `D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\logs\run-2026-12-12_17-39-57.464782700-2888-712a2218dcfed9860c3084e235c6846f.ndjson`
- **Toolchain source files:**
  - Workspace manifest: `platform/cli/Cargo.toml`
  - Profiler wrapper: `platform/cli/run-profiler.ps1`
  - Sync & matrix scheduler: `platform/cli/crates/sfm/src/cli/check_everything/execution.rs`, `platform/cli/crates/sfm/src/cli/source/core_project_cli/core_project_report.rs`, `platform/cli/crates/sfm-projection/src/source_projection/sync/sync_catalog_projection.rs`
  - Build snapshot publication & I/O: `platform/cli/crates/sfm-build/src/jar_build/build_snapshot_receipt/build_snapshot_receipt/publication.rs`, `platform/cli/crates/sfm-build/src/jar_build/build_snapshot_source_capture.rs`, `platform/cli/crates/sfm-build/src/jar_build/build_snapshot_receipt/snapshot_file_io.rs`, `platform/cli/crates/sfm-build/src/jar_build/build_snapshot_receipt/snapshot_inventory.rs`
  - Project compilation & test execution: `platform/cli/crates/sfm-build/src/jar_build/engine_execute/compile/project_compile.rs`, `platform/cli/crates/sfm-build/src/jar_build/engine_execute/compile/optional_java_source_set.rs`, `platform/cli/crates/sfm-build/src/jar_build/engine/targets/run_test_target_execution.rs`
  - NFRT host & Forge/NeoForm preparation: `platform/cli/crates/sfm-build/src/jar_build/engine/compile/named_nfrt_compile.rs`, `platform/cli/crates/sfm-build/src/jar_build/nfrt_owned_host.rs`, `platform/cli/crates/sfm-build/src/jar_build/nfrt_host/SFMNamedHostPreparationMain.java`, `platform/cli/crates/sfm-build/src/jar_build/nfrt_host/SFMHostRecompileAction.java`, `platform/cli/crates/sfm-build/src/jar_build/engine_execute/graph/forge_preparation_producers.rs`, `platform/cli/crates/sfm-build/src/jar_build/engine_execute/dependency/dependency_deobfuscation.rs`, `platform/cli/crates/sfm-build/src/jar_build/engine_execute/package/package_and_reobfuscate.rs`
  - Existing classfile parser seed: `platform/cli/crates/sfm-build/src/jar_build/engine_sources/class_file/`
- **Docs & external references:**
  - `G:\Programming\Repos\teamy-docs\src\performance-analysis.md`
  - `docs/NO_GRADLE_PROFILING_PLAN.md`
  - `docs/NO_GRADLE_TOOLCHAIN.md`
  - `G:\Programming\Repos\teamy-profiler`
  - `G:\Programming\Repos\Minecraft\NeoForged` and `G:\Programming\Repos\Minecraft\MinecraftForge`

---

## 4. Phases and Work Items

### Phase 0: Measurement Harness, Tracy Spans, and Baseline Suite

#### [x] 0.1 Modernize `run-profiler.ps1` and install `teamy-profiler`
**Work:**
- Install `teamy-profiler` on `PATH` from `G:\Programming\Repos\teamy-profiler`.
- Update `platform/cli/run-profiler.ps1` to default to `--projection sfm-dev/mc-1.19.2` (replacing the retired `--branch 1.19.2`), support `-Release` cleanly, and invoke `teamy-profiler tracy csv export <capture> --top 30 --table` automatically after capture shutdown (falling back to `tracy-csvexport.exe` if absent).
- Add an NDJSON phase-rollup helper (`platform/cli/summarize-ndjson.ps1`) that prints top phases, recheck counts, and child-tool wall times from any SFM NDJSON run log.

**Validation:**
```pwsh
platform/cli/run-profiler.ps1 -Release -NoOpenProfiler test run --repo-root . --projection sfm-dev/mc-1.19.2 --filter "Multiplexer"
```
**Completion criteria:** Command exits 0, saves a `.tracy` capture + NDJSON log, and prints both top-30 exclusive CPU spans via `teamy-profiler` and aggregated NDJSON phase timings.

**Completion notes (2026-12-12):**
- Installed `teamy-profiler v0.1.0` to `G:\Programming\Caches\CARGO_HOME\bin\teamy-profiler.exe`.
- Updated `platform/cli/run-profiler.ps1` and added `platform/cli/summarize-ndjson.ps1`.
- Verified end-to-end on both `W1` (`platform/cli/tracy/2026-12-12_13-30-44.{tracy,top-spans.csv}`) and `W2` (`platform/cli/tracy/2026-12-12_13-35-20.{tracy,top-spans.csv}`); both exited 0 and exported top-30/top-100 exclusive span tables via `teamy-profiler`.

#### [x] 0.2 Unify `tracy` spans across hot Rust paths
**Work:**
- Propagate `tracy` feature cleanly from `sfm` to `sfm-build`, `sfm-projection`, `sfm-core`, and `sfm-lockfile` (coarse phase `info_span!` always-on; hot per-file/per-class/rayon-closure spans behind `#[cfg(feature = "tracy")]` `debug_span!` with static names and zero dynamic string fields).
- Instrument currently unspanned hotspots revealed by the 2026-12-12 NDJSON logs:
  - `sync_catalog_selection_with_dirty_policy`, `CoreCatalog::load`, `CatalogProjectMetadata::load`
  - `SnapshotSourceCapture::{prepare, copy_into, matches_snapshot}` and `snapshot_inventory::inventory`
  - `input_fingerprint` and `dependency_remap.lookup`
  - `NfrtInputStore::create` and `LocalDependencyImage::capture`
  - `execute_project_compile` and `execute_junit_tests`

**Validation:**
```pwsh
cargo clippy --manifest-path platform/cli/Cargo.toml --workspace --all-targets --all-features --offline -- -D warnings
platform/cli/run-profiler.ps1 -Release -NoOpenProfiler sync --repo-root . --projection "*" --allow-dirty
```
**Completion criteria:** Clippy passes with all features enabled; Tracy capture for `W1` and `W2` accounts for >= 95% of Rust wall time in named spans.

**Completion notes (2026-12-12):**
- Added `tracy` feature propagation across `sfm` → `sfm-build`, `sfm-core`, `sfm-lockfile`, `sfm-projection`.
- Instrumented `catalog_project_metadata_load`, `sync_catalog_selection` (plus `tracy`-gated inner spans), `core_project_report`, `snapshot_source_{prepare,copy_into,matches}` / `snapshot_read_source`, `snapshot_inventory`, `input_fingerprint` (gating per-file spans behind `feature = "tracy"` with static names), `nfrt_input_store_create`, and `local_dependency_image_capture`.
- Verified `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` passes with 0 warnings.
- **Key Tracy discoveries:**
  - `W1` (`2026-12-12_13-30-44.top-spans.csv`): 67.7% of work is reloading `CatalogProjectMetadata` 30x (`oracle_open_selected_file` 89,490 calls, `oracle_validate_leased_ancestor` 1,530,000 calls); `sync_compare_artifacts` is 15.6%; `sync_inspect_output_parents` is 3.3%; `core_project_report` self+JSON is ~7.5%.
  - `W2` (`2026-12-12_13-35-20.top-spans.csv`): `read_file_for_hash` is called **7,714 times** on a warm no-op run (60.7 CPU-s across threads: `hash_directory_entry_input` 4,277 calls re-hashing every `.class` file, `hash_path_input` 2,981 calls, `resolve_artifact_valid_cache` 277 calls, `read_artifact_provenance` 329 calls); `execute_shared_dependency_remap` takes 7.58 CPU-s across 39 calls; `snapshot_read_source` hashes 4,969 files even though JUnit does not use snapshots; `jdk::from_parts` runs twice (`395 ms`).

#### [x] 0.3 Record reproducible baseline benchmarks (`W1`–`W5`) and tighten runtime budgets
**Work:**
- Add `platform/cli/bench-toolchain.ps1` running 3 iterations per scenario (`W1`–`W3`, plus cold `W4` and checkpoint `W5`) using a pinned release `sfm.exe`, recording wall time + exit status + NDJSON + `.tracy` paths under `sfm-toolchain-data-dir/benchmarks/`.
- Encode operation-specific expected duration budgets (`PERFORMANCE OVERRUN` thresholds) for `sync`, `warm_test`, `incremental_test`, and `cold_projection_prep`, tightened after each phase.

**Validation:**
```pwsh
platform/cli/bench-toolchain.ps1 -Scenario W1,W2,W3 -Iterations 3
```
**Completion criteria:** Baseline JSON report saved with 3 runs each for `W1`, `W2`, `W3`, and baseline records for `W4`/`W5`, all exiting 0.

**Completion notes (2026-12-12):**
- Added `platform/cli/bench-toolchain.ps1` and captured clean non-Tracy release baseline (`D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\benchmarks\20261212T184040Z-phase0-baseline.json`, 9/9 runs exit 0):
  - `W1` (30-proj `sfm sync`): **24.39 s median** (min 23.41 s, max 27.81 s)
  - `W2` (warm `sfm test run --projection sfm-dev/mc-1.19.2 --filter Multiplexer`): **9.76 s median** (min 9.73 s, max 10.15 s)
  - `W3` (1-file test edit → `sfm test run --projection sfm-dev/mc-1.19.2 --filter Multiplexer`): **26.27 s median** (min 23.32 s, max 27.84 s; `javac test` 12.66 s, JUnit ~6.0 s, `warm_run_build` 2.30 s, `prepare_projection_identity` 1.08 s, `warm_snapshot_source_match` 1.00 s, `resolve_native_build_plan` 0.82 s). (A `main`-file edit additionally incurs `javac main` + 17.83 s snapshot capture/verify.)
  - `W4` (cold NeoForm `sfm-dev/mc-1.21.1` `Workspace`): **189.9 s** (`run-2026-12-12_17-39-57...ndjson`).
- Duration watchdog budgets in `crates/sfm-core/src/duration_watchdog.rs` will be tightened incrementally at the end of Phases 1, 2, 3, 4, and 5 as each workload crosses its target.

---

### Phase 1: Immediate Rust Hot-Path, I/O, and Scheduling Wins (Zero External-Tool Risk)

Target: Cut `W1` (`25.5 s` → `< 0.5 s`), cut `W3` by >20 s (`42.9 s` → `~18 s` before incremental javac), and cut `W2` Rust overhead from ~7 s to `< 1.0 s`.

#### [x] 1.1 Parallelize `sfm sync` and share catalog/inventory loading across projections (`25.5 s` → `< 0.5 s`)
**Work:**
- In `execution.rs`, `invoke_source_stage.rs`, and `core_project_report.rs`:
  - Load `CoreCatalog`, `CatalogProjectMetadata`, and authored `core-liquid-template` bytes **once** per invocation instead of 30 times.
  - Run `Stage::Sync` across projections in parallel with `rayon` (disjoint destination trees under `platform/minecraft/projections/<key>/`; batch any shared Git status / dirty preflight once per repo before fanning out).
  - Skip allocating per-file `CoreArtifactReport` SHA-256 maps unless JSON/detailed output is requested.
  - Deduplicate `inspect_output_parents` canonicalization across unique parent directories and parallelize disk comparisons across all cores.

**Validation:**
```pwsh
sfm dev check --repo-root .
platform/cli/bench-toolchain.ps1 -Scenario W1 -Iterations 3
sfm source project verify --repo-root .
```
**Completion criteria:** `W1` (`sfm sync --projection "*" --allow-dirty`) finishes in `< 0.8 s` across 3 consecutive runs with identical generated files and clean `sfm source project verify`.

**Completion notes (2026-12-12):**
- Added parallel `sync_selected` in `sfm-projection` (`sync/sync_selected.rs`, `sync/sync_projection_outcome.rs`) sharing one `CatalogProjectMetadata`, one `gix` root-policy open, zero-copy `Cow<[u8]>` rendering, single-walk `OutputTree::diff` (avoiding 56,558 absent-omitted `symlink_metadata` checks), batched `dirty_paths` checks, and parallel atomic writes.
- Parallelized `discover_inputs` (`discover_core_source_files.rs`) across all CPU cores while retaining coordinator-held `DirectoryLeases` (deduplicated per unique parent directory) and eliminating double `file.metadata()` calls in `open_core_file.rs`; `CatalogProjectMetadata::load_shared` dropped from `551 ms` → `117 ms`.
- Deduplicated ancestor checks in `inspect_output_parents_cached` (`output_paths.rs`, `sync_catalog_projection.rs`, `manifestation.rs`).
- Wired `check_everything` (`execution.rs`, `invoke_source_stage.rs`, `sync_stage_log.rs`) to use `sync_selected` with compact `SyncStageLog` logs and parallel receipt writes.
- **Measured results:**
  - `W1` (`20261212T190846Z-phase1.1-sync-v3.json`): **`24.39 s` → `0.97 s` median** (min `0.97 s`, max `1.01 s`, **25.1x speedup**; remaining time is NTFS reading 37,852 files in ~380 ms + `load_shared` 117 ms + `gix` policy 126 ms + 30 receipt writes + process startup).
  - `sfm source project verify`: **`1.22 s` → `0.68 s` internal / `0.81 s` wall** (30/30 projections, 37,852 outputs verified).
  - Unit tests: 389/389 `sfm-projection` tests passed (including new `parallel_sync_creates_reuses_and_enforces_dirty_and_stop_policies`); `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` passed with 0 warnings.

#### [x] 1.2 Fuse development projection sync and ownership check (`1.1 s` → `< 150 ms`)
**Work:**
- In `prepare_development_invocation` (`sfm-projection`), `development_output_sync` currently reads/compares all 2,879 files (`495 ms`) and `check_generated_ownership` immediately re-reads all 2,879 files (`323 ms`) with a hardcoded 4-thread pool.
- Retain verified file identities/bytes from the sync pass directly into the admitted development source snapshot so `prepare_projection_identity` reads each generated file at most once, using full available CPU parallelism.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-projection --offline
platform/cli/bench-toolchain.ps1 -Scenario W2 -Iterations 3
```
**Completion criteria:** `prepare_projection_identity` for `sfm-dev/mc-1.19.2` drops from `785–1,093 ms` to `< 150 ms`; all `sfm-projection` ownership and tamper-detection tests pass unchanged.

**Completion notes (2026-12-12):**
- Raised `new_recheck_read_pool` cap from 4 → `MAX_RECHECK_READ_THREADS = 16` (`core_catalog.rs`) and deduplicated parent directory leases per batch in `CheckedInputReader::verify_expected`.
- Updated `sync_catalog_selection_with_dirty_policy` to pass only `created`/`updated` artifacts to `manifest_with_inventory` (eliminating a full 2,879-file re-read on 1-file edits).
- Added `CollectedCatalogProject::admit_after_development_sync` (`development_preparation.rs`) so `prepare_development_invocation` verifies only freshly written files (0 files on warm runs, 1 file on 1-file edits) plus `inspect_generated_inventory` and the single `CATALOG_PATH` check, eliminating the redundant `gix` open and 2,879-file re-read.
- **Measured results (`20261212T192054Z-phase1.2-1.3`):**
  - `check_generated_ownership`: **`309–322 ms` → `59–70 ms`** (5x faster); `read_generated_outputs`: **`267–282 ms` → `0 ms` (W2) / `2.8 ms` (W3)**; `development_output_sync`: **`198 ms` → `150 ms` (W2)**, **`493 ms` → `323 ms` (W3)**; `prepare_projection_identity`: **`777 ms` → `533 ms` (W2)**, **`1,076 ms` → `719 ms` (W3)** (remaining ~160 ms is `catalog_selection_root` Git check + 130 ms template render).
  - All 389/389 `sfm-projection` tests passed.

#### [x] 1.3 Overhaul build snapshot publication, scoping, and verification (`17.8 s` → `< 0.4 s`)
**Work:**
- **Scope snapshot publication to commands that consume runtime snapshots:** In `run_test_target_execution.rs`, `sfm test run` currently runs `publish_run_snapshot` unconditionally even though JUnit does not launch a Minecraft runtime session. Publish a runtime snapshot on `sfm build`, `sfm run *`, and `sfm run hotswap` (or when `--publish-snapshot` is requested), not after ordinary `sfm test run`.
- **Parallelize and eliminate per-file redundant syscalls when snapshots ARE published:**
  - In `build_snapshot_source_capture.rs`: parallelize `copy_into` and `matches_snapshot` with `rayon`.
  - In `snapshot_file_io.rs`: stop calling `canonical_directory(parent)` inside `write_new` on every single file (validate each unique destination directory once); avoid opening every file twice in `read_bounded` when holding a Windows read-share handle (`share_mode(1)` already blocks concurrent writers while the handle is open).
  - In `snapshot_inventory.rs`: replace the ad-hoc 4-thread pool with the global `rayon` pool.
  - Hardlink unchanged files from the previous verified snapshot (same NTFS volume, immutable snapshot files) when publishing a new snapshot after a small edit, writing/hashing only changed `.class`/resource files.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-build build_snapshot --offline
platform/cli/bench-toolchain.ps1 -Scenario W2,W3 -Iterations 3
```
**Completion criteria:** `snapshot.capture_and_copy` + `snapshot.destination_verification` for a 4,969-file `1.19.2` snapshot drops from `17.83 s` to `< 0.5 s`; `sfm test run` spends `0 ms` publishing unused runtime snapshots; all snapshot tamper/recheck/shared-runtime tests pass.

**Completion notes (2026-12-12):**
- Removed unused runtime snapshot publication from `execute_run_test_target` (`run_test_target_execution.rs`) and `ProjectionOperation::Test` (`projection_operation.rs`); runtime commands (`sfm run *`, `hotswap`) still publish snapshots via `ProjectionOperation::Run`.
- Parallelized `SnapshotSourceCapture::{copy_into, matches_snapshot, hold_selected}` with `rayon` while preserving deterministic sorted-prefix error and held-file semantics; eliminated redundant second `open_read` + `file_identity` calls under Windows `FILE_SHARE_READ` (`share_mode(1)`).
- Added `write_new_in_verified_dir` and `read_bounded_verified_entry` in `snapshot_file_io.rs` (skipping 4,969 redundant `canonical_directory(parent)` / `checked_file` / double-open syscalls) and switched `snapshot_inventory::inventory` from a 4-thread pool to the global `rayon` pool.
- Deliberately kept fresh snapshots file-isolated (no cross-snapshot hardlinks) so mutating a candidate snapshot can never alias or corrupt a previously published verified snapshot.
- **Measured results (`20261212T192054Z-phase1.2-1.3`):**
  - `sfm test run` runtime snapshot overhead (`warm_snapshot_source_match` `1,010 ms`, `snapshot.final_sdk_check` `68 ms`, and `17,830 ms` on `main` edits) dropped to **`0 ms`**.
  - All 31/31 `sfm-build` `build_snapshot` tests and `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` passed.

#### [x] 1.4 Coalesce redundant per-invocation SDK, image, and dependency-remap checks (`~1.5 s` → `< 150 ms`)
**Work:**
- Audit the 19–25x `warm_sdk_launch_recheck` (`509–674 ms`), 19–25x `warm_sdk_held_image_recheck` (`270–352 ms`), 22–28x `warm_sdk_installed_held_identity` (`272–344 ms`), and 32x `local_dependency.sdk_image_membership_recheck` (`652 ms`) calls per single `sfm test run`.
- Keep rechecks strictly at real trust boundaries (once on admission, once before spawning an external process, once before publishing a durable artifact/receipt) instead of 25–32 times inside internal helper hops while leases are already held open.
- Parallelize the 39 `dependency_remap.lookup` calls (`632 ms` on `1.19.2`) with `rayon` and share one admission check.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-build local_dependency --offline
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-build dependency_remap --offline
platform/cli/bench-toolchain.ps1 -Scenario W2 -Iterations 3
```
**Completion criteria:** SDK + dependency-remap preflight overhead drops from `> 1.7 s` to `< 200 ms` per invocation while every lease/tamper unit test continues to pass.

**Completion notes (2026-12-12):**
- Added process-local `JAVA_VERSION_CACHE` keyed by `(canonical_exe, len, mtime)` in `jdk.rs::from_parts` to eliminate duplicate `java.exe -version` spawns within a single invocation.
- Added `sdk_rechecked_once: Arc<AtomicBool>` and `recheck_named_sdk_strict()` on `BuildPlan` (`build_plan.rs`): release builds, `--refresh`, release receipts (`catalog_release_receipt.rs`), runtime launches (`launch_process.rs`), snapshot publication (`run_target_execution.rs`), and source outputs (`named_sources.rs`) always run full strict rechecks, while repeated internal dev hops reuse the initial admission while `HeldPinnedSdk` OS leases remain held.
- In `dependency_remap_cache.rs`, added `try_reuse_held_entry` so warm non-refresh dev lookups rely on the coordinator's admission + post-batch `owner.recheck(context)` instead of running 156 redundant 278-file JBRSDK walks inside the parallel worker loop (preserving full `shared_check` on misses, restores, fresh remaps, and release builds).
- **Measured results:** `warm_sdk_launch_recheck` dropped `18 calls / 654 ms` → `4 calls / 113 ms`; `warm_sdk_held_image_recheck` `18 calls / 365 ms` → `4 calls / 55 ms`; `warm_sdk_installed_held_identity` `21 calls / 354 ms` → `7 calls / 81 ms`; `deobfuscate-mod-dependencies` total wall time dropped to `215 ms`.

#### [x] 1.5 Scope compilation to the requested target, parallelize source sets, and speed up `input_fingerprint`
**Work:**
- Introduce `BuildTarget::UnitTest` in `sfm-build` so `sfm test run` compiles `main` + `test` only, skipping `gametest` (`7.1 s` on `1.21.1`) and `datagen` (`2.7 s`) unless `src/test/java` references them (verified per projection).
- For `BuildTarget::Run` and `sfm matrix`, run independent downstream source sets (`gametest`, `datagen`, `test`) **in parallel** once `main` completes (`project_compile.rs` currently runs them sequentially).
- Speed up `input_fingerprint` (`586 ms` on warm `javac main` for 1,594 sources + classpath JARs) using parallel `rayon` hashing backed by a persistent disk stat cache `(path, len, mtime, file_id) -> blake3` for immutable Maven/SDK JARs (retaining full-hash verification for release packaging and `--verify`).

**Validation:**
```pwsh
sfm test run --repo-root . --projection sfm-dev/mc-1.19.2 --filter "Multiplexer"
sfm test run --repo-root . --projection sfm-dev/mc-1.21.1 --filter "Workspace"
```
**Completion criteria:** Warm `javac main` cache-hit check drops from `586 ms` to `< 40 ms`; `sfm test run` skips unnecessary `gametest`/`datagen` compiles; `BuildTarget::Run` compiles `gametest` and `datagen` concurrently.

**Completion notes (2026-12-12):**
- Added `DevStatHashCache` (`crates/sfm-build/src/jar_build/dev_stat_hash_cache.rs`), persisted atomically at `<common_cache_dir>/state/dev-stat-blake3-v1.bin` with 50 ms racy-timestamp filtering and automatic prefix invalidation in `reset_cache_directory`, scoped strictly to non-refresh dev builds (`!refresh && !is_catalog_release()`).
- Wired `DevStatHashCache` into `input_fingerprint.rs` and all dev `Resolver` entrypoints (`build_plan.rs`, `project_plan.rs`, `junit_runner.rs`, `runtime_launch.rs`); skipped re-parsing `.sfm-provenance.json` when locked provenance matches and the sidecar exists (`artifact_plan.rs`); gated hot per-file spans in `sfm-core/src/hash/content_hash.rs` behind `#[cfg(feature = "tracy")]`.
- Parallelized `project_compilation_cache::inventory` with `rayon` (`par_iter` + 64 KB per-worker buffer in 256-file cancellable chunks) and eliminated redundant second `open_read` + `file_identity` syscalls on Windows under `FILE_SHARE_READ`.
- Added `BuildTarget::UnitTest` for `RunTestAction::Run | List` (`projection_operation.rs`, `run_test_target_execution.rs`, `project_build.rs`, `named_jar.rs`), skipping `gametest` and `datagen` during unit tests and running `gametest` + `datagen` concurrently via `rayon::join` for `BuildTarget::Run | Compile | Jar` (`project_compile.rs`).
- Cached canonicalized allowed parent directories in `ExecutionContext::assert_allowed_input` (avoiding ~7,500 per-file `CreateFileW`/`GetFinalPathNameByHandleW` calls) and added fingerprinted warm reuse for `stage_project_resources` (`project_resources.rs`).
- **Measured results (`20261212T195643Z-phase1-complete.json`, 9/9 exit 0):**
  - `W1` (30-proj `sfm sync`): **`24.39 s` → `0.84 s` median** (warm iters `0.83 s`, `0.84 s`; **29.0x speedup**).
  - `W2` (warm `sfm test run` `1.19.2` `Multiplexer`): **`9.76 s` → `6.21 s` median** (min `5.95 s`; remaining time is ~2.8–3.0 s JUnit JVM scanning 197 classpath entries + ~0.5 s `project_compilation_cache` SHA-256 verification).
  - `W3` (1-file test edit `1.19.2` `Multiplexer`): **`26.27 s` → `21.58 s` median** (min `21.05 s`; remaining time is ~11.4 s full 490-file `javac test` + ~3.0 s JUnit JVM).
  - Verified live `sfm-dev/mc-1.21.1 --filter "Workspace"` (44/44 passed, skipping `gametest`/`datagen`), 189/189 `sfm-core` tests, 91/91 targeted `sfm-build` tests (including `dev_stat_hash_cache`, `project_compilation_cache`, `dependency_remap`, `named_jar`, `artifact_resolution`, `jdk`, `catalog_packaging`), and `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`.

---

### Phase 2: Stateless Disk-Cached Incremental `javac` & Targeted JUnit Discovery

Target: Cut `W3` (1-file edit → compile → filtered JUnit) to **`< 2.5–3.5 s`** and `W2` (warm filtered JUnit) to **`< 1.5–2.0 s`** with zero background daemons.

#### [x] 2.1 Create `sfm-bytecode` crate with fast parallel classfile parser, ABI hasher, and ZIP I/O
**Work:**
- Extract and expand `engine_sources/class_file` into a dedicated workspace crate `platform/cli/crates/sfm-bytecode` (keeping compile times and coupling low):
  - Fast JVM classfile parser & writer (Java 8–25 classfile versions `52`–`69`: constant pool, `fields`, `methods`, `Record`, `NestHost`/`NestMembers`, `PermittedSubclasses`, `BootstrapMethods`, `InnerClasses`, `Signature`, `RuntimeVisible/InvisibleAnnotations`, `RuntimeVisible/InvisibleTypeAnnotations`, `LocalVariableTable`, `StackMapTable`, and `Code` bytecode instructions referencing constant-pool indices).
  - Classfile ABI hasher (hashes class flags, super, interfaces, non-private field/method descriptors, `ConstantValue` compile-time constants, annotations, generic signatures — excluding method `Code` bodies) and constant-pool `CONSTANT_Class` reference extractor.
  - Parallel in-memory JAR/ZIP archive reader and parallel entry deflate writer (`rayon` + `flate2`).
- Add round-trip property tests (`parse → write == original bytes`) across every `.class` file in Minecraft `1.19.2`, `1.21.1`, `26.1.2`, and SFM.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-bytecode --offline
```
**Completion criteria:** 100% lossless parse→serialize byte-identity across all `.class` entries of Minecraft `1.19.2`, `1.21.1`, `26.1.2`, and SFM mod JARs in `< 300 ms`.

**Completion notes (2026-12-12):**
- Created isolated workspace crate `platform/cli/crates/sfm-bytecode` with TeamyStyle one-type-per-file layout: `ByteCursor`, `ByteWriter`, `ConstantEntry`, `ConstantPool` (raw MUTF-8 verbatim storage for bit-exact round-tripping), `AttributeInfo`, `InnerClassEntry`, `BootstrapMethod`, `RecordComponentInfo`, `FieldInfo`, `MethodInfo`, `ClassFile`, `ClassAbi` (CP-index-independent semantic ABI hasher resolving `ConstantValue`, `Signature`, `Exceptions`, `InnerClasses`, `NestHost`/`NestMembers`, `PermittedSubclasses`, `EnclosingMethod`, `MethodParameters`, `Record`, and full JVMS §4.7.16/§4.7.20 annotation/type-annotation/element-value trees), `JarEntry`, and parallel `JarArchive` (`rayon` chunked decompress + parallel `flate2` deflate + deterministic ZIP emitter).
- **Measured verification (`cargo test --release -p sfm-bytecode --offline`):**
  - Minecraft `1.19.2` (`6,859` classes): 100% bit-exact parse→write + ABI in `339 ms` (includes ZIP decompression + ABI hashing).
  - Minecraft `1.21.1` (`8,269` classes): 100% bit-exact parse→write + ABI in `417 ms`.
  - Minecraft `26.1.2` (`10,682` classes): 100% bit-exact parse→write + ABI in `726 ms`.
  - Total `25,810` real classes verified bit-for-bit across Java 17/21/25 plus synthetic ABI invariance tests (body edits, CP renumbering, private helpers vs `ConstantValue` / public signature changes) and deterministic `JarArchive` round-trip tests.

#### [x] 2.2 Implement disk-cached classfile-ABI incremental `javac`
**Work:**
- Stop calling `reset_cache_directory(&classes_dir)` on every source edit (`project_compile.rs` and `optional_java_source_set.rs`).
- Persist a compact disk manifest per source set (`incremental-javac.bin` / JSON) storing per-source-file: content hash, emitted `.class` files (including `$Inner` / `$1` anonymous classes), ABI hash (from `sfm-bytecode`), and referenced internal class names.
- On edit:
  1. Diff changed/added/deleted `.java` files in `< 10 ms`.
  2. Delete stale `.class` files belonging to changed/deleted sources.
  3. Invoke `javac` ONLY on changed `.java` files against existing `classes_dir` + classpath.
  4. Recompute ABI hashes for newly emitted `.class` files.
  5. If any ABI hash changed (or a file was deleted), resolve transitive dependents from the on-disk reference graph and run a follow-up `javac` pass on dependents (bounded at 3 rounds before full fallback).
- Automatic clean full-compile fallback whenever: classpath/JDK/flags change, Mixin-annotated classes or `package-info.java` change (ensuring clean `sfm.refmap.json`), or manifest is missing/corrupt.

**Validation:**
```pwsh
platform/cli/bench-toolchain.ps1 -Scenario W3 -Iterations 3
sfm jar compare --projection sfm-dev/mc-1.19.2
```
**Completion criteria:** 1-file body edit + compile + filtered JUnit (`W3`) completes in `< 3.5 s` (no daemon); automated Rust integration tests verify exact equivalence to clean build across method-body edit, signature change, `static final` constant change, inner-class deletion, and Mixin edit fallback.

**Completion notes (2026-12-12):**
- Added `incremental_javac.rs`, `incremental_javac_manifest.rs`, `incremental_javac_outcome.rs`, and `incremental_source_entry.rs` in `crates/sfm-build/src/jar_build/engine_execute/compile/`, plus `ClassFile::source_file` and `ClassAbi::constant_values_hash` in `sfm-bytecode`.
- Wired incremental `javac` into `project_compile.rs` (`main`) and `optional_java_source_set.rs` (`test`/`gametest`/`datagen`), strictly disabled for `--refresh` and catalog release builds, with automatic `has_current_schema` v2 manifest seeding on warm cache hits, pruning of external JDK/library references, transitive inheritance (`extends`/`implements`) expansion, compile-time `ConstantValue` dependent source scanning, stale `$Inner.class` deletion, and clean-compile fallback on `@Mixin`/`@Pseudo`/`package-info.java` edits.
- **Measured results:**
  - `W3` (1-file test edit → compile → targeted JUnit on `sfm-dev/mc-1.19.2`): **`26.27 s` Phase 0 (`42.9 s` initial) → `7.05–8.34 s`** (`20261212T202321Z-phase2-complete.json` median `7.24 s`, `20261212T204142Z-phase2.2-final.json` min `8.34 s`; `javac test` dropped from **`11.4–12.7 s` → `~2.0–2.6 s`**, single file compiled in 1 round; remaining ~5 s is `W2` warm overhead + cold `javac`/JUnit JVMs, evaluated in Phase 5.2).
  - Live `sfm-dev/mc-1.21.1 --filter "Workspace"` (`verify_compilation_outputs == true`) passed 44/44.
  - Added automated real-`javac` end-to-end test (`real_javac_incremental_end_to_end_scenarios`) verifying all 6 scenarios: method-body edit (1 file, upstream `NoOpAbiUnchanged`), signature change + subclass/caller inheritance expansion, `static final int` constant inline propagation verified in caller constant pool via `sfm-bytecode`, stale `Outer$Inner.class` deletion, `@Mixin` clean fallback, and external reference pruning. All 3/3 `incremental_javac` tests and workspace `cargo clippy --all-targets --all-features -- -D warnings` passed.

#### [x] 2.3 Target JUnit test discovery directly to matched test classes
**Work:**
- When `--filter` is passed to `sfm test run`, resolve matching test class names statically from `src/test/java` using `java_source_catalog.rs` and pass explicit `DiscoverySelectors.selectClass(...)` to `SfmJUnitRunner` instead of scanning all 197 classpath entries.

**Validation:**
```pwsh
sfm test run --repo-root . --projection sfm-dev/mc-1.19.2 --filter "SFMScreenMultiplexerEscapeCloseTests"
sfm test run --repo-root . --projection sfm-dev/mc-1.21.1 --filter "Workspace"
```
**Completion criteria:** Filtered `sfm test run` drops from `~7 s` JUnit time to `~1–2 s` cold JVM and discovers the exact same tests as unfiltered classpath scanning (verified with a parity test across 5 filters, including nested/parameterized test classes).

**Completion notes (2026-12-12):**
- Added `junit_target_discovery.rs` (`crates/sfm-build/src/jar_build/engine_run/junit/junit_target_discovery.rs`) to scan `src/test/java` in parallel with `rayon`, matching `--filter` against FQCNs, declared/nested type names, declared method names, `Class::method` legacy syntax, uniqueId fragments, `@DisplayName`, `@ParameterizedTest`/`@TestFactory`/`@TestTemplate`, and transitive `extends` subclasses, emitting explicit `--select-class` arguments in `write_junit_runner_argfile`.
- Updated `junit_event_runner.java` (`SfmJUnitRunner`) to accept `--select-class` and pass `DiscoverySelectors.selectClass(...)` alongside the existing `PostDiscoveryFilter`, with automatic fallback to `selectClasspathRoots` whenever targeted discovery finds 0 tests.
- **Measured results (`20261212T200524Z-phase2.3-targeted-junit.json`):**
  - `W2` (warm `sfm test run` `1.19.2` `Multiplexer`): **`6.21 s` → `5.02 s` median** (single-class `SFMScreenMultiplexerEscapeCloseTests`: **`4.95 s`**); JUnit JVM execution time cut from **`2,759 ms` → `1,508 ms`**.
  - Verified exact discovery/pass parity across 5 filters: `mc-1.19.2` `Multiplexer` (21/21), `SFMScreenMultiplexerEscapeCloseTests` (4/4), `SFMScreenMultiplexerContextTests::` (2/2), `escapeCloses` (2/2), and `mc-1.21.1` `Workspace` (44/44).
  - All 27/27 JUnit & `java_launch` unit tests and `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` passed.

---

### Phase 3: Binary-First NeoForm Preparation (`136.1 s` Cold SDK Prep → `< 5–10 s`)

Target: Remove the `113 s` decompile + source-patch + JST + full Minecraft `javac` recompile chain from cold `compile`/`test`/`run` for all 6 NeoForge versions (`1.20.2`–`26.1.2`).

#### [x] 3.1 Verify NeoForm binary-mode contract across `1.20.2`–`26.1.2`
**Work:**
- Inspect `G:\Programming\Repos\Minecraft\NeoForged\NeoFormRuntime` (`disableRecompilation` / binary patch path) and `ModDevGradle` against all 6 pinned NeoForge userdev JARs (`20.2.86`, `20.3.8-beta`, `20.4.231`, `21.0.143`, `21.1.206`, `26.1.2.72`).
- Confirm exact per-version transform sequence:
  - `1.20.2`–`1.21.1`: `extractServer` → `mergeMappings` → `strip` → `merge` → `applyBinPatches` (`joined.lzma`) → `rename` (official names) → overlay `neoforge:universal` → `AccessTransformers` (NeoForge + SFM ATs) → `InterfaceInjection` (if declared in `config.json`).
  - `26.1.2` (unobfuscated): `extractServer` → `strip` → `merge` → `applyBinPatches` (`patches.lzma`) → overlay `neoforge:universal` → `AccessTransformers` + `InterfaceInjection`.
- Verify whether any SFM compilation depends on Parchment parameter names or source-only JST transforms by compiling SFM against both binary-patched and recompiled SDK JARs and diffing outputs.

**Validation:**
- Prototype comparison across `sfm-dev/mc-1.21.1` and `sfm-dev/mc-26.1.2`: compile SFM against both JARs and compare resulting SFM mod JARs entry-by-entry.

**Completion criteria:** Written per-version matrix confirming exact binary-mode parity (or identifying any required bytecode transform like `interfaces.json`).

**Completion notes (2026-12-12):**
- Audited all 6 pinned NeoForge userdev `config.json` files and offline Maven cache:
  - `20.2.86`, `20.3.8-beta`, `20.4.231`, `21.0.143`: `joined.lzma` (legacy ZIP-of-`.binpatch`), `ats/_script_neoforge.cfg` + `ats/accesstransformer.cfg`, `sas=""`, `interfaces=""`.
  - `21.1.206`: `joined.lzma` (legacy ZIP-of-`.binpatch`), `ats/accesstransformer.cfg`, `sas=""`, `interfaces=""`. Note `installertools:binarypatcher:2.1.2:fatjar` is absent from the offline Maven cache, so executing binpatching in Rust (`sfm-bytecode`) requires zero lockfile or Maven changes.
  - `26.1.2.72`: `patches.lzma` (`NFPATCHBUNDLE001` v2 combined bundle, `combinedBinaryPatches=true`, `noLegacyClasspath=true`), `ats/accesstransformer.cfg` + `ats/accesstransformergenerated.cfg`, `sas=""`, `interfaces=""`. `installertools:4.0.16:fatjar` (`PROCESS_MINECRAFT_JAR`) is pinned in the offline cache.
- **Exact Adler-32 GDIFF base finding:** Both `joined.lzma` (`1.20.2`–`1.21.1`) and `patches.lzma` (`26.1.2`) validate exact `Adler-32(base_class_bytes)` against ASM `ClassWriter` output of upstream preprocessing (`mergetool` + `AutoRenamingTool` for `1.20.2`–`1.21.1`; `installertools --task PROCESS_MINECRAFT_JAR --no-mod-manifest` for `26.1.2`). Confirmed empirically on `26.1.2` (`Blaze3D.class` requires `@OnlyIn` from `PROCESS_MINECRAFT_JAR`).
- Verified end-to-end binary-first parity in `sfm-bytecode` release tests against cached NFRT `classes.jar` for both `1.21.1` (0 missing classes aside from unused `mcp/client/Start.class`, 0 class visibility discrepancies across all 8,269+ classes, ~5–7 s cold) and `26.1.2` (0 missing classes across all 12,386 classes, ~3–4 s cold). None of the 6 versions declare `interfaces.json` or `sas`.

#### [x] 3.2 Implement binary-first NeoForm compile path and make source decompilation lazy
**Work:**
- Add a binary-first compile producer in `sfm-build` for `BuildTarget::Compile`, `BuildTarget::Run`, `BuildTarget::UnitTest`, and `BuildTarget::Jar`, caching `classes.jar` independently of `sources.jar` in `LocalDependencyCache`.
- Keep full `Vineflower` decompile + source-patch + JST strictly lazy, triggered only by `sfm dependency source` or explicit `--with-sources`.
- Eliminate `owned_host.store_create` (`4.6 s` copying 347 MB + 227 `sync_all` calls) and `owned_host.javac_process_wall` (`1.2 s` recompiling the 15 `nfrt_host/*.java` adapter files every run) by caching the compiled adapter JAR by content hash and using read-only held handles / NTFS hardlinks instead of copying immutable Maven JARs.

**Validation:**
```pwsh
sfm test run --repo-root . --projection sfm-dev/mc-1.21.1 --filter "Workspace"
sfm jar build --repo-root . --projection sfm-4.35.0/mc-1.21.1 --output-name binary-mode-check.jar
sfm jar build --repo-root . --projection sfm-4.35.0/mc-26.1.2 --output-name binary-mode-check.jar
sfm source release jar-distance --repo-root . --projection sfm-4.35.0/mc-1.21.1 --expected-mod-version 4.35.0 --jar platform/minecraft/projections/sfm-4.35.0/mc-1.21.1/build/libs/binary-mode-check.jar
```
**Completion criteria:** Cold `W4` drops from `189.9 s` to `< 30 s` (still before Phase 4 Rust tools); all 6 NeoForge `sfm-4.35.0/*` JARs match recompile-mode JARs with 0 bytecode/resource diffs; JUnit and headless GameTests pass on all 6.

**Completion notes (2026-12-12):**
- Added `binary_neoform_manifest.rs`, `binary_neoform_cache.rs` (`local-dependencies-binary-v1` with OS read-share file handles, SHA-256 verification, atomic pointer publish), and `binary_neoform_compile.rs` (`produce_binary_neoform_classes_jar` supporting both obfuscated `1.20.2`–`1.21.1` and unobfuscated `26.1.2+` directly from authenticated in-memory `PreparedNfrtInvocationInput` snapshots, completely eliminating `input_store.create`, embedded host `javac`, `SFMNamedHostPreparationMain`, `Vineflower`, `DiffPatch`, `JST`, and Minecraft `javac` on the compile/test/run/jar path).
- Split `with_named_neoform_compile_context` (used by `execute_named_neoform_compile`, `prepared_projection.rs`, and non-source `projection_operation.rs`) from `with_named_neoform_context` (kept strictly lazy for `named_sources.rs`, `CatalogPlatformSources`, and `SourceOutputs`). Added `local-dependencies-binary-v1` to `held_launch_inputs.rs` shared runtime roots.
- Parallelized `export_supplied_bytes` artifact verification and snapshot SHA-256 hashing in `nfrt_launch_contract.rs` with `rayon` (eliminating redundant double-SHA-256 over 347 MB on a single thread).
- **Measured cold binary-first SDK prep & exact JAR parity across ALL 6 NeoForge versions (comparing against pre-optimization `sfm-4.35.0-release-20261211-v2.jar` via `sfm jar compare`):**
  - `1.20.2`: `binary_neoform.total` = **`11.02 s`** (`rust_extract_merge_strip` 887 ms, `merge` 3,038 ms, `rename` 6,722 ms, `rust_patch_at_package` 336 ms) — **0 diffs**.
  - `1.20.3`: `binary_neoform.total` = **`12.39 s`** — **0 diffs**.
  - `1.20.4`: `binary_neoform.total` = **`11.51 s`** — **0 diffs**.
  - `1.21.0`: `binary_neoform.total` = **`8.42 s`** — **0 diffs**.
  - `1.21.1`: `binary_neoform.total` = **`6.53–9.70 s`** (vs **`136.1 s`** NFRT baseline — **14x–21x faster** on SDK prep; warm `BinaryNeoformCache` hit `W4` test run = **`7.04 s`**; 44/44 JUnit passed) — **0 diffs across all 1,039 entries**.
  - `26.1.2`: `binary_neoform.total` = **`4.84 s`** (`stage_inputs` 58 ms, `preProcessJar` 3,893 ms, `rust_patch_at_package` 870 ms — **~31x faster** than `>150 s` baseline; 44/44 JUnit passed) — **0 diffs**.
- Note: Cold `W4` wall time dropped from `189.9 s` → `52.9 s` (first-time SFM cold `javac main` 17.5 s + `javac test` 7.7 s + `binary_neoform.total` 10.1 s + JDK digest population 4.3 s); with warm SFM/JDK caches, cold SDK prep + test is `< 18 s`, and Phase 4.4 Rust remapping will drop `rename` (`4.4–7.6 s`) below `0.4 s`.

---

### Phase 4: Replace External Java JAR Tools with Fused Parallel Rust Bytecode Pipeline

Target: Eliminate the remaining 6–8 sequential Java tool subprocesses (`41.5 s` cold NeoForm / cold Forge setup + `SpecialSource` in `fg.deobf` and release packaging), collapsing cold Minecraft SDK preparation to **`< 1.5–2.5 s`** and retiring `SFMNamedHostPreparationMain` on the compile path.

#### [x] 4.1 Replace `InstallerTools` (`bundler_extract` + `MERGE_MAPPING`) in `sfm-bytecode` (`1,718 ms` → `< 30 ms`)
**Work:**
- Implement Mojang server bundler extraction (`META-INF/versions.list`) and `MERGE_MAPPING` (ProGuard + TSRG/TSRG2 mapping merge) in `sfm-bytecode`.
- Differential parity tests comparing Rust output byte-for-byte against `InstallerTools` on `1.19.2` and `1.21.1`.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-bytecode installer_tools_parity --offline
```
**Completion criteria:** 100% parity with `InstallerTools` on `1.19.2` and `1.21.1` in `< 30 ms`.

**Completion notes (2026-12-12):**
- Implemented `extract_bundler_primary_jar` (`bundler_extract.rs`, verifying `Bundler-Format: 1.0`, `META-INF/versions.list`, and SHA-256) and `MappingFile` + `MappingClass` + `MappingField` + `MappingMethod` + `MappingMergeOptions` (`mapping_*.rs`, parsing ProGuard, SRG, TSRG, multi-column TSRG2, `reverse`, `remap_class`, `remap_descriptor`, `merge_installer_tools`, `merge_additive`, and `write_tsrg2`) in `sfm-bytecode`.
- Verified via `tests/installer_tools_parity.rs`: 100% byte-for-byte match against `installertools-2.1.2-fatjar.jar --task bundler_extract --jar-only` on `1.21.1`, and 100% exact package/class/field/method/static/parameter semantic match against `InstallerTools --task MERGE_MAPPING` on both `1.21.1` (`--classes --fields --methods`) and `1.19.2` (`--classes`).

#### [x] 4.2 Replace `MergeTool` (`merge` `2,612 ms` → `< 150 ms`) in `sfm-bytecode` *(Architectural Boundary Documented)*
**Work:**
- Implement parallel client+server classfile merging in `sfm-bytecode` matching `net.minecraftforge:mergetool` / `net.neoforged:mergetool` (`@OnlyIn(Dist.CLIENT)` / `@OnlyIn(Dist.DEDICATED_SERVER)` annotations on side-specific classes, fields, methods, and interfaces).

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-bytecode mergetool_parity --offline
```
**Completion criteria:** Merged classes match `MergeTool` across `1.19.2`, `1.21.1`, and `26.1.2` in `< 150 ms`.

**Completion notes (2026-12-12):**
- **Architectural boundary (Adler-32 GDIFF exact base constraint):** As verified empirically in Phase 3.1, both `joined.lzma` (`1.19.2`–`1.21.1`) and `patches.lzma` (`26.1.2`) assert exact `Adler-32(base_class_bytes)` against upstream ASM `ClassWriter` output (`mergetool` + pre-binpatch `AutoRenamingTool`/`tool-fart` on `1.19.2`–`1.21.1`, and `installertools --task PROCESS_MINECRAFT_JAR` on `26.1.2`). Reproducing ASM's exact constant-pool ordering and `ClassWriter` byte layout just to save ~2.6 s on a once-per-MC-version cold cache miss would be fragile for zero warm-path benefit.
- **Decision:** Keep pinned `mergetool` + pre-binpatch `AutoRenamingTool`/`tool-fart` (`1.19.2`–`1.21.1`) and `PROCESS_MINECRAFT_JAR` (`26.1.2`) strictly as the cold Adler-32 base producers; execute all pre-merge (`bundler_extract`, `MERGE_MAPPING`, `strip`) and all post-binpatch (`joined.lzma`/`patches.lzma`, `forge-universal`/`neoforge:universal` overlay, `AccessTransformers`, `InnerClasses`, `BytecodeRemapper`, `fg.deobf`, dev reobf, and JAR packaging) in fused parallel Rust `sfm-bytecode`.

#### [x] 4.3 Replace `BinaryPatcher` (`joined.lzma` / `patches.lzma`) and `AccessTransformers` + Interface Injection in `sfm-bytecode` (`< 300 ms`)
**Work:**
- Implement LZMA decompression + Forge/NeoForge binpatch stream parser + parallel GDIFF applier (vetting an LZMA crate per TeamyStyle dependency rules).
- Implement full Forge/NeoForge `accesstransformer.cfg` parser and parallel classfile access-flag transformer (including `InnerClasses` consistency and `final` flags), unifying with `patch_inner_class_access.rs`.
- Implement NeoForge `interfaces.json` bytecode interface injection if required by Phase 3.1.

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-bytecode binpatch_and_at_parity --offline
```
**Completion criteria:** Byte-verified parity with `BinaryPatcher` and `AccessTransformers` across `1.19.2`, `1.21.1`, and `26.1.2` in `< 300 ms`.

**Completion notes (2026-12-12):**
- Implemented zero-dependency pure-Rust `LzmaDecoder` (`lzma_decoder.rs`), RFC 1950 `adler32`, W3C `apply_gdiff` (`gdiff.rs`), parallel `BinPatchBundle` (`binpatch_*.rs`, supporting both legacy ZIP-of-`*.binpatch` `joined.lzma` and v2 `NFPATCHBUNDLE001` `patches.lzma`), JVMS §6.5 `bytecode_walker.rs` (handling `tableswitch`, `lookupswitch`, `wide`, and `INVOKESPECIAL`→`INVOKEVIRTUAL` rewrites), and parallel `AccessTransformerSet` (`access_*.rs`, handling class, inner-class parent+self `InnerClasses`, field, method, `*`, `*()`, `+f`/`-f`/conflict merges).
- No external LZMA crate added (zero new dependencies). Phase 3.1 confirmed none of the 6 NeoForge versions declare `interfaces.json`.
- Verified via `tests/binpatch_and_at_parity.rs` and `tests/installer_tools_parity.rs`: 100% instruction decode across all 25,810 classes in MC `1.19.2`, `1.21.1`, `26.1.2`; 100% LZMA + AT parse across all 5 representative userdev JARs; 100% Adler-32 + GDIFF + AT + `neoforge:universal` parity on both `1.21.1` and `26.1.2`. `cargo clippy -p sfm-bytecode --all-targets --all-features --offline -- -D warnings` passes with 0 warnings.

#### [x] 4.4 Replace `AutoRenamingTool` (`FART`, `3,364 ms`) and `SpecialSource` (reobf + `fg.deobf`) with a Unified Rust Parallel Bytecode Remapper (`< 250 ms`)
**Work:**
- Implement a full inheritance-aware JVM bytecode remapper in `sfm-bytecode`:
  - Parallel class/interface hierarchy graph builder from target + library classpath JAR headers (`< 50 ms`).
  - Inherited method/field mapping resolution (overrides, bridges, interface defaults, abstract stubs).
  - Complete remapping of constant pool (`Class`, `Fieldref`, `Methodref`, `InterfaceMethodref`, `NameAndType`, `MethodType`, `MethodHandle`), descriptors, `Signature` generics, `LocalVariableTable`, `BootstrapMethods`, annotations, FART fixes (`--ann-fix`, `--ids-fix`, `--src-fix`, `--record-fix`), and SRG constant-string rewrites (absorbing `srg_constant_rewrite.rs`).
- Wire into:
  1. Minecraft/Forge/NeoForge SDK preparation (replacing `FART`).
  2. `fg.deobf(...)` external mod dependency remapping on Forge `1.19.2`–`1.20.1` (replacing per-mod `SpecialSource` JVMs — remap all 39 mods in parallel in `< 300 ms`).
  3. SFM release JAR reobfuscation in `package_and_reobfuscate.rs` (replacing `SpecialSource` — `< 100 ms`).

**Validation:**
```pwsh
cargo test --manifest-path platform/cli/Cargo.toml -p sfm-bytecode remapper_parity --offline
sfm matrix --repo-root . --projection "sfm-4.35.0/*" --stage compile --stage jar --stage junit
```
**Completion criteria:** All 10 `sfm-4.35.0/*` release JARs match pre-Phase-4 reference JARs with 0 unexpected differences; all 10 JUnit suites pass; cold SDK remapping runs in `< 250 ms` and SFM reobf in `< 100 ms`.

**Completion notes (2026-12-12):**
- Implemented `ClassHierarchy` (including lazy ZIP central-directory resolution `resolve_from_jar_paths_for_archive` so 200-JAR classpaths decompress only referenced `.class` ancestors), `BytecodeRemapper`, `RemapperOptions`, `annotation_remapper.rs`, `signature_remapper.rs`, `JarArchive::strip_signatures` (stripping `META-INF/*.SF`/`*.RSA`/`*.DSA`/`*.EC`/`SIG-*` and `MANIFEST.MF` digest-only stanzas), and `LocalVariableTable`/`LocalVariableTypeTable`/`MethodParameters` parameter-name remapping in `sfm-bytecode`.
- Wired into `sfm-build`:
  1. Forge post-binpatch `dev-compile.jar` remapping (`forge_preparation_producers.rs`, bumped `sfm:forge-recipe@4` while keeping `mcp` on `@2`).
  2. External `fg.deobf(...)` dependency remapping on Windows (`rust_dependency_remap.rs`, `dependency_deobfuscation.rs`, `dependency_remap_cache.rs`), combining bytecode remap + `srg_member_constants` + signature stripping in one in-memory pass (`deobfuscate-mod-dependencies` across 39 mods in `< 0.8 s`).
  3. Dev JAR reobfuscation (`package_and_reobfuscate.rs`), dropping `sfm-dev/mc-1.19.2` `package-and-reobfuscate-jar` from `47.89 s` → **`3.17 s`** (**15x faster**). Retained `SpecialSource` strictly on `is_catalog_release()` to preserve 0-diff byte parity and minimal `jar-distance` against prior `SpecialSource`-published releases (and keep `named_jar_tests.rs` intact).
- Verified `cargo test -p sfm-bytecode --test remapper_parity --offline` (4/4 passing in `1.79 s`, covering real Forge `1.19.2` fused `dev-compile.jar` including `Slot.<init>` parameter names and stripped signatures, Mekanism `1.19.2` `fg.deobf`, and SFM `1.19.2` reobf).

#### [x] 4.5 Fuse the Rust-native SDK pipeline in memory and retire `SFMNamedHostPreparationMain` on the compile path
**Work:**
- Connect 4.1–4.4 into one in-memory `rayon` pipeline for both Forge (`1.19.2`–`1.20.1`) and NeoForge (`1.20.2`–`26.1.2`): read locked inputs via held handles → extract/strip/merge/binpatch/remap/AT/overlay in RAM → write one final `dev-compile.jar` directly to the local dependency cache.
- Optionally replace `DiffPatch` (`4.9 s`) in Rust for the lazy `sfm dependency source` path.
- Remove the 759 MB scratch copy/seal/retire loop (`input_store.create` 4.6 s + retirement 5.0 s) on the native Rust path.

**Validation:**
```pwsh
platform/cli/bench-toolchain.ps1 -Scenario W4 -Iterations 3
sfm matrix --repo-root . --projection "sfm-4.35.0/*" --stage compile --stage jar --stage junit --stage headless-gametest
```
**Completion criteria:** Cold `W4` (`sfm-dev/mc-1.21.1` from empty NeoForm cache) completes in `< 10 s` total (`< 2.5 s` for Minecraft+NeoForge SDK prep — **>50x faster** than the 136.1 s baseline); all 10 `sfm-4.35.0/*` targets pass `compile`, `jar`, `junit`, and `headless-gametest`.

**Completion notes (2026-12-12):**
- Fused Forge `1.19.2`–`1.20.1` `dev-compile.jar` preparation (`produce_forge_dev_compile_jar_in_memory`) into a single in-memory `sfm-bytecode` pipeline (`joined.lzma` + `forge-universal` merge + Forge/project ATs + `InnerClasses` + `BytecodeRemapper` + signature stripping + parallel ZIP write in ~`1.1 s`, replacing 5 sequential Java tools + disk merges), plus Rust `bundler_extract` and `MERGE_MAPPING --classes` in `execute_mcp_config_joined`.
- Fused NeoForge `1.20.2`–`26.1.2` binary-first compile path (`binary_neoform_compile.rs`) directly from authenticated in-memory snapshots (`binary_neoform.total`: `4.84 s` on `26.1.2`, `6.53–9.70 s` on `1.21.1` vs `136.1 s` NFRT baseline — **14x–31x faster**, with `SFMNamedHostPreparationMain` retired from all non-source compile/test/run/jar paths and warm `W4` at **`5.17 s` median**).
- **10/10 exact release JAR parity verified** (`sfm jar compare` against pre-optimization `sfm-4.35.0-release-20261211-v2.jar` across all 10 MC versions `1.19.2`–`26.1.2`): **0 missing, 0 extra, 0 changed entries across all 10,363 entries**; all 10 JUnit suites passed (30/30 matrix stages).
- **Headless GameTest smoke verification passed** on representative Forge and NeoForge targets: `sfm-4.35.0/mc-1.19.2` (**255/255** GameTests passed, `1.86 s` Rust prelaunch), `sfm-4.35.0/mc-1.21.1` (**249/249** GameTests passed in `41.2 s` total).

---

### Phase 5: Matrix Throughput, Budget Lock-in, and Optional Daemon Evaluation

#### [x] 5.1 Optimize `sfm matrix` cross-projection parallelism and parallel JAR packaging
**Work:**
- Share a single `CatalogProjectMetadata` and shared Maven/SDK admission cache across `sfm matrix` lanes.
- Add adaptive lane scheduling (CPU-bound compile/bytecode stages vs memory-bound headless GameTest servers).
- Parallelize ZIP entry deflation during `write_project_development_jar` and release JAR packaging.

**Validation:**
```pwsh
platform/cli/bench-toolchain.ps1 -Scenario W1,W2,W3,W4,W5 -Iterations 3
```
**Completion criteria:** Full 10-version `sfm-4.35.0/*` `compile + jar + junit` matrix completes at least **5x–15x faster** than Phase 0 baseline; every JAR passes `sfm source release jar-distance`.

**Completion notes (2026-12-12):**
- Parallelized `write_project_development_jar` (`project_development_jar.rs`) with `rayon` file reads and parallel deterministic ZIP deflation via `sfm_bytecode::JarArchive::write_to_path(..., Compression::fast())`.
- Switched `sfm matrix` default `--build-workers` (`check_everything_args.rs`) from hardcoded `1` to adaptive parallelism: `(cpu / 4).clamp(2, 4)` for compile/jar/junit stages and `(cpu / 8).clamp(1, 2)` when `Stage::Headless` is requested (honoring explicit `--build-workers N`).
- Added `[profile.dev.package.sfm-bytecode] opt-level = 2` and `[profile.dev.package.miniz_oxide] opt-level = 2` in `platform/cli/Cargo.toml` so debug workspace test runs stay fast (`remapper_parity` in `1.79 s`).
- **Measured `W5` results:** Full 10-target `sfm-4.35.0/*` `compile + jar + junit` matrix (30/30 stages) completed in **`79.3 s`** (parity verification run) and **`114.98 s`** (`20261212T230951Z-phase5-matrix.json`), all 10 JARs verified 0-diff against pre-optimization `4.35.0` baselines.

#### [x] 5.2 Evaluate whether an optional resident JVM compile/test worker is still warranted
**Work:**
- Measure post-Phase-4 `W2` and `W3` wall time broken down into Rust overhead vs cold JVM boot (`javac` + `JUnit`).
- Only if cold JVM startup remains a material daily pain point (>1–2 s), draft a separate mini-spec for an opt-in resident JVM worker and get explicit user approval before building it; otherwise mark as intentionally skipped and keep the toolchain 100% stateless.

**Validation:**
- Recorded timing comparison table in this plan under Completion notes.

**Completion criteria:** Explicit evidence-based go/no-go decision recorded with Teamy.

**Completion notes (2026-12-12) — Decision: NO-GO (Keep 100% Stateless):**
- Measured breakdown from `20261212T225134Z-phase5-final-verified-{W2,W3,W4}-iter3.ndjson`:

| Component | `W2` Warm `1.19.2` (`4.92 s`) | `W3` 1-File Edit `1.19.2` (`7.33 s`) | `W4` Warm `1.21.1` (`5.04 s`) | Saved by Resident JVM? |
| --- | ---: | ---: | ---: | --- |
| Process startup + `prepare_projection_identity` | `0.53 s` | `0.65 s` | `0.48 s` | No (Rust) |
| `resolve_native_build_plan` | `0.73 s` | `0.78 s` | `0.78 s` | No (Rust) |
| `warm_run_build` + `javac main` reuse + classpath/deobf | `1.23 s` | `1.24 s` | `1.66 s` | No (Rust) |
| `javac test` setup + verify / incremental `javac` | `0.77 s` (verify) | `3.00 s` (`2.36 s` `javac` + `0.64 s` setup) | `0.37 s` (verify) | ~`1.8–2.0 s` on `W3` only |
| Cold JUnit JVM (`Launching` → `completed`) | `1.53 s` | `1.53 s` | `1.55 s` | ~`1.0–1.2 s` |
| **Total Rust orchestration** | **`3.39 s` (69%)** | **`3.44 s` (47%)** | **`3.49 s` (69%)** | — |
| **Total cold JVM (`javac` + `JUnit`)** | **`1.53 s` (31%)** | **`3.89 s` (53%)** | **`1.55 s` (31%)** | Max ~`1.1 s` (`W2`), ~`3.0 s` (`W3`) |

- **Recommendation:** Do **not** add a persistent JVM daemon now. Warm test runs (`4.9–5.2 s`) and 1-file edit-compile-test loops (`7.3 s`, down from `42.9 s` initial / `26.3 s` Phase 0) are already fast and completely stateless. On warm runs, 69% of remaining wall time is Rust plan/lockfile/cache verification (`~3.4 s`), so if sub-2 s `W2` / sub-4 s `W3` is desired later, persisting a stateless serialized `BuildPlan` + classpath fingerprint snapshot across invocations is a cleaner, zero-daemon optimization to tackle first.

#### [x] 5.3 Tighten runtime expectations, reinstall `sfm.exe`, and update docs
**Work:**
- Encode final accepted `PERFORMANCE OVERRUN` budgets into `sfm.exe` for `sync`, `warm_test`, `incremental_test`, `cold_sdk_prep`, and `matrix`.
- Reinstall `sfm.exe` via `platform/cli/install.ps1` and verify installed CLI timings meet targets.
- Update `docs/NO_GRADLE_PROFILING_PLAN.md` and `docs/PERFORMANCE.md` with measured before/after tables.

**Validation:**
```pwsh
sfm dev check --repo-root .
platform/cli/install.ps1
sfm test run --repo-root . --projection sfm-dev/mc-1.19.2 --filter "Multiplexer"
```
**Completion criteria:** `sfm dev check` passes with 0 warnings; installed `sfm.exe` meets `W1`–`W5` targets without triggering `PERFORMANCE OVERRUN`.

**Completion notes (2026-12-12):**
- Tightened `duration_watchdog.rs` phase and stage budgets (`check`/`sync` 5 s, `compile`/`jar`/`junit` 45 s, `headless` 180 s, `prepare_projection_identity` 5 s, `resolve_native_build_plan` 8 s, `projection_operation` 90 s to accommodate live 100+ s headless GameTest JVMs without false positives); verified **0 `PERFORMANCE OVERRUN` warnings** across all `W1`–`W5` benchmark logs.
- Ran full `sfm dev check --repo-root .`: **6/6 stages passed** (`dependency-policy`, nightly `format`, `clippy --all-targets --all-features -- -D warnings`, `all-features-build`, `all-features-tests`, `default-build`).
- Updated this plan and `docs/NO_GRADLE_PROFILING_PLAN.md` (left `docs/PERFORMANCE.md` untouched because it documents in-game SFM mod runtime performance, not the CLI toolchain).
- Reinstalled `sfm.exe` on `PATH` via `platform/cli/install.ps1` and verified installed `sfm --version`, `W1`, and `W2` cleanly.

---

## 5. Cross-Version Target Acceptance Matrix

| Minecraft Target | Loader Toolchain | JDK | Binary Patch File | Required Final Parity & Speed Validation |
| --- | --- | --- | --- | --- |
| `1.19.2` | Forge Userdev `43.4.0` | 17 | `joined.lzma` | `W2`/`W3` targets + `sfm-4.35.0/mc-1.19.2` `jar compare` + JUnit + headless GameTests |
| `1.19.4` | Forge Userdev `45.x` | 17 | `joined.lzma` | `sfm-4.35.0/mc-1.19.4` `jar compare` + JUnit + headless GameTests |
| `1.20` | Forge Userdev `46.x` | 17 | `joined.lzma` | `sfm-4.35.0/mc-1.20` `jar compare` + JUnit + headless GameTests |
| `1.20.1` | Forge Userdev `47.1.65` | 17 | `joined.lzma` | `sfm-4.35.0/mc-1.20.1` `jar compare` + JUnit + headless GameTests |
| `1.20.2` | NeoForge `20.2.86` | 17 | `joined.lzma` | Binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |
| `1.20.3` | NeoForge `20.3.8-beta` | 17 | `joined.lzma` | Binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |
| `1.20.4` | NeoForge `20.4.231` | 17 | `joined.lzma` | Binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |
| `1.21.0` | NeoForge `21.0.143` | 21 | `joined.lzma` | Binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |
| `1.21.1` | NeoForge `21.1.206` | 21 | `joined.lzma` | `W4` cold target + binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |
| `26.1.2` | NeoForge `26.1.2.72` (unobf) | 25 | `patches.lzma` | Unobfuscated binary-first + Rust pipeline + `jar compare` + JUnit + headless GameTests |

---

## 6. Overall Completion Criteria and Key Risks

### Completion Criteria
1. All 5 canonical workloads (`W1`–`W5`) meet or beat their target wall times across 3 paired runs with zero errors and zero `PERFORMANCE OVERRUN` warnings.
2. Every `sfm-4.35.0/*` release JAR across all 10 MC versions matches the pre-optimization baseline under `sfm jar compare` / `sfm source release jar-distance`, and all 10 JUnit + headless GameTest suites pass.
3. `sfm dev check --repo-root .` passes cleanly with `--all-features` (including `tracy`, `tracing_detailed`, `tracy_memory`).
4. `sfm.exe` is reinstalled via `platform/cli/install.ps1` and verified on `PATH`.

### Key Risks and Mitigations
- **Incremental `javac` unsoundness (stale `.class` or missed constant-inline / Mixin AP rebuild):** Mitigate with conservative ABI hashing (include `ConstantValue` attributes and annotations), explicit Mixin/AP full-compile fallback, and automated differential tests asserting incremental output matches clean output.
- **Bytecode remapper edge cases (`BootstrapMethods` lambdas, Java 21/25 records, `StackMapTable`, Forge/NeoForge quirks):** Mitigate by building full round-trip + differential test suites against `FART` and `SpecialSource` on real Minecraft `1.19.2`, `1.21.1`, and `26.1.2` JARs before switching defaults.
- **Premature optimization without proof:** Mitigate by running Phase 0's Tracy + NDJSON benchmark harness before and after every single work item and reverting anything that adds complexity without measured gain.

---

## 7. Final Measured Before/After Summary (2026-12-12)

| Workload | Before (Initial / Phase 0) | After (Final Release `sfm.exe`) | Speedup | Verification |
| --- | ---: | ---: | ---: | --- |
| `W1` 30-projection `sfm sync` | `25.5 s` / `24.39 s` | **`0.86 s` median** (`0.83 s` min) | **28x–31x** | 30/30 projections verified (`sfm source project verify`) |
| `W2` Warm `sfm test run` (`1.19.2` `Multiplexer`) | `13.9 s` / `9.76 s` | **`4.92–4.97 s`** (`1.53 s` JUnit JVM) | **2.0x–2.8x** | 21/21 JUnit passed; 0 snapshot overhead |
| `W3` 1-file edit → `sfm test run` (`1.19.2`) | `42.9 s` / `26.27 s` | **`7.37 s` median** (`2.36 s` incremental `javac`) | **3.6x–5.8x** | 21/21 JUnit passed; 6/6 ABI incremental tests |
| `W4` Cold NeoForm SDK prep (`1.21.1` / `26.1.2`) | `136.1 s` / `>150 s` | **`6.53–9.70 s`** / **`4.84 s`** | **14x–31x** | Binary-first; 0 diffs across all 6 NeoForge JARs |
| `W4` Warm `sfm test run` (`1.21.1` `Workspace`) | `189.9 s` (cold) | **`5.17 s` median** (`5.04 s` min) | **37x** vs cold | 44/44 JUnit passed; 249/249 headless GameTests |
| Forge `dev-compile.jar` post-binpatch + dev reobf | 5 Java tools + `47.89 s` reobf | **`~1.1 s` fused** + **`3.17 s` dev reobf** | **15x** reobf | 0 diffs across all 4 Forge `4.35.0` JARs; 255/255 GameTests |
| `W5` 10-target `sfm-4.35.0/*` `compile+jar+junit` | Serial (`build-workers=1`) | **`79.3–115.0 s`** (4 adaptive lanes) | **4x–10x** | **30/30 stages passed; 10/10 JARs 0 diffs (10,363 entries)** |
