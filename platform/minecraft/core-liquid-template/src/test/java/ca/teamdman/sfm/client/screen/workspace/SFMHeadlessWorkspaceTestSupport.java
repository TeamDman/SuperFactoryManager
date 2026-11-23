{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
{% project_file_if features.workspace_panel_reopening or targets.mc_1_21_1 %}
{% project_file_if features.workspace_panels or targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.workspace;

import net.minecraft.client.gui.screens.Screen;
import sun.misc.Unsafe;

import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.HashSet;

/** Allocates the screen host without bootstrapping Minecraft registries. */
public final class SFMHeadlessWorkspaceTestSupport {
    private SFMHeadlessWorkspaceTestSupport() {
    }

    public static SFMScreenMultiplexer create(SFMWorkspaceLayout layout) {
        try {
            Field unsafeField = Unsafe.class.getDeclaredField("theUnsafe");
            unsafeField.setAccessible(true);
            Unsafe unsafe = (Unsafe) unsafeField.get(null);
            SFMScreenMultiplexer workspace =
                    (SFMScreenMultiplexer) unsafe.allocateInstance(SFMScreenMultiplexer.class);
            setField(SFMScreenMultiplexer.class, workspace, "layout", layout);
            setField(SFMScreenMultiplexer.class, workspace, "openedPanels", new HashSet<>());
{% if features.workspace_lifecycle %}
            setField(SFMScreenMultiplexer.class, workspace, "openedPanelInstances", new HashMap<>());
{% endif %}
{% if features.workspace_panel_reopening %}
            setField(SFMScreenMultiplexer.class, workspace, "reopenRecipes", new SFMPanelReopenCatalog());
{% endif %}
            setField(
                    SFMScreenMultiplexer.class,
                    workspace,
                    "panelBounds",
                    layout.bounds(new SFMScreenPanelBounds(0, 0, 320, 180), 2)
            );
            setIntField(Screen.class, workspace, "width", 320);
            setIntField(Screen.class, workspace, "height", 180);
            return workspace;
        } catch (ReflectiveOperationException failure) {
            throw new AssertionError("Could not allocate a headless SFM workspace", failure);
        }
    }

    private static void setField(Class<?> owner, Object target, String name, Object value)
            throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    private static void setIntField(Class<?> owner, Object target, String name, int value)
            throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.setInt(target, value);
    }
}
