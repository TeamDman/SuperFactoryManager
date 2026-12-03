use super::super::guest_io::WORK;
use super::super::guest_io::json;
use super::super::guest_io::write;
use super::super::session_controller::Operation;
use super::super::session_controller::ResponseHeader;
use super::super::session_controller::publish;
use super::session::History;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use sfm_container::container_build::disk;
use sfm_core::cancellation::CancellationToken;
use std::fs::File;
use std::fs::{self};
use std::iter;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[derive(Clone, Facet)]
pub(super) struct Active {
    schema: String,
    pub session: String,
    projection: String,
    pid: u32,
    process_stamp: String,
    game_directory: PathBuf,
    log: PathBuf,
    seconds: u64,
    #[facet(default,skip_serializing_if=Option::is_none)]
    ready: Option<Value>,
}
fn stamp(pid: u32) -> Option<String> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    if fields.next()? == "Z" {
        return None;
    }
    fields.nth(18).map(str::to_owned)
}
impl Active {
    fn alive(&self) -> bool {
        stamp(self.pid).as_ref() == Some(&self.process_stamp)
    }
    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.try_exists()? {
            return Ok(None);
        }
        let active: Self = json(path, 2 * 1024 * 1024)?;
        ensure!(
            active.schema == "sfm:agent_active@1",
            "unexpected active game schema"
        );
        Ok(active.alive().then_some(active))
    }
    #[cfg_attr(
        not(target_os = "linux"),
        expect(
            clippy::unused_self,
            reason = "The Linux implementation uses the active game's PID and process stamp."
        )
    )]
    fn terminate(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            use rustix::process::Pid;
            use rustix::process::Signal;
            use rustix::process::kill_process_group;
            let pid = Pid::from_raw(i32::try_from(self.pid)?)
                .ok_or_else(|| eyre!("invalid game process id"))?;
            if self.alive() {
                kill_process_group(pid, Signal::TERM)?;
                if !wait_until(Duration::from_secs(15), || !self.alive()) {
                    kill_process_group(pid, Signal::KILL)?;
                }
            }
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            eyre::bail!("managed game control requires Linux");
        }
    }
    pub fn request(&self, op: &Operation, token: &CancellationToken) -> Result<Value> {
        #[derive(Facet)]
        struct Response {
            #[facet(flatten)]
            header: ResponseHeader,
            status: String,
        }

        let root = self.game_directory.join("managed-session");
        let nonce = format!("{:016x}", rand::random::<u64>());
        let seq = publish(&root, op, &nonce)?;
        let response = root.join(format!("{seq:06}.response.json"));
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            token.bail_if_cancelled()?;
            if response.try_exists()? {
                let raw = super::super::guest_io::read(&response, 2 * 1024 * 1024)?;
                let value: Value = facet_json::from_slice(&raw)?;
                let typed: Response = facet_value::from_value(value.clone())?;
                ensure!(
                    typed.header.schema == "sfm.managed-session-response/1"
                        && typed.header.sequence == seq,
                    "unexpected managed response"
                );
                ensure!(
                    typed.status != "error",
                    "managed operation failed: {}",
                    String::from_utf8_lossy(&raw)
                );
                if op.op == "stop" && !wait_until(Duration::from_secs(30), || !self.alive()) {
                    self.terminate()?;
                }
                return Ok(value);
            }
            ensure!(self.alive(), "managed game exited before response");
            ensure!(
                Instant::now() < deadline,
                "managed operation timed out; inspect pending request"
            );
            thread::sleep(Duration::from_millis(200));
        }
    }
}
fn wait_until(timeout: Duration, ready: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !ready() {
        if start.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(200));
    }
    true
}

