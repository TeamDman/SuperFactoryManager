{% project_file_if features.extended_release_regressions %}
package ca.teamdman.sfm.test;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import org.junit.jupiter.api.Test;

import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

/** Resource-only regressions for #583; no Minecraft runtime is required. */
public class Issue583BufferLootTests {
    private static final String[] LOOT_DIRECTORIES = {"loot_tables", "loot_table"};

    @Test
    public void issue583ItemlessBlocksHaveNoPackagedLootTables() throws Exception {
        for (String directory : LOOT_DIRECTORIES) {
            for (String block : new String[]{"buffer", "test_barrel", "test_barrel_tank"}) {
                String path = "/data/sfm/" + directory + "/blocks/" + block + ".json";
                try (var stream = getClass().getResourceAsStream(path)) {
                    assertNull(stream, "Item-less block must not have an item-drop loot table: " + path);
                }
            }
        }
    }

    @Test
    public void issue583PlayableBlocksRetainTheirLootTables() throws Exception {
        int managerTables = 0;
        for (String directory : LOOT_DIRECTORIES) {
            String path = "/data/sfm/" + directory + "/blocks/manager.json";
            try (var stream = getClass().getResourceAsStream(path)) {
                if (stream == null) continue;
                managerTables++;
                JsonObject loot = JsonParser.parseReader(
                        new InputStreamReader(stream, StandardCharsets.UTF_8)
                ).getAsJsonObject();
                assertEquals("minecraft:block", loot.get("type").getAsString(), path);
                JsonObject entry = loot.getAsJsonArray("pools").get(0).getAsJsonObject()
                        .getAsJsonArray("entries").get(0).getAsJsonObject();
                assertEquals("minecraft:item", entry.get("type").getAsString(), path);
                assertEquals("sfm:manager", entry.get("name").getAsString(), path);
            }
        }
        assertEquals(1, managerTables, "The selected version must package its normal manager loot table");
    }
}
