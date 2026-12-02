use super::validate_contract_values::require_sha256;
use super::validate_contract_values::require_text;
use eyre::Result;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ProducerGenerationV1 {
    pub producer_id: String,
    pub generation: String,
    pub input_fingerprint: String,
    pub output_fingerprint: String,
}

pub(super) fn validate_producer(producer: &ProducerGenerationV1) -> Result<()> {
    require_text(&producer.producer_id, "producerGeneration.producerId")?;
    require_text(&producer.generation, "producerGeneration.generation")?;
    require_sha256(
        &producer.input_fingerprint,
        "producerGeneration.inputFingerprint",
    )?;
    require_sha256(
        &producer.output_fingerprint,
        "producerGeneration.outputFingerprint",
    )
}
