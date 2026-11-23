{% project_file_if targets.mc_1_19_2 or targets.mc_1_19_4 %}
{% project_file_if features.workspace_notifications and features.workspace_toast_actions and features.workspace_toast_path_actions %}
package ca.teamdman.sfm.client.screen.workspace;

import ca.teamdman.sfm.client.action.SFMClientActionContext;
import ca.teamdman.sfm.client.action.SFMClientActionDispatcherCompiler;
import ca.teamdman.sfm.client.action.SFMClientActionSource;
import ca.teamdman.sfm.client.action.SFMToastAction;
import ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastLayout;
import ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastQueue;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceLocation;
import org.junit.jupiter.api.Test;
import sun.misc.Unsafe;

import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.LongSupplier;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SFMWorkspaceToastTests {
    @Test
    void conciseToastKeepsSeparateDiagnosticAndDoesNotRetargetItsReplacement() throws Exception {
        var workspace = headlessWorkspace();
        var id = workspace.showWorkspaceToast("review/failed", Component.literal("Draft retained"), false);
        String details = "Exact failure\n" + "雪😀".repeat(500);
        workspace.attachWorkspaceToastDetails(id, details);
        assertEquals("Draft retained", workspace.workspaceToastSnapshot(id).orElseThrow().text());
        assertTrue(workspace.workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(id).orElseThrow())
                .stream().anyMatch(choice -> choice.command().equals("sfm action invoke sfm:toast/details/copy " + id.value())));
        var copied = new AtomicReference<String>();
        assertTrue(workspace.copyWorkspaceToastDetails(id, copied::set));
        assertEquals(details, copied.get());
        assertTrue(workspace.latestWorkspaceToast().orElseThrow().text().startsWith("Copied notification details"));
        var replacement = workspace.showWorkspaceToast("review/failed", Component.literal("Saved"), false);
        assertFalse(workspace.copyWorkspaceToastDetails(id, copied::set));
        assertFalse(workspace.copyWorkspaceToastDetails(replacement, copied::set));
        assertEquals(details, copied.get());
    }

    @Test
    void oversizedDiagnosticIsExplicitlyBoundedWithoutSplittingUnicode() {
        var content = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent
                .capture(Component.literal("Short summary")).withDetails("😀".repeat(40_000));
        String detail = content.details().orElseThrow();
        assertTrue(detail.startsWith("😀".repeat(32_768)));
        assertTrue(detail.endsWith("full payload is in the application log.]"));
        assertFalse(detail.codePoints().anyMatch(cp -> cp >= 0xD800 && cp <= 0xDFFF));
    }

    @Test
    void explicitProducerActionsAreAvailableOnlyOnTheirExactToast() throws Exception {
        var workspace = headlessWorkspace();
        var cancel = ca.teamdman.sfm.client.screen.SFMActionChoice.invoke(
                new ResourceLocation("sfm", "review/session/operation/cancel"), "7", "Cancel pending review operation");
        var id = workspace.showWorkspaceToast("review/7", Component.literal("Opening…"), false, List.of(cancel));
        assertEquals(cancel, workspace.workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(id).orElseThrow()).get(0));
        var completed = workspace.showWorkspaceToast("review/7", Component.literal("Opened"), false, List.of());
        assertTrue(workspace.workspaceToastSnapshot(id).isEmpty());
        assertFalse(workspace.workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(completed).orElseThrow()).contains(cancel));
        assertThrows(UnsupportedOperationException.class, () -> workspace
                .workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(completed).orElseThrow()).add(cancel));
    }

    @Test
    void clipboardVerificationRejectsSilentPlatformFailureAndDoesNotClaimSuccess() throws Exception {
        AtomicReference<String> clipboard = new AtomicReference<>("old");
        SFMScreenMultiplexer.verifyClipboardWrite("new", clipboard::set, clipboard::get);
        assertEquals("new", clipboard.get());
        assertThrows(IllegalStateException.class, () ->
                SFMScreenMultiplexer.verifyClipboardWrite("desired", ignored -> { }, clipboard::get));
        SFMScreenMultiplexer workspace = headlessWorkspace();
        var path = ca.teamdman.sfm.client.explorer.SFMPath.parse("file:///C:/test.java");
        var id = workspace.showWorkspaceToast("path",
                ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage("", path, ""), false);
        assertFalse(workspace.copyWorkspaceToastPath(id, 0, ignored -> {
            throw new IllegalStateException("Platform access denied");
        }));
        assertTrue(workspace.latestWorkspaceToast().orElseThrow().text().startsWith("Clipboard unavailable"));
        assertTrue(workspace.workspaceToastSnapshot(id).isPresent());
        assertFalse(workspace.copyWorkspaceToast(id, ignored -> {
            throw new IllegalStateException("Platform access denied");
        }));
        assertTrue(workspace.latestWorkspaceToast().orElseThrow().text().startsWith("Clipboard unavailable"));
    }

    @Test
    void shortPathToastKeepsExactUnicodePathAndCopyConfirmationWithoutFocusLookup() throws Exception {
        SFMScreenMultiplexer workspace = headlessWorkspace();
        var path = ca.teamdman.sfm.client.explorer.SFMPath.parse(
                "file:///C:/a%20long%20directory/another%20directory/%E9%9B%AA.java");
        var message = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                "Revealed ", path, " in this Explorer");
        var id = workspace.showWorkspaceToast("path", message, false);
        assertEquals("Revealed 雪.java in this Explorer", workspace.workspaceToastSnapshot(id).orElseThrow().text());
        assertEquals(List.of(path), workspace.workspaceToastPaths(id));
        AtomicReference<String> clipboard = new AtomicReference<>();
        assertTrue(workspace.copyWorkspaceToastPath(id, 0, clipboard::set));
        assertEquals(path.canonical(), clipboard.get());
        assertEquals("Copied full path to the clipboard", workspace.latestWorkspaceToast().orElseThrow().text());
        assertTrue(workspace.workspaceToastSnapshot(id).isPresent());
        var choices = workspace.workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(id).orElseThrow());
        assertEquals(6, choices.size());
        assertTrue(choices.stream().anyMatch(choice -> choice.displayText().equals("Open path as text")));
        assertTrue(choices.stream().anyMatch(choice -> choice.displayText().equals("Open path in Explorer")));
    }

    @Test
    void explicitSourceLabelKeepsOpaqueReviewAddressForActions() throws Exception {
        SFMScreenMultiplexer workspace = headlessWorkspace();
        var path = ca.teamdman.sfm.client.explorer.SFMPath.parse("review-tree://review-a/opaque-row-id");
        var message = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                "Revealed ", path, " in this Explorer", "雪.java");
        var id = workspace.showWorkspaceToast("path", message, false);
        assertEquals("Revealed 雪.java in this Explorer", workspace.workspaceToastSnapshot(id).orElseThrow().text());
        assertEquals(List.of(path), workspace.workspaceToastPaths(id));
        AtomicReference<String> clipboard = new AtomicReference<>();
        assertTrue(workspace.copyWorkspaceToastPath(id, 0, clipboard::set));
        assertEquals(path.canonical(), clipboard.get());
        var choices = workspace.workspaceToastChoicesWithPaths(workspace.workspaceToastSnapshot(id).orElseThrow());
        assertTrue(choices.stream().anyMatch(choice -> choice.displayText().equals("Open path in Explorer")));
        String longLabel = "雪".repeat(100);
        var bounded = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage(
                "", path, "", longLabel).getString();
        assertEquals(64, bounded.codePointCount(0, bounded.length()));
        assertTrue(bounded.endsWith("…"));
    }

    @Test
    void replacedOrExpiredPathToastCannotRetargetOrCopyTheReplacement() throws Exception {
        MutableNanoClock clock = new MutableNanoClock();
        SFMScreenMultiplexer workspace = headlessWorkspace(new SFMWorkspaceToastQueue(clock));
        var one = ca.teamdman.sfm.client.explorer.SFMPath.parse("file:///C:/one.java");
        var two = ca.teamdman.sfm.client.explorer.SFMPath.parse("file:///C:/two.java");
        var old = workspace.showWorkspaceToast("path",
                ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage("", one, ""), false);
        var current = workspace.showWorkspaceToast("path",
                ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage("", two, ""), false);
        AtomicInteger writes = new AtomicInteger();
        assertFalse(workspace.copyWorkspaceToastPath(old, 0, ignored -> writes.incrementAndGet()));
        assertEquals(List.of(two), workspace.workspaceToastPaths(current));
        clock.advanceMillis(9_000);
        assertFalse(workspace.copyWorkspaceToastPath(current, 0, ignored -> writes.incrementAndGet()));
        assertTrue(workspace.workspaceToastPaths(current).isEmpty());
        assertEquals(0, writes.get());
    }

    @Test
    void capturedComponentsAreDetachedAndDoNotInterpretArbitraryCommandsOrPlainPaths() {
        var path = ca.teamdman.sfm.client.explorer.SFMPath.parse("file:///C:/folder/hello.java");
        var mutable = Component.literal("Opening ").append(
                ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage("", path, ""));
        var captured = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.capture(mutable);
        mutable.append(" changed later");
        assertEquals("Opening hello.java", captured.component().getString());
        assertEquals(List.of(path), captured.paths());
        var dangerous = Component.literal("file:///C:/not-a-link").withStyle(style -> style.withClickEvent(
                new net.minecraft.network.chat.ClickEvent(net.minecraft.network.chat.ClickEvent.Action.RUN_COMMAND,
                        "/stop")));
        var safe = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.capture(dangerous);
        assertTrue(safe.paths().isEmpty());
        safe.component().visit((style, text) -> {
            assertEquals(null, style.getClickEvent());
            return java.util.Optional.empty();
        }, net.minecraft.network.chat.Style.EMPTY);
    }

    @Test
    void pathMetadataAndUnicodeLabelsStayBounded() {
        var message = Component.empty();
        for (int i = 0; i < 20; i++) {
            message.append(ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.pathMessage("",
                    ca.teamdman.sfm.client.explorer.SFMPath.parse("file:///C:/" + i + ".java"), " "));
        }
        var captured = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.capture(message);
        assertEquals(8, captured.paths().size());
        var longText = ca.teamdman.sfm.client.screen.workspace.toast.SFMWorkspaceToastContent.capture(
                Component.literal("😀".repeat(600)));
        assertEquals(512, longText.component().getString().codePointCount(0, longText.component().getString().length()));
        assertTrue(longText.component().getString().endsWith("…"));
    }

    @Test
    void pathActionsExposeCompleteCanonicalGrammarAndRejectMissingOrNegativeIndices() {
        for (var operation : ca.teamdman.sfm.client.action.SFMToastPathAction.Operation.values()) {
            var dispatcher = new com.mojang.brigadier.CommandDispatcher<SFMClientActionSource>();
            var node = com.mojang.brigadier.builder.LiteralArgumentBuilder.<SFMClientActionSource>literal("action");
            new ca.teamdman.sfm.client.action.SFMToastPathAction(operation).configureCommandNode(node);
            dispatcher.register(node);
            var source = new SFMClientActionSource(new SFMClientActionContext(null, () -> true, null));
            assertTrue(ca.teamdman.sfm.client.action.SFMClientActionExecutor.isExecutable(
                    dispatcher.parse("action 123 0", source)));
            for (String invalid : List.of("action", "action 123", "action 0 0", "action 123 -1", "action 123 8")) {
                assertFalse(ca.teamdman.sfm.client.action.SFMClientActionExecutor.isExecutable(
                        dispatcher.parse(invalid, source)), operation + ": " + invalid);
            }
        }
    }

    private static final long MILLIS = 1_000_000L;

    @Test
    void replacementUsesFreshIdsAndDelayedDismissCannotTargetTheReplacement() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var presentation = SFMWorkspaceToastQueue.Presentation.actionableStatus(false);

        var first = queue.publish("operation", "Looking up definition...", presentation);
        var replacement = queue.publish("operation", "No symbol is present", presentation);

        assertTrue(replacement.value() > first.value());
        assertTrue(queue.snapshot(first).isEmpty());
        assertEquals(SFMWorkspaceToastQueue.MutationResult.STALE, queue.dismiss(first));
        assertEquals("No symbol is present", queue.snapshot(replacement).orElseThrow().text());
        assertEquals(SFMWorkspaceToastQueue.MutationResult.APPLIED, queue.dismiss(replacement));

        var future = queue.publish("operation", "A later request still appears", presentation);
        assertTrue(future.value() > replacement.value());
        assertEquals("A later request still appears", queue.snapshot(future).orElseThrow().text());
    }

    @Test
    void queueAndTextAreBoundedWithoutSplittingUnicodeCodePoints() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var presentation = SFMWorkspaceToastQueue.Presentation.actionableStatus(false);
        String oversized = "😀".repeat(SFMWorkspaceToastQueue.MAX_TEXT_CODE_POINTS + 20);
        var bounded = queue.publish(null, oversized, presentation);
        String stored = queue.snapshot(bounded).orElseThrow().text();

        assertEquals(SFMWorkspaceToastQueue.MAX_TEXT_CODE_POINTS,
                stored.codePointCount(0, stored.length()));
        assertTrue(stored.endsWith("…"));

        List<SFMWorkspaceToastQueue.ToastId> ids = new ArrayList<>();
        for (int index = 0; index < SFMWorkspaceToastQueue.MAX_TOASTS + 1; index++) {
            ids.add(queue.publish("lane-" + index, "message " + index, presentation));
        }
        assertEquals(SFMWorkspaceToastQueue.MAX_TOASTS, queue.snapshots().size());
        assertTrue(queue.snapshot(ids.get(0)).isEmpty());
        assertEquals("message " + SFMWorkspaceToastQueue.MAX_TOASTS,
                queue.latestSnapshot().orElseThrow().text());
    }

    @Test
    void monotonicActiveTimeDrivesProgressFadeAndExpiry() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var id = queue.publish("scale", "gui scale auto (4)",
                SFMWorkspaceToastQueue.Presentation.workspaceStatus(false));

        var initial = queue.snapshot(id).orElseThrow();
        assertEquals(1.0D, initial.remainingFraction(), 0.00001D);
        assertEquals(0.0F, initial.opacity(), 0.00001F);

        clock.advanceMillis(70);
        var fadingIn = queue.snapshot(id).orElseThrow();
        assertEquals(0.5F, fadingIn.opacity(), 0.01F);
        assertEquals(70 * MILLIS, fadingIn.activeElapsedNanos());

        clock.rewindMillis(20);
        assertEquals(70 * MILLIS, queue.snapshot(id).orElseThrow().activeElapsedNanos());
        clock.advanceMillis(30);
        assertEquals(80 * MILLIS, queue.snapshot(id).orElseThrow().activeElapsedNanos());

        clock.advanceNanos(SFMWorkspaceToastQueue.Presentation.DEFAULT_DURATION_NANOS
                - 80 * MILLIS - 1);
        assertTrue(queue.snapshot(id).isPresent());
        clock.advanceNanos(1);
        queue.tick();
        assertTrue(queue.snapshot(id).isEmpty());
    }

    @Test
    void hoverPinAndChoiceLeaseResumeThePreviouslyRemainingLifetime() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var id = queue.publish("failure", "A readable failure",
                SFMWorkspaceToastQueue.Presentation.actionableStatus(false));
        clock.advanceMillis(600);
        long beforePause = queue.snapshot(id).orElseThrow().remainingNanos();

        queue.setHovered(id);
        clock.advanceMillis(4_000);
        assertEquals(beforePause, queue.snapshot(id).orElseThrow().remainingNanos());
        assertEquals(1.0F, queue.snapshot(id).orElseThrow().opacity());

        queue.setHovered(null);
        clock.advanceMillis(100);
        long afterHover = queue.snapshot(id).orElseThrow().remainingNanos();
        assertEquals(beforePause - 100 * MILLIS, afterHover);

        assertEquals(SFMWorkspaceToastQueue.MutationResult.APPLIED, queue.pin(id));
        clock.advanceMillis(5_000);
        assertEquals(afterHover, queue.snapshot(id).orElseThrow().remainingNanos());
        assertEquals(SFMWorkspaceToastQueue.MutationResult.APPLIED, queue.resume(id));
        clock.advanceMillis(100);
        long afterPin = queue.snapshot(id).orElseThrow().remainingNanos();
        assertEquals(afterHover - 100 * MILLIS, afterPin);

        var lease = queue.acquireInteractionLease(id).orElseThrow();
        clock.advanceMillis(5_000);
        assertEquals(afterPin, queue.snapshot(id).orElseThrow().remainingNanos());
        lease.close();
        clock.advanceMillis(100);
        assertEquals(afterPin - 100 * MILLIS, queue.snapshot(id).orElseThrow().remainingNanos());
        assertFalse(queue.disposed(), "Closing an overlay lease must not dispose its workspace queue");
    }

    @Test
    void exactDismissAndWorkspaceDisposalCloseOwnedChoiceLeases() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var first = queue.publish("one", "first",
                SFMWorkspaceToastQueue.Presentation.actionableStatus(false));
        var second = queue.publish("two", "second",
                SFMWorkspaceToastQueue.Presentation.actionableStatus(false));
        AtomicInteger firstSurfaceCloses = new AtomicInteger();
        var firstLease = queue.acquireInteractionLease(first).orElseThrow();
        firstLease.onToastRemoved(firstSurfaceCloses::incrementAndGet);

        assertEquals(SFMWorkspaceToastQueue.MutationResult.APPLIED, queue.dismiss(first));
        assertEquals(1, firstSurfaceCloses.get());
        assertFalse(firstLease.active());
        assertTrue(queue.snapshot(second).isPresent());

        AtomicInteger secondSurfaceCloses = new AtomicInteger();
        var secondLease = queue.acquireInteractionLease(second).orElseThrow();
        secondLease.onToastRemoved(secondSurfaceCloses::incrementAndGet);
        queue.close();
        assertTrue(queue.disposed());
        assertEquals(1, secondSurfaceCloses.get());
        assertTrue(queue.snapshots().isEmpty());
        assertThrows(IllegalStateException.class, () -> queue.publish(
                "later", "not accepted", SFMWorkspaceToastQueue.Presentation.actionableStatus(false)));
    }

    @Test
    void scaleReplacementRetainsDurationFadeAutoTextAndBoundaryShake() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var first = queue.publish("scale", "gui scale auto (4)",
                SFMWorkspaceToastQueue.Presentation.workspaceStatus(false));
        assertEquals(SFMWorkspaceToastQueue.Presentation.DEFAULT_DURATION_NANOS,
                queue.snapshot(first).orElseThrow().durationNanos());
        assertEquals("gui scale auto (4)", queue.snapshot(first).orElseThrow().text());

        var repeatedBoundary = queue.publish("scale", "gui scale auto (4)",
                SFMWorkspaceToastQueue.Presentation.workspaceStatus(true));
        assertTrue(repeatedBoundary.value() > first.value());
        clock.advanceMillis(30);
        assertNotEquals(0, queue.snapshot(repeatedBoundary).orElseThrow().shakeOffset());
        clock.advanceNanos(SFMWorkspaceToastQueue.Presentation.DEFAULT_SHAKE_NANOS);
        assertEquals(0, queue.snapshot(repeatedBoundary).orElseThrow().shakeOffset());
    }

    @Test
    void rightClickChoicesAddressTheExactToastAndSwitchBetweenStopAndResume() {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        var id = queue.publish("failure", "failure",
                SFMWorkspaceToastQueue.Presentation.actionableStatus(false));

        assertEquals(List.of(
                        "sfm action invoke sfm:toast/copy " + id.value(),
                        "sfm action invoke sfm:toast/timer/stop " + id.value(),
                        "sfm action invoke sfm:toast/dismiss " + id.value()),
                SFMScreenMultiplexer.workspaceToastChoices(queue.snapshot(id).orElseThrow())
                        .stream().map(choice -> choice.command()).toList());

        queue.pin(id);
        assertEquals("sfm action invoke sfm:toast/timer/resume " + id.value(),
                SFMScreenMultiplexer.workspaceToastChoices(queue.snapshot(id).orElseThrow())
                        .get(1).command());
    }

    @Test
    void canonicalDismissActionRemovesOnlyItsExactLiveId() throws Exception {
        SFMScreenMultiplexer workspace = headlessWorkspace();
        var first = workspace.showWorkspaceToast("one", Component.literal("first"), false);
        var second = workspace.showWorkspaceToast("two", Component.literal("second"), false);
        ResourceLocation actionId = new ResourceLocation("sfm", "toast/dismiss");
        var tree = SFMClientActionDispatcherCompiler.compileCommandTree(List.of(Map.entry(
                actionId, new SFMToastAction(SFMToastAction.Operation.DISMISS))));
        SFMClientActionSource source = new SFMClientActionSource(
                new SFMClientActionContext(workspace, () -> true, null));

        assertEquals(1, tree.execute(
                "sfm action invoke sfm:toast/dismiss " + first.value(), source));
        assertTrue(workspace.workspaceToastSnapshot(first).isEmpty());
        assertTrue(workspace.workspaceToastSnapshot(second).isPresent());
        assertThrows(CommandSyntaxException.class, () -> tree.execute(
                "sfm action invoke sfm:toast/dismiss " + first.value(), source));
        assertTrue(workspace.workspaceToastSnapshot(second).isPresent());
    }

    @Test
    void pointerCopyDraftUsesTheCanonicalToastAction() {
        assertEquals(
                "sfm:toast/copy 7",
                SFMScreenMultiplexer.workspaceToastActionDraft(
                        new ResourceLocation("sfm", "toast/copy"),
                        new SFMWorkspaceToastQueue.ToastId(7)
                )
        );
    }

    @Test
    void successfulCopyPreservesSourceAndCoalescesOneConfirmationLane() throws Exception {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        SFMScreenMultiplexer workspace = headlessWorkspace(queue);
        var source = workspace.showWorkspaceToast(
                "failure", Component.literal("Exact failure bytes\nsecond line"), false);
        assertEquals(SFMWorkspaceToastQueue.MutationResult.APPLIED,
                workspace.stopWorkspaceToastTimer(source));
        var before = workspace.workspaceToastSnapshot(source).orElseThrow();
        AtomicReference<String> clipboard = new AtomicReference<>();

        assertTrue(workspace.copyWorkspaceToast(source, clipboard::set));
        assertEquals("Exact failure bytes\nsecond line", clipboard.get());
        var afterFirstCopy = workspace.workspaceToastSnapshot(source).orElseThrow();
        assertEquals(before.text(), afterFirstCopy.text());
        assertEquals(before.pinned(), afterFirstCopy.pinned());
        assertEquals(before.remainingNanos(), afterFirstCopy.remainingNanos());
        assertEquals(2, workspace.activeWorkspaceToastIds().size());
        var firstConfirmation = workspace.latestWorkspaceToast().orElseThrow();
        assertEquals("Copied notification " + source.value() + " to the clipboard",
                firstConfirmation.text());

        var unrelated = workspace.showWorkspaceToast(
                "later-unrelated", Component.literal("later unrelated message"), false);
        assertTrue(workspace.copyWorkspaceToast(source, clipboard::set));
        assertTrue(workspace.workspaceToastSnapshot(source).isPresent());
        assertTrue(workspace.workspaceToastSnapshot(firstConfirmation.id()).isEmpty());
        assertTrue(workspace.workspaceToastSnapshot(unrelated).isPresent());
        assertEquals(3, workspace.activeWorkspaceToastIds().size());
        assertEquals("Copied notification " + source.value() + " to the clipboard",
                workspace.latestWorkspaceToast().orElseThrow().text());
    }

    @Test
    void copyConfirmationPreservesAnOldestSourceWhenTheQueueIsFull() throws Exception {
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue();
        SFMScreenMultiplexer workspace = headlessWorkspace(queue);
        var source = workspace.showWorkspaceToast("source", Component.literal("oldest source"), false);
        for (int index = 1; index < SFMWorkspaceToastQueue.MAX_TOASTS; index++) {
            workspace.showWorkspaceToast(
                    "lane-" + index,
                    Component.literal("message " + index),
                    false
            );
        }
        assertEquals(SFMWorkspaceToastQueue.MAX_TOASTS, workspace.activeWorkspaceToastIds().size());

        assertTrue(workspace.copyWorkspaceToast(source, ignored -> { }));

        assertTrue(workspace.workspaceToastSnapshot(source).isPresent());
        assertEquals("oldest source", workspace.workspaceToastSnapshot(source).orElseThrow().text());
        assertEquals(SFMWorkspaceToastQueue.MAX_TOASTS, workspace.activeWorkspaceToastIds().size());
        assertEquals("Copied notification " + source.value() + " to the clipboard",
                workspace.latestWorkspaceToast().orElseThrow().text());
    }

    @Test
    void copyingAConfirmationCreatesAnotherBoundedLaneWithoutMutatingItsSource() throws Exception {
        MutableNanoClock clock = new MutableNanoClock();
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue(clock);
        SFMScreenMultiplexer workspace = headlessWorkspace(queue);
        var source = workspace.showWorkspaceToast("failure", Component.literal("failure"), false);
        AtomicReference<String> clipboard = new AtomicReference<>();
        assertTrue(workspace.copyWorkspaceToast(source, clipboard::set));
        var confirmation = workspace.latestWorkspaceToast().orElseThrow();
        var confirmationBefore = workspace.workspaceToastSnapshot(confirmation.id()).orElseThrow();

        assertTrue(workspace.copyWorkspaceToast(confirmation.id(), clipboard::set));
        assertEquals(confirmationBefore.text(), clipboard.get());
        assertEquals(confirmationBefore,
                workspace.workspaceToastSnapshot(confirmation.id()).orElseThrow());
        assertEquals(3, workspace.activeWorkspaceToastIds().size());
        assertEquals("Copied notification " + confirmation.id().value() + " to the clipboard",
                workspace.latestWorkspaceToast().orElseThrow().text());

        assertTrue(workspace.copyWorkspaceToast(source, clipboard::set));
        assertTrue(workspace.workspaceToastSnapshot(source).isPresent());
        assertTrue(workspace.workspaceToastSnapshot(confirmation.id()).isEmpty());
        assertEquals(3, workspace.activeWorkspaceToastIds().size());
    }

    @Test
    void staleCopyDoesNotWriteClipboardOrClaimSuccess() throws Exception {
        SFMWorkspaceToastQueue queue = new SFMWorkspaceToastQueue();
        SFMScreenMultiplexer workspace = headlessWorkspace(queue);
        AtomicInteger writes = new AtomicInteger();

        assertFalse(workspace.copyWorkspaceToast(
                new SFMWorkspaceToastQueue.ToastId(999),
                ignored -> writes.incrementAndGet()));
        assertEquals(0, writes.get());
        assertTrue(workspace.activeWorkspaceToastIds().isEmpty());
    }

    @Test
    void logicalLayoutStaysInsideResizedAndGuiScaledViewportsWithHalfOpenHits() {
        SFMWorkspaceToastLayout layout = new SFMWorkspaceToastLayout();
        var one = new SFMWorkspaceToastQueue.ToastId(1);
        var two = new SFMWorkspaceToastQueue.ToastId(2);
        List<SFMWorkspaceToastLayout.Bounds> large = layout.place(320, 180, List.of(
                new SFMWorkspaceToastLayout.Measure(one, 260, 28),
                new SFMWorkspaceToastLayout.Measure(two, 180, 40)));

        assertEquals(2, large.size());
        assertTrue(large.get(1).y() > large.get(0).y(), "Newest toast should be closest to the bottom edge");
        large.forEach(bounds -> {
            assertTrue(bounds.x() >= SFMWorkspaceToastLayout.VIEWPORT_INSET);
            assertTrue(bounds.x() + bounds.width() <= 320 - SFMWorkspaceToastLayout.VIEWPORT_INSET);
            assertTrue(bounds.y() >= SFMWorkspaceToastLayout.VIEWPORT_INSET);
            assertTrue(bounds.y() + bounds.height() <= 180 - SFMWorkspaceToastLayout.BOTTOM_INSET);
            assertTrue(bounds.contains(bounds.x(), bounds.y()));
            assertFalse(bounds.contains(bounds.x() + bounds.width(), bounds.y() + bounds.height() - 1));
        });

        List<SFMWorkspaceToastLayout.Bounds> scaledSmall = layout.place(96, 72, List.of(
                new SFMWorkspaceToastLayout.Measure(two, 300, 24)));
        assertEquals(92, scaledSmall.get(0).width());
        assertTrue(scaledSmall.get(0).x() >= 2);
    }

    private static final class MutableNanoClock implements LongSupplier {
        private long now;

        @Override
        public long getAsLong() {
            return now;
        }

        private void advanceMillis(long millis) {
            advanceNanos(millis * MILLIS);
        }

        private void rewindMillis(long millis) {
            now -= millis * MILLIS;
        }

        private void advanceNanos(long nanos) {
            now += nanos;
        }
    }

    private static SFMScreenMultiplexer headlessWorkspace() throws Exception {
        return headlessWorkspace(new SFMWorkspaceToastQueue());
    }

    private static SFMScreenMultiplexer headlessWorkspace(
            SFMWorkspaceToastQueue queue
    ) throws Exception {
        Field unsafeField = Unsafe.class.getDeclaredField("theUnsafe");
        unsafeField.setAccessible(true);
        Unsafe unsafe = (Unsafe) unsafeField.get(null);
        SFMScreenMultiplexer workspace =
                (SFMScreenMultiplexer) unsafe.allocateInstance(SFMScreenMultiplexer.class);
        Field queueField = SFMScreenMultiplexer.class.getDeclaredField("workspaceToasts");
        queueField.setAccessible(true);
        queueField.set(workspace, queue);
        return workspace;
    }
}
