use super::super::guest_io::create;
use super::super::guest_io::json;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::f64::consts::TAU;
use std::fs::OpenOptions;
use std::fs::{self};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Facet)]
pub struct SessionController {
    #[facet(args::positional)]
    pub operation: String,
    #[facet(args::positional)]
    pub nonce: String,
}
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(crate) struct Operation {
    pub op: String,
    #[facet(default, skip_serializing_if=Option::is_none)]
    pub game_test: Option<String>,
    #[facet(default, skip_serializing_if=Option::is_none)]
    pub angle: Option<f64>,
}
#[derive(Facet)]
struct Request<'a> {
    #[facet(flatten)]
    operation: &'a Operation,
    sequence: u64,
}
#[derive(Facet)]
struct Ready {
    schema: String,
    max_requests: u64,
}
#[derive(Facet)]
pub(crate) struct ResponseHeader {
    pub schema: String,
    pub sequence: u64,
}
#[derive(Facet)]
struct Receipt {
    #[facet(default,skip_serializing_if=Option::is_none)]
    sequence: Option<u64>,
    #[facet(default,skip_serializing_if=Option::is_none)]
    error: Option<String>,
}

impl SessionController {
    pub(crate) fn invoke(self) -> Result<()> {
        ensure!(
            self.nonce.len() == 16
                && self
                    .nonce
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "invalid controller nonce"
        );
        let nonce = &self.nonce;
        let operation = facet_json::from_str(&self.operation)?;
        let result = publish(
            Path::new(
                "/work/platform/minecraft/projections/sfm-dev/mc-1.19.2/runGameTestPreview/managed-session",
            ),
            &operation,
            nonce,
        );
        let receipt = match &result {
            Ok(sequence) => Receipt {
                sequence: Some(*sequence),
                error: None,
            },
            Err(error) => Receipt {
                sequence: None,
                error: Some(format!("{error:#}")),
            },
        };
        create(
            &Path::new("/work/output").join(format!("controller-{nonce}.json")),
            &receipt,
        )?;
        result.map(|_| ())
    }
}
pub(crate) fn publish(root: &Path, operation: &Operation, nonce: &str) -> Result<u64> {
    match operation.op.as_str() {
        "stop" | "reset" => ensure!(
            operation.game_test.is_none() && operation.angle.is_none(),
            "unexpected command parameters"
        ),
        "run_game_test" => {
            ensure!(
                operation.angle.is_none()
                    && operation.game_test.as_ref().is_some_and(|s| !s.is_empty()
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')),
                "invalid game test id"
            );
        }
        "capture" => ensure!(
            operation.game_test.is_none()
                && operation
                    .angle
                    .is_some_and(|v| v.is_finite() && v.abs() <= TAU),
            "invalid capture angle"
        ),
        _ => {
            bail!("unsupported controller operation");
        }
    }
    let ready: Ready = json(&root.join("ready.json"), 2 * 1024 * 1024)?;
    ensure!(
        ready.schema == "sfm.managed-session/1" && ready.max_requests == 128,
        "unexpected managed session readiness contract"
    );
    let lock_path = root.join("controller.lock");
    let mut lock = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)?;
    let result = (|| -> Result<u64> {
        lock.write_all(nonce.as_bytes())?;
        for sequence in 1..=ready.max_requests {
            let response = root.join(format!("{sequence:06}.response.json"));
            if response.try_exists()? {
                let prior: ResponseHeader = json(&response, 2 * 1024 * 1024)?;
                ensure!(
                    prior.schema == "sfm.managed-session-response/1" && prior.sequence == sequence,
                    "invalid prior managed response"
                );
                continue;
            }
            let request = root.join(format!("{sequence:06}.request.json"));
            ensure!(
                !request.try_exists()?,
                "another operation is pending; status before retry"
            );
            let mut pending = tempfile::NamedTempFile::new_in(root)?;
            pending.write_all(&facet_json::to_vec(&Request {
                operation,
                sequence,
            })?)?;
            pending.persist_noclobber(request)?;
            return Ok(sequence);
        }
        bail!("managed request budget exhausted");
    })();
    drop(lock);
    fs::remove_file(lock_path)?;
    result
}
