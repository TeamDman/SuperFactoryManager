use std::env;
use std::fs;
use std::io;
use std::io::Write as _;
use std::path::PathBuf;

fn main() -> eyre::Result<()> {
    let definition = "src/sfm_control.vox";
    writeln!(io::stdout().lock(), "cargo:rerun-if-changed={definition}")?;
    let service = fs::read_to_string(definition)?
        .parse::<proc_macro2::TokenStream>()
        .map_err(|error| eyre::eyre!("invalid Vox service tokens: {error}"))?;
    let service = vox_macros_core::parse(&service)
        .map_err(|error| eyre::eyre!("invalid Vox service definition: {}", error.message))?;
    let generated = vox_macros_core::generate_service(
        &service,
        &"vox"
            .parse()
            .map_err(|error| eyre::eyre!("invalid Vox path: {error}"))?,
    )
    .map_err(|error| eyre::eyre!("cannot generate Vox service: {}", error.message))?
    .to_string();

    // Vox injects an allow for all Clippy lints. Keep the generated descriptor
    // subject to the same workspace lints as the rest of the protocol.
    let generated = generated.replace("# [allow (non_snake_case , clippy :: all)]", "");
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or_else(|| eyre::eyre!("missing OUT_DIR"))?);
    fs::write(out.join("sfm_control.rs"), generated)?;
    Ok(())
}
