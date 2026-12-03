use super::authenticated_download::require_named_regular_file;
#[cfg(windows)]
use super::named_compile_options::NamedCompileOptions;
use super::named_pinned_sdk::NamedPinnedSdk;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::model::JavaPlan;
#[cfg(windows)]
use crate::jar_build::engine::projection::refuse_named_sdk_jvm_overrides;
use crate::jar_build::engine::projection::resolve_named_java_with_verified_spelling;
#[cfg(windows)]
use crate::jar_build::forge_cache_recipe::RecipeJava;
#[cfg(windows)]
use crate::jar_build::java_trust::JavaTrust;
use crate::jdk;
use crate::jdk::ResolvedJava;
use crate::source_projection;
#[cfg(windows)]
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub(in crate::jar_build::engine) fn resolve_checked_java_home(
    host: &MinecraftToolchainEnvironment,
    home: &Path,
    pins: Option<&[JdkPinV4]>,
    required_major: u32,
    common_cache: &Path,
    cancellation: &CancellationToken,
) -> eyre::Result<ResolvedJava> {
    resolve_named_java_with_verified_spelling(home, cancellation, |launch_home| {
        jdk::resolve_java_for_lockfile(
            host,
            Some(launch_home),
            pins,
            required_major,
            &common_cache.join("jbrsdk"),
            true,
        )
    })
}

pub(in crate::jar_build::engine) fn java_plan_from_resolution(
    mut resolved: ResolvedJava,
    pinned: Option<&NamedPinnedSdk>,
) -> eyre::Result<JavaPlan> {
    if let Some(selected) = pinned {
        eyre::ensure!(
            resolved.home.as_deref() == Some(selected.home())
                && resolved.major_version == selected.pin.major,
            "Planned Java does not match the held exact JBRSDK pin"
        );
        "lockfile-pin".clone_into(&mut resolved.selection);
        resolved.pin_url = Some(selected.artifact.url.clone());
        resolved.pin_sha512 = Some(selected.artifact.sha512.to_ascii_lowercase());
    }
    Ok(JavaPlan {
        executable: resolved.executable,
        home: resolved.home,
        version_output: resolved.version_output,
        major_version: resolved.major_version,
        selection: resolved.selection,
        pin_url: resolved.pin_url,
        pin_sha512: resolved.pin_sha512,
        pin_spec_identity: pinned.map(NamedPinnedSdk::spec_identity),
        execution_identity: None,
        java_trust_sha256: None,
    })
}

#[cfg(windows)]
pub(in crate::jar_build::engine) fn forge_check_recipe_java(
    options: &NamedCompileOptions,
    project: &CatalogOwnedProject,
    lock_pins: Option<&[JdkPinV4]>,
    common_cache: &Path,
    cancellation: &CancellationToken,
) -> eyre::Result<RecipeJava> {
    cancellation.bail_if_cancelled()?;
    refuse_named_sdk_jvm_overrides(|name| options.host.value(name))?;
    let major = u32::from(project.receipt().java_major);
    let java_trust_sha256 = options
        .java_trust
        .for_major(major)?
        .as_deref()
        .map(JavaTrust::identity);
    let (pin_sha512, execution_identity) = if let Some(pinned) = &options.pinned_sdk {
        eyre::ensure!(
            pinned.home() == options.java_home && pinned.pin.major == major,
            "Selected Forge SDK does not match the projection"
        );
        // The Forge recipe uses the selected archive digest directly.
        (Some(pinned.artifact.sha512.to_ascii_lowercase()), None)
    } else {
        let resolved = resolve_checked_java_home(
            &options.host,
            &options.java_home,
            lock_pins,
            major,
            common_cache,
            cancellation,
        )?;
        let java = java_plan_from_resolution(resolved, None)?;
        (None, Some(named_sdk_identity(&java)?))
    };
    Ok(RecipeJava {
        home: options.java_home.to_str().map(str::to_owned),
        pin_sha512,
        execution_identity,
        java_trust_sha256,
    })
}

