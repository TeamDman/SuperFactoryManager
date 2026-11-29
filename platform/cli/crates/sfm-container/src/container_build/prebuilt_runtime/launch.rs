use super::CONTROL;
use super::JDK;
use super::RuntimeManifest;
use crate::cancellation::CancellationToken;
use crate::source_projection::checked_path::checked_directory;
use eyre::OptionExt as _;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use facet::Facet;
use sfm_build::jar_build::java_mitigation::append_java4shell_mitigation_to_argfile_text;
use sha2::Digest as _;
use sha2::Sha256;
use std::fs::File;
use std::fs::{self};
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::ExitStatus;
use std::process::Stdio;
use std::str::from_utf8;
use std::thread;
use std::time::Duration;
use std::time::Instant;

pub struct LaunchRequest {
    pub work: PathBuf,
    pub projection: String,
    pub game_test: String,
    pub heap_mib: u64,
    pub session_seconds: u64,
    pub startup_seconds: u64,
    pub jvm_options_supplied: bool,
}

#[derive(Facet)]
pub struct LaunchReceipt {
    schema: String,
    game_test: String,
    pub success: bool,
    exit_code: Option<i32>,
    first_capture_seconds: Option<f64>,
    duration_seconds: f64,
    observed_cgroup_peak: u64,
    compiled_at_launch: bool,
    session_seconds: u64,
    stop_reason: Option<String>,
}

#[derive(Facet)]
struct Ready<'a> {
    schema: &'a str,
    pid: u32,
    projection: &'a str,
    game_test: &'a str,
    first_capture_seconds: Option<f64>,
    session_seconds: u64,
}

#[derive(Facet)]
struct ResourceSample {
    seconds: f64,
    peak: u64,
    anon: Option<u64>,
    file: Option<u64>,
    memory_events: String,
}

impl ResourceSample {
    fn read(cgroup: &Path, seconds: f64) -> Option<Self> {
        let peak = fs::read_to_string(cgroup.join("memory.peak"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        let stat = fs::read_to_string(cgroup.join("memory.stat")).ok()?;
        let value = |key: &str| {
            stat.lines()
                .filter_map(|l| l.split_once(' '))
                .find(|(name, _)| *name == key)?
                .1
                .parse()
                .ok()
        };
        Some(Self {
            seconds,
            peak,
            anon: value("anon"),
            file: value("file"),
            memory_events: fs::read_to_string(cgroup.join("memory.events")).ok()?,
        })
    }
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The log can independently contain any combination of these four markers."
)]
struct Markers {
    tail: Vec<u8>,
    captured: bool,
    screenshot: bool,
    ready: bool,
    failed: bool,
}

impl Markers {
    fn update(&mut self, file: &mut File) -> Result<()> {
        let mut buffer = [0; 16384];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            self.tail.extend_from_slice(&buffer[..n]);
            let text = String::from_utf8_lossy(&self.tail);
            self.captured |= text.contains("SFM_GAME_PUPPET_CAPTURE_MESSAGE");
            self.screenshot |= text.contains("Saved screenshot as");
            self.ready |= text.contains("SFM_GAME_PUPPET_COMPLETE failed=0 total=1")
                || text.contains("SFM_MANAGED_SESSION_READY");
            self.failed |= text.contains("SFM_GAME_PUPPET_FAILED");
            let consumed = self.tail.len().saturating_sub(64);
            self.tail.drain(..consumed);
        }
        Ok(())
    }
}

fn launch_args(
    args: &str,
    request: &LaunchRequest,
    game: &Path,
    old_game: Option<&str>,
) -> Result<String> {
    let mut lines = vec![
        format!("-Xmx{}m", request.heap_mib),
        format!(
            "-Dsfm.managedSession.seconds={}",
            request.session_seconds.max(1)
        ),
        "-Dsfm.clientRun.keepOpenSeconds=0".into(),
    ];
    for line in args.lines() {
        let mut line = line.trim_end_matches('\r').to_owned();
        if line.starts_with("-Xmx")
            || line.starts_with("-Dsfm.clientRun.keepOpenSeconds=")
            || line.starts_with("-Dsfm.controlCliSourceRoot=")
        {
            continue;
        }
        if line.starts_with("-Dsfm.gamePuppet.gameTest=") {
            line = format!(
                "-Dsfm.gamePuppet.gameTest={}",
                request.game_test.trim_start_matches("sfm:")
            );
        } else if line.starts_with("-Dsfm.controlCliExecutable=") {
            line = format!("-Dsfm.controlCliExecutable={CONTROL}");
        }
        if request.session_seconds != 0 {
            line = line.replace("game_test_orbit_capture", "managed_superflat_session");
        }
        if let Some(old) = old_game {
            line = line.replace(old, &game.to_string_lossy());
        }
        lines.push(line);
    }
    let args = lines.join("\n");
    // The native launcher writes one argument per line, with -cp after the JVM options.
    let (jvm_options, classpath_and_program) = args
        .split_once("\n-cp\n")
        .ok_or_eyre("missing classpath in the prebuilt Java argument file")?;
    let mut prepared = format!("{jvm_options}\n");
    append_java4shell_mitigation_to_argfile_text(&mut prepared);
    prepared.push_str("-cp\n");
    prepared.push_str(classpath_and_program);
    Ok(prepared)
}

