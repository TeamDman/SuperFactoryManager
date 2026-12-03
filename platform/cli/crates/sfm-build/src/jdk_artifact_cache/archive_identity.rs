use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;

pub(super) fn is_linux_tar(artifact: &JdkArtifactV4) -> bool {
    artifact.platform.starts_with("linux-") && artifact.url.ends_with(".tar.gz")
}

pub(super) fn verify_archive_identity(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
) -> eyre::Result<()> {
    if is_linux_tar(artifact) {
        eyre::ensure!(
            cfg!(target_os = "linux"),
            "Linux JBRSDK tarballs require a Linux host"
        );
        let mut zip_identity = artifact.clone();
        zip_identity.url = artifact
            .url
            .strip_suffix(".tar.gz")
            .ok_or_else(|| eyre::eyre!("Linux JBRSDK archive URL has no .tar.gz suffix"))?
            .to_owned()
            + ".zip";
        return verify_zip_identity(pin, &zip_identity);
    }
    verify_zip_identity(pin, artifact)
}

fn verify_zip_identity(pin: &JdkPinV4, artifact: &JdkArtifactV4) -> eyre::Result<()> {
    if artifact.url.ends_with(".tar.gz") {
        eyre::bail!(
            "JBRSDK tar.gz acquisition is not supported by this ZIP-only cache; an exact ZIP artifact and checksum must be pinned separately"
        );
    }
    let version_parts = pin.version.split('.').collect::<Vec<_>>();
    let build_parts = pin
        .build
        .strip_prefix('b')
        .and_then(|value| value.split_once('.'));
    if pin.major == 0
        || version_parts.len() < 3
        || version_parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        || version_parts[0].parse::<u32>().ok() != Some(pin.major)
        || !build_parts.is_some_and(|(family, revision)| {
            !family.is_empty()
                && !revision.is_empty()
                && family.bytes().all(|byte| byte.is_ascii_digit())
                && revision.bytes().all(|byte| byte.is_ascii_digit())
        })
        || pin.vendor != "JetBrains"
        || pin.flavor != "jbrsdk"
        || artifact.platform.is_empty()
        || !artifact
            .platform
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        eyre::bail!("Invalid exact JBRSDK ZIP identity");
    }
    let expected_url = format!(
        "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-{}-{}-{}.zip",
        pin.version, artifact.platform, pin.build
    );
    if artifact.url != expected_url {
        eyre::bail!("JBRSDK ZIP URL does not match the exact pinned SDK identity");
    }
    if artifact.sha512.len() != 128 || !artifact.sha512.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        eyre::bail!("JBRSDK ZIP needs a 128-character SHA-512 digest");
    }
    Ok(())
}
