use super::CONTROL;
use super::JDK;
use super::RuntimeFile;
use super::RuntimeManifest;
use super::project_dir;
use super::validate_environment;
use crate::cancellation::CancellationToken;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::core_catalog::read_bounded_input;
use eyre::OptionExt as _;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use facet::Facet;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::fs::File;
use std::fs::{self};
use std::io::Read as _;
use std::io::Write as _;
use std::mem;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use walkdir::WalkDir;

#[derive(Facet)]
pub struct PackReport {
    runtime_files: usize,
    runtime_bytes: u64,
    argfile: String,
}

#[derive(Facet)]
struct PreviewSession {
    run_kind: String,
    minecraft_dir: String,
    session_dir: String,
    runtime_slot: u32,
    session_id: String,
}

impl PreviewSession {
    fn load(project: &Path) -> Result<Self> {
        let builds = project.join("build/sfm-native");
        let relative = "run/runGameTestPreview/latest-session.json";
        let checked_builds = checked_directory(&builds)?;
        let found = if checked_builds.join(relative).try_exists()? {
            Some(facet_json::from_slice::<Self>(&read_bounded_input(
                &checked_builds,
                relative,
                65536,
            )?)?)
        } else {
            let mut located = None;
            for namespace in fs::read_dir(&checked_builds)? {
                let dir = namespace?.path();
                if dir.is_dir() && dir.join(relative).try_exists()? {
                    ensure!(
                        located.is_none(),
                        "multiple GameTest preview launch locators in image preparation"
                    );
                    located = Some(facet_json::from_slice::<Self>(&read_bounded_input(
                        &checked_directory(&dir)?,
                        relative,
                        65536,
                    )?)?);
                }
            }
            located
        };
        let session =
            found.ok_or_eyre("GameTest preview dry-run did not produce a session locator")?;
        let path = Path::new(&session.session_dir);
        let expected = project
            .join("build/sfm-runtime/slots")
            .join(session.runtime_slot.to_string())
            .join("launches");
        ensure!(
            Path::new(&session.minecraft_dir) == project
                && session.run_kind == "runGameTestPreview"
                && session.session_id.starts_with("session-")
                && path.parent() == Some(expected.as_path())
                && path
                    .file_name()
                    .is_some_and(|n| n == session.session_id.as_str()),
            "invalid GameTest preview session binding"
        );
        checked_directory(path)?;
        Ok(session)
    }
}

struct RuntimePack<'a> {
    root: &'a Path,
    files: BTreeMap<String, RuntimeFile>,
    cancellation: &'a CancellationToken,
}

