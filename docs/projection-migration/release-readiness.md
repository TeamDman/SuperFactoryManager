# Release 4.35.0 readiness

4.35.0 still needs candidate-specific qualification. This ledger assumes the 10 plain
`sfm-4.35.0` projections as candidates for the current goal. Tooling completion
and release readiness are separate decisions.

## Candidate distance on 25 November 2026

At `a51be0e53`, each of the ten plain 4.35.0 candidates passed the release
metadata and generated-source ownership checks. Each comparison used the
matching Minecraft and loader's pinned 4.34.0 source. Of 11,693 logical file
pairs, 377 changed between the consolidated 4.34.0 projection and the
4.35.0 candidate. The source review traced every one of those changes to
release features, version metadata, or the changelog. [Comparison procedure](../CONTRIBUTING.md#how-we-review-a-proposed-release)

| Minecraft target | 4.35.0-specific file pairs | Changes beyond the six common features |
|---|---:|---|
| 1.19.2, 1.19.4, 1.20, 1.20.1, 1.20.2 | 33 each | None |
| 1.20.3, 1.20.4, 1.21.0, 1.21.1 | 41 each | Tunnelled capability invalidation |
| 26.1.2 | 48 | Tunnelled capability invalidation and the Mekanism producer outputs |

The six common features cover recipe namespaces, French and Brazilian
Portuguese localization, Label Gun success messages, itemless Buffer loot,
and extraction after a source refuses a small request. For every moved
recipe the ingredients and result matched 4.34.0. Each moved advancement
changed only its recipe identifiers. Existing datapacks that override those
recipes must use their new `sfm:` IDs. All six recipe regression checks passed
across the ten targets. Run `sfm-propagate-changes test recipe-namespaces --repo-root .` to repeat the checks.

The package review compares each newly built JAR with the matching published
4.34.0 download. Its size and SHA-512 are checked against the publisher's
record. The retained native 4.34.0 build provides a control. When its class
bytes match the candidate, the difference from the published JAR was already
present in the native build. The per-target records include the three JAR
digests, the source ownership identity, and the candidate's package receipt.
[Local review records](../../.local-review/sfm-4.35.0-distance-20261125/review.json)

## Native matrix timing on 25 November 2026

With eight source readers and six build workers on Windows, the optimized CLI
checked all 74 projections, built the ten plain 4.35.0 JARs, and compared each
with its published 4.34.0 predecessor. All ten targets passed
`LocalizationEntryArgumentValidationTests` and the dedicated-server GameTest
`sfm:round_robin_by_label`. The matrix took 9m 28.222s and failed its 300s
time budget. The source check alone took 17.939s.

A repeat with the same executable, selections and worker counts took **4m 32.636s** after orphaned desktop Git diff processes were stopped. All 104 rows passed, and all ten packages were compared. Both measurements used populated dependency caches.

With the shared compile path and native Git reads, the same 104-row gate took **2m 33.120s** with populated caches. A repeat on the final optimized executable took **2m 28.808s** (2m 32.803s from process launch to exit). Each run built ten new packages and completed all ten JAR comparisons. The first run after changing the NeoForm producer identity took **13m 13.874s**. Each of the six affected targets prepared its compiler inputs once. Both runs used eight source readers, six build workers and the same JUnit and GameTest selections.

For Minecraft 1.20.2, the NeoForm host measured 129.53s compiling 4,905 Java source files and 79.88s writing 7,509 class files into the dependency JAR. For 26.1.2, those steps took 102.96s and 103.80s. These figures come from the Java host log. The Rust trace includes both steps in its wait for the host's next protocol message.

Forge 1.19.2 spent 5m 50s in the game JVM during the matrix and 5m 59.684s
when repeated on its own. Flight Recorder and thread dumps from the isolated
run showed Minecraft canonicalizing Windows paths through
`FolderPackResources.validatePath` during recipe and advancement loading.
These measurements include the release profile's mods. The
[contributor guide's matrix command](../CONTRIBUTING.md#how-we-review-a-proposed-release)
records stage results separately from the elapsed-time decision.

## Historical qualification on 17 November 2026

On 17 November 2026, the installed default-feature CLI verified
all 10 candidates after the flat source and root Gradle files were retired.
No Minecraft, Gradle or provider operation was executed; nothing was published.

The current catalog declares `mod_version` and selects gameplay features independently.
See the [contributor guide](../source-projection-contributor-guide.md#review-one-feature-at-a-time)
for the current format. The feature flags and hashes below record the November 17 snapshot.

## Candidate selection on November 17

The [projection catalog](../../platform/minecraft/projections.json) supplies each
entry's upstream version, environment and declared features. The CLI's
[`SUPPORTED_TARGETS`](../../platform/cli/sfm-propagate-changes/src/source_projection/projection_definition.rs)
maps upstream versions to matrix targets. In particular, target `1.21.0` uses
upstream Minecraft `1.21`. A key's spelling does not determine its context.

Every row declares feature set A, exactly in this catalog order:
`recipe_namespace`, `release_version_4_35_0`, `quantity_sensitive_extraction_progress`.
The [feature registry](../../platform/minecraft/feature-definitions.json)
declares all 3 features for all 10 targets, with no prerequisites.

| Exact projection key | Target | Upstream | Environment | Release flag | Features |
|---|---|---|---|---|---|
| `sfm-4.35.0/mc-1.19.2` | `1.19.2` | `1.19.2` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.19.4` | `1.19.4` | `1.19.4` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.20` | `1.20` | `1.20` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.20.1` | `1.20.1` | `1.20.1` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.20.2` | `1.20.2` | `1.20.2` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.20.3` | `1.20.3` | `1.20.3` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.20.4` | `1.20.4` | `1.20.4` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.21.0` | `1.21.0` | `1.21` | `release` | enabled | A |
| `sfm-4.35.0/mc-1.21.1` | `1.21.1` | `1.21.1` | `release` | enabled | A |
| `sfm-4.35.0/mc-26.1.2` | `26.1.2` | `26.1.2` | `release` | enabled | A |

The release flag column means `release_version_4_35_0` is explicitly declared.
The November qualification checked the rendered `mod_version=4.35.0`,
the release feature and the selected source ownership at that revision.

Exact source bytes used for this selection audit:

| Input | SHA-256 |
|---|---|
| `platform/minecraft/projections.json` | `8884e78a78f1a9dd3e19a1c41836539a5208b3e14183d8bff8bad88f367b28b5` |
| `platform/minecraft/core-liquid-template/feature-definitions.json` | `e4080c96e4ec2e7105248b926ed62d027bc627daa0f31d4997586a7e72887f57` |
| `platform/minecraft/core-liquid-template/project-inputs.json` | `684645a5046f3c541b832da1f6004b18db0663f986a1d9281b8c28d427d9b85c` |

## Evidence recorded per candidate on 17 November

V means verified by the fresh installed CLI on 17 November 2026. P means pending
candidate-specific evidence. N means publication was not performed or authorized.
Older receipts, binaries and runtime reports do not fill these cells.

| Projection key | Metadata | Ownership | Receipt and JAR | Tests | Gameplay | Publication |
|---|---|---|---|---|---|---|
| `sfm-4.35.0/mc-1.19.2` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.19.4` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.20` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.20.1` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.20.2` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.20.3` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.20.4` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.21.0` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-1.21.1` | V | V | P | P | P | N |
| `sfm-4.35.0/mc-26.1.2` | V | V | P | P | P | N |

Metadata requires the fresh CLI's release plan for the exact key and expected
version. Ownership requires a current selected-projection check and its retained
input identities. Receipt and JAR evidence requires a successful native package receipt
bound to the same source selection and the exact JAR digest.

The Tests column requires the selected test IDs, nonzero applicable counts, execution result
and artifact identity. A test listing only establishes selection. Gameplay requires
a recorded compatibility result for the same candidate. These runtime checks
remain pending: this goal does not launch clients or servers.

Publication requires its own authorization and final provider review. Local payload
preparation does not authorize uploads, reference changes or release creation.

## Verified source observations

The installed propagation CLI reports `0.1.1`, base revision `d16af8c38`. Its
SHA-256 is `c2fce89fae1d94cb37be39e5d35480b4939a29346fe9ca2fa1ead862f1b002c7`. The revision is a base hint for this
uncommitted work; the captured source-input manifest binds the working copy.

From the repository root, the command for each exact key was equivalent to:

```powershell
sfm-propagate-changes --output-format json source release plan --repo-root . --projection <exact-key> --expected-mod-version 4.35.0
```

All 10 commands exited zero and reported current ownership, the exact release
feature, matching metadata, zero network requests and no source writes or
publication authority. They ran from an empty directory outside the checkout;
normal logs used a supplied application home. No invocation files or cache
directory were created. HEAD, index bytes and worktree status remained unchanged.

The ignored goal archive contains
[the ten-observation summary](../../.local-review/finish-projection-migration-2026-11-16/metadata-probe-after-retirement/summary.json),
with each exact command, exit status, report path and digest, ownership identity,
selected source/output hashes and changelog digest. Its SHA-256 is
`1a7d45fdc5a5615607d334b90d10b53203b84530d0c8f842717272d0697c1a50`.
The [installed-tool checks](../../.local-review/finish-projection-migration-2026-11-16/installed-cli-checks/summary.json)
record executable paths and hashes. These are local working-copy observations;
rerun them after relevant source, catalog or tool changes.

Native package receipts, SDK identities, selected mod-test counts and gameplay
results remain pending per candidate. Passing Rust tooling tests does not supply
those observations. Publication requires a later authorization and provider review.

## Record fresh evidence

For each completed cell, record the CLI binary digest, exact command, exit status,
report path and digest, and the source or artifact identities it observed. Use
repository-relative evidence paths. If selected inputs change, recheck the evidence
before carrying its result forward.

The [migration plan](plan.md) owns tooling qualification, including its required
Rust gate and fresh CLI checks. Passing that goal does not complete the pending
native artifact, test and gameplay evidence above. Leave this ledger uncommitted
for review with the implementation.
