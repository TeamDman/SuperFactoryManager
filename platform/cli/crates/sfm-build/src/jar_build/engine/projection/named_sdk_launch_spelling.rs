use super::named_sdk_launch::normal_named_sdk_spelling;
use super::named_sdk_spelling_input::NamedSdkSpellingInput;
use crate::cancellation::CancellationToken;
use crate::jdk;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) struct NamedSdkLaunchSpelling {
    pub(in crate::jar_build::engine) canonical_home: PathBuf,
    pub(in crate::jar_build::engine) launch_home: PathBuf,
    pub(in crate::jar_build::engine) inputs: Vec<NamedSdkSpellingInput>,
}

impl NamedSdkLaunchSpelling {
    pub(in crate::jar_build::engine) fn capture(
        home: &Path,
        cancellation: &CancellationToken,
    ) -> eyre::Result<Self> {
        use crate::source_projection::checked_path::checked_directory;
        cancellation.bail_if_cancelled()?;
        let canonical_home = checked_directory(home)?;
        let launch_home = normal_named_sdk_spelling(&canonical_home)?;
        eyre::ensure!(
            checked_directory(&launch_home)? == canonical_home,
            "named SDK normal home does not resolve to its checked canonical home"
        );
        let mut inputs = Vec::with_capacity(4);
        for relative in [
            if cfg!(windows) {
                "bin/java.exe"
            } else {
                "bin/java"
            },
            if cfg!(windows) {
                "bin/javac.exe"
            } else {
                "bin/javac"
            },
            "release",
            "lib/modules",
        ] {
            inputs.push(NamedSdkSpellingInput::capture(
                &canonical_home,
                &launch_home,
                relative,
                cancellation,
            )?);
        }
        let captured = Self {
            canonical_home,
            launch_home,
            inputs,
        };
        captured.recheck(cancellation)?;
        Ok(captured)
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        use crate::source_projection::checked_path::checked_directory;
        use crate::source_projection::checked_path::checked_file;
        cancellation.bail_if_cancelled()?;
        eyre::ensure!(
            checked_directory(&self.canonical_home)? == self.canonical_home
                && checked_directory(&self.launch_home)? == self.canonical_home,
            "named SDK home changed after spelling verification"
        );
        for input in &self.inputs {
            let relative = input.canonical_path.strip_prefix(&self.canonical_home)?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            checked_file(&self.canonical_home, &relative)?;
            checked_file(&self.launch_home, &relative)?;
            input.recheck(cancellation)?;
        }
        Ok(())
    }

    pub(in crate::jar_build::engine) fn require_resolved_paths(
        &self,
        resolved: &jdk::ResolvedJava,
    ) -> eyre::Result<()> {
        eyre::ensure!(
            resolved.home.as_deref() == Some(self.launch_home.as_path())
                && resolved.executable == self.inputs[0].launch_path,
            "named SDK resolver changed the verified home or executable; no fallback is permitted"
        );
        Ok(())
    }
}
