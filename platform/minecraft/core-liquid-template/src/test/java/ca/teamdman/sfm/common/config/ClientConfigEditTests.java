{% project_file_if features.client_config_edit_fix %}
package ca.teamdman.sfm.common.config;

import com.electronwill.nightconfig.core.CommentedConfig;
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
import com.electronwill.nightconfig.core.file.FileWatcher;
{% endcase %}
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
import net.minecraftforge.common.ForgeConfigSpec;
import net.minecraftforge.fml.ModContainer;
import net.minecraftforge.fml.config.ConfigTracker;
import net.minecraftforge.fml.config.IConfigEvent;
import net.minecraftforge.fml.config.ModConfig;
import net.minecraftforge.fml.loading.FMLConfig;
import net.minecraftforge.fml.loading.FMLPaths;
import net.minecraftforge.forgespi.language.IConfigurable;
import net.minecraftforge.forgespi.language.IModInfo;
import net.minecraftforge.server.ServerLifecycleHooks;
{% when '1.20.2', '1.20.3', '1.20.4' %}
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.config.ConfigTracker;
import net.neoforged.fml.config.IConfigEvent;
import net.neoforged.fml.config.ModConfig;
import net.neoforged.fml.loading.FMLConfig;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.neoforge.common.ModConfigSpec;
import net.neoforged.neoforge.server.ServerLifecycleHooks;
import net.neoforged.neoforgespi.language.IConfigurable;
import net.neoforged.neoforgespi.language.IModInfo;
{% when '1.21', '1.21.1', '26.1.2' %}
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.config.IConfigSpec;
import net.neoforged.fml.config.ModConfig;
import net.neoforged.fml.event.config.ModConfigEvent;
import net.neoforged.neoforge.common.ModConfigSpec;
import net.neoforged.neoforge.server.ServerLifecycleHooks;
import net.neoforged.neoforgespi.language.IModInfo;
{% endcase %}
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

{% case minecraft_version %}
{% when '1.21', '1.21.1', '26.1.2' %}
import java.lang.reflect.Constructor;
{% endcase %}
import java.lang.reflect.Proxy;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
{% case minecraft_version %}
{% when '1.21', '1.21.1', '26.1.2' %}
import java.util.concurrent.locks.ReentrantLock;
{% endcase %}

import static org.junit.jupiter.api.Assertions.*;

public class ClientConfigEditTests {
    @Test
    public void clientConfigBasePathResolvesWithoutLocalServer(@TempDir Path tempDir) {
        assertNull(ServerLifecycleHooks.getCurrentServer());
        assertNull(
                SFMConfigReadWriter.getConfigBasePath(),
                "Server config base path requires a local MinecraftServer"
        );

        Path flatPath = tempDir.resolve("sfm-client.toml");
        assertEquals(
                tempDir.toAbsolutePath().normalize(),
                SFMConfigReadWriter.getClientConfigBasePath(flatPath, "sfm-client.toml")
        );

        Path nestedPath = tempDir.resolve("nested").resolve("custom-client.toml");
        assertEquals(
                tempDir.toAbsolutePath().normalize(),
                SFMConfigReadWriter.getClientConfigBasePath(nestedPath, "nested/custom-client.toml")
        );
    }

    @Test
    public void loaderReloadDispatchMethodMatchesTargetLoader() throws Exception {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
        assertNotNull(ModConfig.class.getDeclaredMethod("fireEvent", IConfigEvent.class));
{% when '1.20.2', '1.20.3', '1.20.4' %}
        assertNotNull(IConfigEvent.class.getMethod("post"));
        assertThrows(
                NoSuchMethodException.class,
                () -> ModConfig.class.getDeclaredMethod("fireEvent", IConfigEvent.class),
                "NeoForge 1.20.2-1.20.4 uses IConfigEvent.post() instead of ModConfig.fireEvent"
        );
{% when '1.21', '1.21.1', '26.1.2' %}
        Class<?> loadedConfigClass = Class.forName("net.neoforged.fml.config.LoadedConfig");
        assertNotNull(ModConfig.class.getDeclaredMethod(
                "setConfig",
                loadedConfigClass,
                java.util.function.Function.class
        ));
{% endcase %}
    }

