use super::super::guest_io::BINARY;
use super::super::guest_io::WORK;
use super::super::session_controller::Operation;
use super::catalog::Catalog;
use super::game::Active;
use super::game::Game;
use super::game::GameResult;
use super::producers;
use super::session::History;
use super::session::State;
use super::session::{self};
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use sfm_container::container_build::disk;
use sfm_core::cancellation::CancellationToken;
use sfm_projection::native_project_target::development_native_loader;
use std::f64::consts::TAU;
use std::fs::File;
use std::fs::{self};
use std::iter;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

const DEFAULT_SOURCE: &str = "/opt/sfm/catalog";
const DEFAULT_SESSIONS: &str = "/work/agent-sessions";
const DEFAULT_GAME_TEST: &str = "sfm:move_1_stack_direct";

#[derive(Debug, Facet)]
pub struct SupportAgent {
    /// Catalog source directory. Defaults to `SFM_SUPPORT_SOURCE_ROOT` or /opt/sfm/catalog.
    #[facet(default, args::named)]
    pub source: Option<PathBuf>,
    /// Root directory for isolated support-agent sessions. Defaults to /work/agent-sessions.
    #[facet(default, args::named)]
    pub sessions: Option<PathBuf>,
    /// Path to the SFM CLI binary inside the container.
    #[facet(default, args::named)]
    pub cli: Option<PathBuf>,
    /// Support-agent subcommand to run.
    #[facet(args::subcommand)]
    pub command: SupportAgentCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SupportAgentCommand {
    /// List catalog projections and Linux readiness metadata.
    List,
    /// Create a private session checkout for an exact catalog projection.
    Select(SelectArgs),
    /// Derive a new dev projection inside a fresh session checkout.
    Generate(GenerateArgs),
    /// Inspect session status, readiness, and active game state.
    Status(SessionIdArgs),
    /// Compile and dry-run prepare the session's projection.
    Build(RunSessionArgs),
    /// Run a one-shot `GameTest` orbit capture in Xvfb.
    Launch(RunSessionArgs),
    /// Start a managed superflat `GameTest` session in Xvfb.
    Start(StartSessionArgs),
    /// Request a camera orbit capture from an active managed session.
    Capture(CaptureArgs),
    /// Stop an active managed session cleanly.
    Stop(SessionIdArgs),
    /// Run a named `GameTest` inside an active managed session.
    RunGameTest(RunGameTestArgs),
}

#[derive(Debug, Facet)]
pub struct SessionIdArgs {
    #[facet(args::named)]
    pub session: String,
}

#[derive(Debug, Facet)]
pub struct SelectArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(args::named)]
    pub projection: String,
}

#[derive(Debug, Facet)]
pub struct GenerateArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(args::named)]
    pub projection: String,
    #[facet(args::named)]
    pub name: String,
    #[facet(default, args::named)]
    pub feature: Vec<String>,
}

#[derive(Debug, Facet)]
pub struct RunSessionArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    #[facet(default = DEFAULT_GAME_TEST, args::named)]
    pub game_test: String,
    #[facet(default = 4096, args::named)]
    pub heap_mib: u32,
}

#[derive(Debug, Facet)]
pub struct StartSessionArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    #[facet(default = DEFAULT_GAME_TEST, args::named)]
    pub game_test: String,
    #[facet(default = 4096, args::named)]
    pub heap_mib: u32,
    #[facet(default = 1800, args::named)]
    pub seconds: u64,
}

#[derive(Debug, Facet)]
pub struct CaptureArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(default = 0.0, args::named)]
    pub angle: f64,
}

#[derive(Debug, Facet)]
pub struct RunGameTestArgs {
    #[facet(args::named)]
    pub session: String,
    #[facet(args::named)]
    pub game_test: String,
}

struct DirLock {
    path: PathBuf,
}

impl DirLock {
    fn acquire(path: PathBuf) -> Result<Self> {
        fs::create_dir(&path)?;
        Ok(Self { path })
    }
}

impl Drop for DirLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.path);
    }
}

