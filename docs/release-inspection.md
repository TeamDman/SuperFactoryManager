# In-game release inspection

The comparison is an ordinary contributed Explorer root. Select two native directory
entries (generated projections or working trees) or two JAR entries using Ctrl-click,
then right-click a row and choose **Show diff · old: … → new: …**. Both orientations
are explicit. The comparison is added to that Explorer. Unsupported input pairs and
failed preparation report an error without replacing existing roots.

Expand a comparison, then a strategy, a file pair, and a representation. Strategies
include All changes, Instruction changes only, Printed debug only, Changed resources /
source files, Unknown class changes, Added / removed, Certified source whitespace,
and Exact bytes. Empty strategies show zero. The prepared release workspace uses this
same feature and starts with exactly two collapsed comparison roots.

Instruction-only compares the printed `Code:` bodies (offsets, operands, symbolic
comments and switch targets), excluding debug tables and declarations. Other changed
printed class data with equal instruction bodies has its own strategy. Added/removed
classes are in the membership strategy. Neither equal printed bodies nor equal
instruction/signature views exhaust class attributes or prove behavior.
Bodies are keyed by method name and complete JVM descriptor, so declaration order
cannot hide swapped bodies. Identical bodies under changed method declarations stay
outside instruction-only; added/deleted bodies remain visible. Unsupported javap
structure remains unclassified. The complete printed view remains a separate choice.

The client sends JAR pairs to `sfm-propagate-changes source inspect-prepare`. The CLI reads each JAR once and passes changed class files to the launching JDK’s javap in batches. Use `run client --inspection-javap PATH` to select another JDK disassembler. A client without javap can still show raw member bytes.

`printed-debug-only` means equal printed instruction/signature views with differing
printed debug tables. It does not exhaust class attributes, prove behavior, or explain
the difference as source whitespace. Exact bytes, source whitespace classification,
instruction changes, unrepresented class changes and unknowns remain separate.
The Rust reader verifies archive and member hashes, retains original bytes, source
provenance and source mappings, and never treats a failed input as an empty tree.
Original byte evidence uses explicit base64 encoding with its byte length/hash and
all source metadata. Imported class views remain producer assertions bound to those
bytes, not authenticated proof of how the producer ran.

## Prepare and open

Build the existing locked CLI without installing it:

```bash
cargo build --manifest-path platform/cli/sfm-propagate-changes/Cargo.toml --locked --offline --bin sfm-propagate-changes
```

Prepare a workspace using explicit release projections and JARs. The output must be a new file.

```bash
"$CLI" source inspect-release --repo-root . \
  --old-projection sfm-4.34.0/mc-1.19.2 --new-projection sfm-4.35.0/mc-1.19.2 \
  --old-jar "$OLD_JAR" --new-jar "$NEW_JAR" --javap "$JDK/bin/javap" \
  --output "$EVIDENCE/release.sfm-inspection.json"
"$CLI" run client --repo-root . --projection sfm-dev/mc-1.19.2 \
  --java-home "$JDK" --inspection-workspace "$EVIDENCE/release.sfm-inspection.json"
```

Pass `--class-evidence PATH` to reuse existing evidence bound to both release artifacts. For other source and JAR comparisons use `source inspect-prepare --request PATH --output NEW_FILE`.

In a running development client, use the command palette:

```text
sfm action invoke sfm:explorer/diff open "/absolute/path/release.sfm-inspection.json"
```

The launch flag queues opening after the first title-screen event. Preparation is on
a worker; closing the originating screen discards its result. Explorer clicks retain
scroll; explicit reveals and keyboard navigation may scroll. A representation click
opens its preview while keeping Explorer focus; double-click focuses the preview. Previews
reuse the Explorer preview slot. Source leaves retain file language; diff leaves use
validated source maps and the existing parser-backed syntax worker, independently of
comment/review state. Missing syntax service remains visible through existing status.

## Verification

```bash
"$CLI" source inspect-qualify --java-home "$JDK" --output "$EVIDENCE/fixture-001"
cargo test --manifest-path platform/cli/sfm-propagate-changes/Cargo.toml --locked --offline --lib inspection_cli::
```

`InspectionProbe.java` exercises the production Java tree and in-memory resolver against
that generated fixture: hierarchy, strategy membership, pagination, text, mapped diffs,
missing input and disposal. Compile against the generated development sources and the
existing Gson classpath. This is headless model evidence, not UI rendering evidence.
The focused workspace suite includes `pointerSelectionPreservesScrollWhileExternalSelectionReveals`. Use the class directory and javac arguments from the same native build.

