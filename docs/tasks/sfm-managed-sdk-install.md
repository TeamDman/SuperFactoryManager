# Managed Linux SDK-only installation

On Linux, `jdk install` installs the SDK selected by a projection's toolchain
lock into an external cache. The first installation verifies the archive and
extracted files. A later invocation can reuse the completed installation offline.

```sh
"$CLI" --output-format json jdk install \
  --project-root "$REPO/platform/minecraft/projections/sfm-dev/mc-26.1.2" \
  --major 25 --cache-root "$SDK_ROOT" --offline \
  --extract-bytes-per-second 2097152
```

The projection must already pass current source ownership checks. The external
root must be an absolute normal path outside the source repository and outside
any marked native build root or installed SDK. Existing linked ancestors or markers in the actual
SDK write directories fail closed. This command does not create/adopt a native
cache marker or merge SDK and native build roots.

The SDK cache is `$SDK_ROOT/minecraft-toolchain/jbrsdk`. Its `archives` and
`installs` directories use the vendor, flavor, version, platform and build as
the entry name. Linux archives have the `.tar.gz` extension. On first use, the
manager adopts a matching entry from the older SHA-named cache. Existing JVMs
can keep using the old paths.

The manager takes a writer lock for that SDK. It authenticates the archive
against the vendor SHA-512 in the projection lock and checks the extracted
bytes, links and file modes before marking the install complete. A warm launch
checks the completion record and required paths. To repeat the full check, run
`cache verify-jdk --project-root "$PROJECT_ROOT" --cache-root "$SDK_ROOT"`.

`--extract-bytes-per-second` is optional, decimal 1..1073741824. It caps regular
file payload writes in chunks of at most 64 KiB. Each chunk waits before writing
and flushes afterward; read/fsync stalls provide no catch-up credit. Directories,
link metadata, final receipt/seal writes, reads and OS writeback are not governed
by this payload rate. Keep the external disk/inode/rate supervisor unchanged:
this is an operational control, not a hard free-space guarantee.

Every helper has a one-hour runtime limit. A paced payload whose minimum delay
alone exceeds one hour is refused before extraction; parsing, verification and
filesystem stalls can still exhaust the limit at a higher rate. Cancellation
kills/reaps the exact no-descendant helper before private-stage teardown. Original
archive/hash/tar/tree/link/mode checks and final full verification remain enabled.
The rate is excluded from SDK receipts, install names, seals and consumer keys.

The typed `sfm:managed_sdk_install@1` report identifies the projection, raw lock,
selected major/platform/archive digest, external root and persistent home. It
records that runtime execution was not performed. A successful installation is
not a Java HTTPS probe, game-build qualification, prepared-image gate or image
publication. Follow `docs/codex-cloud-environment.md` for external trust and layout
audits after installation. Do not install/redirect another task's active CLI.
