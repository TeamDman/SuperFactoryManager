{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_core or targets.mc_1_21_1 %}
{% project_file_if features.dev_explorer_editor or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.dev_119 or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.inspection;

import ca.teamdman.sfm.client.explorer.SFMPath;
import ca.teamdman.sfm.client.explorer.lazy.SFMInMemoryTextExplorerResolver;
import com.google.gson.JsonArray;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import org.junit.jupiter.api.Test;

import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMInspectionTreeDefaultsTests {
    @Test
    void selectsHealthyDefaultRepresentationsPerClassificationAndMarksPairsOpenable() {
        JsonObject root = new JsonObject();
        root.addProperty("label", "Release projection · old → new");
        root.addProperty("identity", "old vs new");
        root.addProperty("provenance", "unit-test");
        root.add("error", JsonNull.INSTANCE);

        JsonArray pairs = new JsonArray();
        pairs.add(pair("added.java", "added", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("new-added.java", "New source", "class Added {}"),
                rep("view.diff", "Text diff · Histogram", "+class Added {}"),
                rep("view.diff", "Java structured diff", "+class Added {}")
        )));
        pairs.add(pair("added.class", "added", List.of(
                rep("evidence.json", "Original member bytes and hashes", "{}"),
                rep("new-class.txt", "Instruction/signature · New listing", "class Added"),
                rep("view.diff", "Instruction/signature · Text diff · Histogram", "+class Added")
        )));
        pairs.add(pair("changed.java", "changed", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("old-changed.java", "Old source", "class Old {}"),
                rep("new-changed.java", "New source", "class New {}"),
                rep("view.diff", "Text diff · Histogram", "-class Old {}\n+class New {}"),
                rep("view.diff", "Java structured diff", "structured")
        )));
        pairs.add(pair("moved-with-new.json", "moved", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("old-moved.json", "Old source", "{}"),
                rep("new-moved.json", "New source", "{\"id\":\"sfm:x\"}"),
                rep("view.diff", "Text diff · Histogram", "-{}\n+{\"id\":\"sfm:x\"}")
        )));
        pairs.add(pair("moved-identical.json", "moved", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("moved-identical.json", "Identical text", "{\"same\":true}")
        )));
        pairs.add(pair("removed-diff.json", "removed", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("old-removed.json", "Old source", "{\"gone\":true}"),
                rep("view.diff", "Text diff · Histogram", "-{\"gone\":true}")
        )));
        pairs.add(pair("removed-old-only.txt", "removed", List.of(
                rep("evidence.json", "Provenance and original bytes", "{}"),
                rep("old-removed.txt", "Old source", "old content")
        )));
        pairs.add(pair("Changed.class", "instruction-view-changed", List.of(
                rep("evidence.json", "Original member bytes and hashes", "{}"),
                rep("old-instructions.txt", "Instruction bodies · Old source", "old"),
                rep("new-instructions.txt", "Instruction bodies · New source", "new"),
                rep("view.diff", "Instruction bodies · Text diff · Histogram", "-old\n+new"),
                rep("view.diff", "Debug tables · Text diff · Histogram", "debug")
        )));
        pairs.add(pair("DebugOnly.class", "printed-debug-only", List.of(
                rep("evidence.json", "Original member bytes and hashes", "{}"),
                rep("equal.txt", "Instruction/signature · equal printed view", "same"),
                rep("view.diff", "Debug tables · Text diff · Histogram", "-line1\n+line2")
        )));
        root.add("pairs", pairs);

        JsonObject document = new JsonObject();
        document.addProperty("schema", "sfm:explorer-inspection@1");
        JsonArray roots = new JsonArray();
        roots.add(root);
        document.add("roots", roots);

        SFMInspectionTree tree = SFMInspectionTree.parse(document.toString(), "defaults-test").get(0);

        SFMInMemoryTextExplorerResolver.Node rootNode = findNode(tree, tree.root());
        assertTrue(rootNode.entry().expandable());
        assertFalse(rootNode.entry().opensOnActivate());

        SFMInMemoryTextExplorerResolver.Node allChanges = tree.nodes().stream()
                .filter(n -> n.entry().label().startsWith("All changes ("))
                .findFirst().orElseThrow();
        assertTrue(allChanges.entry().expandable());
        assertFalse(allChanges.entry().opensOnActivate());

        assertDefaultLabel(tree, "[added] added.java", "New source");
        assertDefaultLabel(tree, "[added] added.class", "Instruction/signature · New listing");
        assertDefaultLabel(tree, "[changed] changed.java", "Text diff · Histogram");
        assertDefaultLabel(tree, "[moved] moved-with-new.json", "New source");
        assertDefaultLabel(tree, "[moved] moved-identical.json", "Identical text");
        assertDefaultLabel(tree, "[removed] removed-diff.json", "Text diff · Histogram");
        assertDefaultLabel(tree, "[removed] removed-old-only.txt", "Old source");
        assertDefaultLabel(tree, "[instruction-view-changed] Changed.class", "Instruction bodies · Text diff · Histogram");
        assertDefaultLabel(tree, "[printed-debug-only] DebugOnly.class", "Debug tables · Text diff · Histogram");
    }

    private static void assertDefaultLabel(SFMInspectionTree tree, String pairLabel, String expectedRepresentation) {
        SFMInMemoryTextExplorerResolver.Node pairNode = tree.nodes().stream()
                .filter(n -> n.entry().label().equals(pairLabel))
                .findFirst()
                .orElseThrow(() -> new AssertionError("Missing pair node " + pairLabel));
        assertTrue(pairNode.entry().expandable(), "Pair node stays expandable: " + pairLabel);
        assertTrue(pairNode.entry().opensOnActivate(), "Pair node opens default representation on click: " + pairLabel);
        SFMInspectionTree.DefaultTarget target = tree.defaultTargets().get(pairNode.entry().path());
        assertEquals(expectedRepresentation, target.representationLabel(), "Default view for " + pairLabel);
        assertEquals(pairLabel, target.pairLabel());
        assertTrue(pairNode.children().contains(target.path()), "Default target must be a child of pair node");
    }

    private static SFMInMemoryTextExplorerResolver.Node findNode(SFMInspectionTree tree, SFMPath path) {
        return tree.nodes().stream().filter(n -> n.entry().path().equals(path)).findFirst().orElseThrow();
    }

    private static JsonObject pair(String path, String classification, List<JsonObject> representations) {
        JsonObject pair = new JsonObject();
        pair.addProperty("path", path);
        pair.addProperty("classification", classification);
        JsonArray reps = new JsonArray();
        representations.forEach(reps::add);
        pair.add("representations", reps);
        return pair;
    }

    private static JsonObject rep(String filename, String label, String text) {
        JsonObject rep = new JsonObject();
        rep.addProperty("filename", filename);
        rep.addProperty("label", label);
        rep.addProperty("text", text);
        rep.add("surface_json", JsonNull.INSTANCE);
        rep.add("surface_request_json", JsonNull.INSTANCE);
        return rep;
    }
}
