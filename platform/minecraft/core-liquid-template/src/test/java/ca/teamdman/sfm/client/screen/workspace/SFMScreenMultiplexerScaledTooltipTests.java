{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.dev_119 %}
package ca.teamdman.sfm.client.screen.workspace;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMScreenMultiplexerScaledTooltipTests {
    @Test
    void scaleOnePreservesScreenDimensionsAndCursorCoordinates() {
        SFMScreenMultiplexer.ScaledTooltipViewport viewport =
                SFMScreenMultiplexer.scaledTooltipViewport(800, 600, 300, 200, 1.0D);

        assertEquals(1.0D, viewport.scale());
        assertEquals(800, viewport.screenWidth());
        assertEquals(600, viewport.screenHeight());
        assertEquals(300, viewport.mouseX());
        assertEquals(200, viewport.mouseY());
        assertEquals(357, viewport.maxWrapWidth());
    }

    @Test
    void downscalingExpandsVirtualViewportAndCursorForEdgeClamping() {
        SFMScreenMultiplexer.ScaledTooltipViewport viewport =
                SFMScreenMultiplexer.scaledTooltipViewport(800, 600, 300, 200, 0.5D);

        assertEquals(0.5D, viewport.scale());
        assertEquals(1600, viewport.screenWidth());
        assertEquals(1200, viewport.screenHeight());
        assertEquals(600, viewport.mouseX());
        assertEquals(400, viewport.mouseY());
        assertEquals(757, viewport.maxWrapWidth());
    }

    @Test
    void upscalingContractsVirtualViewportAndCursorToStayOnScreen() {
        SFMScreenMultiplexer.ScaledTooltipViewport viewport =
                SFMScreenMultiplexer.scaledTooltipViewport(800, 600, 300, 200, 2.0D);

        assertEquals(2.0D, viewport.scale());
        assertEquals(400, viewport.screenWidth());
        assertEquals(300, viewport.screenHeight());
        assertEquals(150, viewport.mouseX());
        assertEquals(100, viewport.mouseY());
        assertEquals(220, viewport.maxWrapWidth());
    }

    @Test
    void invalidScalesFallBackToOne() {
        for (double scale : new double[]{0.0D, -1.0D, Double.NaN,
                Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY}) {
            SFMScreenMultiplexer.ScaledTooltipViewport viewport =
                    SFMScreenMultiplexer.scaledTooltipViewport(800, 600, 300, 200, scale);

            assertEquals(1.0D, viewport.scale(), "scale " + scale);
            assertEquals(800, viewport.screenWidth(), "scale " + scale);
            assertEquals(600, viewport.screenHeight(), "scale " + scale);
            assertEquals(300, viewport.mouseX(), "scale " + scale);
            assertEquals(200, viewport.mouseY(), "scale " + scale);
        }
    }

    @Test
    void narrowViewportsKeepWrapWidthBounded() {
        for (int screenWidth : new int[]{1, 10, 60, 100}) {
            SFMScreenMultiplexer.ScaledTooltipViewport viewport =
                    SFMScreenMultiplexer.scaledTooltipViewport(screenWidth, 600, 5, 5, 1.0D);

            assertTrue(viewport.maxWrapWidth() >= 40, "width " + screenWidth);
            assertTrue(viewport.maxWrapWidth() <= Math.max(40, viewport.screenWidth() - 24),
                    "width " + screenWidth);
        }
    }
}
