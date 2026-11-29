# Java4Shell JVM mitigation

Java4Shell (CVE-2026-114938) is a heap memory corruption vulnerability in the
OpenJDK HotSpot `java.util.Base64` decoder intrinsic for x86-64 CPUs with AVX-512
VBMI. The vulnerable code is in the JVM. SFM hardens the Java processes it
launches while its pinned JDKs await updates. See [SFM issue #638](https://github.com/TeamDman/SuperFactoryManager/issues/638),
the [JetBrains advisory](https://blog.jetbrains.com/security/2026/11/java4shell-vulnerability/),
the [Calif advisory](https://calif.io/java4shell), and
[Oracle’s November 2026 security update](https://www.oracle.com/security-alerts/cspunov2026.html).

## SFM launch defaults

SFM supplies these JVM arguments in order by default.

```text
-XX:+IgnoreUnrecognizedVMOptions -XX:-UseBASE64Intrinsics
```

The second flag disables the intrinsic and leaves the regular Java decoder in
use. The first lets JVMs that honor `IgnoreUnrecognizedVMOptions` accept the
same launch arguments when they lack `UseBASE64Intrinsics`. The three pinned
JetBrains SDKs expose `UseBASE64Intrinsics` as a product flag. They accept the
disable flag without unlocking diagnostic options.

- Native Minecraft clients, dedicated servers, GameTest servers and previews,
  client smoke tests, data generation, and client puppet sessions. The generated
  launch argfile carries the mitigation into local, CI, and cloud execution.
  Prebuilt cloud runtimes also apply it when preparing a fresh argfile from an
  older verified bundle.
- The native JUnit runner, inspection qualification and workspace tests, and the
  Java fixtures for action-service and Vox-control tests.
- The clean-loader proof's Forge installer and dedicated server. The installer
  gets the flags before `-jar`. The server reads them from `user_jvm_args.txt`.
- Build and source tools including SpecialSource, ANTLR, Vineflower, and the
  owned NeoForm Runtime (NFRT) host and its tool subprocesses.
- JDK discovery's Java version probe and the client hotswap helper.

The Rust launch helper checks the JVM arguments and any captured
`JAVA_TOOL_OPTIONS`, `JDK_JAVA_OPTIONS`, and `_JAVA_OPTIONS` forwarded to the JVM.
An explicit `-XX:+UseBASE64Intrinsics` skips the default and produces a warning.
If `-XX:-UseBASE64Intrinsics` is already set, SFM uses it. The clean-loader proof
retains its existing environment restrictions and honors either flag in the
server's `user_jvm_args.txt` outside comments.

The core Gradle template and its projections also set both flags in
`org.gradle.jvmargs` for the Gradle build JVM. Gradle game and test tasks and
external launchers use their own JVM arguments. That includes Prism and tracked
server scripts that SFM starts on the user's behalf.

## Pinned JetBrains SDKs

The canonical [toolchain lockfile](../platform/minecraft/core-liquid-template/sfm-toolchain.lock.json)
pins these JBRSDK builds. All three predate the November 17, 2026 patch.

| Minecraft targets | Pinned JBRSDK |
| --- | --- |
| 1.19.2 through 1.20.4 | `17.0.14-b1367.22` |
| 1.21.0 and 1.21.1 | `21.0.11-b1163.116` |
| 26.1.2 | `25.0.3-b480.61` |

Update each pin and its artifact hashes once a compatible JetBrains SDK release
from November 17, 2026 or later is available and verified to contain the fix.
Verify each supported Windows and Linux artifact for that pin. Use the selected
Java executable to check that it starts and reports `UseBASE64Intrinsics = false`
when the flag is supplied.

```text
java -XX:+IgnoreUnrecognizedVMOptions -XX:-UseBASE64Intrinsics -XX:+PrintFlagsFinal -version
```

All three pinned Windows JBRSDKs and Linux Temurin 21.0.12.1 and 25.0.4.1
reported `false` and ran a small Java program with both flags.

Check the generated argfiles and run normal client and dedicated server or
GameTest smoke tests on representative Windows and Linux targets. This verifies
that the game launches with the selected SDK and options.

## Player and server guidance

Update to a vendor build that fixes CVE-2026-114938 and matches the Java major
version required by your Minecraft version. Select that executable in your
launcher or server startup script. Until you can update, add the two flags above
to the existing JVM arguments for the process that runs Minecraft. Remove any
`-XX:+UseBASE64Intrinsics` setting from that launcher's configuration and JVM
option environment variables so the intrinsic stays disabled.

- **Prism Launcher** — edit the instance, open **Settings → Java**, and add the
  flags under **Java arguments**. If you enable an instance override, preserve
  any arguments you want to keep from the global setting.
- **CurseForge** — use **Additional Arguments** in the Minecraft settings or in
  the modpack's **Profile Options**. [CurseForge launcher guide](https://support.curseforge.com/support/solutions/articles/9000218572-getting-started)
- **Modrinth App** — open the instance settings and add the flags to its Java
  arguments.
- **Minecraft Launcher** — open **Installations**, edit the installation, then
  select **More Options → JVM Arguments**. [Minecraft launcher instructions](https://help.minecraft.net/hc/en-us/articles/39083573916941)
- **Dedicated server** — if the Forge or NeoForge startup script reads
  `user_jvm_args.txt`, add each flag on its own uncommented line in that order.
  For a direct `java -jar` command, place the flags before `-jar`. Restart the
  server after changing its options or executable.