impl RuntimePack<'_> {
    fn copy_file(&mut self, source: &Path) -> Result<()> {
        self.cancellation.bail_if_cancelled()?;
        let name = source.to_str().ok_or_eyre("non-Unicode runtime path")?;
        if self.files.contains_key(name) {
            return Ok(());
        }
        let relative = source.strip_prefix("/")?;
        ensure!(
            !relative
                .components()
                .any(|p| !matches!(p, Component::Normal(_))),
            "runtime path traversal: {}",
            source.display()
        );
        let destination = self.root.join(relative);
        fs::create_dir_all(
            destination
                .parent()
                .ok_or_eyre("missing runtime file parent")?,
        )?;
        let mut input = File::open(source)
            .wrap_err_with(|| format!("required runtime file {}", source.display()))?;
        let metadata = input.metadata()?;
        ensure!(
            metadata.is_file(),
            "nonregular runtime file {}",
            source.display()
        );
        let mut out = File::create_new(&destination)?;
        let mut hash = Sha256::new();
        let mut bytes = 0;
        let mut buf = vec![0; 64 * 1024];
        loop {
            self.cancellation.bail_if_cancelled()?;
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hash.update(&buf[..n]);
            bytes += n as u64;
        }
        ensure!(bytes == metadata.len(), "runtime input changed: {name}");
        fs::set_permissions(destination, metadata.permissions())?;
        self.files.insert(
            name.to_owned(),
            RuntimeFile {
                bytes,
                sha256: format!("{:x}", hash.finalize()),
            },
        );
        Ok(())
    }

    fn copy(&mut self, source: &Path, mutable_root: Option<&Path>) -> Result<()> {
        if source.is_dir() {
            for entry in WalkDir::new(source).follow_links(false).sort_by_file_name() {
                let entry = entry?;
                if entry.path().is_file() {
                    if let Some(root) = mutable_root {
                        ensure!(
                            entry.path().canonicalize()?.starts_with(root),
                            "runtime file escaped selected input directory"
                        );
                    }
                    self.copy_file(entry.path())?;
                }
            }
        } else {
            if let Some(root) = mutable_root {
                ensure!(
                    source.canonicalize()?.starts_with(root),
                    "runtime file escaped selected input directory"
                );
            }
            self.copy_file(source)?;
        }
        Ok(())
    }

    fn system(&mut self, paths: &[PathBuf]) -> Result<()> {
        for name in [
            "xkbcomp", "mcookie", "stty", "fmt", "sh", "Xvfb", "xauth", "xvfb-run", "getopt",
            "sed", "awk", "grep", "mktemp", "cat", "kill", "rm", "env", "head", "tail", "df",
            "sleep", "setpriv", "id", "glxinfo", "pgrep", "mkdir", "chmod", "touch",
        ] {
            let path = paths
                .iter()
                .map(|p| p.join(name))
                .find(|p| p.is_file())
                .ok_or_else(|| eyre::eyre!("runtime executable missing: {name}"))?;
            self.copy_file(&path)?;
        }
        self.copy_file(Path::new("/bin/sh"))?;
        for root in ["/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu"].map(Path::new) {
            for entry in fs::read_dir(root)? {
                let path = entry?.path();
                if path.is_file()
                    && path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().contains(".so"))
                {
                    self.copy_file(&path)?;
                }
            }
            for name in ["dri", "pulseaudio", "alsa-lib"] {
                let path = root.join(name);
                if path.is_dir() {
                    self.copy(&path, None)?;
                }
            }
        }
        for path in [
            "/lib64/ld-linux-x86-64.so.2",
            "/etc/fonts",
            "/usr/share/fonts",
            "/usr/share/fontconfig",
            "/usr/share/X11",
            "/etc/ssl/certs",
            "/etc/java-17-openjdk",
            "/etc/passwd",
            "/etc/group",
            "/etc/nsswitch.conf",
            "/etc/hosts",
            "/etc/resolv.conf",
            "/etc/localtime",
        ]
        .map(Path::new)
        {
            if path.try_exists()? {
                self.copy(path, None)?;
            }
        }
        for name in ["lib", "conf", "legal", "bin/java", "bin/jcmd", "bin/jps"] {
            self.copy(&Path::new(JDK).join(name), None)?;
        }
        self.copy_file(Path::new(CONTROL))?;
        Ok(())
    }

    fn launch_inputs(
        &mut self,
        work: &Path,
        project: &Path,
        session: &PreviewSession,
    ) -> Result<RuntimeManifest> {
        let dir = Path::new(&session.session_dir);
        let run = dir.join("run");
        let argfile = run.join("launch.java.args");
        let args = read_bounded_input(dir, "run/launch.java.args", 16 * 1024 * 1024)?;
        let tokens = shlex::split(from_utf8(&args)?).ok_or_eyre("malformed Java argument file")?;
        let environment: BTreeMap<String, String> = facet_json::from_slice(&read_bounded_input(
            dir,
            "run/launch.environment.json",
            1024 * 1024,
        )?)?;
        validate_environment(&environment)?;
        let toolchain = work.join(".sfm-cache/minecraft-toolchain");
        let native = project.join("build/sfm-native");
        let slot_game = project
            .join("build/sfm-runtime/slots")
            .join(session.runtime_slot.to_string())
            .join("runGameTestPreview");
        let game = project.join("runGameTestPreview");
        let alias = work.join("platform/cli/target/debug/sfm");
        for token in tokens.iter().chain(environment.values()) {
            if let Some(value) = token.strip_prefix("-Dsfm.controlCliExecutable=") {
                ensure!(
                    Path::new(value) == alias && fs::read(&alias)? == fs::read(CONTROL)?,
                    "unexpected control CLI alias"
                );
                continue;
            }
            for segment in token.split(':') {
                let prefix = work.to_str().ok_or_eyre("non-Unicode work directory")?;
                let Some(pos) = segment.find(&format!("{prefix}/")) else {
                    continue;
                };
                let path = Path::new(&segment[pos..]);
                ensure!(
                    !path
                        .components()
                        .any(|c| matches!(c, Component::ParentDir | Component::CurDir)),
                    "runtime input path traversal"
                );
                if path == slot_game || path == game {
                    continue;
                }
                // Control CLI source is a builder path replaced by the packaged binary at launch.
                if token.starts_with("-Dsfm.controlCliSourceRoot=")
                    && path == work.join("platform/cli")
                {
                    continue;
                }
                let allowed = [&toolchain, &native, dir]
                    .into_iter()
                    .find(|p| path.starts_with(p))
                    .ok_or_else(|| eyre::eyre!("unexpected runtime input: {}", path.display()))?;
                ensure!(
                    path != allowed
                        && !path.components().any(|c| [
                            "saves",
                            "world",
                            "worlds",
                            "screenshots",
                            "config",
                            "defaultconfigs"
                        ]
                        .iter()
                        .any(|s| c.as_os_str() == *s)),
                    "mutable game data cannot enter runtime pack: {}",
                    path.display()
                );
                if path.try_exists()? {
                    self.copy(path, Some(allowed))?;
                } else {
                    fs::create_dir_all(self.root.join(path.strip_prefix("/")?))?;
                }
            }
        }
        self.copy_file(&argfile)?;
        self.copy_file(&run.join("launch.environment.json"))?;
        // Forge reads the classpath file's path-valued lines separately from the JVM arguments.
        let assets = toolchain.join("minecraft/assets");
        self.copy(&assets, Some(&toolchain))?;
        let staged_game = self.root.join(game.strip_prefix("/")?);
        fs::create_dir_all(staged_game)?;
        let files = mem::take(&mut self.files);
        Ok(RuntimeManifest {
            schema: "sfm:prebuilt_runtime@1".into(),
            projection: project
                .strip_prefix(work.join("platform/minecraft/projections"))?
                .to_string_lossy()
                .into_owned(),
            game_directory: game.to_string_lossy().into_owned(),
            argfile: argfile.to_string_lossy().into_owned(),
            bytes: files.values().map(|row| row.bytes).sum(),
            files,
            compilation_at_launch: false,
            launch_environment: environment,
        })
    }
}

