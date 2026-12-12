# Comparing Rust Release JARs Against Legacy Gradle Builds

Every generated projection under `platform/minecraft/projections/<projection-key>/` still contains a complete, standalone Gradle project (`build.gradle`, `settings.gradle`, `gradle.properties`, `gradlew`, `gradlew.bat`, `gradle/wrapper/*`, and `gradle/*.gradle`). You can build a release projection with Gradle and compare its JAR against the Rust-built JAR using `sfm jar compare` to confirm parity before publishing.

Automated agent work stays on the `sfm` CLI per [AGENTS.md](AGENTS.md); run Gradle manually (or authorize a scoped Gradle verification step explicitly) when you want an independent cross-check.

## Output files and ownership safety

Running Gradle inside a projection directory does not collide with `sfm` outputs or generated-source ownership checks:

- **Gradle output name:** `build/libs/Super Factory Manager (SFM)-MC<minecraft_version>-<mod_version>.jar` (configured by `gradle/archive-name.gradle`).
- **Rust output name:** `build/libs/Super Factory Manager (SFM)-MC<minecraft_version>-<mod_version>-rust.jar` by default, or whatever filename you pass to `sfm jar build --output-name <name>` / `sfm matrix --output-name <name>`.
- **Ignored build state:** `.gradle/` and `build/` inside a projection directory are ignored by `sfm source project verify` and catalog ownership checks.

## Matching the pinned JDK

Different JDK patch versions can emit slightly different `javac` bytecode (for example, synthetic bridge or constant-pool ordering) even from identical Java sources. To get clean byte-level normalized parity, point Gradle at the exact JetBrains JBRSDK pinned in that projection's `sfm-toolchain.lock.json`.

| Minecraft targets | JDK major |
| --- | ---: |
| `1.19.2`, `1.19.4`, `1.20`, `1.20.1`, `1.20.2`, `1.20.3`, `1.20.4` | 17 |
| `1.21.0`, `1.21.1` | 21 |
| `26.1.2` | 25 |

Inspect the resolved pinned JDK path for any projection with:

```powershell
sfm jar plan --projection sfm-4.35.0/mc-1.21.1
```

Look for the `Java:` line in the output (its parent directory of `bin/java.exe` is `JAVA_HOME`), then pass it to Gradle via `JAVA_HOME` or `-Dorg.gradle.java.home=<jdk-home>`.

## Building the Gradle reference JAR

Enter the projection directory (`platform/minecraft/projections/<projection-key>/`) and run `build` (or `assemble` if you only want the packaged JAR without re-running Gradle's `check` / unit-test tasks):

```powershell
$env:JAVA_HOME = '<pinned-jdk-home>'
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
.\gradlew.bat --no-daemon build
```

Both `build` and `assemble` work uniformly across all 10 targets (`1.19.2`–`26.1.2`):

- **Forge release projections (`1.19.2`, `1.19.4`, `1.20`, `1.20.1`):** ForgeGradle's `UserDevPlugin` attaches `reobfJar` to `assemble` (which `build` depends on), so `build` and `assemble` automatically produce the SRG-reobfuscated production JAR. Do **not** run bare `jar` alone on Forge release projections: plain release projections do not declare `jarJar` dependencies, so `gradle/jar-jar.gradle` does not wire `finalizedBy('reobfJar')` onto `jar`, leaving bare `jar` un-reobfuscated (Mojang-named). If you run `clean` on a Forge projection, run `.\gradlew.bat --no-daemon clean` in a separate invocation before `build` / `assemble` so Gradle does not delete `build/fg_cache` mid-invocation (see [source-projection-contributor-guide.md](source-projection-contributor-guide.md#validated-4350-visitor-build)).
- **NeoForge release projections (`1.20.2`, `1.20.3`, `1.20.4`, `1.21.0`, `1.21.1`, `26.1.2`):** NeoForge ships Mojang-named / unobfuscated runtime JARs with no SRG reobfuscation step, so `build`, `assemble`, and `jar` all produce the production archive. On `26.1.2`, `settings.gradle` also supports `-PsfmUseRepositoryToolchainData=true` (and optionally `-PsfmUseLockedMinecraftMetadata=true --offline`) to resolve Gradle bootstrap artifacts from local repository toolchain data instead of hitting remote repositories.
- **Development projections (`sfm-dev/*`):** Development projections with bundled `jarJar` dependencies may require `-PsfmProfile=rust-toolchain`. On Forge development projections where `jarJar` is active, `gradle/jar-jar.gradle` already finalizes `jarJar` with `reobfJarJar`.

## Comparing Gradle and Rust JARs

After both JARs exist under `build/libs/`, compare them with `sfm jar compare`. By default, `sfm jar compare` normalizes ZIP metadata/compression and ignores volatile manifest timestamps such as `Implementation-Timestamp` (pass `--strict-manifest` to include manifest timestamps).

Compare default `Gradle` (`<mod>.jar`) against default Rust (`<mod>-rust.jar`) across all 10 targets in parallel:

```powershell
sfm jar compare --projection "sfm-4.35.0/*" --parallel
```

Compare a specific named Rust release JAR against a Gradle JAR on a single target (explicit overrides apply to one selected projection at a time):

```powershell
sfm jar compare `
  --projection sfm-4.35.0/mc-1.21.1 `
  --gradle-jar "platform/minecraft/projections/sfm-4.35.0/mc-1.21.1/build/libs/Super Factory Manager (SFM)-MC1.21.1-4.35.0.jar" `
  --rust-jar "platform/minecraft/projections/sfm-4.35.0/mc-1.21.1/build/libs/<release-jar>.jar"
```

Optional: pass `--report-json <path>` to save a structured comparison report.

> **Why release reobfuscation matches SpecialSource:** Catalog release builds (`is_catalog_release()`) keep `SpecialSource` for final Forge JAR reobfuscation so release `.class` bytes remain directly comparable with prior `SpecialSource`-produced releases and Gradle `reobfJar`, while development builds use the faster in-memory Rust `sfm-bytecode` remapper.

## Complementary pre-publish verification

Comparing Rust against Gradle confirms the Rust toolchain packaged the projection identically to Gradle. Pair it with these checks to confirm the release content itself is ready:

1. **Diff against the previous published release:** `sfm source release jar-distance --projection <key> --expected-mod-version <ver> --jar <rust-jar>` (or `sfm matrix ... --published-inventory <inventory.json>` per [CONTRIBUTING.md](CONTRIBUTING.md#how-we-review-a-proposed-release)).
2. **Inspect changed classes and resources interactively:** Follow [release-inspection.md](release-inspection.md) (`sfm source inspect-release` + in-game Explorer diff).
3. **Confirm clean projection ownership after Gradle runs:** `sfm source project verify`.
