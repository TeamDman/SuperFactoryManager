package ca.teamdman.sfm.common.config;

import ca.teamdman.sfm.SFM;
import ca.teamdman.sfm.common.localization.LocalizationEntry;
import ca.teamdman.sfm.common.localization.SFMLocalizationDatagen;
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import com.electronwill.nightconfig.core.CommentedConfig;
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
import com.electronwill.nightconfig.core.file.CommentedFileConfig;
{% when '1.21', '1.21.1', '26.1.2' %}
{% endcase %}
import com.electronwill.nightconfig.core.io.WritingMode;
import com.electronwill.nightconfig.toml.TomlFormat;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.server.MinecraftServer;
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
import net.minecraftforge.common.ForgeConfigSpec;
{% if features.client_config_edit_fix %}
import net.minecraftforge.fml.config.IConfigEvent;
import net.minecraftforge.fml.config.ModConfig;
import net.minecraftforge.fml.event.config.ModConfigEvent;
import net.minecraftforge.fml.loading.FMLPaths;
{% else %}
import net.minecraftforge.fml.Bindings;
import net.minecraftforge.fml.config.IConfigEvent;
import net.minecraftforge.fml.config.ModConfig;
{% endif %}
import net.minecraftforge.network.ConfigSync;
import net.minecraftforge.network.HandshakeHandler;
import net.minecraftforge.network.HandshakeMessages;
import net.minecraftforge.server.ServerLifecycleHooks;
{% when '1.20.2', '1.20.3', '1.20.4' %}
{% if features.client_config_edit_fix %}
import net.neoforged.fml.config.ConfigFileTypeHandler;
import net.neoforged.fml.config.ModConfig;
import net.neoforged.fml.event.config.ModConfigEvent;
import net.neoforged.fml.loading.FMLPaths;
{% else %}
import net.neoforged.fml.Bindings;
import net.neoforged.fml.config.ConfigFileTypeHandler;
import net.neoforged.fml.config.IConfigEvent;
import net.neoforged.fml.config.ModConfig;
{% endif %}
import net.neoforged.neoforge.common.ModConfigSpec;
import net.neoforged.neoforge.server.ServerLifecycleHooks;
{% when '1.21', '1.21.1', '26.1.2' %}
import net.neoforged.fml.config.IConfigSpec;
import net.neoforged.fml.config.ModConfig;
import net.neoforged.fml.event.config.ModConfigEvent;
{% if features.client_config_edit_fix %}
import net.neoforged.fml.loading.FMLPaths;
{% endif %}
import net.neoforged.neoforge.common.ModConfigSpec;
import net.neoforged.neoforge.server.ServerLifecycleHooks;
{% endcase %}
import org.jetbrains.annotations.Nullable;

import java.io.IOException;
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
{% when '1.21', '1.21.1', '26.1.2' %}
import java.lang.reflect.Constructor;
{% endcase %}
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
{% when '1.21', '1.21.1', '26.1.2' %}
import java.util.function.Function;
{% endcase %}
import java.util.function.Supplier;
{% if features.client_config_edit_fix %}
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
import java.util.function.Predicate;
{% endcase %}
{% endif %}