pub(super) struct Game<'a> {
    pub cli: &'a Path,
    pub root: &'a Path,
    pub projection: &'a str,
    pub session: &'a str,
    pub home: &'a Path,
    pub test: &'a str,
    pub heap: u32,
}
impl Game<'_> {
    fn spawn(&self, lifetime: Option<u64>, log: &Path) -> Result<(Child, Vec<String>)> {
        ensure!(
            cfg!(target_os = "linux"),
            "game preview requires the Linux image"
        );
        let output = File::create(log)?;
        let mut command = Command::new("/usr/bin/xvfb-run");
        command
            .arg("-a")
            .arg(self.cli)
            .args([
                "puppet",
                "run",
                if lifetime.is_some() {
                    "managed_superflat_session"
                } else {
                    "game_test_orbit_capture"
                },
            ])
            .arg("--repo-root")
            .arg(self.root)
            .arg("--projection")
            .arg(self.projection)
            .arg("--java-home")
            .arg(self.home)
            .args([
                "--require-portable-artifacts",
                "--game-test",
                self.test,
                "--java-max-heap-mib",
            ])
            .arg(self.heap.to_string())
            .args(["--control-cli-source-root", WORK, "--keep-open", "1s"])
            .current_dir(self.root)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output)
            .env("HOME", self.root.join(".home"))
            .env("LIBGL_ALWAYS_SOFTWARE", "true")
            .env("GALLIUM_DRIVER", "llvmpipe")
            .env("LP_NUM_THREADS", "2")
            .env("ALSOFT_DRIVERS", "null");
        if let Some(seconds) = lifetime {
            command.env("SFM_CONTAINER_SESSION_SECONDS", seconds.to_string());
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let argv = iter::once(command.get_program())
            .chain(command.get_args())
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        Ok((command.spawn()?, argv))
    }
    pub fn run(
        &self,
        lifetime: Option<u64>,
        active_path: &Path,
        token: &CancellationToken,
    ) -> Result<GameResult> {
        let game = self
            .root
            .join("platform/minecraft/projections")
            .join(self.projection)
            .join("runGameTestPreview");
        if lifetime.is_some() {
            ensure!(
                !game.join("managed-session").try_exists()?,
                "managed game already ran here; choose a fresh session id"
            );
        }
        let log = self.root.join(if lifetime.is_some() {
            format!("agent-start-{:016x}.log", rand::random::<u64>())
        } else {
            "agent-launch.log".into()
        });
        let start = Instant::now();
        let (mut child, argv) = self.spawn(lifetime, &log)?;
        let mut active = Active {
            schema: "sfm:agent_active@1".into(),
            session: self.session.into(),
            projection: self.projection.into(),
            pid: child.id(),
            process_stamp: stamp(child.id()).ok_or_else(|| {
                eyre!(
                    "could not identify Xvfb game process; inspect {}",
                    log.display()
                )
            })?,
            game_directory: game,
            log: log.clone(),
            seconds: lifetime.unwrap_or_default(),
            ready: None,
        };
        let result = (|| -> Result<GameResult> {
            if lifetime.is_some() {
                write(active_path, &active)?;
            }
            let ready = active.game_directory.join("managed-session/ready.json");
            loop {
                token.bail_if_cancelled()?;
                if let Some(code) = child.try_wait()? {
                    ensure!(
                        lifetime.is_none(),
                        "managed launch exited; inspect {}",
                        log.display()
                    );
                    return Ok(GameResult::Finished(History {
                        exit_code: code.code().unwrap_or(1),
                        seconds: start.elapsed().as_secs_f64(),
                        argv,
                        log,
                    }));
                }
                if lifetime.is_some() {
                    if ready.try_exists()? {
                        #[derive(Facet)]
                        struct Ready {
                            schema: String,
                            max_requests: u64,
                        }
                        let value: Value = json(&ready, 2 * 1024 * 1024)?;
                        let typed: Ready = facet_value::from_value(value.clone())?;
                        ensure!(
                            typed.schema == "sfm.managed-session/1" && typed.max_requests == 128,
                            "unexpected readiness contract"
                        );
                        active.ready = Some(value);
                        write(active_path, &active)?;
                        return Ok(GameResult::Started(active.clone()));
                    }
                    disk::check(self.root, 2 * 1024 * 1024 * 1024)?;
                }
                ensure!(
                    start.elapsed() < Duration::from_mins(15),
                    "game launch timed out; inspect {}",
                    log.display()
                );
                thread::sleep(Duration::from_millis(500));
            }
        })();
        if result.is_err() {
            active.terminate()?;
            let _ = child.wait();
            if lifetime.is_some() && active_path.try_exists()? {
                fs::remove_file(active_path)?;
            }
        }
        result
    }
}
pub(super) enum GameResult {
    Started(Active),
    Finished(History),
}
