use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::RetainedSpecialSourceScratch;
use crate::jar_build::engine::escape_argfile_arg;
use crate::jar_build::java_mitigation;
use eyre::Context as _;
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
#[cfg(windows)]
use std::path::Component;
use std::path::Path;
#[cfg(windows)]
use std::path::Prefix;
use tempfile::NamedTempFile;

pub(in crate::jar_build::engine) fn java_tool_argfile_argument(
    argfile: &Path,
) -> eyre::Result<OsString> {
    #[cfg(windows)]
    use std::os::windows::ffi::OsStrExt as _;

    eyre::ensure!(
        argfile.is_absolute(),
        "Java tool transport path must be absolute"
    );
    #[cfg(windows)]
    eyre::ensure!(
        argfile.as_os_str().encode_wide().count() < 260
            && !matches!(
                argfile.components().next(),
                Some(Component::Prefix(prefix))
                    if matches!(prefix.kind(), Prefix::Verbatim(_)
                        | Prefix::VerbatimDisk(_)
                        | Prefix::VerbatimUNC(_, _))
            ),
        "Java tool transport path must use a normal Windows spelling below 260 UTF-16 units"
    );
    let mut argument = OsString::from("@");
    argument.push(argfile);
    Ok(argument)
}

pub(in crate::jar_build::engine) fn java_tool_argfile_transport(
    contents: &[u8],
) -> eyre::Result<NamedTempFile> {
    let mut transport = tempfile::Builder::new()
        .prefix("sfm-java-args-")
        .suffix(".args")
        .tempfile()
        .wrap_err("cannot create owned Java argument-file transport")?;
    java_tool_argfile_argument(transport.path())?;
    transport.as_file_mut().write_all(contents)?;
    transport.as_file_mut().flush()?;
    Ok(transport)
}

pub(in crate::jar_build::engine) fn java_tool_launch_cwd<'a>(
    diagnostic_dir: &'a Path,
    scratch: Option<&'a RetainedSpecialSourceScratch>,
) -> eyre::Result<&'a Path> {
    if let Some(scratch) = scratch {
        scratch.recheck_empty()?;
        Ok(&scratch.path)
    } else {
        Ok(diagnostic_dir)
    }
}

pub(in crate::jar_build::engine) fn encoded_java_argfile(arguments: Vec<String>) -> String {
    arguments
        .into_iter()
        .map(escape_argfile_arg)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(in crate::jar_build::engine) fn java_tool_option_host(
    plan: &BuildPlan,
) -> Option<&MinecraftToolchainEnvironment> {
    plan.java_trust
        .inherits_java_options(plan.java.major_version)
        .then_some(&plan.host)
}

pub(in crate::jar_build::engine) fn write_java_tool_argument_file(
    path: &Path,
    jvm_args: &[&str],
    classpath: &str,
    main_class: &str,
    args: &[String],
    host: Option<&MinecraftToolchainEnvironment>,
) -> eyre::Result<String> {
    let mut java_args = jvm_args
        .iter()
        .map(|arg| (*arg).to_string())
        .collect::<Vec<_>>();
    java_mitigation::prepend_java4shell_mitigation_args(&mut java_args, host);
    java_args.extend([
        "-cp".to_string(),
        classpath.to_owned(),
        main_class.to_owned(),
    ]);
    java_args.extend(args.iter().cloned());
    let contents = encoded_java_argfile(java_args);
    fs::write(path, &contents).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    Ok(contents)
}