pub(in crate::jar_build::engine) fn named_sdk_identity(java: &JavaPlan) -> eyre::Result<String> {
    let home = java
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("named compile requires an explicit verified SDK home"))?;
    if java.selection == "lockfile-pin" {
        let spec = java.pin_spec_identity.as_deref().ok_or_else(|| {
            eyre::eyre!("Pinned SDK requires its verified portable spec identity")
        })?;
        let pin_url = java
            .pin_url
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Pinned SDK requires its exact selected archive URL"))?;
        let pin_sha512 = java
            .pin_sha512
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Pinned SDK requires its exact selected archive SHA-512"))?;
        eyre::ensure!(
            spec.starts_with("sha256:") && pin_sha512.len() == 128,
            "Pinned SDK spec or archive identity is malformed"
        );
        let expected_java = home
            .join("bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" });
        eyre::ensure!(
            java.executable == expected_java,
            "Pinned SDK executable is not the selected home Java"
        );
        let mut evidence = format!("sfm:native_sdk_identity@2\nmajor={}\n", java.major_version);
        for field in [spec, pin_url, pin_sha512, java.version_output.as_str()] {
            writeln!(evidence, "{}:{field}", field.len())?;
        }
        for (relative, path) in [
            ("bin/java", expected_java),
            (
                "bin/javac",
                home.join("bin")
                    .join(if cfg!(windows) { "javac.exe" } else { "javac" }),
            ),
            ("release", home.join("release")),
            ("lib/modules", home.join("lib").join("modules")),
        ] {
            require_named_regular_file(&path, &fs::symlink_metadata(&path)?)?;
            let hash = ContentHash::from_path(&path, ContentHashAlgorithm::Blake3)?;
            writeln!(evidence, "{relative}={hash}")?;
        }
        return Ok(source_projection::provenance::sha256(evidence.as_bytes()));
    }
    let javac = home
        .join("bin")
        .join(if cfg!(windows) { "javac.exe" } else { "javac" });
    let mut evidence = format!(
        "sfm:native_sdk_identity@1\n{}\n{}\n",
        java.version_output,
        home.display()
    );
    for path in [
        &java.executable,
        &javac,
        &home.join("release"),
        &home.join("lib/modules"),
    ] {
        require_named_regular_file(path, &fs::symlink_metadata(path)?)?;
        let hash = ContentHash::from_path(path, ContentHashAlgorithm::Blake3)?;
        writeln!(evidence, "{}={hash}", path.display())?;
    }
    Ok(source_projection::provenance::sha256(evidence.as_bytes()))
}

pub(in crate::jar_build::engine) fn verify_named_sdk_identity(java: &JavaPlan) -> eyre::Result<()> {
    let captured = java
        .execution_identity
        .as_deref()
        .ok_or_else(|| eyre::eyre!("named SDK identity was not captured"))?;
    eyre::ensure!(
        named_sdk_identity(java)? == captured,
        "named SDK bytes changed after preparation; refusing cache reuse or subprocess without rekeying"
    );
    Ok(())
}

#[cfg(test)]
mod portable_pinned_sdk_identity_tests {
    use super::*;

    fn fixture(home: &Path, spec: &str) -> eyre::Result<JavaPlan> {
        fs::create_dir_all(home.join("bin"))?;
        fs::create_dir_all(home.join("lib"))?;
        let executable = home
            .join("bin")
            .join(if cfg!(windows) { "java.exe" } else { "java" });
        for path in [
            executable.clone(),
            home.join("bin")
                .join(if cfg!(windows) { "javac.exe" } else { "javac" }),
            home.join("release"),
            home.join("lib").join("modules"),
        ] {
            fs::write(path, b"same verified test bytes")?;
        }
        Ok(JavaPlan {
            executable,
            home: Some(home.to_path_buf()),
            version_output: "openjdk version \"17.0.14\"".to_owned(),
            major_version: 17,
            selection: "lockfile-pin".to_owned(),
            pin_url: Some("https://vendor.example/selected.zip".to_owned()),
            pin_sha512: Some("a".repeat(128)),
            pin_spec_identity: Some(spec.to_owned()),
            execution_identity: None,
            java_trust_sha256: None,
        })
    }

    #[test]
    fn pinned_identity_reuses_across_safe_home_paths_but_not_changed_pin_or_bytes()
    -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let first = fixture(
            &temporary.path().join("first"),
            &format!("sha256:{}", "b".repeat(64)),
        )?;
        let mut second = fixture(
            &temporary.path().join("second"),
            &format!("sha256:{}", "b".repeat(64)),
        )?;
        let identity = named_sdk_identity(&first)?;
        assert_eq!(identity, named_sdk_identity(&second)?);
        second.execution_identity = Some(identity.clone());
        verify_named_sdk_identity(&second)?;
        second.pin_spec_identity = Some(format!("sha256:{}", "c".repeat(64)));
        assert_ne!(identity, named_sdk_identity(&second)?);
        second.pin_spec_identity = first.pin_spec_identity.clone();
        second.pin_sha512 = Some("d".repeat(128));
        assert_ne!(identity, named_sdk_identity(&second)?);
        second.pin_sha512 = first.pin_sha512.clone();
        fs::write(
            second.home.as_ref().unwrap().join("lib/modules"),
            b"changed bytes",
        )?;
        assert!(verify_named_sdk_identity(&second).is_err());
        Ok(())
    }
}
