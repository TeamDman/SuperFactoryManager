use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::library_platform::allows as library_allowed_on_host;
use eyre::Result;
use std::env;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct MinecraftLibraryJar {
    pub(in crate::jar_build::engine) path: PathBuf,
    pub(super) url: String,
    pub(in crate::jar_build::engine) sha1: Option<ContentHash>,
}

pub(in crate::jar_build::engine) fn minecraft_library_jars_from_version_json(
    libraries_root: &Path,
    version_json: &MinecraftVersionJson,
) -> Result<Vec<MinecraftLibraryJar>> {
    let mut libraries = Vec::new();
    for library in &version_json.libraries {
        let Some(artifact) = library
            .downloads
            .as_ref()
            .and_then(|downloads| downloads.artifact.as_ref())
        else {
            continue;
        };
        if !library_allowed_on_host(
            &artifact.path,
            &library.rules,
            env::consts::OS,
            env::consts::ARCH,
        )
        .map_err(|message| eyre::eyre!(message))?
        {
            continue;
        }
        libraries.push(MinecraftLibraryJar {
            path: minecraft_library_path(libraries_root, &artifact.path),
            url: artifact.url.clone(),
            sha1: artifact.sha1,
        });
    }
    Ok(libraries)
}

fn minecraft_library_path(libraries_root: &Path, artifact_path: &str) -> PathBuf {
    let mut path = libraries_root.to_path_buf();
    for segment in artifact_path
        .split('/')
        .filter(|segment| !segment.is_empty())
    {
        path.push(segment);
    }
    path
}
