{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_control_cli or features.context_actions or features.editor_documents or features.explorer_compaction or features.explorer_navigation or features.explorer_search or features.file_explorer or features.java_symbols or features.registry_explorer or features.release_review or features.selection_history or features.theme_preview_rules or features.workspace_counterfactuals or features.workspace_notifications %}
package ca.teamdman.sfm.client.explorer;

import org.junit.jupiter.api.Test;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import static org.junit.jupiter.api.Assertions.*;

class SFMPathIdentityTests {
    @Test
    void canonicalValueIsRetainedWithoutChangingIdentityOrOrdering() {
        var segments = new ArrayList<>(List.of("C:", "space 雪", "a.java"));
        var path = new SFMPath(SFMPath.Kind.FILE, "file", "", segments, Optional.empty(), false);
        segments.set(2, "changed");
        String value = path.canonical();
        assertEquals("file:///C:/space%20%E9%9B%AA/a.java", value);
        assertSame(value, path.canonical());
        var parsed = SFMPath.parse(value);
        assertEquals(path, parsed);
        assertEquals(path.hashCode(), parsed.hashCode());
        assertEquals(0, path.compareTo(parsed));
        assertThrows(UnsupportedOperationException.class, () -> path.segments().add("x"));
        var values = List.of(path, SFMPath.parse("registry://minecraft/item/"),
                SFMPath.parse("selection://a@2"), SFMPath.parse("review://root/child/"));
        for (var left : values) for (var right : values) {
            assertEquals(Integer.signum(left.canonical().compareTo(right.canonical())),
                    Integer.signum(left.compareTo(right)));
        }
    }
}
