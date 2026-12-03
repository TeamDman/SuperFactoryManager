use gix::path::from_bstr;
use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::fs::File;
use std::io;
use std::io::BufWriter;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let mut cargo = io::stdout().lock();
    write_source_manifest(
        Path::new("src/jar_build/engine"),
        "engine-sources.bin",
        &mut cargo,
    )?;
    write_source_manifest(
        Path::new("src/jar_build/engine_execute"),
        "engine-execute-sources.bin",
        &mut cargo,
    )?;
    write_source_manifest(
        Path::new("src/jar_build/engine_sources"),
        "engine-sources-sources.bin",
        &mut cargo,
    )?;
    add_git_revision(&mut cargo)
}

fn write_source_manifest(
    root: &Path,
    output_name: &str,
    cargo: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    writeln!(cargo, "cargo:rerun-if-changed={}", root.display())?;
    let mut directories = vec![PathBuf::new()];
    let mut sources = Vec::new();
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(root.join(&directory))? {
            let entry = entry?;
            let path = directory.join(entry.file_name());
            let rel_path = root.join(&path);
            if entry.file_type()?.is_dir() {
                // Test modules are outside the release artifact recipe.
                if path == Path::new("tests") {
                    continue;
                }
                writeln!(cargo, "cargo:rerun-if-changed={}", rel_path.display())?;
                directories.push(path);
            } else if path.extension() == Some(OsStr::new("rs")) {
                writeln!(cargo, "cargo:rerun-if-changed={}", rel_path.display())?;
                let name = path.to_str().ok_or("invalid Rust source path")?;
                sources.push((name.replace('\\', "/"), path));
            }
        }
    }
    // The receipt hashes this manifest, including each relative path and its source bytes.
    sources.sort_unstable_by(|left, right| left.0.cmp(&right.0));

    let out_dir = env::var_os("OUT_DIR").ok_or("missing Cargo output directory")?;
    let mut output = BufWriter::new(File::create(PathBuf::from(out_dir).join(output_name))?);
    for (name, path) in sources {
        output.write_all(name.as_bytes())?;
        output.write_all(&[0])?;
        output.write_all(&fs::read(root.join(path))?)?;
        output.write_all(&[0])?;
    }
    output.flush()?;
    Ok(())
}

/// In your code you can now access git revision using
/// ```rust
/// let git_rev = option_env!("GIT_REVISION").unwrap_or("unknown");
/// ```
fn add_git_revision(cargo: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let repository =
        gix::discover(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing Cargo manifest directory")?)
            .ok();
    add_git_revision_inputs(repository.as_ref(), cargo)?;

    // `cargo install --path` builds from a temporary source copy without `.git`. The installer
    // captures its worktree revision before Cargo makes that copy and supplies this narrow override.
    let rev = install_git_revision_override()?.unwrap_or_else(|| {
        repository
            .as_ref()
            .and_then(|repo| repo.head_id().ok()?.shorten().ok())
            .map_or_else(|| "unknown".to_owned(), |id| id.to_string())
    });

    writeln!(cargo, "cargo:rustc-env=GIT_REVISION={rev}")?;
    Ok(())
}

/// Re-run the build script when the current git revision changes.
fn add_git_revision_inputs(
    repository: Option<&gix::Repository>,
    cargo: &mut impl Write,
) -> io::Result<()> {
    writeln!(
        cargo,
        "cargo:rerun-if-env-changed=SFM_PROPAGATE_CHANGES_INSTALL_GIT_REVISION"
    )?;
    if let Some(repo) = repository {
        writeln!(
            cargo,
            "cargo:rerun-if-changed={}",
            repo.git_dir().join("HEAD").display()
        )?;
        if let Ok(Some(name)) = repo.head_name() {
            writeln!(
                cargo,
                "cargo:rerun-if-changed={}",
                repo.common_dir().join(from_bstr(name.as_bstr())).display()
            )?;
            let packed_refs = repo.common_dir().join("packed-refs");
            if packed_refs.is_file() {
                writeln!(cargo, "cargo:rerun-if-changed={}", packed_refs.display())?;
            }
        }
    }
    Ok(())
}

fn install_git_revision_override() -> Result<Option<String>, Box<dyn Error>> {
    let Some(value) = env::var_os("SFM_PROPAGATE_CHANGES_INSTALL_GIT_REVISION") else {
        return Ok(None);
    };
    let value = value.into_string().map_err(
        |_non_unicode_value| "SFM_PROPAGATE_CHANGES_INSTALL_GIT_REVISION must be valid Unicode",
    )?;
    if !(7..=64).contains(&value.len())
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("SFM_PROPAGATE_CHANGES_INSTALL_GIT_REVISION must contain 7 to 64 lowercase hexadecimal characters".into());
    }
    Ok(Some(value))
}
