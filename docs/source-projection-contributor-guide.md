# Build and edit a projected Minecraft version

## Author an SFM projection

Each projected file is authored under `platform/minecraft/core-liquid-template/`. Its contents and leading directives describe how it varies by target and feature. The catalog is `platform/minecraft/projections.json`. Generated projects live under `platform/minecraft/projections/<projection-key>/`. Edit the file at its project-relative path in the core. SFM reads template directives from that file directly.

The catalog selects the Minecraft version and fine-grained features explicitly. A key's spelling does not select behavior. For example, `sfm-4.34.0/mc-1.19.2` reproduces the pinned previous release; `sfm-dev/mc-1.19.2` reproduces that version's pinned unpublished development state. Development features differ across versions. They are not all replaced with the 1.19.2 feature set.

From the repository root, use the current installed CLI:

```powershell
sfm-propagate-changes --output-format json source list --repo-root .
sfm-propagate-changes --output-format json source show --repo-root . --projection sfm-dev/mc-1.19.2
sfm-propagate-changes --output-format json source oracle next --repo-root .
sfm-propagate-changes --output-format json source oracle status --repo-root .
```

`next` uses the incremental index. `status` performs the full comparison against pinned Git oracles. Git is comparison evidence, not a production rendering fallback. Use `source render` to inspect a selected template and `source project dry-run` to inspect output changes before writing.

Generate and check one exact catalog project:

```powershell
sfm-propagate-changes --output-format json source project dry-run --repo-root . --projection sfm-dev/mc-1.19.2
sfm-propagate-changes --output-format json source project sync --repo-root . --projection sfm-dev/mc-1.19.2
sfm-propagate-changes --output-format json source project check --repo-root . --projection sfm-dev/mc-1.19.2
```

The `check` report compares generated files with the catalog and template bytes captured by that invocation. It also checks that every file under the projection’s `src/` belongs to the selection. Run it again after editing an input to compare against the new contents.

### Write a template expression

SFM recognizes control directives on their own lines. Use `if`, `elsif` and `else` to select text using boolean feature or target flags. Prefix a flag with `!` to negate it. In an expression such as `features.a or features.b and features.c`, `and` groups the last two flags together. Use `case` and `when` to match a reflected string such as `minecraft_version` or `projection.mod_version`. The same boolean expressions work in file membership and path directives.

Use `@@sfm.<path>@@` to insert a reflected string or boolean in a line of ordinary source. For example, `mod_version=@@sfm.projection.mod_version@@` in `gradle.properties` writes the SFM version from the catalog. Java templates can use `@@sfm.registry.label_gun.java_field@@` to insert the registered field name. SFM reports unknown paths during rendering. Ordinary braces, including Java's `{{1, 2}, {3, 4}}` array initializer, are copied literally.

### Apply a conditional JSON patch

Put `{% json_patch %}` on the first line to write the whole file as an RFC 6902 operation array. The initial document is `null`. Set the root with an empty path, then apply the operations for each enabled feature. An empty array produces `null`.

```text
{% json_patch %}
[
  {"op": "add", "path": "", "value": {"libraries": ["core"]}}
{% if features.mekanism_producer_outputs %}
  ,{"op": "add", "path": "/libraries/-", "value": "mekanism"}
{% endif %}
]
```

If most projections share an existing document, write the base JSON first. Then put the marker and patch inside the branch that changes it.

```text
{"libraries": ["core"]}
{% if features.mekanism_producer_outputs %}
{% json_patch %}
[{"op": "add", "path": "/libraries/-", "value": "mekanism"}]
{% endif %}
```

