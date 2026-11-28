package ca.teamdman.sfm.common.config;

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1" %}
import net.minecraftforge.common.ForgeConfigSpec;
{% else %}
import net.neoforged.neoforge.common.ModConfigSpec;
{% endcase %}

public class SFMClientConfig {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1" %}
    public final ForgeConfigSpec.BooleanValue showLabelGunReminderOverlay;
{% if features.configurable_label_gun_chat %}
    public final ForgeConfigSpec.BooleanValue showLabelGunPushPullMessages;
{% endif %}
    public final ForgeConfigSpec.BooleanValue showNetworkToolReminderOverlay;
{% if features.dev_119 %}
    public final ForgeConfigSpec.BooleanValue commandPaletteHistoryEnabled;
{% endif %}
{% if features.dev_core or features.dev_119 %}
    public final ForgeConfigSpec.ConfigValue<String> terminalRustServerAddress;
    public final ForgeConfigSpec.ConfigValue<String> terminalRustServerExecutable;
{% endif %}
{% else %}
    public final ModConfigSpec.BooleanValue showLabelGunReminderOverlay;
{% if features.configurable_label_gun_chat %}
    public final ModConfigSpec.BooleanValue showLabelGunPushPullMessages;
{% endif %}
    public final ModConfigSpec.BooleanValue showNetworkToolReminderOverlay;
{% if features.dev_119 %}
    public final ModConfigSpec.BooleanValue commandPaletteHistoryEnabled;
{% endif %}
{% if features.dev_core or features.dev_119 %}
    public final ModConfigSpec.ConfigValue<String> terminalRustServerAddress;
    public final ModConfigSpec.ConfigValue<String> terminalRustServerExecutable;
{% endif %}
{% endcase %}

{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1" %}
    SFMClientConfig(ForgeConfigSpec.Builder builder) {
{% else %}
    SFMClientConfig(ModConfigSpec.Builder builder) {
{% endcase %}
        showLabelGunReminderOverlay = builder.define("showLabelGunReminderOverlay", true);
{% if features.configurable_label_gun_chat %}
{% issue 493 %}
        showLabelGunPushPullMessages = builder
                .comment("Show chat confirmations after pushing or pulling labels with the Label Gun.")
                .define("showLabelGunPushPullMessages", true);
{% endif %}
        showNetworkToolReminderOverlay = builder.define("showNetworkToolReminderOverlay", true);
{% if features.dev_119 %}
        commandPaletteHistoryEnabled = builder.define("commandPaletteHistoryEnabled", true);
{% endif %}
{% if features.dev_core or features.dev_119 %}
        terminalRustServerAddress = builder.define("terminalRustServerAddress", "127.0.0.1:63946");
        terminalRustServerExecutable = builder.define("terminalRustServerExecutable", "teamy-terminal.exe");
{% endif %}
    }
}
