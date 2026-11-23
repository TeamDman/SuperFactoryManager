{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.editor_documents and features.java_symbols and features.workspace_panels %}
package ca.teamdman.sfm.client.symbol;

/** Completion handoff owned by the jump controller. */
interface SFMNavigationCompletionGate {
    SFMNavigationCompletionGate DIRECT = new SFMNavigationCompletionGate() {
        @Override
        public void accepted(SFMNavigationRequestWitness witness) {
        }

        @Override
        public void dispatchCompletion(SFMNavigationRequestWitness witness, Runnable completion) {
            completion.run();
        }

        @Override
        public void rejected(
                SFMNavigationRequestWitness witness,
                SFMNavigationRequestWitness.RejectionReason reason
        ) {
        }
    };

    void accepted(SFMNavigationRequestWitness witness);

    void dispatchCompletion(SFMNavigationRequestWitness witness, Runnable completion);

    void rejected(
            SFMNavigationRequestWitness witness,
            SFMNavigationRequestWitness.RejectionReason reason
    );
}