Each active marker starts a new patch array. Operations run in source order. A missing target or failed `test` stops rendering before the file is written. With no active marker, an empty patch, or only successful `test` operations, the renderer preserves the base text. A patch that writes a value produces two-space-indented JSON with LF line endings and preserves object member order. The `line_endings crlf` and `no_final_newline` directives still apply. [JSON Patch operations](https://www.rfc-editor.org/rfc/rfc6902) · [JSON Pointer paths](https://www.rfc-editor.org/rfc/rfc6901)

### Put a project file in the template

Use the path you want the generated project to have. For example, edit `core-liquid-template/settings.gradle` to change `settings.gradle` in a projection. Gradle creates `build/` when someone builds a generated project. Minecraft resources belong at their actual output paths, such as `src/main/resources/assets/sfm/`.

Build configuration is split by purpose. For example, edit `gradle/dependencies.gradle` for dependencies and `gradle/plugins.gradle` for plugin application. Each projected file contains the choices for its Minecraft target. The wrapper and source-exclusion lists also live under `gradle/`. [Gradle templates](../platform/minecraft/core-liquid-template/gradle/)

Open the corresponding file in the template to edit a Gradle property, a Java class, or a resource. The same rule applies to `gradle/wrapper/gradle-wrapper.jar`. Its first line, `{% project_file_encoding base64 %}`, tells the renderer to decode the selected body into the binary JAR. A binary shared by every target can live at its ordinary path as raw bytes.

To generate a text file only in certain contexts, place `project_file_if` on its first line. Use more leading guards when all conditions must hold. The following guards select a launcher on two Minecraft targets when its runtime is enabled.

```text
{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime %}
```

A false `project_file_if` omits the entire file. Use `project_file_unless` to omit it when a condition is true. Guard lines disappear from the output. Use ordinary `if` or `case` blocks for differences inside the file. An empty rendered body still produces a file when its guards pass. Use `{% no_final_newline %}` inside a branch when that version of the file ends without a newline. Use `{% line_endings crlf %}` inside a branch when that version needs Windows line endings.

When the same logical file changes location between projections, put it at its usual output path in the template. Use a leading `project_file_path_if` or `project_file_path_unless` to select a different project-relative destination. For example, a template at `src/generated/resources/data/minecraft/recipe/example.json` can switch to the `sfm` namespace when a projection enables it.

```text
{% project_file_path_if features.recipe_namespace 'src/generated/resources/data/sfm/recipe/example.json' %}
```

The default destination is the template's own path. Each condition takes one quoted destination. At most one destination condition may match in a projection. Membership guards can still omit the file altogether. Select the authored file with `manifest --file` to refresh its active destination and remove stale copies at the other declared destinations. The [disk reset recipe](../platform/minecraft/core-liquid-template/src/generated/resources/data/sfm/recipes/disk_reset.json) also handles Minecraft's change from `recipes/` to `recipe/`.

Import the shared [IntelliJ Java code style](../platform/intellij-idea/intellij-java-code-style.xml) into the IDE once. The project generator does not distribute the scheme.

### Verify the catalog

Run `sfm-propagate-changes source project verify --repo-root .` to compare every selected output and omission with the files on disk. It reads the authored tree once and passes that snapshot to Rust workers. Use `--jobs` to set the maximum number of projections checked together. A stale generated Java file, changed output or missing file fails the command.

The catalog's `environment` determines which generated files belong in Git. A `dev` projection such as `sfm-dev/mc-1.19.2` must be ignored, and its directory must contain no paths in Git's index. A `release` projection such as `sfm-4.34.0/mc-1.19.2` must allow Git to see each selected output, including newly generated files that have yet to be staged. For example, an ignore rule matching `*.java` can hide a new release source even when its bytes are correct. Gradle's own `build/` products can stay ignored.

The verifier uses `gix` to evaluate the worktree's ignore rules, repository excludes and configured global excludes. It checks a synthetic filename under each projection root as well as the selected output paths. Writers also check existing files they would remove because a template condition omitted them.

Add new release checks as Rust subcommands. Call the underlying operation when another check needs it. Resolve the working directory, homes and environment at startup and pass those inputs to the operation. Keep parsed inputs and cached results within the invocation. Each projection reports its duration through tracing. The CLI writes an NDJSON log under the selected cache's `logs` directory.

### Refresh selected files

Use `manifest` to refresh specific input files in one or more projects. Pass a path relative to the template root. Repeat either option to select several. Omit an option, or pass a quoted `'*'`, to select all. `manifest --dry-run` previews the same selection. `sync` updates a whole named project, and `check` verifies it without writing. All three account for files that the current feature selection explicitly omits.

```powershell
sfm-propagate-changes source project manifest --repo-root . --file src/main/java/ca/teamdman/sfm/SFM.java --projection sfm-dev/mc-1.19.2
sfm-propagate-changes source project manifest --repo-root . --file src/main/java/ca/teamdman/sfm/SFM.java --projection '*'
sfm-propagate-changes source project manifest --repo-root . --file '*' --projection '*' --dry-run
```

Git status protects dirty selected outputs when their bytes would change. Identical outputs need no write. Ignored development outputs are disposable and can be regenerated.

Bare `--allow-dirty` permits replacing dirty outputs within the selected write set. Add a repository-relative file or directory to restrict that override, for example `--allow-dirty platform/minecraft/projections/sfm-4.34.0/mc-1.19.2/src/main/java/ca/teamdman/sfm/SFM.java`. The override never selects additional files. Review the diff before using it. A second manifestation may need this override because the first changed tracked output files.

### Hydrate contributor changes before merging

1. Keep the contributor's generated-file PR available for review. Do not merge it into the canonical branch yet.
2. Create a hydration PR that includes the original contribution and applies its intent to the core templates.
3. Verify the affected enabled and disabled feature contexts. Manifest their outputs, using a scoped dirty override only when needed.
4. Review the generated diff against the original contribution. Merge the hydration PR only when the core and outputs agree.

There is no automatic inverse transform from Java edits to core templates. There is no generation-history manifest or reconciliation step. If the core already renders the contributor's exact bytes, manifestation leaves those bytes untouched.

Each generated root has ordinary Java, resources, build scripts and a Gradle wrapper. Contributors can use that standalone Gradle project without Rust. Automated work in this repository must follow `docs/AGENTS.md`: use native Rust build tooling rather than executing Gradle. Native `source project compile` and `jar` take exactly one of `--released-recipe <exact-recipe-id>` or `--dependency-profile rust-toolchain`, plus `--java-home <approved-sdk-directory>`. Release recipes retain their original locks. Development builds use the selected project's captured schema-4 profile; they do not borrow a release recipe or fabricate a version branch.

The following native-build and latency results are historical evidence from the
[oracle workflow](tasks/sfm-core-liquid-oracle-workflow-plan.md). They describe its
recorded SDKs, binaries and source snapshots before later normalization. They do
not qualify the CLI installed on 17 November or current candidate artifacts; use
the [current candidate ledger](projection-migration/release-readiness.md).

At that checkpoint, the development native route passed compilation and packaging for all ten supported Minecraft targets using the recorded CLI. Older installed executables may lack these routes. The first NeoForm development build exposed a graph-boundary mismatch. Its narrow correction passes retained 1.20.2 and 26.1.2 graph checks, the full v41 Rust gate, fresh installation and all six NeoForm development JAR builds. Consult `source project jar --help` and the active plan before choosing a route. A successful JAR build does not establish a named native application-launch contract.

At that checkpoint, all 20 required text comparisons and generated-output checks passed. All ten previous-release native JARs pass practical published-JAR inventory checks, and all ten development JARs compile and package. Three representative partial-feature builds, the final Rust gate and CLI installation also pass. The recorded CLI's twenty unchanged launches measured 963 ms p95; ten earlier real edit cycles measured 972 ms p95. Explicit content-index initialization remains separate at 4.76 seconds. Text matching does not prove compilation, GameTest execution, gameplay compatibility or publication readiness. Follow the [completed oracle workflow plan](tasks/sfm-core-liquid-oracle-workflow-plan.md) for per-target evidence and operational readiness.

### Build a current projection without Gradle

From the repository root, replace the SDK placeholder with an existing approved Java 17 SDK directory:

```powershell
sfm-propagate-changes --output-format json source project jar --repo-root . --projection sfm-4.34.0/mc-1.19.2 --released-recipe sfm:released-native-inputs/4.34.0/1.19.2@1 --java-home '<approved-java-17-sdk>'
sfm-propagate-changes --output-format json source project jar --repo-root . --projection sfm-dev/mc-1.19.2 --dependency-profile rust-toolchain --java-home '<approved-java-17-sdk>'
```

These are separate alternatives, not two required steps. Release builds check existing generated outputs; synchronize them first if the check reports missing or stale files. Development builds can regenerate their declared ignored destination. Keep contributor edits in tracked release projections or authored templates, not disposable development outputs. Neither command launches Minecraft or runs GameTests. Inspect the returned build receipt rather than treating a preflight receipt as compilation evidence.

### List projections and launch a client

From the repository root:

```powershell
sfm-propagate-changes --output-format json source list --repo-root .
sfm-propagate-changes run client --projection sfm-dev/mc-1.19.2
sfm-propagate-changes run client --projection sfm-4.34.0/mc-1.19.2
```

For a compact PowerShell listing:

```powershell
(sfm-propagate-changes --output-format json source list --repo-root . | ConvertFrom-Json).projections |
    Select-Object projection_key, minecraft_version, environment
```

`jar build/plan`, `run`, `test`, `game-test` and `puppet` commands require
`--projection`. Use an exact catalog key or a quoted glob such as `'sfm-dev/*'`.
Hotswap and artifact lookup require exactly one match. The former `--branch`
option is removed, not aliased. Use `--repo-root` to select another checkout. Otherwise,
the command discovers the current Git root. The selected catalog entry supplies
the generated sources. Development entries use their dependency profile;
previous-release entries retain their original pinned dependency recipe. The command uses
the native Rust build pipeline and resolves its approved JDK automatically;
`--java-home` remains available for an explicit compatible SDK.

Runtime files and saves live under the selected projection's run directory.
Existing saves in version-branch checkouts are not moved or reused. Development
source outputs remain disposable; edit the core templates.

The native route handles Forge and NeoForm runtime preparation. NeoForm retains
ownership of its prepared inputs through launch; its held-input adapter currently
requires Windows. Release outputs must match
their templates; the launch command does not overwrite contributor edits.
It never falls back to a version branch or Gradle.
Genuine Git branch operations keep their branch selectors. Dependency editing,
publishing and managed-installation commands are separate from this cutover.

### Compile, test and hotswap a projection

Run these from the repository root:

```powershell
sfm-propagate-changes jar build --projection sfm-dev/mc-1.19.2
sfm-propagate-changes run compile --projection sfm-dev/mc-1.19.2
sfm-propagate-changes test list --projection sfm-dev/mc-1.19.2
sfm-propagate-changes test run --projection sfm-dev/mc-1.19.2
sfm-propagate-changes game-test list --projection sfm-dev/mc-1.19.2
sfm-propagate-changes run server --projection sfm-dev/mc-1.19.2
sfm-propagate-changes run data --projection sfm-dev/mc-1.19.2
```

For hotswap, start `run client --projection sfm-dev/mc-1.19.2 --hotswap`.
Edit the core templates, then run
`run hotswap --projection sfm-dev/mc-1.19.2` in another terminal.
Compilation and class lookup use the selected projection's completed build plan.
The client must expose the matching JDWP port; use `--port` for a non-default port.

Puppet artifact directories and matrix entries are keyed by projection, so two
feature combinations for the same Minecraft version do not share captures.

`--dry-run` prepares the complete runtime without opening Minecraft. It still
compiles sources and acquires missing pinned inputs. `--smoke` requires the
smoke harness in the selected projection. Historical releases without that
harness support ordinary launching, not that readiness test. Consult the
[launch validation plan](tasks/projection-native-client-cutover.md) for tested
targets and pending checks.

### Use the projection tasks in VS Code

Open `platform/minecraft` as the VS Code folder to use its `SFM:` tasks. Each task
asks for an exact projection key and passes the repository root explicitly to the
Rust CLI. The default is the declared `sfm-dev/mc-1.19.2` entry; change it to the
projection you intend to build or run. Preview and synchronize the selected
projection after editing the core templates. These tasks require a current
`sfm-propagate-changes` executable on `PATH`.

For Java debugging, start `SFM: Run Client with JDWP`. Once the client is running,
use the attach configuration and enter the same projection key. It attaches on
localhost port 5005 and reads Java sources from that projection. The folder's
settings disable automatic Gradle import; the core template tree is authoring input,
not a Java source root.

The selected GameTest task also asks for a test selector. The equivalent wrapper
requires both the projection and selector, and works from any current directory:

```powershell
./platform/minecraft/Run-SelectedGameTests.ps1 -Projection sfm-dev/mc-1.19.2 -Pattern 'sfm:*'
```

For additional native runtime options, use `game-test run-server --help` and
invoke the CLI directly.

### Prepare release metadata for review

The release comparison uses the previous published version as its baseline. [How we review a proposed release](CONTRIBUTING.md#how-we-review-a-proposed-release)

Select one exact catalog projection and state the expected release version:

```powershell
sfm-propagate-changes --output-format json source release plan --repo-root . --projection sfm-4.35.0/mc-1.21.0 --expected-mod-version 4.35.0
```

Omit `--repo-root` to discover the containing checkout. Explicit roots may be
absolute or non-traversing relative paths; parent (`..`) components are rejected.

The command checks that the requested version matches the catalog entry’s
`mod_version`, the rendered Gradle properties and one nonempty changelog
section for that version. It also checks the release environment and current
generated files. It reads the selected
projection's retained rendered inputs; branch names, global JAR settings and the
flat Minecraft source tree supply no fallback. Stale or absent projections are
reported without synchronization.

The result records source metadata and input hashes. Target ID `1.21.0` remains
separate from upstream Minecraft version `1.21`. The package loader comes from the
validated build target; provider compatibility labeling is not selected here.
Artifact readiness remains `not_assessed`: no compilation, JAR inspection,
provider request, tag or publication occurs. Normal CLI logging remains enabled;
automatic logs use the CLI application directory independently of invocation CWD.
An explicit `--log-file` retains its usual caller-selected destination.

Catalog checkouts reject legacy provider, collection and tag commands. Use the
projection-specific preparation route below. Explicit historical checkouts retain
their legacy workflows. The [migration plan](projection-migration/plan.md) records
qualification and the remaining release evidence.

### Prepare provider handoffs from one native artifact

After a native release JAR build, inspect its exact artifact and provider handoff:

```powershell
sfm-propagate-changes --output-format json source release prepare --repo-root . --projection sfm-4.35.0/mc-1.19.2 --expected-mod-version 4.35.0 --jar "build/libs/release-review.jar" --curseforge-game-versions "./offline-game-versions.json"
```

`--jar` is relative to the selected projection and must name a direct `build/libs`
JAR with its native packaging receipt. Older artifacts without that receipt need a
native rebuild; a matching filename does not qualify them. Preparation rechecks
current selected inputs, recipe/producer identity, retained artifact bytes and
archive metadata. The receipt records local native provenance; it is unsigned and
cannot authenticate evidence against a writer who can fabricate both files.

Receipt creation never replaces an existing record. On Windows, an exclusive
writer blocks readers until it writes, syncs and closes the receipt; the filename
is visible while writing. Failure can leave partial or complete bytes. Independent
verification decides whether the record qualifies. Preserve failed records and
use a fresh `--output-name` for another build. Unix uses create-only atomic rename.

The provider catalog is an explicitly supplied JSON array of CurseForge
`id`, `name` and `gameVersionTypeID` observations. Missing or ambiguous mappings
are rejected. Its hash is reported; no freshness or remote existence is inferred.
Creation is the default. To prepare amendments, add `--operation amend`,
`--modrinth-version-id <existing-version>` and
`--curseforge-file-id <existing-file>`. Both existing IDs are required; no latest
object is selected automatically.

The result contains provider payloads and proposed collection/tag records. Git status and an existing tag object are reported for review; these observations
do not qualify source-to-commit binding or authorize tag creation. Preparation performs no copy,
tag creation, provider request or publication. Normal cache-home logging
remains enabled.

### Review one feature at a time

The versioned catalog in `platform/minecraft/projections.json` has a `features` map for available features, supported targets and prerequisites. Its sibling `projections` map declares the Minecraft version, SFM `mod_version`, environment and enabled features for each project. A projection can carry an `oracle` that identifies its historical Git baseline. The template writes the declared SFM version into `gradle.properties` with `@@sfm.projection.mod_version@@`. When preparing another release, carry forward the features it should ship and add a changelog section for its version. The file at each project-relative path in the core declares its own membership.

1. Add a separate development entry in `platform/minecraft/projections.json`, using a nested key under `sfm-dev/`. Copy the relevant version's context, then change its explicit feature list. Keep the existing 20 oracle contexts unchanged.
2. Run `source show`, `source project dry-run`, `sync` and `check` with the new exact key. Unknown flags, unsupported targets and missing prerequisites fail validation; do not widen prerequisites simply to silence a failure.
3. Compare the generated Java and resource files with the corresponding release or dev-all projection. Review ordinary output, not just template branches. Exclude provenance and build outputs from the code review diff.
4. Compile or package the experimental context through its supported native route. A successful render does not prove that providers, registrations and imports compile together.

Ownership receipts record the digest of the authored file inventory as `authored_source_inventory_sha256`. Version 1 receipts also recorded `project_inputs_sha256`, which identified a separate manifest in older checkouts. The reader preserves that historical field for verifying archived evidence.

Changing the catalog invalidates retained build receipts that bind its full hash. Use separate keys to keep feature combinations available side by side. Do not change the catalog or authored inputs during a running build. Experimental contexts do not add to the 20 required release and dev-all acceptance rows.

For contributor edits, follow the hydration PR procedure above before regenerating or merging.

## Find whitespace-only simplification candidates

For an assigned Java file, the worker loop is read-only:

```powershell
sfm-propagate-changes --output-format json source simplify verify --repo-root . --file src/main/java/ca/teamdman/sfm/common/resourcetype/ItemResourceType.java --summary
```

Use `--summary` in worker assignments. It performs the same complete checks but
returns the outcome, failed contexts and bounded whitespace examples. Successful
contexts and pairwise code differences are omitted from this compact report.
Examples are a sample, not an exhaustive edit list. Omit `--summary` when you
need the complete evidence report. Do not print the complete report into a worker
conversation merely to find its next whitespace edit.

This renders the current template in memory and compares complete Java with
the immutable commit and path in the projection's `oracle` in `projections.json`. Exit 0 means
all selected oracle comparisons passed (exact or whitespace-only); it does not
mean all candidate gaps were eliminated. Inspect `all_oracles_verified`,
`pairs_with_whitespace_candidates`, `simplification_complete`, and diagnostics.
Candidate gaps can be alignment artifacts between genuinely different methods.
Never distort formatting merely to force their count to zero.

For a custom projection already committed in Git, supply `--projection KEY`
and `--baseline-commit FULL_COMMIT_SHA`. Its committed catalog context
must match the selected context. Branch movement and on-disk projection edits
do not move the pinned oracle. Missing objects, unsupported Java and semantic
changes are not certified. This checks selected contexts, not every possible
feature combination or general program equivalence.

Workers edit only their assigned core file; they neither discover global work
nor synchronize outputs. The coordinator captures the oracle identities before
fan-out, collects per-file evidence, and synchronizes projections after the
batch. This command does not require on-disk projections to be current.

The exact migration checkpoint is tagged
`source-projection-exact-baseline-2026-10-07`. Subsequent normalization is tracked
in the [whitespace normalization plan](tasks/sfm-whitespace-normalization-plan.md).
The SFM.java batch merges a duplicate constructor branch and normalizes
registration spacing, including removing a whitespace-only template conditional.
Seven projection cells intentionally differ from the historical oracle. Its pins and exact
comparison policy remain unchanged; the earlier all-green migration evidence
describes the tagged baseline, not normalized HEAD.

Scan complete generated Java before deciding which template branches to combine:

```powershell
sfm-propagate-changes --output-format json source simplify scan --repo-root . --file src/main/java/ca/teamdman/sfm/SFM.java
```

The default compares all catalog contexts. Repeat `--projection <exact-key>` to
select at least 2 contexts. `--max-regions 128` increases the displayed regions
per pair from the default of 16. Counts remain complete when snippets are limited.

The scanner reads existing projections; it does not generate, format or modify
files. It uses catalog-selected paths and parses each distinct complete Java
source once. It does not certify their origin or freshness. It preserves comment and literal
bytes, including text-block indentation. Unicode escapes and unsupported syntax
remain unverified rather than being treated as equivalent.

Each pair reports `exact`, `whitespace_only` or `code_or_comment_change`.
Whitespace-only whole-file results require matching tokens and syntax-tree shape.
Local whitespace candidates can also appear in otherwise different files. They
include before/after snippets with zero-based, end-exclusive byte ranges and
one-based line numbers. They are review leads, not permission to rewrite a branch.

Check `all_inputs_parsed` and the per-input diagnostics. A successful command
can return an incomplete scan with unparsed inputs. It does not establish that
the core still renders those files, that every possible feature combination was
checked, or that Java compilation and behaviour are equivalent. Use `source
project check` for core freshness. Existing exact oracle checks remain unchanged;
this command does not waive differences caused by later template edits.

## Standalone Gradle projects

Contributors can build the ordinary generated project under `platform/minecraft/projections/<projection-key>/` with its own Gradle wrapper. Rust is not required to edit or build those generated files. Automated work in this repository must not execute Gradle.

| Minecraft targets | JDK major |
| --- | ---: |
| 1.19.2 through 1.20.4 | 17 |
| 1.21.0 and 1.21.1 | 21 |
| 26.1.2 | 25 |

From the selected generated root, contributors can run `./gradlew jar` or `.\gradlew.bat jar`. Development projections may require `-PsfmProfile=rust-toolchain` for their captured bundled dependencies. The native development builds use that explicit profile; they do not prove compilation with the default Gradle profile.

### Validated 4.35.0 visitor build

The `sfm-4.35.0/mc-1.19.2` generated root was copied independently and built with JDK 17 and its Gradle 7.5 wrapper, with Rust and `sfm-propagate-changes` absent from PATH. Main/datagen compilation, the two namespace regression tests and `jar` packaging passed using an existing dependency cache. A cold machine and the other targets have not been tested this way. See the [release validation evidence](tasks/sfm-4.35.0-release-projection-validation.md).

Enter `platform/minecraft/projections/sfm-4.35.0/mc-1.19.2` and select an installed JDK 17. Keep the checked-in wrapper, build scripts and dependency versions. For bounded Windows commands:

```powershell
$env:JAVA_HOME = '<installed-jdk-17>'
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
$visitorGradleArgs = @('--no-daemon', '--max-workers=1', '-Dorg.gradle.jvmargs=-Xmx2G -XX:ActiveProcessorCount=2')
.\gradlew.bat @visitorGradleArgs clean
.\gradlew.bat @visitorGradleArgs compileJava compileDatagenJava
.\gradlew.bat @visitorGradleArgs test --tests ca.teamdman.sfm.test.Issue621RecipeNamespaceTests
.\gradlew.bat @visitorGradleArgs processResources jar
```

Run `clean` in its own invocation: this Forge configuration can prepare Minecraft dependencies under `build/fg_cache` before tasks run; a combined `clean compileJava` removed them and failed. Separate compilation recreated them successfully without source/dependency changes. Existing caches speed dependency resolution but do not prove a cold-machine build. First-time resolution needs access to the wrapper, plugin and dependency repositories. Compilation does not run Minecraft or datagen.

`jar` currently produces a named development archive; its task graph does not include Forge production reobfuscation. Do not treat it as a validated game-ready release. Datagen execution, production reobfuscation and runtime checks remain separate. Automated repository work still requires the active AGENTS rules or an explicit scoped exception.

The twenty-project static audit verifies required scripts, wrapper entry points and literal script references. It does not execute Gradle or prove dynamic dependency resolution. Use the wrapper and profile selected by that exact projection; do not copy build files from another Minecraft version.

## Adoption and historical reference

The flat `platform/minecraft/src` tree and its root Gradle project were retired.
Current tooling reads the core template tree or an explicitly selected rendered
projection. The platform toolchain lock supports worktree-based commands. Each
projection supplies its own Gradle properties.

The snapshot-era `development-baselines`, `development-overlays`, `release-baselines`, `mc-version` and `projection-resources` trees have been retired. The old root `source-projection.json` is retained only as a test fixture. Current commands use `projections.json` and the core template tree.

Historical preset, import, seed and publication commands are grouped under `source legacy`. They exist for explicit work with pre-consolidation checkouts and compatibility tests. Ordinary generation uses `source project`; do not recreate the retired directories in the current checkout. Historical documentation retains old paths as evidence.

The source-projection branch is now `main`, published as the GitHub default branch with the user's authorization. Existing version branches remain available. Native packaging does not establish publication readiness; a future release requires its own review and compatibility evidence.

The authored migration is committed as `b7a61a287`; the ten manifested release roots are tracked in `1eebf2b2b`, following the user's separate commit authorization on 7 October 2026. Development roots under `sfm-dev/` remain ignored. Local partial-feature experiments are not part of the checked-in release snapshot. The migration was pushed as `main`; no mod release was published. The [layout retirement plan](tasks/sfm-projection-retirement-plan.md) records the subsequent cleanup and its validation.

The [archived contributor workflow](source-projection-contributor-guide-history-through-20261007.md) preserves the earlier frozen imports, overlays, candidate and publication notes without deleting their decisions or evidence. Its old paths, progress counts and owner-selection instructions are historical, not the current generation workflow.