impl SupportAgent {
    pub(crate) fn invoke(
        self,
        token: &CancellationToken,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        let source = support_source(self.source, homes)?;
        let sessions = self
            .sessions
            .unwrap_or_else(|| PathBuf::from(DEFAULT_SESSIONS));
        let cli = self.cli.unwrap_or_else(|| PathBuf::from(BINARY));

        let catalog = Catalog::load(&source)?;
        if matches!(self.command, SupportAgentCommand::List) {
            return Ok(CliOutput::facet(catalog.list()?));
        }

        let session_id = self.command.session_id().to_owned();
        session::valid_id(&session_id)?;
        session::directory(&sessions)?;

        let active_path = sessions.join(".active-game.json");
        let active = load_active_cleaning_stale(&active_path)?;
        if matches!(
            self.command,
            SupportAgentCommand::Start(_) | SupportAgentCommand::Launch(_)
        ) && let Some(active) = &active
        {
            eyre::bail!("one game is already active: {}", active.session);
        }

        let operations = sessions.join(".operations");
        session::directory(&operations)?;
        let _session_lock = DirLock::acquire(operations.join(&session_id))?;

        let root = session_root(&sessions, &session_id)?;
        match self.command {
            SupportAgentCommand::List => unreachable!("handled above"),
            SupportAgentCommand::Select(args) => session::select(
                &source,
                &root,
                catalog,
                &args.projection,
                None,
                token,
                homes,
            ),
            SupportAgentCommand::Generate(args) => session::select(
                &source,
                &root,
                catalog,
                &args.projection,
                Some((&args.name, args.feature)),
                token,
                homes,
            ),
            SupportAgentCommand::Status(_) => {
                let mut state = State::load(&root)?;
                state.active = Some(active.as_ref().is_some_and(|a| a.session == session_id));
                state.dependency_snapshot = catalog.readiness.get(&state.base_projection).cloned();
                let generated = state.generated;
                Ok(state.output(generated))
            }
            command @ (SupportAgentCommand::Capture(_)
            | SupportAgentCommand::Stop(_)
            | SupportAgentCommand::RunGameTest(_)) => {
                request_game_operation(command, active, &session_id, token)
            }
            SupportAgentCommand::Build(args) => run_session_build(
                &cli,
                &root,
                args.java_home.as_deref(),
                &args.game_test,
                args.heap_mib,
                token,
                homes,
            ),
            SupportAgentCommand::Launch(args) => run_session_game(
                &cli,
                &root,
                &sessions,
                &active_path,
                &session_id,
                args.java_home.as_deref(),
                &args.game_test,
                args.heap_mib,
                None,
                token,
                homes,
            ),
            SupportAgentCommand::Start(args) => {
                ensure!(
                    (1..=28_800).contains(&args.seconds),
                    "session lifetime must be 1..=28800 seconds"
                );
                run_session_game(
                    &cli,
                    &root,
                    &sessions,
                    &active_path,
                    &session_id,
                    args.java_home.as_deref(),
                    &args.game_test,
                    args.heap_mib,
                    Some(args.seconds),
                    token,
                    homes,
                )
            }
        }
    }
}

fn support_source(source: Option<PathBuf>, homes: &InvocationHomes) -> Result<PathBuf> {
    for key in ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"] {
        ensure!(
            homes.host().value(key).is_none_or(|value| value.is_empty()),
            "JVM environment override refused: {key}"
        );
    }

    let source = source
        .or_else(|| {
            homes
                .host()
                .value("SFM_SUPPORT_SOURCE_ROOT")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOURCE));
    Ok(source)
}

fn session_root(sessions: &Path, session_id: &str) -> Result<PathBuf> {
    let root = sessions.join(session_id);
    if root.try_exists()? {
        ensure!(
            !fs::symlink_metadata(&root)?.file_type().is_symlink(),
            "session symlink refused"
        );
    }

    Ok(root)
}

