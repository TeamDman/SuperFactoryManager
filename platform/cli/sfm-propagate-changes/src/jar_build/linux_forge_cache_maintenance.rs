use super::FORGE_ROLES;
use super::MCP_ROLES;
use super::REMAP_ROLES;
use super::Store;
use crate::cancellation::CancellationToken;
use crate::jar_build::DependencyCacheKind;
use crate::jar_build::local_dependency_cache::linux_io::Directory;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use std::fs;
use std::path::Path;

fn open_store(
    root: &Path,
    kind: DependencyCacheKind,
    key: &str,
    cancel: &CancellationToken,
) -> Result<Store> {
    ensure!(
        crate::jar_build::forge_cache_recipe::valid_store_directory(key),
        "Invalid Forge recipe key"
    );
    let (label, roles) = match kind {
        DependencyCacheKind::Mcp => ("mcp", MCP_ROLES),
        DependencyCacheKind::Forge => ("forge", FORGE_ROLES),
        DependencyCacheKind::Remap => ("remap", REMAP_ROLES),
        DependencyCacheKind::Neoform => bail!("NeoForm uses a separate store"),
    };
    let directory = Directory::open(&root.join(kind.store()))?.child(key, false)?;
    directory.require_owner()?;
    let fingerprint = if key.starts_with("mc-") {
        let marker = crate::jar_build::local_dependency_cache::linux_io::HeldFile::capture(
            &directory,
            "producer.txt",
            128,
            cancel,
        )?;
        String::from_utf8(marker.content(cancel)?)?
    } else {
        format!("sha256:{key}")
    };
    Store::begin_named(root, label, key, &fingerprint, roles, cancel)
}

pub(crate) fn doctor_linux_forge_cache(
    root: &Path,
    kind: DependencyCacheKind,
    key: Option<&str>,
    cancel: &CancellationToken,
) -> Result<Vec<String>> {
    let keys = match key {
        Some(key) => vec![key.to_owned()],
        None => {
            let dir = Directory::open(&root.join(kind.store()))?;
            let mut keys = Vec::new();
            for item in fs::read_dir(dir.access(""))? {
                cancel.bail_if_cancelled()?;
                keys.push(
                    item?
                        .file_name()
                        .into_string()
                        .map_err(|_| eyre::eyre!("Non-UTF8 Forge cache key"))?,
                );
            }
            keys.sort_unstable();
            keys
        }
    };
    let mut verified = Vec::new();
    for key in keys {
        let mut store = open_store(root, kind, &key, cancel)?;
        if store.audit(cancel)? {
            verified.push(key);
        }
    }
    Ok(verified)
}

pub(crate) fn invalidate_linux_forge_cache(
    root: &Path,
    kind: DependencyCacheKind,
    key: &str,
    cancel: &CancellationToken,
) -> Result<bool> {
    open_store(root, kind, key, cancel)?.detach_current()
}
