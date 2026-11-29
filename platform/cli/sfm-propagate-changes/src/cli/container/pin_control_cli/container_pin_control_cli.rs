use super::super::guest_io::create;
use super::super::guest_io::read;
use crate::source_projection::provenance::sha256;
use facet::Facet;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct PinControlCli;

#[derive(Facet)]
struct Pin {
    schema: String,
    executable: String,
    sha256: String,
}

impl PinControlCli {
    pub(crate) fn invoke() -> eyre::Result<()> {
        let executable = "/opt/sfm/cargo/bin/sfm";
        let bytes = read(Path::new(executable), 256 * 1024 * 1024)?;
        create(
            Path::new("/opt/sfm/control-cli-pin.json"),
            &Pin {
                schema: "sfm:container_control_cli@2".into(),
                executable: executable.into(),
                sha256: sha256(&bytes),
            },
        )
    }
}
