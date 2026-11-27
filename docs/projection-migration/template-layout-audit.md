# Minecraft projection layout audit

Updated 26 November 2026. The original inventory was taken at `16d966dbb`. The working tree now uses the template's relative path as the default output path. To change a projected `settings.gradle`, edit [the root settings template](../../platform/minecraft/core-liquid-template/settings.gradle). Its five former inputs have been consolidated there. [Contributor workflow](../source-projection-contributor-guide.md#put-a-project-file-in-the-template)

## Manifest, sync and check

| Command under `sfm-propagate-changes source project` | Scope | Effect |
| --- | --- | --- |
| `manifest` | One or more authored files and projections. Omit either selector to include all. | Writes selected changes and removes known omitted outputs. `--dry-run` previews that selection. It checks dirty paths before writing. |
| `sync` | One complete named projection. | Writes selected changes and removes known omitted outputs. `source project dry-run` previews the whole project. |
| `check` | One complete named projection. | Reads generated output, verifies selected bytes and source membership, and fails on differences, including a stale root file explicitly omitted by its template. |

The generator protects unrelated local files. Omitting a known path by turning off its feature is different from deleting its last authoring rule or template. When the last template is deleted, remove its obsolete generated copies as part of the same change. [Named sync](../../platform/cli/sfm-propagate-changes/src/source_projection/sync.rs) · [Scoped manifestation](../../platform/cli/sfm-propagate-changes/src/source_projection/manifestation.rs)

## Where to edit

