use gix::path::from_bstr;
use std::env;
use std::error::Error;
use std::time::SystemTime;
use std::time::SystemTimeError;
use std::time::UNIX_EPOCH;

fn main() -> Result<(), Box<dyn Error>> {
    add_build_script_inputs();
    add_exe_resources()?;
    add_git_revision()?;
    add_build_timestamp()?;
    Ok(())
}

/// Re-run the build script when normal binary inputs change so embedded build metadata stays fresh.
fn add_build_script_inputs() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
}

/// Embeds Windows resources (like application icon) into the executable.
fn add_exe_resources() -> Result<(), embed_resource::CompilationResult> {
    println!("cargo:rerun-if-changed=resources");

    embed_resource::compile("resources/app.rc", embed_resource::NONE).manifest_required()
}

/// In your code you can now access git revision using
/// ```rust
/// let git_rev = option_env!("GIT_REVISION").unwrap_or("unknown");
/// ```
fn add_git_revision() -> Result<(), Box<dyn Error>> {
    let repository =
        gix::discover(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing Cargo manifest directory")?)
            .ok();
    add_git_revision_inputs(repository.as_ref());

    // `cargo install --path` builds from a temporary source copy without `.git`. The installer
    // captures its worktree revision before Cargo makes that copy and supplies this narrow override.
    let rev = install_git_revision_override()?.unwrap_or_else(|| {
        repository
            .as_ref()
            .and_then(|repo| repo.head_id().ok()?.shorten().ok())
            .map_or_else(|| "unknown".to_owned(), |id| id.to_string())
    });

    println!("cargo:rustc-env=GIT_REVISION={rev}");
    Ok(())
}

/// Re-run the build script when the current git revision changes.
fn add_git_revision_inputs(repository: Option<&gix::Repository>) {
    println!("cargo:rerun-if-env-changed=SFM_PROPAGATE_CHANGES_INSTALL_GIT_REVISION");
    if let Some(repo) = repository {
        println!(
            "cargo:rerun-if-changed={}",
            repo.git_dir().join("HEAD").display()
        );
        if let Ok(Some(name)) = repo.head_name() {
            println!(
                "cargo:rerun-if-changed={}",
                repo.common_dir().join(from_bstr(name.as_bstr())).display()
            );
            let packed_refs = repo.common_dir().join("packed-refs");
            if packed_refs.is_file() {
                println!("cargo:rerun-if-changed={}", packed_refs.display());
            }
        }
    }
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

/// Capture build time as a UTC instant so the runtime can render it in the user's local timezone.
fn add_build_timestamp() -> Result<(), SystemTimeError> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    println!("cargo:rustc-env=BUILD_TIMESTAMP_UNIX={timestamp}");
    Ok(())
}
