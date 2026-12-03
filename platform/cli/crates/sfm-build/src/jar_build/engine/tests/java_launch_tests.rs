use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine;
use crate::jar_build::engine::JavaPlan;
use crate::jar_build::engine::diagnostic_counts_from_log_text;
use crate::jar_build::java_mitigation::DISABLE_BASE64_INTRINSICS;
use crate::jar_build::java_mitigation::ENABLE_BASE64_INTRINSICS;
use crate::jar_build::java_mitigation::IGNORE_UNRECOGNIZED_VM_OPTIONS;
#[cfg(windows)]
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use tracing::subscriber;

#[test]
fn engine_run_junit_argfile_disables_base64_intrinsics_before_classpath() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("junit.java.args");
    engine::write_junit_runner_argfile(
        &path,
        &["runner".into(), "console.jar".into()],
        dir.path(),
        dir.path(),
        &engine::RunTestOptions::default(),
        Some(&MinecraftToolchainEnvironment::default()),
    )?;
    let contents = fs::read_to_string(&path)?;
    assert_eq!(
        contents.lines().take(3).collect::<Vec<_>>(),
        [
            IGNORE_UNRECOGNIZED_VM_OPTIONS,
            DISABLE_BASE64_INTRINSICS,
            "-cp"
        ],
    );
    Ok(())
}

#[test]
fn engine_execute_argfile_mitigates_only_the_jvm_arguments() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("tool.java.args");
    let contents = engine::write_java_tool_argument_file(
        &path,
        &["-Xmx512m"],
        "tool.jar",
        "example.Main",
        &[
            ENABLE_BASE64_INTRINSICS.to_owned(),
            "an argument".to_owned(),
        ],
        Some(&MinecraftToolchainEnvironment::default()),
    )?;
    assert_eq!(fs::read_to_string(&path)?, contents);
    assert_eq!(
        contents.lines().collect::<Vec<_>>(),
        [
            IGNORE_UNRECOGNIZED_VM_OPTIONS,
            DISABLE_BASE64_INTRINSICS,
            "-Xmx512m",
            "-cp",
            "tool.jar",
            "example.Main",
            ENABLE_BASE64_INTRINSICS,
            "\"an argument\"",
        ],
    );
    Ok(())
}

#[test]
fn java_tool_diagnostics_are_debug_only_but_runtime_logs_remain_info() {
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    for level in [tracing::Level::INFO, tracing::Level::DEBUG] {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writer = Arc::clone(&bytes);
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(level)
            .with_writer(move || Capture(Arc::clone(&writer)))
            .finish();
        subscriber::with_default(subscriber, || {
            engine::trace_subprocess_line("java-tool", "decompiler", "stdout", "tool-trace-marker");
            engine::trace_subprocess_line("minecraft", "client", "stdout", "runtime-info-marker");
        });
        let output = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(output.contains("runtime-info-marker"));
        assert_eq!(
            output.contains("tool-trace-marker"),
            level == tracing::Level::DEBUG
        );
    }
}

#[cfg(windows)]
#[test]
fn development_java_launch_transports_long_cwd_but_retains_diagnostic_location() -> eyre::Result<()>
{
    let fixture = tempfile::tempdir()?;
    let mut diagnostic = fixture.path().to_path_buf();
    while diagnostic.as_os_str().len() < 273 {
        diagnostic.push("projection-cache-segment");
    }
    fs::create_dir_all(&diagnostic)?;
    let exe = env::current_exe()?;
    let original = Command::new(&exe)
        .args(["--list", "no_matching_regression_test"])
        .current_dir(engine::java_tool_launch_cwd(&diagnostic, None)?)
        .output()
        .unwrap_err();
    assert_eq!(original.raw_os_error(), Some(267));
    let scratch = engine::RetainedSpecialSourceScratch::create(&env::temp_dir())?;
    let cwd = engine::java_tool_launch_cwd(&diagnostic, Some(&scratch))?;
    assert_ne!(cwd, diagnostic);
    assert!(cwd.as_os_str().len() < 240);
    assert!(
        Command::new(exe)
            .args(["--list", "no_matching_regression_test"])
            .current_dir(cwd)
            .output()?
            .status
            .success()
    );
    fs::write(scratch.path.join("unexpected.bin"), b"changed")?;
    drop(engine::java_tool_launch_cwd(&diagnostic, Some(&scratch)).unwrap_err());
    assert!(diagnostic.is_dir());
    Ok(())
}