/// Stage the root-owned system tree and writable game inputs in a single new directory.
/// # Errors
/// Returns an error if a runtime input is invalid or the package cannot be written.
pub fn pack(
    work: &Path,
    projection: &str,
    paths: &[PathBuf],
    cancellation: &CancellationToken,
) -> Result<PackReport> {
    ensure!(
        cfg!(target_os = "linux"),
        "runtime packing requires the Linux image preparation stage"
    );
    let work = checked_directory(work)?;
    let project = project_dir(&work, projection)?;
    let session = PreviewSession::load(&project)?;
    let destination = work.join(".runtime-pack");
    ensure!(!destination.try_exists()?, "runtime pack already exists");
    let staging = tempfile::Builder::new()
        .prefix(".packing-")
        .tempdir_in(&work)?;
    let root = staging.path().join("root");
    fs::create_dir_all(root.join("tmp/.X11-unix"))?;
    fs::create_dir_all(root.join(work.strip_prefix("/")?).join(".home"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for directory in [root.join("tmp"), root.join("tmp/.X11-unix")] {
            fs::set_permissions(directory, fs::Permissions::from_mode(0o1777))?;
        }
    }
    let mut pack = RuntimePack {
        root: &root,
        files: BTreeMap::new(),
        cancellation,
    };
    pack.system(paths)?;
    let mut manifest = pack.launch_inputs(&work, &project, &session)?;
    let receipts = work.join("test-receipts");
    if receipts.try_exists()? {
        pack.copy(&receipts, Some(&receipts))?;
    }
    manifest.files.extend(pack.files);
    manifest.bytes = manifest.files.values().map(|row| row.bytes).sum();
    let game = root.join(work.strip_prefix("/")?);
    fs::write(
        game.join("runtime-manifest.json"),
        facet_json::to_string(&manifest)?,
    )?;
    fs::rename(game, staging.path().join("game"))?;
    fs::rename(staging.path(), destination)?;
    Ok(PackReport {
        runtime_files: manifest.files.len(),
        runtime_bytes: manifest.bytes,
        argfile: manifest.argfile,
    })
}
