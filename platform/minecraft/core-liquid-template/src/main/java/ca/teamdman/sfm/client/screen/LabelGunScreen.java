package ca.teamdman.sfm.client.screen;

import ca.teamdman.sfm.client.screen.widget.SFMButtonBuilder;
import ca.teamdman.sfm.common.label.LabelPositionHolder;
import ca.teamdman.sfm.common.localization.LocalizationEntry;
import ca.teamdman.sfm.common.localization.SFMLocalizationDatagen;
import ca.teamdman.sfm.common.net.ServerboundLabelGunClearPacket;
import ca.teamdman.sfm.common.net.ServerboundLabelGunCycleViewModePacket;
import ca.teamdman.sfm.common.net.ServerboundLabelGunPrunePacket;
import ca.teamdman.sfm.common.net.ServerboundLabelGunSetActiveLabelPacket;
import ca.teamdman.sfm.common.registry.registration.SFMPackets;
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.Minecraft;
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
{% when "26.1.2" %}
import net.minecraft.client.gui.GuiGraphicsExtractor;
{% endcase %}
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
{% case minecraft_version %}
{% when "26.1.2" %}
import net.minecraft.client.input.KeyEvent;
{% endcase %}
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.item.ItemStack;
import org.lwjgl.glfw.GLFW;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;

