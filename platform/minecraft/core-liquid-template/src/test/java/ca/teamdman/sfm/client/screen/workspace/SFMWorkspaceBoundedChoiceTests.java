{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.client_actions and features.input_diagnostics_panel and features.screen_diagnostics %}
{% project_file_if features.terminal_properties and features.terminal_vox_runtime and features.workspace_panel_reopening %}
{% project_file_if features.workspace_panels and features.workspace_widget_hosts %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.terminal.SFMTerminalPanel;
import ca.teamdman.sfm.client.terminal.SFMTerminalPropertiesPanel;
import ca.teamdman.sfm.client.terminal.SFMVoxTerminalService;
import org.junit.jupiter.api.Test;

import java.net.InetSocketAddress;
import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;

class SFMWorkspaceBoundedChoiceTests {
    @Test
    void f3OffersEachDiagnosticPanelPlacementExactlyOnce() {
        assertEquals(List.of(
                "sfm action invoke sfm:panel/open sfm:input_diagnostics",
                "sfm action invoke sfm:panel/open/left sfm:input_diagnostics",
                "sfm action invoke sfm:panel/open/right sfm:input_diagnostics",
                "sfm action invoke sfm:panel/open/above sfm:input_diagnostics",
                "sfm action invoke sfm:panel/open/below sfm:input_diagnostics",
                "sfm action invoke sfm:overlay/visibility/toggle id(sfm%3Afps)",
                "sfm action invoke sfm:panel/open sfm:size_display",
                "sfm action invoke sfm:panel/open/left sfm:size_display",
                "sfm action invoke sfm:panel/open/right sfm:size_display",
                "sfm action invoke sfm:panel/open/above sfm:size_display",
                "sfm action invoke sfm:panel/open/below sfm:size_display"
        ), SFMScreenMultiplexer.diagnosticChoices().stream().map(choice -> choice.command()).toList());
    }

    @Test
    void f3NamesTheFpsToggleWithoutExposingSelectorSyntaxAsItsPrimaryLabel() {
        var choice = SFMScreenMultiplexer.diagnosticChoices().get(5);

        assertEquals("Toggle FPS overlay", choice.displayText());
        assertEquals(
                "sfm action invoke sfm:overlay/visibility/toggle id(sfm%3Afps)",
                choice.command()
        );
    }

    @Test
    void f3TreatsInputDiagnosticsAsARealToggleablePanel() {
        var diagnostics = new ca.teamdman.sfm.client.screen.workspace.diagnostic.SFMInputDiagnosticsPanel();
        try {
            assertEquals(
                    "sfm action invoke sfm:panel/close",
                    SFMScreenMultiplexer.diagnosticChoices(diagnostics).get(0).command()
            );
        } finally {
            diagnostics.closed();
        }
    }

    @Test
    void escapeOffersOnlyPanelScreenAndCancelActions() {
        assertEquals(List.of(
                "sfm action invoke sfm:panel/close",
                "sfm action invoke sfm:screen/close",
                "sfm action invoke sfm:palette/close"
        ), SFMScreenMultiplexer.escapeChoices().stream().map(choice -> choice.command()).toList());
    }

    @Test
    void f3PrefersOpeningPropertiesBesideAFocusedRustTerminal() {
        SFMTerminalPanel terminal = new SFMTerminalPanel(
                new SFMVoxTerminalService(new InetSocketAddress("127.0.0.1", 63946)));
        try {
            assertEquals(
                    "sfm action invoke sfm:panel/open/right sfm:terminal_properties",
                    SFMScreenMultiplexer.diagnosticChoices(terminal).get(0).command());
        } finally {
            terminal.closed();
        }
    }

    @Test
    void f3OffersClosingTheFocusedPropertiesPanelAsItsToggle() {
        SFMTerminalPropertiesPanel properties =
                new SFMTerminalPropertiesPanel(new SFMWorkspacePanelId(4));

        assertEquals(
                "sfm action invoke sfm:panel/close",
                SFMScreenMultiplexer.diagnosticChoices(properties).get(0).command());
    }
}