    @Test
    public void writeClientConfigHotReloadsLabelGunSettingWithoutLocalServer(@TempDir Path gameDir) throws Exception {
        assertNull(ServerLifecycleHooks.getCurrentServer());

        Path configDir = gameDir.resolve("config");
        Files.createDirectories(configDir);
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        if (FMLPaths.GAMEDIR.get() == null) {
            FMLPaths.loadAbsolutePaths(gameDir);
            FMLConfig.load();
        }
{% endcase %}

        String fileName = "sfm-client-edit-test.toml";
        Path configPath = configDir.resolve(fileName);

{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
        var pair = new ForgeConfigSpec.Builder().configure(SFMClientConfig::new);
        ForgeConfigSpec spec = pair.getRight();
{% else %}
        var pair = new ModConfigSpec.Builder().configure(SFMClientConfig::new);
        ModConfigSpec spec = pair.getRight();
{% endcase %}
        SFMClientConfig clientConfig = pair.getLeft();

        List<Object> reloadEvents = new ArrayList<>();
        ModContainer container = createTestModContainer(reloadEvents);
        ModConfig modConfig = createClientModConfig(spec, container, fileName);

        try {
            CommentedConfig initial = CommentedConfig.inMemory();
            spec.correct(initial);
            assertTrue(
                    writeClientConfigForTest(initial, configPath, modConfig, reloadEvents),
                    "Initial client config write must succeed without a local MinecraftServer"
            );
            assertTrue(SFMConfig.getOrDefault(clientConfig.showLabelGunPushPullMessages));
            assertEquals(1, reloadEvents.size());
{% case minecraft_version %}
{% when '1.21', '1.21.1', '26.1.2' %}
            assertInstanceOf(ModConfigEvent.Reloading.class, reloadEvents.get(0));
{% else %}
            assertSame(modConfig, reloadEvents.get(0));
{% endcase %}

            String originalToml = Files.readString(configPath, StandardCharsets.UTF_8);
            assertTrue(
                    originalToml.contains("showLabelGunPushPullMessages = true"),
                    "Initial config TOML should contain showLabelGunPushPullMessages = true"
            );

            String disabledToml = originalToml.replace(
                    "showLabelGunPushPullMessages = true",
                    "showLabelGunPushPullMessages = false"
            );
            CommentedConfig parsedDisabled = SFMConfigReadWriter.parseConfigToml(disabledToml, spec);
            assertNotNull(parsedDisabled, "Edited client config TOML should pass spec validation");
            assertTrue(
                    writeClientConfigForTest(parsedDisabled, configPath, modConfig, reloadEvents),
                    "Client config edit must save and reload without a local MinecraftServer"
            );
            assertFalse(
                    clientConfig.showLabelGunPushPullMessages.get(),
                    "Updated client config value must take effect immediately without relaunching"
            );
            assertFalse(SFMConfig.getOrDefault(clientConfig.showLabelGunPushPullMessages));
            assertTrue(
                    Files.readString(configPath, StandardCharsets.UTF_8)
                            .contains("showLabelGunPushPullMessages = false")
            );
            assertEquals(2, reloadEvents.size());
{% case minecraft_version %}
{% when '1.21', '1.21.1', '26.1.2' %}
            assertInstanceOf(ModConfigEvent.Reloading.class, reloadEvents.get(1));
{% else %}
            assertSame(modConfig, reloadEvents.get(1));
{% endcase %}

            String reEnabledToml = disabledToml.replace(
                    "showLabelGunPushPullMessages = false",
                    "showLabelGunPushPullMessages = true"
            );
            CommentedConfig parsedReEnabled = SFMConfigReadWriter.parseConfigToml(reEnabledToml, spec);
            assertNotNull(parsedReEnabled);
            assertTrue(writeClientConfigForTest(parsedReEnabled, configPath, modConfig, reloadEvents));
            assertTrue(clientConfig.showLabelGunPushPullMessages.get());
            assertEquals(3, reloadEvents.size());
        } finally {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
            ConfigTracker.INSTANCE.fileMap().remove(fileName);
            ConfigTracker.INSTANCE.configSets().get(ModConfig.Type.CLIENT).remove(modConfig);
            try {
                FileWatcher.defaultInstance().removeWatch(configPath);
            } catch (RuntimeException ignored) {
                // Ignore when the watcher was disabled or already removed.
            }
{% endcase %}
        }
    }

    private static boolean writeClientConfigForTest(
            CommentedConfig config,
            Path configPath,
            ModConfig modConfig,
            List<Object> reloadEvents
    ) {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        // Standalone JUnit runs without ModLauncher's ModuleLayer, which IConfigEvent.<clinit>
        // requires via Bindings. Injecting the reload dispatcher exercises the real file write,
        // ConfigFileTypeHandler reader, and ModConfig/spec cache reload without booting ModLauncher.
        return SFMConfigReadWriter.writeClientConfig(config, configPath, modConfig, reloaded -> {
            reloadEvents.add(reloaded);
            return true;
        });
{% when '1.21', '1.21.1', '26.1.2' %}
        return SFMConfigReadWriter.writeClientConfig(config, configPath, modConfig);
{% endcase %}
    }

    private static ModContainer createTestModContainer(List<Object> reloadEvents) {
        IModInfo modInfo = createTestModInfo();
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
        return new ModContainer(modInfo) {
            {
                this.configHandler = Optional.of(reloadEvents::add);
            }

            @Override
            public boolean matches(Object mod) {
                return false;
            }

            @Override
            public Object getMod() {
                return null;
            }
        };
{% when '1.20.2', '1.20.3', '1.20.4' %}
        IEventBus eventBus = createRecordingEventBus(reloadEvents);
        return new ModContainer(modInfo) {
            @Override
            public boolean matches(Object mod) {
                return false;
            }

            @Override
            public Object getMod() {
                return null;
            }

            @Override
            public IEventBus getEventBus() {
                return eventBus;
            }
        };
{% when '1.21', '1.21.1', '26.1.2' %}
        IEventBus eventBus = createRecordingEventBus(reloadEvents);
        return new ModContainer(modInfo) {
            @Override
            public IEventBus getEventBus() {
                return eventBus;
            }
        };
{% endcase %}
    }

{% case minecraft_version %}
{% when '1.20.2', '1.20.3', '1.20.4', '1.21', '1.21.1', '26.1.2' %}
    private static IEventBus createRecordingEventBus(List<Object> reloadEvents) {
        return (IEventBus) Proxy.newProxyInstance(
                IEventBus.class.getClassLoader(),
                new Class<?>[]{IEventBus.class},
                (proxy, method, args) -> {
                    if ("post".equals(method.getName()) && args != null && args.length > 0) {
                        Object event = args[args.length - 1];
                        reloadEvents.add(event);
                        return event;
                    }
                    return defaultReturnValue(method.getReturnType());
                }
        );
    }

{% endcase %}
    private static IModInfo createTestModInfo() {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        IConfigurable configurable = (IConfigurable) Proxy.newProxyInstance(
                IConfigurable.class.getClassLoader(),
                new Class<?>[]{IConfigurable.class},
                (proxy, method, args) -> {
                    if ("getConfigElement".equals(method.getName())) {
                        return Optional.empty();
                    }
                    return defaultReturnValue(method.getReturnType());
                }
        );
{% endcase %}
        return (IModInfo) Proxy.newProxyInstance(
                IModInfo.class.getClassLoader(),
                new Class<?>[]{IModInfo.class},
                (proxy, method, args) -> switch (method.getName()) {
                    case "getModId", "getNamespace" -> "sfm";
                    case "getDisplayName" -> "SFM";
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
                    case "getConfig" -> configurable;
{% endcase %}
                    default -> defaultReturnValue(method.getReturnType());
                }
        );
    }

    private static ModConfig createClientModConfig(
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1' %}
            ForgeConfigSpec spec,
{% else %}
            ModConfigSpec spec,
{% endcase %}
            ModContainer container,
            String fileName
    ) throws Exception {
{% case minecraft_version %}
{% when '1.19.2', '1.19.4', '1.20', '1.20.1', '1.20.2', '1.20.3', '1.20.4' %}
        return new ModConfig(ModConfig.Type.CLIENT, spec, container, fileName);
{% when '1.21', '1.21.1', '26.1.2' %}
        Constructor<ModConfig> ctor = ModConfig.class.getDeclaredConstructor(
                ModConfig.Type.class,
                IConfigSpec.class,
                ModContainer.class,
                String.class,
                ReentrantLock.class
        );
        ctor.setAccessible(true);
        return ctor.newInstance(ModConfig.Type.CLIENT, spec, container, fileName, new ReentrantLock());
{% endcase %}
    }

    private static Object defaultReturnValue(Class<?> returnType) {
        if (returnType == boolean.class) {
            return false;
        }
        if (returnType == int.class) {
            return 0;
        }
        if (returnType == long.class) {
            return 0L;
        }
        if (returnType == Optional.class) {
            return Optional.empty();
        }
        return null;
    }
}
