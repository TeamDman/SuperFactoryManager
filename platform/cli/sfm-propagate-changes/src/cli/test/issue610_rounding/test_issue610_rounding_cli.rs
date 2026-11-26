use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::cli::test::java_fixture::execute;
use crate::cli::test::java_fixture::jdk_tool;
use crate::cli::test::java_fixture::run_fixture;
use eyre::ContextCompat;
use eyre::Result;
use facet::Facet;
use figue as args;
use std::env::join_paths;
use std::env::split_paths;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct Issue610RoundingArgs {
    /// JDK matching the resolved Minecraft 1.21.1 classpath.
    #[facet(args::named)]
    pub java_home: PathBuf,
    /// Existing javac-gametest.args containing -classpath and the resolved dependencies.
    #[facet(args::named)]
    pub compile_args: PathBuf,
}

impl Issue610RoundingArgs {
    pub(in crate::cli::test) fn invoke(
        self,
        invocation_dir: &Path,
        token: &CancellationToken,
    ) -> Result<CliOutput> {
        let home = invocation_dir.join(self.java_home);
        let args = fs::read_to_string(invocation_dir.join(self.compile_args))?;
        let mut lines = args.lines();
        let classpath = lines
            .find(|line| line.trim() == "-classpath")
            .and_then(|_| lines.next())
            .map(|line| line.trim().trim_matches('"'))
            .filter(|s| !s.is_empty())
            .wrap_err("missing -classpath value in javac arguments")?;
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("MekanismRoundingProbe.java");
        fs::write(
            &source,
            include_bytes!("../../../../tests/fixtures/issue610/MekanismRoundingProbe.java"),
        )?;
        let runtime = join_paths(
            std::iter::once(temp.path().to_path_buf()).chain(split_paths(OsStr::new(classpath))),
        )?;
        run_fixture(token, async {
            execute(
                jdk_tool(&home, "javac")
                    .args(["-proc:none", "-cp", classpath, "-d"])
                    .arg(temp.path())
                    .arg(source),
                60,
            )
            .await?;
            let result = execute(
                jdk_tool(&home, "java")
                    .arg("-cp")
                    .arg(runtime)
                    .arg("mekanism.common.integration.energy.forgeenergy.MekanismRoundingProbe"),
                20,
            )
            .await?;
            Ok(CliOutput::facet(
                String::from_utf8(result.stdout)?
                    .lines()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            ))
        })
    }
}
