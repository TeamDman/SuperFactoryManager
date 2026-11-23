{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.game_puppet_runtime or targets.mc_1_21_1 %}
{% project_file_if features.issue_610_visual_evidence or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.mixins;

import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
import net.minecraft.client.MouseHandler;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Invoker;

/** Exposes Minecraft's raw GLFW mouse callbacks to client-side GameTest puppets. */
@Mixin(MouseHandler.class)
public interface MouseHandlerInvoker {
    @Invoker("onMove")
    @MCVersionDependentBehaviour
    void sfm$invokeOnMove(long window, double nativeX, double nativeY);

    @Invoker("onPress")
    @MCVersionDependentBehaviour
    void sfm$invokeOnPress(long window, int button, int action, int modifiers);

    @Invoker("onScroll")
    @MCVersionDependentBehaviour
    void sfm$invokeOnScroll(long window, double horizontal, double vertical);
}