```bash
"$CLI" source inspect-workspace-tests --projection "$PROJECTION" \
  --native-javac-args "$BUILD/javac-main.args" --main-classes "$MAIN_CLASSES" \
  --java-home "$JDK" --junit-console "$JUNIT_CONSOLE" --vanilla-client "$CLIENT_JAR" \
  --output "$EVIDENCE/workspace-tests"
```

Pass `--inspection-workspace` and `--syntax-worker` together to exercise the runtime smoke probe after JUnit.

The complete headless qualification command uses existing local tools/classpaths:

```bash
"$CLI" source inspect-qualify --java-home "$JDK" --output "$EVIDENCE/probes" \
  --projection platform/minecraft/projections/sfm-dev/mc-1.19.2 \
  --classpath "$GSON_JAR" --classpath "$CODEC_JAR" --classpath "$GUAVA_JAR"
```

The command retains the Java fixtures, JARs, Explorer workspaces and probe logs. Explorer keeps source mappings for Java and instruction-body diffs. The complete javap listings and debug tables have old and new text plus a unified Histogram patch. It checks instruction changes, debug tables, reordered methods, original bytes, binary resources and missing inputs. Supplying the projection and its classpath also exercises Explorer, text decoration and Nucleo probes.

## Interactive bounds and threading

Native comparison waits run separately from reads of mounted results. Canonical mount
graphs and immutable diff decorations are prepared before publication on the client
thread. Strategy aliases share validated surfaces and decoration lists; the editor
does not rebuild those decorations every tick.

Interactive admission limits each source file/archive member to 4 MiB, each expanded
side to 32 MiB, and archive entries/source pairs to 20,000. Retained representation
text is limited to 64 MiB per workspace, individual representation strings to 8 MiB,
and serialized workspace JSON to 128 MiB with a bounded writer. The Java reader caps
expanded nodes at 100,000, JSON nesting at 64 and values per JSON document at 500,000.
Oversized inputs fail explicitly. Projection/pinned-Git capture still uses the existing
source engine's upstream bounds before inspection's post-capture limits; this is not
a constant-memory streaming source comparator.

Prepared JSON is read as a stream from an admitted regular file. Basic identity,
size and modification checks detect ordinary replacement/editing. Local filesystem
capture is not an atomic or tamper-proof snapshot. Comparison process waits retain
their existing bounded timeouts; the native provider is not interrupted mid-row by
the future Nucleo adapter contract.

For a recording acceptance pass, launch the command above; capture actual in-game
screenshots of the two roots, instruction strategy, changed Java structured diff and
missing-input root. Select/expand a bottom visible row, record the scroll offset before
and after, Ctrl-select two inputs, Show diff, change representations, then use external
Reveal to verify intentional scrolling. Test a long diff and a long strategy separately.
Do not report this checklist as passed until the real client has executed it.

## Nucleo integration

The optional **N** button selects the reviewed Nucleo matcher. Literal/default,
legacy fuzzy (`~`), regex, and independent Find/Filter highlight switches remain.
Nucleo uses RESPECT/IGNORE from the case switch, SMART normalization, DEFAULT
boundaries and no prefix preference. It matches literal subsequences, not typo edit
distance or parsed Nucleo query syntax. Whole-word plus Nucleo is explicitly unsupported;
turn off W or use another mode. It does not silently reinterpret that option.

The matcher implementation and MPL/Unicode notices come from
verified `feature/nucleo-java-parity` commit `9378a217e254bfd601d8cc47a9b7e8a7839d8084`.
Production source was authored in `eaf0350b84deae772b01b95d486e8c23546c6bc5`; its Rust
pin is `8c16d47cdfa9607d3e44df5f81c635c6f43c65ee`. Catalog additions were reconciled
individually; no baseline catalog or dependency pin was replaced.

Matching returns original UTF-16 spans. Native scores are excluded from Explorer
ordering. Hierarchy and flat views preserve their normal order. Materialized Nucleo
filtering runs on a worker with bounded per-row work and cancellation between rows.
Publication checks the full roots/options/layout/loader-generation context and closure.
Compatible prior rows remain while pending; changed roots get a pending placeholder.
Existing complete-domain and Finder stale-generation guards remain. Compaction scroll
anchors are deferred until the new layout is accepted and invalidated by user scrolling.
See [the live qualification receipt](tasks/release-inspection-live-qualification.md)
for executed client checks, captures and remaining test boundaries.

`NucleoIntegrationProbe` and the imported `CoreChecks` exercise the actual matcher,
including original spans, case/normalization, limits and cancelled/stale work. The fake
provider probe remains for malformed-provider cases. Pass the projection’s existing Gson, Guava and Commons Codec dependencies with `--classpath`.
