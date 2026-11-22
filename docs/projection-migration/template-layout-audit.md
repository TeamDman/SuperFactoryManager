# Minecraft projection layout audit

21 November 2026. The original inventory was taken at `16d966dbb`. The working tree now uses the template's relative path as the default output path. To change a projected `settings.gradle`, edit [the root settings template](../../platform/minecraft/core-liquid-template/settings.gradle). Its five former inputs have been consolidated there. [Contributor workflow](../source-projection-contributor-guide.md#put-a-project-file-in-the-template)

## Manifest, sync and check

| Command under `sfm-propagate-changes source project` | Scope | Effect |
| --- | --- | --- |
| `manifest` | One or more authored files and projections. Omit either selector to include all. | Writes selected changes and removes known omitted outputs. `--dry-run` previews that selection. It checks dirty paths before writing. |
| `sync` | One complete named projection. | Writes selected changes and removes known omitted outputs. `source project dry-run` previews the whole project. |
| `check` | One complete named projection. | Reads generated output, verifies selected bytes and source membership, and fails on differences, including a stale root file explicitly omitted by its template. |

The generator protects unrelated local files. Omitting a known path by turning off its feature is different from deleting its last authoring rule or template. In the latter case there is no previous-output manifest from which to infer ownership. [Named sync](../../platform/cli/sfm-propagate-changes/src/source_projection/sync.rs) · [Scoped manifestation](../../platform/cli/sfm-propagate-changes/src/source_projection/manifestation.rs)

## Where to edit