struct ProcessGroup {
    child: Child,
    reaped: bool,
}

impl ProcessGroup {
    fn status(&mut self) -> Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        self.reaped = status.is_some();
        Ok(status)
    }

    fn signal(&mut self, force: bool) -> Result<()> {
        #[cfg(unix)]
        {
            use rustix::process::Pid;
            use rustix::process::Signal;
            use rustix::process::kill_process_group;
            match kill_process_group(
                Pid::from_child(&self.child),
                if force { Signal::KILL } else { Signal::TERM },
            ) {
                Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
                Err(error) => Err(error.into()),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = force;
            self.child.kill()?;
            Ok(())
        }
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.signal(true);
            let _ = self.child.wait();
        }
    }
}

fn write_json<'a, T: Facet<'a>>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().ok_or_eyre("missing output parent")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(facet_json::to_string_pretty(value)?.as_bytes())?;
    temporary.persist(path)?;
    Ok(())
}

struct StartedLaunch {
    out: PathBuf,
    reader: File,
    start: Instant,
    group: ProcessGroup,
}

fn validate_launch_request(request: &LaunchRequest) -> Result<()> {
    ensure!(
        cfg!(target_os = "linux"),
        "the prebuilt client requires a Linux container"
    );
    ensure!(
        !request.jvm_options_supplied,
        "JVM environment overrides are refused"
    );
    ensure!(
        (512..=8192).contains(&request.heap_mib)
            && request.session_seconds <= 28800
            && (30..=900).contains(&request.startup_seconds),
        "prebuilt client heap or time limit is out of range"
    );
    let test = request
        .game_test
        .strip_prefix("sfm:")
        .ok_or_eyre("prebuilt GameTest must use the sfm namespace")?;
    ensure!(
        !test.is_empty() && test.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "invalid GameTest name"
    );
    Ok(())
}

fn start_launch(request: &LaunchRequest) -> Result<StartedLaunch> {
    validate_launch_request(request)?;
    let manifest = RuntimeManifest::load(&request.work, &request.projection)?;
    let game = Path::new(&manifest.game_directory);
    let args = fs::read(&manifest.argfile)?;
    for (file, bytes) in [
        (&*manifest.argfile, args.as_slice()),
        (CONTROL, fs::read(CONTROL)?.as_slice()),
    ] {
        ensure!(
            manifest
                .files
                .get(file)
                .is_some_and(|row| row.bytes == bytes.len() as u64
                    && row.sha256 == format!("{:x}", Sha256::digest(bytes))),
            "prebuilt launch input changed: {file}"
        );
    }
    let slot_game = Path::new(&manifest.argfile)
        .ancestors()
        .find(|p| {
            p.parent()
                .and_then(Path::file_name)
                .is_some_and(|n| n == "slots")
        })
        .map(|slot| slot.join("runGameTestPreview"));
    let launch_arguments = launch_args(
        from_utf8(&args)?,
        request,
        game,
        slot_game.as_deref().and_then(Path::to_str),
    )?;
    fs::create_dir_all(game)?;
    // A packed session supplies immutable code. Forge owns all first-start configs and worlds.
    for name in ["config", "defaultconfigs", "saves", "world", "worlds"] {
        let dir = game.join(name);
        ensure!(
            !dir.try_exists()? || fs::read_dir(checked_directory(&dir)?)?.next().is_none(),
            "expected a fresh disposable game directory: {}",
            dir.display()
        );
    }
    let out = request.work.join("output");
    fs::create_dir(&out).wrap_err("prebuilt runtime needs a fresh output directory")?;
    let prepared = out.join("launch.java.args");
    fs::write(&prepared, launch_arguments)?;
    let log = out.join("console.log");
    let writer = File::create_new(&log)?;
    let reader = File::open(&log)?;
    let start = Instant::now();
    let mut command = Command::new("/usr/bin/xvfb-run");
    command
        .arg("-a")
        .arg(Path::new(JDK).join("bin/java"))
        .arg(format!("@{}", prepared.display()))
        .current_dir(game)
        .envs(manifest.launch_environment)
        .env("HOME", request.work.join(".home"))
        .envs([
            ("LIBGL_ALWAYS_SOFTWARE", "true"),
            ("GALLIUM_DRIVER", "llvmpipe"),
            ("LP_NUM_THREADS", "2"),
            ("ALSOFT_DRIVERS", "null"),
        ])
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let group = ProcessGroup {
        child: command
            .spawn()
            .wrap_err("launching Xvfb and the Minecraft client")?,
        reaped: false,
    };
    Ok(StartedLaunch {
        out,
        reader,
        start,
        group,
    })
}