| Project path | Authored input and membership |
| --- | --- |
| `build.gradle`, `settings.gradle` | Both are at the template root. Build conditionals cover the locked Gradle bootstrap and `lockfile-features.gradle`. Settings conditionals choose the per-target project identity and the locked 26.1.2 bootstrap. The root build script applies individual files such as `gradle/dependencies.gradle` and `gradle/plugins.gradle`. Each projection receives the target-specific contents at those paths. [Build template](../../platform/minecraft/core-liquid-template/build.gradle) · [Frozen role check](../../platform/cli/sfm-propagate-changes/src/source_projection/frozen_recipe_project.rs) |
| `Run-ClientProgramSigningPuppet.ps1`, `Run-PacketInspectionPuppet.ps1`, `Run-TouchDisplayTerminalPuppet.ps1` | Each lives at the template root and declares its own version and feature guards. The current catalog includes them in dev 1.19.2 and 1.19.4. Run the generated copies with the control directory for the active session. [Packet inspection guards](../../platform/minecraft/core-liquid-template/Run-PacketInspectionPuppet.ps1) · [Testing guide](../touch%20display%20and%20client%20manager%20testing.md) |
| `Run-SelectedGameTests.ps1` | The template-root file runs the Gradle wrapper in a generated project. The platform-level command accepts `-Projection` and invokes the Rust CLI. Both interfaces have callers. [Projected launcher](../../platform/minecraft/core-liquid-template/Run-SelectedGameTests.ps1) · [Platform launcher](../../platform/minecraft/Run-SelectedGameTests.ps1) |
| `intellij-java-code-style.xml`, `codestyles/Default.xml` | Contributors import one shared XML from the IntelliJ directory. Both former copies have been removed from the generated projects. All 20 historical witnesses still attest to the original Git trees, including both old paths. Current output comparisons exclude those two files. [Style source](../../platform/intellij-idea/intellij-java-code-style.xml) · [Original comparison](../tasks/sfm-core-liquid-oracle-workflow-history-through-20261005.md#L273) |
| `sfm.audit_rules`, `gradle/sfm-pinned-jbr.ps1` | Each template lives at its output path. A leading guard controls membership. The JBR helper uses a target condition for its 1.19.2 implementation. [Audit rules](../../platform/minecraft/core-liquid-template/sfm.audit_rules) · [JBR helper](../../platform/minecraft/core-liquid-template/gradle/sfm-pinned-jbr.ps1) |
| `src/…` | Four Java files for GameTest infrastructure now declare their own membership. The same mechanism works for new text files. Multiple leading `project_file_if` or `project_file_unless` guards must all pass. A failed guard omits the file. A selected file can intentionally render to zero bytes. [Java example](../../platform/minecraft/core-liquid-template/src/gametest/java/ca/teamdman/sfm/gametest/SFMGameTestInfrastructure.java) |

## Flat Gradle scripts

The old project carried dependencies, plugins and other build scripts for all Minecraft versions. To review the new `gradle/dependencies.gradle` for 1.19.2, compare it with the 1.19.2 body **and** the old `versioned-dependencies.gradle` that set its prerequisites and applied it. Projects with locked dependencies still apply `dependencies-from-lock.gradle`. Source exclusion lists follow their source set at `gradle/source-excludes/main-java.txt`, `test-java.txt` and `gametest-java.txt`.

The release-tree tests bind the paths and contents of 141 historical Gradle files to the 25 corresponding flat files for each target. They name missing or extra Gradle paths. For the rest of the tree, each test keeps its original release witness and its documented exceptions. To inspect the Forge 1.19.2 dependency comparison from the repository root, run these commands in PowerShell. [Historical Gradle checks](https://github.com/TeamDman/SuperFactoryManager/blob/a51be0e53c7ef836f1cf2cce14b62896e563e157/scripts/historical_gradle_layout.py)

```powershell
$project = "platform/minecraft/projections/sfm-4.34.0/mc-1.19.2"
git show "e2ba833b:$project/gradle/versioned-dependencies.gradle"
git show "e2ba833b:$project/gradle/dependencies/1.19.2/dependencies.gradle"
Get-Content "$project/gradle/dependencies.gradle"
```

The checkpoint before flattening was `6fa432052`. Each of its 74 catalog projects carried 120 files from the ten version directories and eight dispatcher scripts. Each project now has 12 files in their place. That removes 8,584 projected files across the catalog. All 888 per-target role checks passed, including the 54 projections whose dependencies come from the lockfile. The remaining source, resource and toolchain-lock outputs kept their previous bytes.

The installed CLI checked all 1,850 affected Gradle outputs in a second manifestation dry-run and found no writes. The ten-target JUnit preflight passed, as did 2,640 Rust tests (30 ignored). Whole-project dry-runs still report the same 54 pre-existing local toolchain-lock differences. Strict Clippy reports the same 209 diagnostics as the checkpoint.

## Files beside the template

- Each named project gets its own `gradle.properties`. The [root properties template](../../platform/minecraft/core-liquid-template/gradle.properties) represents the 22 previous inputs. The former platform-level copy described the 4.34.0 release for Minecraft 1.19.2 and was removed. Milestone cleanup now uses the published GitHub release title. Historical candidate locks use the committed preset’s release version or, for presets that inherited it, the properties blob in the locked Git commit. The verifier still checks each candidate project’s own file. [Milestone cleanup](../../platform/pwsh/milestone-cleanup.ps1) · [Candidate-lock verifier](../../platform/cli/sfm-propagate-changes/src/source_projection/candidate_lock.rs)
- `jar artifact-audit` reads the platform toolchain lock for the catalog checkout. To compare two JARs from that checkout, pass both `--gradle-jar` and `--rust-jar` to `jar compare`. Version branches retain their Gradle-based default filenames. [Artifact audit](../../platform/cli/sfm-propagate-changes/src/jar_build/engine.rs) · [JAR comparison](../../platform/cli/sfm-propagate-changes/src/jar_build/engine_mappings_compare_artifacts.rs)
- **`projections.json`** declares each feature's supported targets and prerequisites under `features`. The sibling `projections` map selects a Minecraft version, environment and features for each named project. Twenty entries have an `oracle` that identifies the Git tree used for historical comparisons. The catalog also holds the shared comparison policy. [Projection catalog](../../platform/minecraft/projections.json)
- **`sfm-toolchain.lock.json`** at platform level describes Forge 1.19.2 for worktree-based commands. Named projections render the [project lock template](../../platform/minecraft/core-liquid-template/sfm-toolchain.lock.json), which incorporates the 24 previous inputs. None was byte-identical to the platform copy in the audit. Plain 4.34.0 for 1.19.2 uses schema 2 and dev uses schema 4. [Dependency lookup](../../platform/cli/sfm-propagate-changes/src/dependency_inventory.rs#L48)
- **`build-configuration/`** holds released-native recipes for ten targets and NeoForm pipelines for six. Each has a historical 26.1.2 companion. The released-native and NeoForm recipes pin the bytes of the release lock they were reviewed against. The JUnit dependency preflight checks that release lock even when compiling tests for a development projection. Development NeoForm builds also compare their captured lock to their own preparation receipt. [Release lock check](../../platform/cli/sfm-propagate-changes/src/source_projection/released_native_inputs.rs) · [JUnit release inputs](../../platform/cli/sfm-propagate-changes/src/jar_build/junit_inputs/roles.rs) · [Development NeoForm inputs](../../platform/cli/sfm-propagate-changes/src/source_projection/development_nfrt_dependencies.rs)

## Canonical authoring tree

A new projection walks `core-liquid-template/`. A file defaults to its own relative path. Its leading directives can omit it or select a different destination. SFM conditions select the contents, including the bytes of an encoded binary. Gradle generates its own build directory. Minecraft assets live at their resource paths under `src/`.

The retired `projection-variants/` directory held 354 resource inputs and 135 build inputs. Some resource paths included a content digest as a directory name. Each projected file now has a named source in the template. The former JSON mapping declared 2,241 source paths and 19 project paths. Native build recipes and their supporting evidence live under `build-configuration/`. [Gradle templates](../../platform/minecraft/core-liquid-template/gradle/) · [Native build recipes](../../platform/minecraft/build-configuration/)

## Canonical source tree

At the 22 November layout audit, the template contained 3,107 project files. All used project-relative names. File headers account for 158 alternate resource destinations across recipes, advancements, loot tables and tags. Six Java templates also select a different package directory by target. For example, one [enchanted book copy recipe](../../platform/minecraft/core-liquid-template/src/generated/resources/data/sfm/recipes/enchanted_book_copy.json) selects the singular or plural recipe directory and uses a body conditional for the 26.1.2 ingredient format.

The source and the seven Minecraft 26.1.2 projects used to include two hash-named Minecraft DataGen cache records apiece. Removing those records retired 14 generated files. The remaining lockfile and native recipe digests identify dependency artifacts and verify historical release bytes.

The before-and-after CLI comparison covered all 74 catalog projects. Of the original 96,977 outputs, 96,855 kept their exact bytes. The 108 updated bootstrap files comprise 54 repository scripts, 49 JBR helpers and five settings scripts. The other 14 were the retired DataGen records. A subsequent scoped manifestation found all 202 selected bootstrap files current. Full-project dry-runs found only the 54 local toolchain locks that already differed from their authored inputs before the cutover.

The six Java authors account for 444 class/projection combinations. They reproduce all 381 expected files byte-for-byte and omit the remaining 63. Both plain release families pass the current action-service tree tests. The older 4.35.0 release witness still expects seven tests later moved to extended projects (60 entries across versions). The older extension witness also predates a managed-action change in 12 contexts.

The all-features Rust suite passed 2,639 tests, with 30 ignored. Strict Clippy reported 209 existing diagnostics in the same five categories as the pre-migration build. Clippy passed with those five categories allowed. The installed CLI also passed whole-project checks for 4.34.0 on Minecraft 1.19.2 and 4.35.0 on Minecraft 1.21.1 and 26.1.2.

## Earlier verification of conditional recipe paths

Minecraft reads crafting recipes from their generated resource paths. The native build recipes in `build-configuration/` each record the build inputs and digests for a target. Changing a crafting recipe’s output path does not relocate a native build input.

In the inventory before the recipe migration, 27 pairs of recipe destinations shared the same input across the `minecraft` and `sfm` namespaces. For a given Minecraft target, switching the namespace preserved the recipe bytes. The corresponding advancements also change recipe IDs inside their JSON. All 22 Gradle properties candidates wrote to a single `gradle.properties` destination.

The first two recipes consolidated into individual templates were disk reset and label gun reset. Their headers select the namespace and Minecraft’s singular or plural recipe directory. The body handles the target-specific `category` field and records issues #527 and #621 for the namespaced form. That first conversion removed eight alternate inputs and eight mapping entries. [Disk reset](../../platform/minecraft/core-liquid-template/src/generated/resources/data/sfm/recipes/disk_reset.json) · [Label gun reset](../../platform/minecraft/core-liquid-template/src/generated/resources/data/sfm/recipes/label_gun_reset.json)

Moving the file changes its resource ID, for example from `minecraft:disk_reset` to `sfm:disk_reset`. Source receipts now point to the canonical template.

Across 74 projections, all 148 selected recipes kept their original paths and SHA-256 digests. All 444 alternate paths were absent and explicitly listed as omitted. The scoped manifest dry-run reported zero writes. The full catalog dry-runs found 96,923 current files and the same 54 local toolchain-lock differences recorded before the migration.

Whole-project checks passed in `sfm-4.34.0/mc-1.19.2` (1,141 files) and `sfm-4.35.0/mc-1.21.1` (1,148 files). In a temporary checkout, switching the namespace refreshed the active path and removed the old one. A second run found no changes. A tracked edit at the old path stopped the write.

The locked, offline Rust suite passed 2,652 tests with 30 ignored. The strict Clippy check reported the same 210 diagnostics as the starting revision. Allowing those five existing lint categories produced a passing Clippy run.

## Before-change baseline

A scoped dry-run checked 302 Gradle, launcher and XML outputs across all 74 projects. All 302 matched. On a full 1.19.2 dry-run, plain 4.34.0 had all 1,143 files current. Dev had 2,987 of 2,988 current. Its generated lock lacked the Linux JBR SDK entry and platform-specific Vox JDK settings already in the authored schema-4 lock. This pre-existing difference is independent of the template relocation.

## Verification of the first migration

A scoped `manifest --dry-run` selected 81 authored files across all 74 projections. All 5,592 selected outputs matched. The two root Gradle scripts reproduce their previous generated bytes, including the five former `settings.gradle` variants. The 68 moved Gradle inputs match their original Git blobs. The only generated edit was the relocated metadata path in 49 JBR helpers.

Full `source project check` runs verified all 11,463 files in the ten `sfm-4.34.0` release projects, including all 1,143 files in `mc-1.19.2`. A full dev 1.19.2 dry-run still reports the pre-existing toolchain-lock difference described above.

The locked, offline all-features Rust suite passed 2,643 tests, with 30 ignored. On Rust 1.100, `check-all.ps1` stops at Clippy on 210 diagnostics in five lint categories already present at the starting revision. A second Clippy run with those five lints allowed completed successfully.

## Verification of the variant move

A 66-input manifest dry-run found all 4,824 selected files current across 74 projections. It covered the 64 relocated Gradle inputs and the two bootstrap scripts that reference the sibling variants. Regeneration changed 54 copies of `gradle/repositories.gradle` and five of `settings.gradle`. The only byte changes in those 59 files were the directory references.

Whole-project checks verified 22,896 files across the ten 4.34.0 and ten 4.35.0 plain releases. Each release config still points to the original lock and artifact digests. The historical 4.34.0 oracle for Minecraft 1.19.2 saw the expected 1,141 files. Its 93 Java differences also occur in the generated files from before this move.

Dry-runs of the other 54 catalog projects found 74,027 current files. Each project had one pre-existing difference in its local `sfm-toolchain.lock.json`. The 24 authored lock inputs match their original Git bytes, and their selection rules are identical. The local locks were left in place.

The release-tree tests for both plain release families pass. A separate archive check matches all ten 4.34.0 projects. Its older 4.35.0 witness reports 60 pre-existing source differences and counts ignored log and GameTest files on disk.

The 74 catalog projects had 148 byte-identical IntelliJ exports. Four retired local project directories contained another eight. All were removed after comparing them to the shared import.

The locked, offline all-features Rust suite passed 2,647 tests, with 30 ignored. The installed CLI verified the JUnit inputs for all ten targets. The strict Clippy gate still reports the 210 diagnostics recorded in the first migration.
