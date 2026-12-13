{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 or targets.mc_1_21_1 %}
{% project_file_if features.dev_explorer_editor or targets.mc_1_21_1 %}
{% project_file_if features.inspection_workspace or !targets.mc_1_21_1 %}
package ca.teamdman.sfm.client.screen.text_editor;

import ca.teamdman.sfm.client.context.SFMContextCaptureRequest;
import ca.teamdman.sfm.client.context.SFMContextContribution;
import ca.teamdman.sfm.client.context.SFMContextContributor;
import ca.teamdman.sfm.client.context.SFMContextOriginId;
import ca.teamdman.sfm.client.explorer.lazy.SFMExplorerCancellationToken;
import ca.teamdman.sfm.client.screen.SFMFontUtils;
{% if features.dev_119 %}
import ca.teamdman.sfm.client.registry.SFMKeyboardUsageSituations;
{% endif %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
{% endif %}
{% if features.dev_119 %}
import ca.teamdman.sfm.client.screen.workspace.SFMPanelCloseState;
import ca.teamdman.sfm.client.screen.workspace.SFMPanelTooltip;
{% endif %}
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanel;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenPanelBounds;
import ca.teamdman.sfm.client.screen.workspace.SFMWorkspacePanelContext;
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSnapshot;
import ca.teamdman.sfm.client.text_editor.SFMTextDocumentSource;
import ca.teamdman.sfm.client.text_editor.SFMTextEditorPanelRecipe;
{% if targets.mc_1_21_1 %}
import net.minecraft.client.gui.GuiGraphics;
{% else %}
import com.mojang.blaze3d.vertex.PoseStack;
{% endif %}
import net.minecraft.client.Minecraft;
{% if targets.mc_1_21_1 %}
{% else %}
import net.minecraft.client.gui.GuiComponent;
{% endif %}
import net.minecraft.network.chat.Component;
{% if features.dev_119 %}
import net.minecraft.resources.ResourceLocation;
{% endif %}

import java.util.Objects;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;

/** Non-blocking panel that resolves one addressed document before hosting its editor. */
public final class SFMDeferredTextEditorPanel
        implements SFMScreenPanel, SFMTextDocumentPanelState, SFMContextContributor {
    private final SFMTextEditorPanelRecipe recipe;
    private final SFMExplorerCancellationToken cancellation = new SFMExplorerCancellationToken();
    private SFMScreenPanelBounds bounds = new SFMScreenPanelBounds(0, 0, 1, 1);
    private SFMWorkspacePanelContext panelContext;
    private SFMScreenPanel delegate;
    private CompletableFuture<SFMTextDocumentSnapshot> load;
    private Optional<SFMTextDocumentSnapshot> snapshot = Optional.empty();
    private String status = "Loading addressed document...";
    private boolean closed;

    public SFMDeferredTextEditorPanel(SFMTextEditorPanelRecipe recipe) {
        this.recipe = Objects.requireNonNull(recipe, "recipe");
    }

    @Override
    public Component title() {
        return Component.literal(recipe.title());
    }

{% if features.dev_119 %}
    @Override
    public ResourceLocation keyboardUsageSituationId() {
        return delegate == null
                ? SFMKeyboardUsageSituations.TEXT_EDITOR
                : delegate.keyboardUsageSituationId();
    }

{% endif %}
    @Override
    public Component narration() {
        return delegate == null ? Component.literal(recipe.title() + ". " + status) : delegate.narration();
    }

    @Override
    public boolean isReadOnly() {
        return true;
    }

{% if features.dev_119 %}
    @Override
    public SFMPanelCloseState closeState() {
        return delegate == null ? SFMPanelCloseState.cleanReadOnly() : delegate.closeState();
    }

{% endif %}
    @Override
    public Optional<SFMTextDocumentSnapshot> documentSnapshot() {
        return snapshot;
    }

    @Override
    public boolean navigateToRange(ca.teamdman.sfm.client.text_editor.SFMTextDocumentRange range) {
        if (!(delegate instanceof SFMTextDocumentPanelState state) || !state.navigateToRange(range)) {
            return false;
        }
        Optional<SFMTextDocumentSnapshot> navigated = state.documentSnapshot()
                .filter(SFMTextDocumentSnapshot::ready)
                .filter(document -> document.targetRange().filter(range::equals).isPresent());
        if (navigated.isEmpty()) return false;
        // The deferred wrapper is the panel state observed by navigation,
        // context capture, and puppets. Publish the delegate's exact new
        // destination in the same client-thread operation.
        snapshot = navigated;
        return true;
    }

    @Override
    public String id() {
        return delegate instanceof SFMContextContributor contributor
                ? contributor.id()
                : "sfm:text-editor";
    }

    @Override
    public Optional<SFMContextOriginId> focusedOriginId() {
        return delegate instanceof SFMContextContributor contributor
                ? contributor.focusedOriginId()
                : Optional.empty();
    }

    @Override
    public java.util.List<SFMContextContribution> capture(SFMContextCaptureRequest request) {
        return delegate instanceof SFMContextContributor contributor
                ? contributor.capture(request)
                : java.util.List.of();
    }

    /** Returns the loaded EditorV3 delegate without exposing unrelated panel implementations. */
    public Optional<SFMTextEditorPanel> resolvedEditorPanel() {
        return delegate instanceof SFMTextEditorPanel editor
                ? Optional.of(editor)
                : Optional.empty();
    }

    @Override
    public void opened(Minecraft minecraft, SFMScreenPanelBounds bounds, SFMWorkspacePanelContext context) {
        this.bounds = Objects.requireNonNull(bounds, "bounds");
        panelContext = Objects.requireNonNull(context, "context");
        load = recipe.documentSource().load(cancellation);
        load.whenComplete((loaded, failure) -> minecraft.execute(() -> complete(minecraft, loaded, failure)));
    }

    private void complete(Minecraft minecraft, SFMTextDocumentSnapshot loaded, Throwable failure) {
        if (closed) return;
        if (failure != null) {
            status = "Document load failed: " + rootMessage(failure);
            return;
        }
        snapshot = Optional.of(Objects.requireNonNull(loaded, "loaded"));
        SFMTextEditorPanelRecipe resolvedRecipe = recipe;
        if (loaded.ready()
                && recipe.documentSource() instanceof SFMTextDocumentSource.PathAddress pathSource
                && pathSource.expectedSha256().isEmpty()
                && loaded.sha256().isPresent()) {
            resolvedRecipe = recipe.withDocumentSource(pathSource.withExpectedSha256(loaded.sha256().orElseThrow()));
{% if features.dev_119 %}
            if (panelContext.host() instanceof SFMScreenMultiplexer workspace) {
                workspace.setPanelReopenRecipe(panelContext.panelId(), resolvedRecipe);
            }
{% endif %}
        }
        delegate = resolvedRecipe.createResolvedPanel(loaded);
        delegate.opened(minecraft, bounds, panelContext);
        status = loaded.ready() ? "Ready" : "Document unavailable: " + loaded.state().name().toLowerCase();
    }

    @Override
    public void resized(Minecraft minecraft, SFMScreenPanelBounds bounds) {
        this.bounds = Objects.requireNonNull(bounds, "bounds");
        if (delegate != null) delegate.resized(minecraft, bounds);
    }

    @Override
    public void closed() {
        if (closed) return;
        closed = true;
        cancellation.cancel();
        if (load != null) load.cancel(false);
        if (delegate != null) delegate.closed();
        delegate = null;
        panelContext = null;
    }

    @Override public void tick() { if (delegate != null) delegate.tick(); }

{% if features.dev_119 %}
    @Override
    public Optional<SFMPanelTooltip> tooltipAt(double mouseX, double mouseY) {
        return delegate == null ? Optional.empty() : delegate.tooltipAt(mouseX, mouseY);
    }

{% endif %}

    @Override
{% if targets.mc_1_21_1 %}
    public void render(GuiGraphics poseStack, Minecraft minecraft, SFMScreenPanelBounds bounds,
{% else %}
    public void render(PoseStack poseStack, Minecraft minecraft, SFMScreenPanelBounds bounds,
{% endif %}
                       int mouseX, int mouseY, float partialTick, boolean focused) {
        if (delegate != null) {
            delegate.render(poseStack, minecraft, bounds, mouseX, mouseY, partialTick, focused);
            return;
        }
        fillGraphics(poseStack, bounds.x(), bounds.y(), bounds.x() + bounds.width(),
                bounds.y() + bounds.height(), 0xFF15191E);
        SFMFontUtils.draw(poseStack, minecraft.font, recipe.title(), bounds.x() + 8, bounds.y() + 8,
                0xFFE6EDF3, true);
        SFMFontUtils.draw(poseStack, minecraft.font,
                minecraft.font.plainSubstrByWidth(status, Math.max(0, bounds.width() - 16)),
                bounds.x() + 8, bounds.y() + 24, 0xFFAAAAAA, false);
    }

    @Override public boolean keyPressed(int keyCode, int scanCode, int modifiers) {
        return delegate != null && delegate.keyPressed(keyCode, scanCode, modifiers);
    }
    @Override public boolean keyReleased(int keyCode, int scanCode, int modifiers) {
        return delegate != null && delegate.keyReleased(keyCode, scanCode, modifiers);
    }
    @Override public boolean charTyped(char character, int modifiers) {
        return delegate != null && delegate.charTyped(character, modifiers);
    }
    @Override public boolean mouseClicked(double mouseX, double mouseY, int button) {
        return delegate != null && delegate.mouseClicked(mouseX, mouseY, button);
    }
    @Override public void mouseMoved(double mouseX, double mouseY) {
        if (delegate != null) delegate.mouseMoved(mouseX, mouseY);
    }
    @Override public boolean mouseReleased(double mouseX, double mouseY, int button) {
        return delegate != null && delegate.mouseReleased(mouseX, mouseY, button);
    }
    @Override public boolean mouseDragged(double mouseX, double mouseY, int button, double dragX, double dragY) {
        return delegate != null && delegate.mouseDragged(mouseX, mouseY, button, dragX, dragY);
    }
{% if features.dev_119 %}
    @Override public boolean handlesControlScrollZoomAt(double mouseX, double mouseY) {
        return delegate != null && delegate.handlesControlScrollZoomAt(mouseX, mouseY);
    }
{% endif %}
    @Override public boolean mouseScrolled(double mouseX, double mouseY, double delta) {
        return delegate != null && delegate.mouseScrolled(mouseX, mouseY, delta);
    }

    private static String rootMessage(Throwable failure) {
        Throwable current = failure;
        while (current.getCause() != null) current = current.getCause();
        return current.getMessage() == null ? current.getClass().getSimpleName() : current.getMessage();
    }
    @ca.teamdman.sfm.common.util.MCVersionDependentBehaviour
{% if targets.mc_1_21_1 %}
    private static void fillGraphics(GuiGraphics graphics, int x1, int y1, int x2, int y2, int color) {
        graphics.fill(x1, y1, x2, y2, color);
    }
{% else %}
    private static void fillGraphics(PoseStack graphics, int x1, int y1, int x2, int y2, int color) {
        GuiComponent.fill(graphics, x1, y1, x2, y2, color);
    }
{% endif %}

}
