use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::project_compilation_cache;
use crate::jar_build::engine::project_compile_identity;
use eyre::Context;
use eyre::Result;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn write_javac_argfile(
    context: &ExecutionContext<'_>,
    argfile: &Path,
    classpath: &[PathBuf],
    sources: &[PathBuf],
    classes_dir: &Path,
) -> Result<()> {
    context.bail_if_cancelled()?;
    let refmap = context
        .plan
        .cache_dir
        .join("project")
        .join("resources")
        .join("sfm.refmap.json");
    let out_tsrg = context
        .plan
        .cache_dir
        .join("project")
        .join("compileJava-mappings.tsrg");
    let reobf_tsrg = context.forge_mapping_path("official_to_srg.tsrg")?;
    if let Some(parent) = refmap.parent() {
        fs::create_dir_all(parent)?;
    }
    context.bail_if_cancelled()?;

    let mut args = Vec::new();
    args.extend([
        "-encoding".to_string(),
        "UTF-8".to_string(),
        "-g".to_string(),
        "-Xmaxerrs".to_string(),
        "0".to_string(),
        "-d".to_string(),
        classes_dir.display().to_string(),
        "-classpath".to_string(),
        join_classpath(classpath),
        "-sourcepath".to_string(),
        String::new(),
        "-AoutRefMapFile=".to_string() + &refmap.display().to_string(),
    ]);
    append_javac_release_args(
        &mut args,
        context.plan.java_release,
        context.plan.java.major_version,
    );
    if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        args.extend([
            "-AdefaultObfuscationEnv=named".to_string(),
            "-AdisableTargetValidator=true".to_string(),
        ]);
    } else {
        args.extend([
            "-AoutTsrgFile=".to_string() + &out_tsrg.display().to_string(),
            "-AreobfTsrgFile=".to_string() + &reobf_tsrg.display().to_string(),
            "-AmappingTypes=tsrg".to_string(),
            "-AdefaultObfuscationEnv=searge".to_string(),
        ]);
    }
    for source in sources {
        context.bail_if_cancelled()?;
        args.push(source.display().to_string());
    }

    if let Some(parent) = argfile.parent() {
        fs::create_dir_all(parent)?;
    }
    context.bail_if_cancelled()?;
    write_compilation_argfiles(context, argfile, classpath, &args)?;
    Ok(())
}

pub(in crate::jar_build::engine) fn write_javac_no_ap_argfile(
    context: &ExecutionContext<'_>,
    argfile: &Path,
    classpath: &[PathBuf],
    sources: &[PathBuf],
    classes_dir: &Path,
) -> Result<()> {
    context.bail_if_cancelled()?;
    let mut args = no_ap_javac_arguments(
        classpath,
        classes_dir,
        context.plan.java_release,
        context.plan.java.major_version,
    );
    for source in sources {
        context.bail_if_cancelled()?;
        args.push(source.display().to_string());
    }

    if let Some(parent) = argfile.parent() {
        fs::create_dir_all(parent)?;
    }
    context.bail_if_cancelled()?;
    write_compilation_argfiles(context, argfile, classpath, &args)?;
    Ok(())
}

pub(in crate::jar_build::engine) fn no_ap_javac_arguments(
    classpath: &[PathBuf],
    classes_dir: &Path,
    release: u32,
    major: u32,
) -> Vec<String> {
    let mut args = Vec::new();
    args.extend([
        "-encoding".to_string(),
        "UTF-8".to_string(),
        "-g".to_string(),
        "-Xmaxerrs".to_string(),
        "0".to_string(),
        "-proc:none".to_string(),
        "-d".to_string(),
        classes_dir.display().to_string(),
        "-classpath".to_string(),
        join_classpath(classpath),
        "-sourcepath".to_string(),
        String::new(),
    ]);
    append_javac_release_args(&mut args, release, major);
    args
}

fn append_javac_release_args(args: &mut Vec<String>, java_release: u32, java_major_version: u32) {
    if java_major_version != java_release {
        args.extend(["--release".to_string(), java_release.to_string()]);
    }
}

pub(in crate::jar_build::engine) fn join_classpath(classpath: &[PathBuf]) -> String {
    let separator = if cfg!(windows) { ";" } else { ":" };
    classpath
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(separator)
}

pub(in crate::jar_build::engine) fn escape_argfile_arg(arg: String) -> String {
    if arg.is_empty() {
        "\"\"".to_string()
    } else if arg.contains(' ') || arg.contains('(') || arg.contains(')') {
        format!("\"{}\"", arg.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        arg
    }
}

pub(in crate::jar_build::engine) fn compilation_argfile_fingerprint_path(
    context: &ExecutionContext<'_>,
    argfile: &Path,
) -> PathBuf {
    if context.verify_compilation_outputs && context.held_neoform_compile_jar.is_some() {
        argfile.with_extension("fingerprint.args")
    } else {
        argfile.to_path_buf()
    }
}

fn write_compilation_argfiles(
    context: &ExecutionContext<'_>,
    argfile: &Path,
    classpath: &[PathBuf],
    args: &[String],
) -> Result<()> {
    let canonical = if context.verify_compilation_outputs {
        context
            .held_neoform_compile_jar
            .map(|held| project_compile_identity::arguments(args, classpath, held))
            .transpose()?
    } else {
        None
    };
    write_compilation_arguments(context, argfile, args)?;
    if let Some(canonical) = canonical {
        write_compilation_arguments(
            context,
            &compilation_argfile_fingerprint_path(context, argfile),
            &canonical,
        )?;
    }
    Ok(())
}

// Call through either the product classpath guard above or the held, built-in
// JunitRunnerCompile contract. This writer retains strict cache ownership.
pub(in crate::jar_build::engine) fn write_compilation_arguments(
    context: &ExecutionContext<'_>,
    argfile: &Path,
    args: &[String],
) -> Result<()> {
    let render = |values: &[String]| {
        values
            .iter()
            .cloned()
            .map(escape_argfile_arg)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let actual = render(args);
    if context.verify_compilation_outputs {
        project_compilation_cache::write_record(
            &context.plan.cache_dir,
            argfile,
            actual.as_bytes(),
        )?;
    } else {
        fs::write(argfile, actual)
            .wrap_err_with(|| format!("Failed to write {}", argfile.display()))?;
    }
    Ok(())
}
