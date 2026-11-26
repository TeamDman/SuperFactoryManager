Ahoy!

The single-branch source-projection workflow is experimental. If you are working in a `platform/minecraft/projections/<projection-key>/` project, follow the [generated-project contributor guide](source-projection-contributor-guide.md): generated roots contain standalone Gradle projects, and you may propose edits to generated Java. The guide records the validated 4.35.0/1.19.2 visitor build, prerequisites and remaining limits. Maintainers must reconcile those edits into canonical source before regeneration. The version-branch notes below describe older checkouts.

## How we review a proposed release

Use the native matrix to verify every projection and exercise a release family. For the 4.35.0 candidate, the following invocation checks the catalog, builds a JAR for each of the ten release targets, runs one JUnit and one GameTest selection per target, then compares each successful package with its published predecessor. Each projected `build/libs` directory must have room for the new output name.

```text
sfm-propagate-changes matrix --repo-root . --projection sfm-4.35.0 --check-all-projections --stage check --stage jar --stage junit --stage headless --output-name candidate-review.jar --junit-filter LocalizationEntryArgumentValidationTests --headless-filter sfm:round_robin_by_label --published-inventory published-4.34.0.json --read-workers 8 --build-workers 3 --max-seconds 300
```

Supply the reviewed publisher inventory as a JSON array. Each entry identifies the Minecraft versions (`minecraft`), loaders (`loader`), local download (`local`), publisher page (`source`), byte count (`size`) and published `sha512`. Relative download paths resolve from the inventory file. The package comparison verifies the publisher's size and digest, binds the candidate bytes to the local packaging receipt, and lists the added, removed and changed JAR entries for review. An expected difference is still part of the review. A missing artifact, a failed test, or a run over five minutes makes this command exit unsuccessfully. The time limit lets every stage finish so the report shows where the time went.

The summary records elapsed time and per-stage receipts. The performance target for the complete run is five minutes. Source-only timings and selected JUnit or GameTest results describe their individual checks.

One template edit can update thousands of files. To propose SFM 4.35.0, set each release projection's `mod_version` to `4.35.0`, select the features we intend to ship on that target and describe them in the changelog. Then review what a player would get by upgrading on the same Minecraft version and loader. For Forge 1.19.2, compare the candidate with the published SFM 4.34.0 for Forge 1.19.2. [Release projections](../platform/minecraft/projections.json)

1. **Compare the sources.** Take the previous release's pinned Git commit and project prefix from the oracle bindings. Compare that tree with the exact candidate projection, such as `sfm-4.35.0/mc-1.19.2`. The `source compare-prepare` command accepts a `PinnedGit` input on the left and a `Projection` on the right. Review the added, removed and changed files. Pinning the commit keeps the baseline fixed even when both release projections share a template. [Oracle bindings](../platform/minecraft/projection-oracles.json) · [Comparison command and request format](../platform/cli/sfm-propagate-changes/README-comparison.md)
2. **Compare the JARs.** Build the candidate with `jar build --repo-root . --projection sfm-4.35.0/mc-1.19.2`. Record the published download, the SHA-256 of each JAR and the candidate's packaging receipt. Pass the published JAR as `--old-jar` and the candidate as `--new-jar` to `sfm-propagate-changes source inspect-release`. Inspect added or removed entries, changed classes, resources and mod metadata. ZIP timestamps or compression can change the archive digest even when its contents match. For example, moving a Gradle script should leave packaged recipes intact. A recipe that disappears needs an explanation. [JAR inspection guide](release-inspection.md) · [Build receipt verification](source-projection-contributor-guide.md#prepare-provider-handoffs-from-one-native-artifact)
3. **Decide what ships.** Explain each difference in terms of a release feature or a specific change to the build. Check player-facing changes against the changelog and test the affected behavior on that target. Hold the candidate while any difference is unexplained. The release plan checks the selected version and metadata. A maintainer reviews the differences, test results and JAR identity before approving publication. [Release readiness by target](projection-migration/release-readiness.md)

## Historical version-branch checkouts

I'm pretty stingy with accepting contributions beyond localization changes.
You are welcome to submit stuff, but **there's no guarantee your submissions will get merged or that they will receive much of a response.**

To get started, you are going to want to create a dir for SFM where you will clone the repo once and subsequently set up adjacent workdirs.
See [AGENTS.md](./AGENTS.md) for additional context on how my personal setup looks like. I use Windows for my support tooling but it's not mandatory.

In IntelliJ IDEA, open **Settings → Editor → Code Style** and choose **Import Scheme → IntelliJ IDEA code style XML** from the scheme menu. Select the [SFM Java code style](../platform/intellij-idea/intellij-java-code-style.xml).

When opening IntelliJ, I recommend you open the [platform/minecraft](../platform/minecraft/) dir instead of the top-level of the repo.

Personally, I have a [function in my shell](../platform/pwsh/profile.ps1) that lets me `Set-Location` between the different dirs.  
So for me it's as easy as 

```powershell
cs # "change source"; opens a fuzzy finder TUI with all the platform/minecraft dirs listed
1.19.2 # pick the 1.19.2 TUI entry and enter its platform/minecraft directory
idea . # open intellij in the cwd
```

Edit the canonical Minecraft template and render the affected projections from the same checkout. See the [source projection contributor guide](source-projection-contributor-guide.md) for the edit and verification commands.

You may ping me on [Discord](https://discord.gg/5mbUY3mu6m) if you have any questions.

If you are reporting a bug rather than contributing code, the [issue-reporting guide](REPORTING_ISSUES.md) explains which environment details and small comparison tests help us reproduce it.