/// # Errors
/// Returns an error if the packaged runtime cannot be validated or launched.
pub fn launch(request: &LaunchRequest, cancel: &CancellationToken) -> Result<LaunchReceipt> {
    let StartedLaunch {
        out,
        mut reader,
        start,
        mut group,
    } = start_launch(request)?;
    let mut markers = Markers::default();
    let mut ready = false;
    let mut capture = None;
    let mut stop_started = None;
    let mut stop_reason = None;
    let mut peak = 0;
    let mut history = File::create_new(out.join("resource-history.jsonl"))?;
    let deadline = request.startup_seconds + request.session_seconds + 30;
    let status = loop {
        let status = group.status()?;
        markers.update(&mut reader)?;
        let elapsed = start.elapsed();
        if markers.captured && markers.screenshot && capture.is_none() {
            capture = Some(elapsed.as_secs_f64());
        }
        if markers.ready && !ready {
            write_json(
                &out.join("ready.json"),
                &Ready {
                    schema: "sfm:live_session@1",
                    pid: group.child.id(),
                    projection: &request.projection,
                    game_test: &request.game_test,
                    first_capture_seconds: capture,
                    session_seconds: request.session_seconds,
                },
            )?;
            ready = true;
        }
        if let Some(status) = status {
            break status;
        }
        if let Some(sample) =
            ResourceSample::read(Path::new("/sys/fs/cgroup"), elapsed.as_secs_f64())
        {
            peak = peak.max(sample.peak);
            write_json(&out.join("resource-sample.json"), &sample)?;
            writeln!(history, "{}", facet_json::to_string(&sample)?)?;
        }
        if let Some(stopped) = stop_started {
            if elapsed.saturating_sub(stopped) >= Duration::from_secs(20) {
                group.signal(true)?;
            }
        } else {
            let reason = if cancel.is_cancelled() {
                Some("cancelled")
            } else if out.join("stop.request").try_exists()? {
                Some("requested")
            } else if (!ready && elapsed.as_secs() >= request.startup_seconds)
                || elapsed.as_secs() >= deadline
            {
                Some("timeout")
            } else {
                #[cfg(unix)]
                {
                    low_disk(&request.work)?.then_some("disk reserve exhausted")
                }
                #[cfg(not(unix))]
                {
                    None
                }
            };
            if let Some(reason) = reason {
                stop_reason = Some(reason.to_owned());
                stop_started = Some(elapsed);
                group.signal(false)?;
            }
        }
        thread::sleep(Duration::from_millis(250));
    };
    let receipt = LaunchReceipt {
        schema: "sfm:prebuilt_launch_receipt@1".into(),
        game_test: request.game_test.clone(),
        success: markers.ready
            && !markers.failed
            && status.success()
            && stop_reason
                .as_deref()
                .is_none_or(|reason| reason == "requested"),
        exit_code: status.code(),
        first_capture_seconds: capture,
        duration_seconds: start.elapsed().as_secs_f64(),
        observed_cgroup_peak: peak,
        compiled_at_launch: false,
        session_seconds: request.session_seconds,
        stop_reason,
    };
    write_json(&out.join("launch-receipt.json"), &receipt)?;
    Ok(receipt)
}

#[cfg(unix)]
fn low_disk(path: &Path) -> Result<bool> {
    let stats = rustix::fs::statvfs(path)?;
    Ok(stats.f_bavail.saturating_mul(stats.f_frsize) < 2 * 1024 * 1024 * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_build::jar_build::java_mitigation::DISABLE_BASE64_INTRINSICS;
    use sfm_build::jar_build::java_mitigation::ENABLE_BASE64_INTRINSICS;
    use sfm_build::jar_build::java_mitigation::IGNORE_UNRECOGNIZED_VM_OPTIONS;

    #[test]
    fn prepared_argfile_applies_the_default_only_to_jvm_options() -> Result<()> {
        let request = LaunchRequest {
            work: PathBuf::from("work"),
            projection: "sfm-dev/mc-1.19.2".to_owned(),
            game_test: "sfm:test".to_owned(),
            heap_mib: 512,
            session_seconds: 0,
            startup_seconds: 30,
            jvm_options_supplied: false,
        };
        let program = format!("classes\nMain\n{ENABLE_BASE64_INTRINSICS}");
        let mitigation = format!("{IGNORE_UNRECOGNIZED_VM_OPTIONS}\n{DISABLE_BASE64_INTRINSICS}");
        let opt_out = format!("\"{ENABLE_BASE64_INTRINSICS}\"");
        for (options, expected) in [
            (String::new(), &mitigation),
            (format!("{opt_out}\n"), &opt_out),
            (format!("{mitigation}\n"), &mitigation),
        ] {
            let original = format!("{options}-cp\n{program}");
            let prepared = launch_args(&original, &request, Path::new("game"), None)?;
            let (jvm_options, classpath_and_program) = prepared
                .split_once("\n-cp\n")
                .ok_or_eyre("missing classpath in prepared arguments")?;
            assert_eq!(
                jvm_options,
                format!(
                    "-Xmx512m\n-Dsfm.managedSession.seconds=1\n-Dsfm.clientRun.keepOpenSeconds=0\n{expected}"
                )
            );
            assert_eq!(classpath_and_program, program);
        }
        Ok(())
    }
}
