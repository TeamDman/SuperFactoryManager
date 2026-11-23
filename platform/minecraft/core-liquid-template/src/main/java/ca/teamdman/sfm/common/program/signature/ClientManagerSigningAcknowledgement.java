{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_manager or features.client_program_signing %}
package ca.teamdman.sfm.common.program.signature;

import java.util.Objects;
import java.util.UUID;

/** A client must compile this exact source and compare its resolved manifest before enabling Sign. */
public record ClientManagerSigningAcknowledgement(ClientManagerSigningSnapshot snapshot,
                                                   ProgramSignatureDescriptor descriptor,
                                                   UUID challenge, long expiresAtTick) {
    public ClientManagerSigningAcknowledgement {
        Objects.requireNonNull(snapshot);
        Objects.requireNonNull(descriptor);
        Objects.requireNonNull(challenge);
        ProgramAttestationCodec.require(expiresAtTick >= 0
                && descriptor.equals(snapshot.descriptor(descriptor.capabilities())));
    }
    public int chargedBytes() { return snapshot.chargedBytes() + descriptor.canonicalBytes().length + 32; }
}