public class LabelGunScreen extends Screen {
    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_TITLE = new LocalizationEntry(
            "gui.sfm.title.labelgun",
            "Label Gun"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_LABEL_PLACEHOLDER = new LocalizationEntry(
            "gui.sfm.label_gun.placeholder",
            "Label"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_LABEL_BUTTON = new LocalizationEntry(
            "gui.sfm.label_gun.label_button",
            "%s (%d)"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_LABEL_EDIT_PLACEHOLDER = new LocalizationEntry(
            "gui.sfm.label_gun.label_edit_placeholder",
            "Search or enter new label"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_PRUNE_BUTTON = new LocalizationEntry(
            "gui.sfm.label_gun.prune_button",
            "Prune"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_CLEAR_BUTTON = new LocalizationEntry(
            "gui.sfm.label_gun.clear_button",
            "Clear"
    );

    @SFMLocalizationDatagen
    public static final LocalizationEntry LABEL_GUN_GUI_CYCLE_VIEW_BUTTON = new LocalizationEntry(
            "gui.sfm.label_gun.button.toggle_label_view",
            "Cycle label view"
    );

    private final InteractionHand HAND;

    private final LabelPositionHolder LABEL_HOLDER;

    private final ArrayList<Button> labelButtons = new ArrayList<>();

    @SuppressWarnings("NotNullFieldNotInitialized")
    private EditBox labelField;

    private boolean shouldRebuildWidgets = false;

    public LabelGunScreen(
            ItemStack labelGunStack,
            InteractionHand hand
    ) {

        super(LABEL_GUN_GUI_TITLE.getComponent());
        LABEL_HOLDER = LabelPositionHolder.from(labelGunStack);
        HAND = hand;
    }

    @Override
    public boolean keyPressed(
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            int key,
            int mod1,
            int mod2
{% when "26.1.2" %}
            KeyEvent keyEvent
{% endcase %}
    ) {
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        if (super.keyPressed(key, mod1, mod2)) return true;
{% when "26.1.2" %}
        if (super.keyPressed(keyEvent)) return true;
        int key = keyEvent.key();
{% endcase %}
        if (key != GLFW.GLFW_KEY_ENTER && key != GLFW.GLFW_KEY_KP_ENTER) return false;
        onDone();
        return true;
    }

    public void onDone() {

        SFMPackets.sendToServer(new ServerboundLabelGunSetActiveLabelPacket(
                labelField.getValue(),
                HAND
        ));
        onClose();
    }

    @Override
    public void resize(
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
            Minecraft mc,
{% endcase %}
            int x,
            int y
    ) {

        var prev = this.labelField.getValue();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4", "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        init(mc, x, y);
        super.resize(mc, x, y);
{% when "26.1.2" %}
        init(x, y);
        super.resize(x, y);
{% endcase %}
        this.labelField.setValue(prev);
    }

    @Override
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
    public void render(
            PoseStack poseStack,
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
    public void render(
            GuiGraphics graphics,
{% when "26.1.2" %}
    public void extractRenderState(
            GuiGraphicsExtractor graphics,
{% endcase %}
            int mx,
            int my,
            float partialTicks
    ) {

        if (shouldRebuildWidgets) {
            // we delay this because focus gets reset _after_ the button event handler
            // we want to end with the label input field focused
            shouldRebuildWidgets = false;
            rebuildWidgets();
        }
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
        this.renderBackground(poseStack);
        super.render(poseStack, mx, my, partialTicks);
{% when "1.20", "1.20.1" %}
        this.renderBackground(graphics);
        super.render(graphics, mx, my, partialTicks);
{% when "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1" %}
        this.renderTransparentBackground(graphics);
        super.render(graphics, mx, my, partialTicks);
{% when "26.1.2" %}
        this.extractTransparentBackground(graphics);
        super.extractRenderState(graphics, mx, my, partialTicks);
{% endcase %}
    }

    @Override
    protected void init() {

        super.init();
        SFMScreenRenderUtils.enableKeyRepeating();
{% case minecraft_version %}
{% when "1.19.2", "1.19.4" %}
{% if features.dev_explorer_editor %}
        this.labelField = addRenderableWidget(new ca.teamdman.sfm.client.input.SFMSingleLineEditBox(
{% else %}
        this.labelField = addRenderableWidget(new EditBox(
{% endif %}
{% when "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.21", "1.21.1", "26.1.2" %}
        this.labelField = addRenderableWidget(new EditBox(
{% endcase %}
                this.font,
                this.width / 2 - 150,
                50,
                300,
                20,
                LABEL_GUN_GUI_LABEL_PLACEHOLDER.getComponent()
        ));
        this.labelField.setResponder(this::onTextUpdated);
        this.labelField.setSuggestion(LABEL_GUN_GUI_LABEL_EDIT_PLACEHOLDER.getString());
        this.labelField.setMaxLength(ServerboundLabelGunSetActiveLabelPacket.MAX_LABEL_LENGTH);
        this.setInitialFocus(labelField);
        this.setFocused(labelField);
        this.labelField.setFocused(true);

        this.addRenderableWidget(
                new SFMButtonBuilder()
                        .setSize(50, 20)
                        .setPosition(this.width / 2 - 210, 50)
                        .setText(LABEL_GUN_GUI_CLEAR_BUTTON)
                        .setOnPress((btn) -> {
                            SFMPackets.sendToServer(new ServerboundLabelGunClearPacket(HAND));
                            LABEL_HOLDER.clear();
                            shouldRebuildWidgets = true;
                        })
                        .build()
        );
        this.addRenderableWidget(
                new SFMButtonBuilder()
                        .setSize(50, 20)
                        .setPosition(this.width / 2 + 160, 50)
                        .setText(LABEL_GUN_GUI_PRUNE_BUTTON)
                        .setOnPress((btn) -> {
                            SFMPackets.sendToServer(new ServerboundLabelGunPrunePacket(HAND));
                            LABEL_HOLDER.prune();
                            shouldRebuildWidgets = true;
                        })
                        .build()
        );
        this.addRenderableWidget(
                new SFMButtonBuilder()
                        .setSize(200, 20)
                        .setPosition(this.width / 2 - 2 - 100, this.height - 25)
                        .setText(LABEL_GUN_GUI_CYCLE_VIEW_BUTTON)
                        .setOnPress((btn) -> {
                            SFMPackets.sendToServer(new ServerboundLabelGunCycleViewModePacket(HAND));
                            onClose();
                        })
                        .build()
        );
        this.addRenderableWidget(
                new SFMButtonBuilder()
                        .setSize(300, 20)
                        .setPosition(this.width / 2 - 2 - 150, this.height - 50)
                        .setText(CommonComponents.GUI_DONE)
                        .setOnPress((p_97691_) -> this.onDone())
                        .build()
        );
        onTextUpdated("");
    }

    private void onTextUpdated(String newText) {

        labelField.setSuggestion(newText.isEmpty() ? LABEL_GUN_GUI_LABEL_EDIT_PLACEHOLDER.getString() : "");
        labelButtons.forEach(this::removeWidget);
        labelButtons.clear();

        int buttonWidth = LABEL_HOLDER.labels().entrySet().stream()
                                  .map(entry -> LABEL_GUN_GUI_LABEL_BUTTON.getComponent(
                                          entry.getKey(), entry.getValue()
                                                  .size()
                                  ).getString()).mapToInt(this.font::width).max().orElse(50) + 10;
        int paddingX = 5;
        int paddingY = 5;
        int buttonHeight = 20;

        int buttonsPerRow = this.width / (buttonWidth + paddingX);

        int i = 0;
        List<String> labels = LABEL_HOLDER.labels().keySet().stream()
                .filter(text -> text.toLowerCase().contains(newText.toLowerCase()))
                .sorted(Comparator.naturalOrder()).toList();

        for (String label : labels) {
            int x = (this.width - (buttonWidth + paddingX) * Math.min(buttonsPerRow, labels.size())) / 2
                    + paddingX
                    + (i % buttonsPerRow) * (buttonWidth + paddingX);
            int y = 80 + (i / buttonsPerRow) * (buttonHeight + paddingY);
            addLabelButton(label, x, y, buttonWidth, buttonHeight);

            i++;
        }
    }

    private void addLabelButton(
            String label,
            int x,
            int y,
            int width,
            int height
    ) {

        int count = LABEL_HOLDER.getPositions(label).size();
        Button button = new SFMButtonBuilder()
                .setSize(width, height)
                .setPosition(x, y)
                .setText(LABEL_GUN_GUI_LABEL_BUTTON.getComponent(label, count))
                .setOnPress((btn) -> {
                    this.labelField.setValue(label);
                    this.onDone();
                })
                .build();
        labelButtons.add(button);
        this.addRenderableWidget(button);
    }

}
