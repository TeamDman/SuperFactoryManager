{% project_file_if features.dev_119 or features.dev_core %}
package ca.teamdman.sfm.mixins;

{% if features.dev_119 and features.dev_core %}
import ca.teamdman.sfm.client.overlay.scene.SFMClientOverlayRuntime;
{% endif %}
{% if features.dev_core %}
import ca.teamdman.sfm.properties.SFMProperties;
{% if targets.mc_1_19_2 and features.dev_core %}
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetInputOwnership;
{% else %}
import ca.teamdman.sfm.gametest.puppet.SFMGamePuppetMouseOwnership;
{% endif %}
{% endif %}
{% if features.dev_119 %}
import ca.teamdman.sfm.common.util.MCVersionDependentBehaviour;
{% endif %}
import net.minecraft.client.MouseHandler;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

{% if features.dev_core %}
/**
 * Keeps the operating-system cursor available while an SFM client puppet is
 * running. Vanilla {@link MouseHandler#grabMouse()} recentres and captures the
 * cursor, which makes a puppet run disruptive to use alongside other tools.
 */
{% endif %}
@Mixin(MouseHandler.class)
public class MouseHandlerMixin {
{% if features.dev_119 %}
    @Inject(method = "onPress", at = @At("HEAD"), cancellable = true)
    @MCVersionDependentBehaviour
    private void routeSfmOverlayButton(
            long window,
            int button,
            int action,
            int modifiers,
            CallbackInfo callback
    ) {
{% if features.dev_119 %}
        ca.teamdman.sfm.client.input.SFMPointerInputModifiers.begin(modifiers);
{% endif %}
{% if features.dev_119 and features.dev_core %}
{% if features.dev_119 %}
        try {
            if (SFMClientOverlayRuntime.get().mouseButton(window, button, action, modifiers)) {
                ca.teamdman.sfm.client.input.SFMPointerInputModifiers.end();
                callback.cancel();
            }
        } catch (RuntimeException | Error failure) {
            ca.teamdman.sfm.client.input.SFMPointerInputModifiers.end();
            throw failure;
        }
{% else %}
        if (SFMClientOverlayRuntime.get().mouseButton(window, button, action, modifiers)) {
            callback.cancel();
        }
{% endif %}
{% endif %}
    }
{% endif %}
{% if features.dev_119 %}

    @Inject(method = "onPress", at = @At("RETURN"))
    @MCVersionDependentBehaviour
    private void finishSfmPointerModifiers(long window, int button, int action, int modifiers, CallbackInfo callback) {
        ca.teamdman.sfm.client.input.SFMPointerInputModifiers.end();
    }
{% endif %}
{% if features.dev_119 and features.dev_core %}

    @Inject(method = "onScroll", at = @At("HEAD"), cancellable = true)
    @MCVersionDependentBehaviour
    private void routeSfmOverlayScroll(
            long window,
            double horizontal,
            double vertical,
            CallbackInfo callback
    ) {
        if (SFMClientOverlayRuntime.get().mouseScroll(window, horizontal, vertical)) callback.cancel();
    }

    @Inject(method = "onMove", at = @At("HEAD"))
    @MCVersionDependentBehaviour
    private void observeSfmOverlayPointer(
            long window,
            double x,
            double y,
            CallbackInfo callback
    ) {
        SFMClientOverlayRuntime.get().mouseMoved(window, x, y);
    }
{% endif %}
{% if features.dev_core %}
{% if features.dev_119 %}

{% endif %}
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1" %}
    @Inject(method = "grabMouse", at = @At("HEAD"), cancellable = true)
{% else %}
    @Inject(method = "grabMouse", at = @At("HEAD"), cancellable = true, remap = false)
{% endcase %}
    private void preventPuppetMouseGrab(CallbackInfo ci) {
        var mode = SFMProperties.clientRunMode();
        if (mode == SFMProperties.ClientRunMode.PUPPET
                || (mode == SFMProperties.ClientRunMode.GAME_PUPPET
{% if targets.mc_1_19_2 and features.dev_core %}
                    && SFMGamePuppetInputOwnership.INSTANCE.suppressMouseGrab())) {
{% else %}
                    && SFMGamePuppetMouseOwnership.suppressMouseGrab())) {
{% endif %}

            ci.cancel();
        }
    }
{% endif %}
}
