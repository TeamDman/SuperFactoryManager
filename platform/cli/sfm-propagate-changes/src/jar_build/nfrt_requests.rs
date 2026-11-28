//! Unified schema-4 request authority for NeoForm input export.

use super::authenticated_minecraft_inputs::AuthenticatedMinecraftInputs;
use super::authenticated_minecraft_inputs::authenticate_pinned_version_json;
use crate::source_projection::development_nfrt_dependencies::DevelopmentNfrtArtifactRequest;
use crate::source_projection::development_nfrt_dependencies::DevelopmentNfrtDependencies;
use crate::source_projection::nfrt_project_owner::NfrtProjectOwner;
use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;
use crate::toolchain_lockfile_schema::version::v3::ArtifactV3;
use eyre::Result;
use eyre::ensure;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(crate) struct NfrtRequestCatalog(Arc<DevelopmentNfrtDependencies>);

#[derive(Clone, Debug)]
pub(crate) struct NfrtArtifactRequest {
    request: DevelopmentNfrtArtifactRequest,
    pin: Box<ArtifactV3>,
    index: usize,
}

impl NfrtArtifactRequest {
    pub(crate) fn resolved_coordinate(&self) -> Option<&str> {
        self.pin.coordinate.as_deref()
    }

    pub(crate) fn exact_transport_url(&self) -> Option<&str> {
        match self.pin.provenance {
            ArtifactProvenanceV3::RemoteMaven | ArtifactProvenanceV3::RemoteHttp => {
                self.pin.url.as_deref()
            }
            _ => None,
        }
    }

    pub(crate) fn original_content_hash(&self) -> String {
        self.pin.hash.to_string()
    }

    fn artifact_index(&self) -> usize {
        self.index
    }

    pub(crate) fn origin(&self) -> &'static str {
        "captured_schema4_pin"
    }
}

impl NfrtRequestCatalog {
    pub(crate) fn new(dependencies: Arc<DevelopmentNfrtDependencies>) -> Self {
        Self(dependencies)
    }

    pub(crate) fn source_pin_origin(&self) -> &'static str {
        "captured_schema4_pin"
    }

    /// Retain exact pin authority when the engine selects a cache/transport path.
    pub(crate) fn transport_pin(
        &self,
        request: &NfrtArtifactRequest,
    ) -> Result<(super::hash::ContentHash, bool)> {
        ensure!(
            self.0.artifact_pin(&request.request)? == request.pin.as_ref()
                && request.request.artifact_index() == request.index,
            "NeoForm transport metadata lost its catalog binding"
        );
        Ok((
            request.pin.hash,
            matches!(
                request.pin.provenance,
                ArtifactProvenanceV3::RemoteMaven | ArtifactProvenanceV3::RemoteHttp
            ),
        ))
    }

    pub(crate) fn coordinate(
        &self,
        coordinate: &str,
        refresh: bool,
    ) -> Result<NfrtArtifactRequest> {
        let request = self.0.coordinate(coordinate, refresh)?;
        self.wrap(request)
    }

    pub(crate) fn exact_url(&self, url: &str, refresh: bool) -> Result<NfrtArtifactRequest> {
        let request = self.0.exact_url(url, refresh)?;
        self.wrap(request)
    }

    fn wrap(&self, request: DevelopmentNfrtArtifactRequest) -> Result<NfrtArtifactRequest> {
        let pin = self.0.artifact_pin(&request)?.clone();
        let index = request.artifact_index();
        Ok(NfrtArtifactRequest {
            request,
            pin: Box::new(pin),
            index,
        })
    }

    pub(crate) fn verify_artifact_bytes(
        &self,
        request: &NfrtArtifactRequest,
        bytes: &[u8],
        refresh: bool,
    ) -> Result<()> {
        ensure!(
            self.0.artifact_pin(&request.request)? == request.pin.as_ref()
                && request.request.artifact_index() == request.index,
            "NeoForm request metadata lost its catalog binding"
        );
        self.0.verify_artifact_bytes(&request.request, bytes, refresh)
    }

    pub(crate) fn recheck_source(&self, project: &dyn NfrtProjectOwner) -> Result<()> {
        project.recheck_source()?;
        ensure!(
            project.preparation_identity()? == self.0.receipt().source_preparation_identity,
            "NeoForm request catalog belongs to another source owner"
        );
        ensure!(
            project
                .project()
                .selected_input("sfm-toolchain.lock.json")?
                .output_bytes()
                == self.0.raw_source_lock_bytes(),
            "NeoForm request source lock changed"
        );
        Ok(())
    }

    pub(crate) fn authenticate_version_json(
        &self,
        minecraft: &str,
        exact_url: &str,
        bytes: &[u8],
    ) -> Result<AuthenticatedMinecraftInputs> {
        let request = self.exact_url(exact_url, false)?;
        ensure!(
            request.resolved_coordinate().is_none()
                && request.exact_transport_url() == Some(exact_url),
            "Minecraft version parent must be an exact non-Maven transport pin"
        );
        self.verify_artifact_bytes(&request, bytes, false)?;
        authenticate_pinned_version_json(
            minecraft,
            request.artifact_index(),
            exact_url,
            &request.original_content_hash(),
            bytes,
        )
    }
}
