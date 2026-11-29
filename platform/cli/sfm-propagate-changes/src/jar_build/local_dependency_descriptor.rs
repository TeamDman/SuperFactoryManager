//! Wire format of the local `NeoForm` dependency producer key.

use super::super::nfrt_launch_contract::NamedNfrtInvocationInput;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub(super) struct LocalDependencyDescriptor {
    pub schema: String,
    pub producer_format_revision: u32,
    pub os: String,
    pub arch: String,
    pub sdk_identity: String,
    pub sdk_image_identity: String,
    pub access_transformer_sha256: Option<String>,
    pub recipe: NamedNfrtInvocationInput,
}