#[test]
fn java_tool_argument_file_transport_retains_exact_bytes_and_owned_lifetime() {
    let contents = b"-cp\n\"literal long classpath\"\nexample.Main\n";
    let transport = engine::java_tool_argfile_transport(contents).unwrap();
    let path = transport.path().to_path_buf();
    assert_eq!(fs::read(&path).unwrap(), contents);
    let mut expected = OsString::from("@");
    expected.push(&path);
    assert_eq!(engine::java_tool_argfile_argument(&path).unwrap(), expected);
    drop(transport);
    assert!(!path.exists());
}

#[test]
fn java_tool_argument_file_refuses_relative_transport_paths() {
    drop(engine::java_tool_argfile_argument(Path::new("java.args")).unwrap_err());
}

#[cfg(windows)]
#[test]
fn java_tool_argument_file_refuses_long_and_verbatim_windows_transports() {
    let long = PathBuf::from("C:/").join("a".repeat(300));
    drop(engine::java_tool_argfile_argument(&long).unwrap_err());
    drop(engine::java_tool_argfile_argument(Path::new(r"\\?\C:\short\java.args")).unwrap_err());
}

#[test]
fn java_cache_identity_changes_with_verified_archive_digest() {
    let mut java = JavaPlan {
        executable: PathBuf::from("jdk/bin/java"),
        home: Some(PathBuf::from("jdk")),
        version_output: "openjdk version \"17.0.14\"".to_owned(),
        major_version: 17,
        selection: "lockfile-pin".to_owned(),
        pin_url: Some("https://example.invalid/jbrsdk.zip".to_owned()),
        pin_sha512: Some("a".repeat(128)),
        pin_spec_identity: None,
        execution_identity: None,
        java_trust_sha256: None,
    };
    let first = java.cache_identity();
    java.home = Some(PathBuf::from("another-jdk-cache-home"));
    assert_eq!(first, java.cache_identity());
    java.pin_sha512 = Some("b".repeat(128));
    assert_ne!(first, java.cache_identity());
    java.pin_sha512 = None;
    assert_ne!(first, java.cache_identity());
    java.selection = "legacy-discovery".to_owned();
    assert_eq!(java.cache_identity(), java.version_output);
    let default_trust = java.cache_identity();
    java.java_trust_sha256 = Some("sha256:a".to_owned());
    assert_ne!(java.cache_identity(), default_trust);
    java.execution_identity = Some("held-sdk".to_owned());
    let first_store = java.cache_identity();
    java.java_trust_sha256 = Some("sha256:b".to_owned());
    assert_ne!(java.cache_identity(), first_store);
}

#[test]
fn diagnostic_counts_prefer_compiler_summary_lines() {
    let counts = diagnostic_counts_from_log_text(
        "src/Main.java:1: error: cannot find symbol\n\
         src/Main.java:2: warning: [unchecked] unchecked conversion\n\
         3 errors\n\
         100 warnings\n",
    );

    assert_eq!(counts.errors, 3);
    assert_eq!(counts.warnings, 100);
}

#[test]
fn diagnostic_counts_fall_back_to_diagnostic_lines() {
    let counts = diagnostic_counts_from_log_text(
        "error: first failure\n\
         note: this is informational\n\
         warning: first warning\n\
         [ERROR] second failure\n",
    );

    assert_eq!(counts.errors, 2);
    assert_eq!(counts.warnings, 1);
}