fn request_game_operation(
    command: SupportAgentCommand,
    active: Option<Active>,
    session_id: &str,
    token: &CancellationToken,
) -> Result<CliOutput> {
    match command {
        SupportAgentCommand::Capture(args) => {
            let active = require_active(active, session_id)?;
            ensure!(
                args.angle.is_finite() && args.angle.abs() <= TAU,
                "camera angle outside finite +/-2pi"
            );
            let result = active.request(
                &Operation {
                    op: "capture".into(),
                    game_test: None,
                    angle: Some(args.angle),
                },
                token,
            )?;
            Ok(CliOutput::facet(result))
        }
        SupportAgentCommand::Stop(_) => {
            let active = require_active(active, session_id)?;
            let result = active.request(
                &Operation {
                    op: "stop".into(),
                    game_test: None,
                    angle: None,
                },
                token,
            )?;
            Ok(CliOutput::facet(result))
        }
        SupportAgentCommand::RunGameTest(args) => {
            let active = require_active(active, session_id)?;
            let test = args
                .game_test
                .strip_prefix("sfm:")
                .unwrap_or(&args.game_test);
            ensure!(
                !test.is_empty() && test.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "invalid game test id"
            );
            let result = active.request(
                &Operation {
                    op: "run_game_test".into(),
                    game_test: Some(test.to_owned()),
                    angle: None,
                },
                token,
            )?;
            Ok(CliOutput::facet(result))
        }
        _ => unreachable!("managed game operation dispatch"),
    }
}

impl SupportAgentCommand {
    fn session_id(&self) -> &str {
        match self {
            Self::List => "",
            Self::Select(args) => &args.session,
            Self::Generate(args) => &args.session,
            Self::Status(args) | Self::Stop(args) => &args.session,
            Self::Build(args) | Self::Launch(args) => &args.session,
            Self::Start(args) => &args.session,
            Self::Capture(args) => &args.session,
            Self::RunGameTest(args) => &args.session,
        }
    }
}

fn load_active_cleaning_stale(active_path: &Path) -> Result<Option<Active>> {
    let active = Active::load(active_path)?;
    if active.is_none() && active_path.try_exists()? {
        fs::remove_file(active_path)?;
    }
    Ok(active)
}

fn require_active(active: Option<Active>, session_id: &str) -> Result<Active> {
    match active {
        Some(active) if active.session == session_id => Ok(active),
        _ => Err(eyre!("this managed session is not active")),
    }
}

fn prepare_build_or_launch(
    root: &Path,
    explicit_java_home: Option<&Path>,
    game_test: &str,
    heap_mib: u32,
    homes: &InvocationHomes,
) -> Result<(State, PathBuf)> {
    let mut state = State::load(root)?;
    ensure!(
        state.generated,
        "generation failed; inspect agent-generate.log"
    );
    let lock = root
        .join("platform/minecraft/projections")
        .join(&state.projection)
        .join("sfm-toolchain.lock.json");
    let cache = homes
        .available_cache_home()
        .map_or_else(|| PathBuf::from("/work/.sfm-cache"), |c| c.0.clone())
        .join("minecraft-toolchain");
    state.producer_receipts = Some(producers::verify(&lock, &cache)?);

    let mc_version = if state.target == "1.21.0" {
        "1.21"
    } else {
        state.target.as_str()
    };
    development_native_loader(&state.target, mc_version)?;

    let tool_major = if state.tool_java_major > 0 {
        state.tool_java_major
    } else if matches!(
        state.target.as_str(),
        "1.19.2" | "1.19.4" | "1.20" | "1.20.1"
    ) {
        17
    } else if state.target == "26.1.2" {
        25
    } else {
        21
    };
    let java_home = explicit_java_home.map_or_else(
        || {
            if tool_major == 17 {
                PathBuf::from("/usr/lib/jvm/java-17-openjdk-amd64")
            } else {
                PathBuf::from("/opt/sfm/jdks").join(tool_major.to_string())
            }
        },
        Path::to_path_buf,
    );
    let javac = java_home.join(if cfg!(windows) {
        "bin/javac.exe"
    } else {
        "bin/javac"
    });
    ensure!(javac.is_file(), "missing reviewed Linux JDK {tool_major}");
    let output = Command::new(&javac).arg("-version").output()?;
    let version = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let prefix = format!("javac {tool_major}");
    ensure!(
        version
            .trim_start()
            .strip_prefix(&prefix)
            .is_some_and(|rest| rest.is_empty()
                || rest.starts_with('.')
                || rest.starts_with(char::is_whitespace)),
        "JDK major does not match selected target (expected {tool_major}, got {})",
        version.trim()
    );

    let test_name = game_test
        .strip_prefix("sfm:")
        .ok_or_else(|| eyre!("invalid game test id: {game_test}"))?;
    ensure!(
        !test_name.is_empty()
            && test_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && (512..=8192).contains(&heap_mib),
        "invalid game test or heap bound"
    );
    disk::check(root, 8 * 1024 * 1024 * 1024)?;
    Ok((state, java_home))
}