@SuppressWarnings("BooleanMethodIsAlwaysInverted")
public class SFMConfigReadWriter {
    @SFMLocalizationDatagen
    public static final LocalizationEntry CONFIG_UPDATE_AND_SYNC_RESULT_SUCCESS = new LocalizationEntry(
            "chat.sfm.config_update_and_sync_result.success",
            "Successfully updated SFM config."
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry CONFIG_UPDATE_AND_SYNC_RESULT_INVALID_CONFIG = new LocalizationEntry(
            "chat.sfm.config_update_and_sync_result.invalid_config",
            "The provided SFM config was invalid, no changes were made."
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry CONFIG_UPDATE_AND_SYNC_RESULT_FAILED_TO_FIND = new LocalizationEntry(
            "chat.sfm.config_update_and_sync_result.failed_to_find",
            "Failed to find the SFM config toml."
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry CONFIG_UPDATE_AND_SYNC_RESULT_INTERNAL_FAILURE = new LocalizationEntry(
            "chat.sfm.config_update_and_sync_result.internal_failure",
            "Something went wrong while updating the SFM config, I have no idea if changes were made. Check the server logs."
    );

    /**
     * SERVER configs are synced at login to servers, which can serve as inspiration for how we should update the configs on our own.
     * <p>
     * <p>
     * The {@link ConfigSync#syncConfigs(boolean)} method provides a list of {@link HandshakeMessages.S2CConfigData}
     * Those packets are registered in {@link net.minecraftforge.network.NetworkInitialization#getHandshakeChannel()}
     * Those packets have handler {@link HandshakeHandler#handleConfigSync(HandshakeMessages.S2CConfigData, Supplier)}
     * which calls {@link ConfigSync#receiveSyncedConfig(HandshakeMessages.S2CConfigData, Supplier)}
     * which calls {@link ModConfig#acceptSyncedConfig(byte[])}
     */
    @SuppressWarnings("JavadocReference")
    public static ConfigSyncResult updateAndSyncServerConfig(String newConfigToml) {

        try {
            SFM.LOGGER.debug("Received server config for update and sync:\n{}", newConfigToml);
            CommentedConfig config = parseConfigToml(newConfigToml, SFMConfig.SERVER_CONFIG_SPEC);
            if (config == null) {
                SFM.LOGGER.error("Received invalid server config from player");
                return ConfigSyncResult.INVALID_CONFIG;
            }
            if (!writeServerConfig(config)) {
                SFM.LOGGER.error("Failed to write server config");
                return ConfigSyncResult.INTERNAL_FAILURE;
            }
            // Here is where SFM would distribute the new config to players.
            // For now, we don't care if the client doesn't have the latest server config.
            return ConfigSyncResult.SUCCESS;
        } catch (Throwable t) {
            SFM.LOGGER.error("Failed to update and sync server config", t);
            return ConfigSyncResult.INTERNAL_FAILURE;
        }
    }

    public static ConfigSyncResult updateClientConfig(String newConfigToml) {

        try {
            SFM.LOGGER.debug("Received client config for update and sync:\n{}", newConfigToml);
            CommentedConfig config = parseConfigToml(newConfigToml, SFMConfig.CLIENT_CONFIG_SPEC);
            if (config == null) {
                SFM.LOGGER.error("Received invalid config");
                return ConfigSyncResult.INVALID_CONFIG;
            }
            if (!writeClientConfig(config)) {
                SFM.LOGGER.error("Failed to write client config");
                return ConfigSyncResult.INTERNAL_FAILURE;
            }
            // Here is where SFM would distribute the new config to players.
            // For now, we don't care if the client doesn't have the latest server config.
            return ConfigSyncResult.SUCCESS;
        } catch (Throwable t) {
            SFM.LOGGER.error("Failed to update and sync client config", t);
            return ConfigSyncResult.INTERNAL_FAILURE;
        }
    }

    public static @Nullable Path getConfigBasePath() {

        MinecraftServer server = ServerLifecycleHooks.getCurrentServer();
        if (server == null) {
            return null;
        }
        try {
            Method getServerConfigPath = ServerLifecycleHooks.class.getDeclaredMethod(
                    "getServerConfigPath",
                    MinecraftServer.class
            );
            getServerConfigPath.setAccessible(true);
            return (Path) getServerConfigPath.invoke(null, server);
        } catch (NoSuchMethodException | IllegalAccessException | InvocationTargetException e) {
            return null;
        }
    }
{% if features.client_config_edit_fix %}

    public static @Nullable Path getClientConfigBasePath(
            @Nullable Path configPath,
            @Nullable String configFileName
    ) {
        if (configPath != null) {
            Path normalizedConfigPath = configPath.toAbsolutePath().normalize();
            if (configFileName != null && !configFileName.isEmpty()) {
                Path relativeFileName = Path.of(configFileName).normalize();
                if (!relativeFileName.isAbsolute() && normalizedConfigPath.endsWith(relativeFileName)) {
                    Path base = normalizedConfigPath;
                    for (int i = 0; i < relativeFileName.getNameCount(); i++) {
                        base = base.getParent();
                        if (base == null) {
                            break;
                        }
                    }
                    if (base != null) {
                        return base;
                    }
                }
            }
            Path parent = normalizedConfigPath.getParent();
            if (parent != null) {
                return parent;
            }
        }
        return FMLPaths.CONFIGDIR.get();
    }
{% endif %}

    @SuppressWarnings("unused")
    @MCVersionDependentBehaviour
    public static boolean updateActiveConfigAndFireReloadedEvent(
            ModConfig modConfig,
            Path configBasePath,
            Path configPath,
            CommentedConfig newConfig
    ) {
{% if features.client_config_edit_fix %}
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        return updateActiveConfigAndFireReloadedEvent(modConfig, configBasePath, configPath, newConfig, null);
    }

    @MCVersionDependentBehaviour
    static boolean updateActiveConfigAndFireReloadedEvent(
            ModConfig modConfig,
            Path configBasePath,
            Path configPath,
            CommentedConfig newConfig,
            @Nullable Predicate<ModConfig> reloadEventDispatcher
    ) {
{% endcase %}
{% endif %}

{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
        final CommentedFileConfig fileConfig = modConfig.getHandler()
                .reader(configBasePath)
                .apply(modConfig);
        SFM.LOGGER.info("Setting up new config data for {}", modConfig.getFileName());
        if (!setConfigData(modConfig, fileConfig)) {
            SFM.LOGGER.warn("Failed to set new config data for {}", modConfig.getFileName());
{% when '1.20.2', '1.20.3', '1.20.4' %}
        final CommentedFileConfig fileConfig = ConfigFileTypeHandler.TOML
                .reader(configBasePath)
                .apply(modConfig);
        SFM.LOGGER.info("Setting up new config data for {}", modConfig.getFileName());
        if (!setConfigData(modConfig, fileConfig)) {
            SFM.LOGGER.warn("Failed to set new config data for {}", modConfig.getFileName());
{% when '1.21', '1.21.1', '26.1.2' %}
        SFM.LOGGER.info("Updating active client config and firing reloaded event");
        Class<?> loadedConfigClass;
        try {
            loadedConfigClass = Class.forName("net.neoforged.fml.config.LoadedConfig");
        } catch (ClassNotFoundException e) {
            SFM.LOGGER.error("Failed to get LoadedConfig class", e);
            return false;
        }
        IConfigSpec.ILoadedConfig loadedConfig;
        try {
            Constructor<?> declaredConstructor = loadedConfigClass.getDeclaredConstructor(
                    CommentedConfig.class,
                    Path.class,
                    ModConfig.class
            );
            declaredConstructor.setAccessible(true);
            loadedConfig = (IConfigSpec.ILoadedConfig) declaredConstructor.newInstance(
                    newConfig,
                    configPath,
                    modConfig
            );
        } catch (InstantiationException | IllegalAccessException | InvocationTargetException |
                 NoSuchMethodException e) {
            SFM.LOGGER.error("Failed to create LoadedConfig instance", e);
{% endcase %}
            return false;
        }

{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        SFM.LOGGER.info("Firing config changed event for {}", modConfig.getFileName());
{% when '1.21', '1.21.1', '26.1.2' %}
{% endcase %}
{% if features.client_config_edit_fix %}
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
        if (reloadEventDispatcher != null) {
            return reloadEventDispatcher.test(modConfig);
        }
        try {
            Method fireEvent = ModConfig.class.getDeclaredMethod("fireEvent", IConfigEvent.class);
            fireEvent.setAccessible(true);
            IConfigEvent event = new ModConfigEvent.Reloading(modConfig);
            fireEvent.invoke(
                    modConfig,
                    event
            );
        } catch (InvocationTargetException | IllegalAccessException | NoSuchMethodException e) {
            SFM.LOGGER.warn("Failed to fire changed event for {}", modConfig.getFileName(), e);
            return false;
        }
{% when '1.20.2', '1.20.3', '1.20.4' %}
        if (reloadEventDispatcher != null) {
            return reloadEventDispatcher.test(modConfig);
        }
        new ModConfigEvent.Reloading(modConfig).post();
{% when '1.21', '1.21.1', '26.1.2' %}
        try {
            Method setConfig = ModConfig.class.getDeclaredMethod("setConfig", loadedConfigClass, Function.class);
            setConfig.setAccessible(true);
            setConfig.invoke(
                    modConfig,
                    loadedConfig,
                    (Function) (Function<ModConfig, ModConfigEvent>) (ModConfigEvent.Reloading::new)
            );
        } catch (NoSuchMethodException | IllegalAccessException | InvocationTargetException e) {
            SFM.LOGGER.error("Failed to set new config data", e);
            return false;
        }
{% endcase %}
{% else %}
        try {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
            Method fireEvent = ModConfig.class.getDeclaredMethod("fireEvent", IConfigEvent.class);
            fireEvent.setAccessible(true);
            IConfigEvent event = Bindings.getConfigConfiguration().get().reloading().apply(modConfig);
            fireEvent.invoke(
                    modConfig,
                    event
            );
        } catch (InvocationTargetException | IllegalAccessException | NoSuchMethodException e) {
            SFM.LOGGER.warn("Failed to fire changed event for {}", modConfig.getFileName(), e);
{% when '1.21', '1.21.1', '26.1.2' %}
            Method setConfig = ModConfig.class.getDeclaredMethod("setConfig", loadedConfigClass, Function.class);
            setConfig.setAccessible(true);
            setConfig.invoke(
                    modConfig,
                    loadedConfig,
                    (Function) (Function<ModConfig, ModConfigEvent>) (ModConfigEvent.Reloading::new)
            );
        } catch (NoSuchMethodException | IllegalAccessException | InvocationTargetException e) {
            SFM.LOGGER.error("Failed to set new config data", e);
{% endcase %}
            return false;
        }
{% endif %}
        return true;
    }

    public static @Nullable CommentedConfig parseConfigToml(
            String configToml,
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
            ForgeConfigSpec configSpec
{% when '1.20.2', '1.20.3', '1.20.4', '1.21', '1.21.1', '26.1.2' %}
            ModConfigSpec configSpec
{% endcase %}
    ) {

        CommentedConfig config = TomlFormat.instance().createParser().parse(configToml);
        if (!configSpec.isCorrect(config)) {
            return null;
        }
        return config;
    }

{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
    public static @Nullable String getConfigToml(ForgeConfigSpec configSpec) {
{% when '1.20.2', '1.20.3', '1.20.4', '1.21', '1.21.1', '26.1.2' %}
    public static @Nullable String getConfigToml(ModConfigSpec configSpec) {
{% endcase %}

        Path configPath = SFMConfigTracker.getPathForConfig(configSpec);
        if (configPath == null) {
            SFM.LOGGER.error("Failed to get config path when trying to get config TOML contents");
            return null;
        }
        try {
            return Files.readString(configPath, StandardCharsets.UTF_8);
        } catch (IOException e) {
            SFM.LOGGER.error("Failed reading config contents", e);
            return null;
        }
    }

    private static boolean writeServerConfig(CommentedConfig config) {
        // Get the config base path
        Path configBasePath = getConfigBasePath();
        if (configBasePath == null) {
            SFM.LOGGER.warn("Failed to get server config base path");
            return false;
        }

        // Get the config path
        Path configPath = SFMConfigTracker.getPathForConfig(SFMConfig.SERVER_CONFIG_SPEC);
        if (configPath == null) {
            SFM.LOGGER.warn("Failed to get server config path");
            return false;
        }

        // Get the mod config obj
        ModConfig modConfig = SFMConfigTracker.getServerModConfig();
        if (modConfig == null) {
            SFM.LOGGER.warn("Failed to get server mod config");
            return false;
        }

        // We do not have to close the config before changing.
        // If you were to do so, it would break the file watching because the unload method unwatches the whole dir.
        // This causes "Failed to remove config {} from tracker!" warnings vvv
        // java.lang.NullPointerException: Cannot read field "watchedFileCount" because "watchedDir" is null
        // So, we do nothing to close the old config
        // modConfig.getHandler().unload(configBasePath, modConfig);

        // Write the new config
        TomlFormat.instance().createWriter().write(config, configPath, WritingMode.REPLACE);

        // Load the new config
        return updateActiveConfigAndFireReloadedEvent(modConfig, configBasePath, configPath, config);
    }

    private static boolean writeClientConfig(CommentedConfig config) {
{% if features.client_config_edit_fix %}
        // Get the config path
        Path configPath = SFMConfigTracker.getPathForConfig(SFMConfig.CLIENT_CONFIG_SPEC);
        if (configPath == null) {
            SFM.LOGGER.warn("Failed to get client config path");
            return false;
        }

        // Get the mod config obj
        ModConfig modConfig = SFMConfigTracker.getClientModConfig();
        if (modConfig == null) {
            SFM.LOGGER.warn("Failed to get client mod config");
            return false;
        }

        return writeClientConfig(config, configPath, modConfig);
    }

    static boolean writeClientConfig(
            CommentedConfig config,
            Path configPath,
            ModConfig modConfig
    ) {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        return writeClientConfig(config, configPath, modConfig, null);
    }

    static boolean writeClientConfig(
            CommentedConfig config,
            Path configPath,
            ModConfig modConfig,
            @Nullable Predicate<ModConfig> reloadEventDispatcher
    ) {
{% endcase %}
        // Get the client config base path (independent of any local MinecraftServer)
        Path configBasePath = getClientConfigBasePath(configPath, modConfig.getFileName());
        if (configBasePath == null) {
            SFM.LOGGER.warn("Failed to get client config base path");
            return false;
        }
{% else %}
        // Get the config base path
        Path configBasePath = getConfigBasePath();
        if (configBasePath == null) {
            SFM.LOGGER.warn("Failed to get client config base path");
            return false;
        }

        // Get the config path
        Path configPath = SFMConfigTracker.getPathForConfig(SFMConfig.CLIENT_CONFIG_SPEC);
        if (configPath == null) {
            SFM.LOGGER.warn("Failed to get client config path");
            return false;
        }

        // Get the mod config obj
        ModConfig modConfig = SFMConfigTracker.getClientModConfig();
        if (modConfig == null) {
            SFM.LOGGER.warn("Failed to get client mod config");
            return false;
        }
{% endif %}

        // We do not have to close the config before changing.
        // If you were to do so, it would break the file watching because the unload method unwatches the whole dir.
        // This causes "Failed to remove config {} from tracker!" warnings vvv
        // java.lang.NullPointerException: Cannot read field "watchedFileCount" because "watchedDir" is null
        // So, we do nothing to close the old config
        // modConfig.getHandler().unload(configBasePath, modConfig);

        // Write the new config
        TomlFormat.instance().createWriter().write(config, configPath, WritingMode.REPLACE);

        // Load the new config
{% if features.client_config_edit_fix %}
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        return updateActiveConfigAndFireReloadedEvent(
                modConfig,
                configBasePath,
                configPath,
                config,
                reloadEventDispatcher
        );
{% when '1.21', '1.21.1', '26.1.2' %}
        return updateActiveConfigAndFireReloadedEvent(modConfig, configBasePath, configPath, config);
{% endcase %}
{% else %}
        return updateActiveConfigAndFireReloadedEvent(modConfig, configBasePath, configPath, config);
{% endif %}
    }

    private static boolean setConfigData(
            ModConfig modConfig,
            CommentedConfig configData
    ) {

        try {
            Method setConfigData = ModConfig.class.getDeclaredMethod("setConfigData", CommentedConfig.class);
            setConfigData.setAccessible(true);
            setConfigData.invoke(modConfig, configData);
        } catch (NoSuchMethodException | IllegalAccessException | InvocationTargetException e) {
            SFM.LOGGER.warn("Failed to set new config data", e);
            return false;
        }
        return true;
    }

    public enum ConfigSyncResult {
        SUCCESS,
        INVALID_CONFIG,
        FAILED_TO_FIND,
        INTERNAL_FAILURE;

        public MutableComponent component() {

            return switch (this) {
                case SUCCESS -> CONFIG_UPDATE_AND_SYNC_RESULT_SUCCESS.getComponent();
                case INVALID_CONFIG -> CONFIG_UPDATE_AND_SYNC_RESULT_INVALID_CONFIG.getComponent();
                case FAILED_TO_FIND -> CONFIG_UPDATE_AND_SYNC_RESULT_FAILED_TO_FIND.getComponent();
                case INTERNAL_FAILURE -> CONFIG_UPDATE_AND_SYNC_RESULT_INTERNAL_FAILURE.getComponent();
            };
        }
    }

}