| Project path | Authored input and membership |
| --- | --- |
| `build.gradle`, `settings.gradle` | Both are at the template root. Build conditionals cover the locked Gradle bootstrap and `lockfile-features.gradle`. Settings conditionals choose the per-target project identity and the locked 26.1.2 bootstrap. Frozen release and JUnit preparation compare the rendered build script against the original release digest and bind the authored template separately. [Build template](../../platform/minecraft/core-liquid-template/build.gradle) · [Frozen role check](../../platform/cli/sfm-propagate-changes/src/source_projection/frozen_recipe_project.rs) |
| `Run-ClientProgramSigningPuppet.ps1`, `Run-PacketInspectionPuppet.ps1`, `Run-TouchDisplayTerminalPuppet.ps1` | Each lives at the template root and declares its own version and feature guards. The current catalog includes them in dev 1.19.2 and 1.19.4. Run the generated copies with the control directory for the active session. [Packet inspection guards](../../platform/minecraft/core-liquid-template/Run-PacketInspectionPuppet.ps1) · [Testing guide](../touch%20display%20and%20client%20manager%20testing.md) |
| `Run-SelectedGameTests.ps1` | The template-root file runs the Gradle wrapper in a generated project. The platform-level command accepts `-Projection` and invokes the Rust CLI. Both interfaces have callers. [Projected launcher](../../platform/minecraft/core-liquid-template/Run-SelectedGameTests.ps1) · [Platform launcher](../../platform/minecraft/Run-SelectedGameTests.ps1) |
| `intellij-java-code-style.xml`, `codestyles/Default.xml` | One authored XML at the template root supplies both filenames. All 20 historical witnesses include both paths. [Style source](../../platform/minecraft/core-liquid-template/intellij-java-code-style.xml) · [Original comparison](../tasks/sfm-core-liquid-oracle-workflow-history-through-20261005.md#L273) |
| `sfm.audit_rules`, `gradle/sfm-pinned-jbr.ps1` | Each template lives at its output path. A leading guard controls membership. The JBR helper uses a target condition for its 1.19.2 implementation. [Audit rules](../../platform/minecraft/core-liquid-template/sfm.audit_rules) · [JBR helper](../../platform/minecraft/core-liquid-template/gradle/sfm-pinned-jbr.ps1) |
| `src/…` | Four Java files for GameTest infrastructure now declare their own membership. The same mechanism works for new text files. Multiple leading `project_file_if` or `project_file_unless` guards must all pass. A failed guard omits the file. A selected file can intentionally render to zero bytes. [Java example](../../platform/minecraft/core-liquid-template/src/gametest/java/ca/teamdman/sfm/gametest/SFMGameTestInfrastructure.java) |

## Files beside the template

- Each named project gets its own `gradle.properties` from the template. The former platform-level copy described the 4.34.0 release for Minecraft 1.19.2 and was removed. Milestone cleanup now uses the published GitHub release title. Historical candidate locks use the committed preset’s release version or, for presets that inherited it, the properties blob in the locked Git commit. The verifier still checks each candidate project’s own file. [Milestone cleanup](../../platform/pwsh/milestone-cleanup.ps1) · [Candidate-lock verifier](../../platform/cli/sfm-propagate-changes/src/source_projection/candidate_lock.rs)
- `jar artifact-audit` reads the platform toolchain lock for the catalog checkout. To compare two JARs from that checkout, pass both `--gradle-jar` and `--rust-jar` to `jar compare`. Version branches retain their Gradle-based default filenames. [Artifact audit](../../platform/cli/sfm-propagate-changes/src/jar_build/engine.rs) · [JAR comparison](../../platform/cli/sfm-propagate-changes/src/jar_build/engine_mappings_compare_artifacts.rs)
- **`feature-definitions.json`** registers 214 features, their supported targets and prerequisites. **`projections.json`** chooses the Minecraft version, environment and features for 74 named projects. **`project-inputs.json`** contains target loader/JDK metadata and the remaining explicit file mappings. All three now live at platform level. [Feature registry](../../platform/minecraft/feature-definitions.json) · [Catalog](../../platform/minecraft/projections.json) · [Remaining mappings](../../platform/minecraft/project-inputs.json)
- **`projection-oracles.json`** binds 20 historical release and dev contexts to Git commits, trees and comparison policy. The other catalog entries can be checked against their generated outputs. [Historical bindings](../../platform/minecraft/projection-oracles.json)
- **`sfm-toolchain.lock.json`** at platform level describes Forge 1.19.2 for worktree-based commands. Named projections select among 24 lock inputs. None was byte-identical to the platform copy in the audit. Plain 4.34.0 for 1.19.2 uses schema 2 and dev uses schema 4. [Dependency lookup](../../platform/cli/sfm-propagate-changes/src/dependency_inventory.rs#L48)
- **`build-configuration/`** holds released-native recipes for ten targets and NeoForm pipelines for six. Each has a historical 26.1.2 companion. The six current pairs and one historical pair repeat a recipe ID and full source-lock identity. A shared binding could remove that duplication while preserving the distinct execution steps and original lock bytes. [Released recipe](../../platform/minecraft/build-configuration/released-native.json) · [NeoForm pipeline](../../platform/minecraft/build-configuration/nfrt.json)

## Remaining layout work

The manifest now has 2,249 explicit source rules (down from 2,253) and 84 project-file mappings (down from 161). The 68 single-input Gradle files that moved to `gradle/` had identical membership across all 74 projections. Two of those files retain conditions inside their bodies. [Gradle templates](../../platform/minecraft/core-liquid-template/gradle/)

The private `build/` and `assets/` directories still hold variants. Of the remaining project-file mappings, 62 have a single input whose path is pinned by the native release recipes. Moving those files requires resolving the historical recipe path to the new template and verifying the original digest, as the root `build.gradle` now does. Other entries cover aliases, binary versions and frozen locks. The Windows wrapper bootstrap also checks the authored `build/versions/` prefix, and container planning checks for `/build/lockfiles/`. Many remaining `src/` rules already have the same input and output path and can migrate independently to file guards. [Frozen role check](../../platform/cli/sfm-propagate-changes/src/source_projection/frozen_recipe_project.rs) · [Wrapper transformation](../../platform/cli/sfm-propagate-changes/src/source_projection/core_inputs.rs) · [Container lock selection](../../platform/cli/sfm-propagate-changes/src/container_build/planner.rs)

## Before-change baseline

A scoped dry-run checked 302 Gradle, launcher and XML outputs across all 74 projects. All 302 matched. On a full 1.19.2 dry-run, plain 4.34.0 had all 1,143 files current. Dev had 2,987 of 2,988 current. Its generated lock lacked the Linux JBR SDK entry and platform-specific Vox JDK settings already in the authored schema-4 lock. This pre-existing difference is independent of the template relocation.

## Verification after migration

A scoped `manifest --dry-run` selected 81 authored files across all 74 projections. All 5,592 selected outputs matched. The two root Gradle scripts reproduce their previous generated bytes, including the five former `settings.gradle` variants. The 68 moved Gradle inputs match their original Git blobs. The only generated edit was the relocated metadata path in 49 JBR helpers.

Full `source project check` runs verified all 11,463 files in the ten `sfm-4.34.0` release projects, including all 1,143 files in `mc-1.19.2`. A full dev 1.19.2 dry-run still reports the pre-existing toolchain-lock difference described above.

The locked, offline all-features Rust suite passed 2,643 tests, with 30 ignored. On Rust 1.100, `check-all.ps1` stops at Clippy on 210 diagnostics in five lint categories already present at the starting revision. A second Clippy run with those five lints allowed completed successfully.
