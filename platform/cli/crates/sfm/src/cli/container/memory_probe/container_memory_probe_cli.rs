use super::super::guest_io::WorkerSecurity;
use super::super::guest_io::create;
use super::super::guest_io::field;
use super::super::guest_io::read;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::path::Path;
use std::str::from_utf8;

#[derive(Debug, Facet)]
pub struct MemoryProbe;
#[derive(Facet)]
struct Capacity {
    schema: String,
    total: u64,
    available: u64,
    uid: u64,
    no_new_privileges: u64,
    effective_caps: String,
    seccomp: u64,
}
impl MemoryProbe {
    pub(crate) fn invoke() -> Result<()> {
        let bytes = read(Path::new("/proc/meminfo"), 32768)?;
        let input = from_utf8(&bytes)?;
        let memory = |name| -> Result<u64> {
            let raw = field(input, name)?;
            let amount = raw
                .strip_suffix(" kB")
                .ok_or_else(|| eyre!("unexpected unit for {name}"))?;
            amount
                .trim()
                .parse::<u64>()?
                .checked_mul(1024)
                .ok_or_else(|| eyre!("memory count overflow"))
        };
        let security =
            WorkerSecurity::parse(from_utf8(&read(Path::new("/proc/self/status"), 65536)?)?)?;
        let total = memory("MemTotal")?;
        let available = memory("MemAvailable")?;
        ensure!(available <= total, "invalid available memory");
        create(
            Path::new("/tmp/sfm-memory.json"),
            &Capacity {
                schema: "sfm:memory_probe@1".into(),
                total,
                available,
                uid: security.uid,
                no_new_privileges: security.no_new_privileges,
                effective_caps: security.effective_caps,
                seccomp: security.seccomp,
            },
        )
    }
}
