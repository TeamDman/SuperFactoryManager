{% project_file_unless targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.game_puppet_runtime and features.legacy_comment_review_ui and features.workspace_panels %}
package ca.teamdman.sfm.gametest.puppet.action;
import ca.teamdman.sfm.client.screen.review.comment.SFMReviewCommentPanel;
import ca.teamdman.sfm.client.screen.workspace.SFMScreenMultiplexer;
import ca.teamdman.sfm.gametest.puppet.ISFMGamePuppetRuntime;
import net.minecraft.client.Minecraft;
public record ApplyReviewCommentFixturePuppetAction(String command) implements SFMPuppetAction {
 public String description(){return "apply review-comment fixture command "+command;}
 public boolean tick(ISFMGamePuppetRuntime runtime){if(!(Minecraft.getInstance().screen instanceof SFMScreenMultiplexer m))throw new IllegalStateException("Expected multiplexer");var p=m.panels().stream().filter(SFMReviewCommentPanel.class::isInstance).map(SFMReviewCommentPanel.class::cast).findFirst().orElseThrow();p.applyAutomation(command);return true;}
}
