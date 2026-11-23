{% project_file_if features.item_picker %}
package ca.teamdman.sfm.client.screen.item_picker;

import ca.teamdman.sfm.common.registry.SFMWellKnownRegistries;
import ca.teamdman.sfm.common.registry.registration.SFMResourceTypes;
{% case minecraft_version %}
{% when "26.1.2" %}
import net.minecraft.resources.Identifier;
{% else %}
import net.minecraft.resources.ResourceLocation;
{% endcase %}
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;

/** Takes a stable, searchable snapshot of the live item registry. */
public final class SFMItemPickerRegistryEntries {
    private static final Map<String, Integer> FEATURED_ORDER = Map.of(
            "sfm:disk", 0,
            "minecraft:chest", 1,
            "minecraft:compass", 2,
            "minecraft:book", 3,
            "minecraft:diamond", 4,
            "minecraft:paper", 5
    );

    private SFMItemPickerRegistryEntries() {
    }

    public static List<SFMItemPickerEntry> load() {
        List<SFMItemPickerEntry> answer = new ArrayList<>();
{% case minecraft_version %}
{% when "26.1.2" %}
        for (Identifier id : SFMWellKnownRegistries.ITEMS.keys()) {
            Item item = SFMWellKnownRegistries.ITEMS.get(id).map(reference -> reference.value()).orElse(null);
{% else %}
        for (ResourceLocation id : SFMWellKnownRegistries.ITEMS.keys()) {
            Item item = SFMWellKnownRegistries.ITEMS.get(id);
{% endcase %}
            if (item == null || item == Items.AIR) continue;
            ItemStack stack = new ItemStack(item);
            answer.add(new SFMItemPickerEntry(
                    id,
                    stack.getHoverName().getString(),
                    SFMResourceTypes.ITEM.get().getTagsForStack(stack).distinct().toList()
            ));
        }
        answer.sort(Comparator
                .comparingInt((SFMItemPickerEntry entry) -> FEATURED_ORDER.getOrDefault(entry.itemId().toString(), 100))
                .thenComparing(entry -> entry.itemId().toString()));
        return List.copyOf(answer);
    }
}
