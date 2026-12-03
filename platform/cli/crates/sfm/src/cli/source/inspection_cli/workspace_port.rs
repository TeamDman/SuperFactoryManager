use super::*;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::apply_java4shell_mitigation_to_command;
use std::ffi::OsString;
use std::fs;
use std::iter;
use std::process::Command;
use std::time::Duration;

const TESTS: &[&str] = &[
    "screen/SFMScissorStackTests",
    "screen/explorer/SFMExplorerPreviewPlacementTests",
    "action/SFMClientActionContinuationTests",
    "screen/workspace/SFMHeadlessWorkspaceTestSupport",
    "screen/explorer/SFMExplorerPanelViewportTests",
    "screen/explorer/SFMExplorerPanelInteractionTests",
    "screen/SFMTextEditorReadOnlyChromeTests",
    "syntax/SFMTextEditorSyntaxSessionTests",
];

#[derive(Debug, Facet)]
pub struct InspectionWorkspaceTestsArgs {
    #[facet(args::named)]
    pub projection: PathBuf,
    #[facet(args::named)]
    pub native_javac_args: PathBuf,
    #[facet(args::named)]
    pub main_classes: PathBuf,
    #[facet(args::named)]
    pub java_home: PathBuf,
    #[facet(args::named)]
    pub junit_console: PathBuf,
    #[facet(args::named)]
    pub vanilla_client: PathBuf,
    /// Empty output directory to create for focused test classes and logs.
    #[facet(args::named)]
    pub output: PathBuf,
    #[facet(default, args::named)]
    pub inspection_workspace: Option<PathBuf>,
    #[facet(default, args::named)]
    pub syntax_worker: Option<PathBuf>,
}

impl InspectionWorkspaceTestsArgs {
    fn test_classpath(&self) -> Result<OsString> {
        let args = fs::read_to_string(&self.native_javac_args)?;
        let mut lines = args.lines().map(str::trim);
        let classpath = lines
            .find(|&line| line == "-classpath")
            .and_then(|_| lines.next())
            .ok_or_else(|| eyre::eyre!("Native javac args have no classpath"))?
            .trim_matches('"');
        let cp = env::join_paths(
            iter::once(self.main_classes.clone())
                .chain(env::split_paths(classpath))
                .chain([
                    self.projection.join("src/main/resources"),
                    self.junit_console.clone(),
                    self.vanilla_client.clone(),
                ]),
        )?;
        Ok(cp)
    }

    pub(in super::super) fn invoke(
        mut self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        host: &MinecraftToolchainEnvironment,
    ) -> Result<CliOutput> {
        let base = sfm_core::paths::InvocationDirectory::new(invocation_dir)?;
        self.projection = base.resolve(&self.projection)?;
        self.native_javac_args = base.resolve(&self.native_javac_args)?;
        self.main_classes = base.resolve(&self.main_classes)?;
        self.java_home = base.resolve(&self.java_home)?;
        self.junit_console = base.resolve(&self.junit_console)?;
        self.vanilla_client = base.resolve(&self.vanilla_client)?;
        self.output = base.resolve(&self.output)?;
        self.inspection_workspace = self
            .inspection_workspace
            .as_deref()
            .map(|p| base.resolve(p))
            .transpose()?;
        self.syntax_worker = self
            .syntax_worker
            .as_deref()
            .map(|p| base.resolve(p))
            .transpose()?;
        let runtime = match (&self.inspection_workspace, &self.syntax_worker) {
            (Some(workspace), Some(worker)) => Some((workspace, worker)),
            (None, None) => None,
            _ => {
                return Err(eyre::eyre!(
                    "Supply --inspection-workspace and --syntax-worker together"
                ));
            }
        };
        let cp = self.test_classpath()?;
        fs::create_dir(&self.output)?;
        let classes = self.output.join("classes");
        fs::create_dir(&classes)?;
        let src = self.projection.join("src/test/java/ca/teamdman/sfm/client");
        let mut compile = Command::new(jdk_tool(&self.java_home, "javac"));
        compile
            .args(["-proc:none", "-encoding", "UTF-8", "-cp"])
            .arg(&cp)
            .arg("-d")
            .arg(&classes)
            .args(TESTS.iter().map(|name| src.join(format!("{name}.java"))));
        if runtime.is_some() {
            let probe = self.output.join("PortRuntimeSmoke.java");
            fs::write(
                &probe,
                include_bytes!(
                    "../../../../tests/fixtures/release-inspection/PortRuntimeSmoke.java"
                ),
            )?;
            compile.arg(probe);
        }
        fs::write(
            self.output.join("compile.log"),
            run_jdk(&mut compile, cancellation, Duration::from_secs(300))?,
        )?;
        let cp = env::join_paths(iter::once(classes).chain(env::split_paths(&cp)))?;
        let java = jdk_tool(&self.java_home, "java");
        let mut tests = Command::new(&java);
        apply_java4shell_mitigation_to_command(&mut tests, &[], Some(host));
        tests
            .args(["-Xmx1G", "-cp"])
            .arg(&cp)
            .arg("org.junit.platform.console.ConsoleLauncher")
            .args(["--details", "summary", "--disable-ansi-colors"]);
        for name in TESTS.iter().filter(|n| n.ends_with("Tests")) {
            tests
                .arg("--select-class")
                .arg(format!("ca.teamdman.sfm.client.{}", name.replace('/', ".")));
        }
        fs::write(
            self.output.join("tests.log"),
            run_jdk(&mut tests, cancellation, Duration::from_secs(300))?,
        )?;
        if let Some((workspace, worker)) = runtime {
            let mut smoke = Command::new(java);
            apply_java4shell_mitigation_to_command(&mut smoke, &[], Some(host));
            smoke
                .args(["-Xmx256m", "-cp"])
                .arg(cp)
                .arg("PortRuntimeSmoke")
                .arg(worker)
                .arg(workspace)
                .arg(self.output.join("deliberately-missing.json"));
            fs::write(
                self.output.join("runtime.log"),
                run_jdk(&mut smoke, cancellation, Duration::from_secs(60))?,
            )?;
        }
        Ok(CliOutput::facet((
            "workspace tests passed",
            self.output.to_string_lossy().into_owned(),
        )))
    }
}
