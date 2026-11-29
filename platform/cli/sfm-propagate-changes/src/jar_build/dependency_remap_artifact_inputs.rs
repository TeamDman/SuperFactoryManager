//! One current pinned dependency jar retained through remap-cache effects.
//!
//! The common SDK/tool/mapping owner stays on the caller thread. This owner
//! captures only this dependency's actual bytes and retains its existing leases.

#[cfg(all(test, windows))]
#[path = "dependency_remap_artifact_inputs_tests.rs"]
mod tests;

use super::ArtifactPlan;
use crate::jar_build::forge_cache_recipe::remap_fingerprint;
use super::DirectoryLeases;
use super::ExecutionContext;
use super::ForgePreparationInputRequest;
use super::HeldForgePreparationInput;
use super::MAX_DIRECTORY_LEASES;
use super::append;
use crate::cancellation::CancellationToken;
use crate::jar_build::hash::ContentHash;
use eyre::Result;
use eyre::ensure;
use sha2::Digest as _;
use sha2::Sha256;
use std::path::Path;

pub(in crate::jar_build::engine) struct DependencyRemapArtifactInputs {
    fingerprint: String,
    held: Option<HeldForgePreparationInput>,
    _directories: DirectoryLeases,
}

impl DependencyRemapArtifactInputs {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::jar_build::engine) fn performance_fixture(
        path: &std::path::Path,
        shared_key: &str,
        cancel: &CancellationToken,
    ) -> Result<Self> {
        Self::capture_selected(
            &ForgePreparationInputRequest::new("benchmark:artifact", path.to_path_buf()),
            "benchmark:artifact:1",
            shared_key,
            cancel,
        )?
        .ok_or_else(|| eyre::eyre!("benchmark artifact unavailable"))
    }
    pub(in crate::jar_build::engine) fn capture(
        context: &ExecutionContext<'_>,
        artifact: &ArtifactPlan,
        coordinate: &str,
        shared_key: &str,
    ) -> Result<Option<Self>> {
        ensure!(
            artifact.coordinate.as_deref() == Some(coordinate),
            "Dependency remap coordinate differs from the current resolved artifact"
        );
        Self::capture_pinned(
            context,
            &artifact.cache_path,
            coordinate,
            super::resolved_artifact_hash(artifact)?,
            shared_key,
        )
    }

    pub(in crate::jar_build::engine) fn capture_pinned(
        context: &ExecutionContext<'_>,
        path: &Path,
        coordinate: &str,
        pin: ContentHash,
        shared_key: &str,
    ) -> Result<Option<Self>> {
        context.bail_if_cancelled()?;
        context.assert_allowed_input(path)?;
        ensure!(valid_shared_key(shared_key), "Invalid common remap recipe");
        Ok(Some(Self {
            fingerprint: remap_fingerprint(
                shared_key,
                coordinate,
                &pin.to_string(),
            ),
            held: None,
            _directories: DirectoryLeases::default(),
        }))
    }

    fn capture_selected(
        request: &ForgePreparationInputRequest,
        coordinate: &str,
        shared_key: &str,
        cancellation: &CancellationToken,
    ) -> Result<Option<Self>> {
        ensure!(
            !coordinate.is_empty() && valid_shared_key(shared_key),
            "Dependency remap requires a full common authority key and coordinate"
        );
        let parent = request
            .path
            .parent()
            .ok_or_else(|| eyre::eyre!("Dependency has no parent"))?;
        if parent.ancestors().count() > MAX_DIRECTORY_LEASES {
            return Ok(None);
        }
        let mut directories = DirectoryLeases::default();
        let Some(captured) =
            HeldForgePreparationInput::capture(request, &mut directories, cancellation)?
        else {
            return Ok(None);
        };
        let fingerprint = artifact_fingerprint(shared_key, coordinate, &captured.input);
        Ok(Some(Self {
            fingerprint,
            held: Some(captured.input),
            _directories: directories,
        }))
    }

    pub(in crate::jar_build::engine) fn admit_fresh(
        context: &ExecutionContext<'_>,
        artifact: &ArtifactPlan,
        coordinate: &str,
        shared_key: &str,
    ) -> Result<Self> {
        let request = super::artifact_request(context, artifact)?;
        let tool = context.artifact(super::ArtifactId::from("tool-specialsource"))?;
        ensure!(
            super::reviewed_remap_identity(
                tool.coordinate.as_deref(),
                super::resolved_artifact_hash(tool)?,
                tool.provenance.hash,
                &super::super::super::read_main_class(&tool.cache_path)?,
            ),
            "Fresh remap requires the pinned SpecialSource entry point"
        );
        Self::capture_selected(
            &request,
            coordinate,
            shared_key,
            &context.cancellation_token,
        )?
        .ok_or_else(|| eyre::eyre!("Cannot retain the source for fresh dependency remap"))
    }

    pub(in crate::jar_build::engine) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        context: &ExecutionContext<'_>,
    ) -> Result<()> {
        context.bail_if_cancelled()?;
        self.held
            .as_ref()
            .map_or(Ok(()), HeldForgePreparationInput::recheck)
    }
}

fn valid_shared_key(key: &str) -> bool {
    key.strip_prefix("sha256:").is_some_and(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn artifact_fingerprint(
    shared_key: &str,
    coordinate: &str,
    held: &HeldForgePreparationInput,
) -> String {
    let mut hash = Sha256::new();
    append(
        &mut hash,
        b"sfm:ordinary_forge_dependency_remap_actual_inputs@1",
    );
    append(&mut hash, shared_key.as_bytes());
    append(&mut hash, coordinate.as_bytes());
    append(&mut hash, &held.bytes.to_le_bytes());
    append(&mut hash, held.sha256.as_bytes());
    format!("sha256:{:x}", hash.finalize())
}