fn run_session_build(
    cli: &Path,
    root: &Path,
    explicit_java_home: Option<&Path>,
    game_test: &str,
    heap_mib: u32,
    token: &CancellationToken,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    let (mut state, java_home) =
        prepare_build_or_launch(root, explicit_java_home, game_test, heap_mib, homes)?;
    let log = root.join("agent-build.log");
    let output = File::create(&log)?;
    let mut command = Command::new(cli);
    command
        .args(["puppet", "run", "game_test_orbit_capture", "--repo-root"])
        .arg(root)
        .arg("--projection")
        .arg(&state.projection)
        .arg("--java-home")
        .arg(&java_home)
        .args([
            "--require-portable-artifacts",
            "--game-test",
            game_test,
            "--java-max-heap-mib",
        ])
        .arg(heap_mib.to_string())
        .args(["--control-cli-source-root", WORK, "--dry-run"])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(output)
        .env("HOME", root.join(".home"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LIBGL_ALWAYS_SOFTWARE", "true")
        .env("GALLIUM_DRIVER", "llvmpipe")
        .env("LP_NUM_THREADS", "2")
        .env("ALSOFT_DRIVERS", "null");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    let argv = iter::once(command.get_program())
        .chain(command.get_args())
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let started = Instant::now();
    let mut child = command.spawn()?;
    let exit_code = loop {
        if token.is_cancelled() || started.elapsed() >= Duration::from_mins(15) {
            terminate_child(&mut child);
            token.bail_if_cancelled()?;
            eyre::bail!("support-agent build timed out after 900s");
        }
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(1);
        }
        thread::sleep(Duration::from_millis(200));
    };
    state.operations.push(History {
        argv,
        exit_code,
        seconds: started.elapsed().as_secs_f64(),
        log,
    });
    state.built = exit_code == 0;
    state.save(root)?;
    Ok(state.output(exit_code == 0))
}

#[expect(
    clippy::too_many_arguments,
    reason = "Passes explicit container runtime state without process-global env lookups"
)]
fn run_session_game(
    cli: &Path,
    root: &Path,
    sessions: &Path,
    active_path: &Path,
    session_id: &str,
    explicit_java_home: Option<&Path>,
    game_test: &str,
    heap_mib: u32,
    lifetime: Option<u64>,
    token: &CancellationToken,
    homes: &InvocationHomes,
) -> Result<CliOutput> {
    let (mut state, java_home) =
        prepare_build_or_launch(root, explicit_java_home, game_test, heap_mib, homes)?;
    let _game_start_lock = DirLock::acquire(sessions.join(".game-start-lock"))?;
    if let Some(active) = load_active_cleaning_stale(active_path)? {
        eyre::bail!("one game is already active: {}", active.session);
    }
    let game = Game {
        cli,
        root,
        projection: &state.projection,
        session: session_id,
        home: &java_home,
        test: game_test,
        heap: heap_mib,
    };
    match game.run(lifetime, active_path, token)? {
        GameResult::Started(active) => {
            state.managed = Some(active.clone());
            state.save(root)?;
            Ok(CliOutput::facet(active))
        }
        GameResult::Finished(history) => {
            let ok = history.exit_code == 0;
            state.operations.push(history);
            state.launch_completed = Some(ok);
            state.save(root)?;
            Ok(state.output(ok))
        }
    }
}

fn terminate_child(child: &mut process::Child) {
    #[cfg(unix)]
    {
        use rustix::process::Pid;
        use rustix::process::Signal;
        use rustix::process::kill_process_group;
        let pid = Pid::from_child(child);
        let _ = kill_process_group(pid, Signal::TERM);
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(200));
        }
        let _ = kill_process_group(pid, Signal::KILL);
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}
