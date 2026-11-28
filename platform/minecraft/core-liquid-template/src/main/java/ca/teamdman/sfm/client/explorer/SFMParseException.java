{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or features.dev_explorer_editor or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.explorer;

/** A stable, machine-inspectable failure while parsing explorer contract text. */
public final class SFMParseException extends IllegalArgumentException {
    private final String code;
    private final int offset;

    public SFMParseException(String code, String message, int offset) {
        super(message);
        this.code = code;
        this.offset = offset;
    }

    public String code() {
        return code;
    }

    public int offset() {
        return offset;
    }
}
