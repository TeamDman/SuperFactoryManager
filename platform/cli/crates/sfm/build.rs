use std::error::Error;
use std::io;
use std::io::Write;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn main() -> Result<(), Box<dyn Error>> {
    let mut output = io::stdout().lock();
    add_build_script_inputs(&mut output)?;
    writeln!(output, "cargo:rerun-if-changed=resources")?;
    add_exe_resources()?;
    add_build_timestamp(&mut output)?;
    Ok(())
}

/// Re-run the build script when normal binary inputs change so embedded build metadata stays fresh.
fn add_build_script_inputs(output: &mut impl Write) -> io::Result<()> {
    writeln!(output, "cargo:rerun-if-changed=build.rs")?;
    writeln!(output, "cargo:rerun-if-changed=Cargo.toml")?;
    writeln!(output, "cargo:rerun-if-changed=src")
}

/// Embeds Windows resources (like application icon) into the executable.
fn add_exe_resources() -> Result<(), embed_resource::CompilationResult> {
    embed_resource::compile("resources/app.rc", embed_resource::NONE).manifest_required()
}

/// Capture build time as a UTC instant so the runtime can render it in the user's local timezone.
fn add_build_timestamp(output: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    writeln!(output, "cargo:rustc-env=BUILD_TIMESTAMP_UNIX={timestamp}")?;
    Ok(())
}
