// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import QtTest
import "../../apps/arinn-shell/ui" as Ui
import "../../apps/arinn-shell/ui/screens/downloads" as Downloads

TestCase {
    id: suite
    name: "Downloads"
    width: 1920
    height: 1080
    visible: true
    when: windowShown

    property var view
    Component {
        id: factory
        Downloads.DownloadsView {
            jobs: [
                {id: "active", title: "Feature", subtitle: "Part two", state: "downloading", progress: 0.82, statusText: "82%", availableActions: ["pause"], importState: "pending"},
                {id: "waiting", title: "Queued item", state: "queued", availableActions: ["start_now"], importState: "pending"},
                {id: "held", title: "Held item", state: "paused", progress: 0.4, availableActions: ["resume"], importState: "pending"},
                {id: "failed", title: "Failed item", state: "error", errorText: "Could not download", availableActions: ["retry"], importState: "pending"},
                {id: "ready", title: "Ready item", state: "completed", importState: "imported"},
                {id: "extra", title: "Extra file", state: "completed", importState: "unsupported"}
            ]
        }
    }
    SignalSpy { id: pauses; signalName: "pauseRequested" }
    SignalSpy { id: resumes; signalName: "resumeRequested" }
    SignalSpy { id: starts; signalName: "startNowRequested" }
    SignalSpy { id: retries; signalName: "retryRequested" }
    SignalSpy { id: watches; signalName: "watchRequested" }
    SignalSpy { id: refreshes; signalName: "refreshRequested" }
    SignalSpy { id: backs; signalName: "backRequested" }
    Component { id: spyFactory; SignalSpy {} }

    function sameColor(a, b) {
        const x = Qt.color(a), y = Qt.color(b);
        return Math.abs(x.r - y.r) < 0.01 && Math.abs(x.g - y.g) < 0.01
                && Math.abs(x.b - y.b) < 0.01 && Math.abs(x.a - y.a) < 0.01;
    }
    function child(name) {
        const item = findChild(view, name);
        verify(item !== null, name);
        return item;
    }
    function focused(name) { tryCompare(child(name), "activeFocus", true, 5000, name); }
    function insideView(item) {
        let cursor = item;
        while (cursor) {
            if (cursor === view) return true;
            cursor = cursor.parent;
        }
        return false;
    }
    function arm(target) {
        pauses.target = target; pauses.clear();
        resumes.target = target; resumes.clear();
        starts.target = target; starts.clear();
        retries.target = target; retries.clear();
        watches.target = target; watches.clear();
        refreshes.target = target; refreshes.clear();
        backs.target = target; backs.clear();
    }
    function createView(props) {
        mouseMove(suite, 10, 10);
        view = createTemporaryObject(factory, suite, props || {});
        verify(view);
        arm(view);
        mouseMove(view, 8, 8);
        // D-pad mode without the key cooldown (ADR-0095).
        Ui.InputMode.reset();
        // Creation/focus can precede the Column's layout polish. Pointer
        // coordinates must refer to the scene that has actually rendered.
        verify(waitForRendering(view));
    }
    function init() { createView(); }
    function cleanup() { arm(null); }

    function test_fixture_is_ready_for_pointer_input() {
        const first = child("job-active"), next = child("job-waiting");
        verify(next.y >= first.y + first.height,
               "fixture rows must be laid out before coordinate-based input");
    }

    function test_queue_rows_progress_and_actions() {
        focused("job-active");
        compare(child("downloadsTitle").text, "Downloads");
        compare(child("downloadsSummary").text, "1 downloading");
        compare(child("title-active").text, "Feature");
        compare(child("subtitle-active").text, "Part two");
        compare(child("status-active").text, "82%");
        verify(child("progress-active").visible);
        compare(child("progress-active").fraction, 0.82);
        verify(!child("artwork-active").artworkReady);
        tryCompare(child("action-active"), "visible", true);
        compare(child("action-active").text, "Pause");
        compare(child("status-waiting").text, "Queued");
        verify(!child("progress-waiting").visible);
        compare(child("action-waiting").text, "Start now");
        compare(child("status-held").text, "Paused · 40%");
        verify(child("progress-held").visible);
        compare(child("action-held").text, "Resume");
        compare(child("status-failed").text, "Could not download");
        compare(child("status-failed").color, Ui.Theme.error);
        compare(child("action-failed").text, "Retry");
        compare(child("status-ready").text, "Done · Added to the library");
        compare(child("status-ready").color, Ui.Theme.ember);
        compare(child("action-ready").text, "Watch");
        compare(child("status-extra").text, "Done");
        compare(child("action-extra").text, "");
        verify(!child("action-extra").visible);
        compare(view.toastMessage, "");
        verify(!child("completionToast").visible);
    }

    function test_intent_signals() {
        focused("job-active");
        keyClick(Qt.Key_Return);
        compare(pauses.count, 1);
        compare(pauses.signalArguments[0][0], "active");
        keyClick(Qt.Key_Down); focused("job-waiting");
        keyClick(Qt.Key_Return);
        compare(starts.count, 1);
        compare(starts.signalArguments[0][0], "waiting");
        keyClick(Qt.Key_Down); focused("job-held");
        keyClick(Qt.Key_Space);
        compare(resumes.count, 1);
        compare(resumes.signalArguments[0][0], "held");
        keyClick(Qt.Key_Down); focused("job-failed");
        keyClick(Qt.Key_Enter);
        compare(retries.count, 1);
        compare(retries.signalArguments[0][0], "failed");
        keyClick(Qt.Key_Down); focused("job-ready");
        tryCompare(child("action-ready"), "visible", true);
        // Visibility changes synchronously; its scene geometry is polished
        // and rendered later, before the synthetic click can hit the button.
        verify(waitForRendering(view));
        mouseClick(child("action-ready"), child("action-ready").width / 2, child("action-ready").height / 2);
        compare(watches.count, 1);
        compare(watches.signalArguments[0][0], "ready");
        keyClick(Qt.Key_Down); focused("job-extra");
        keyClick(Qt.Key_Return);
        compare(watches.count, 1);
        compare(pauses.count, 1);
    }

    function test_missing_action_is_not_invented() {
        view.jobs = [{id: "active", title: "Feature", state: "downloading", progress: 0.5, availableActions: []}];
        focused("job-active");
        compare(child("action-active").text, "");
        keyClick(Qt.Key_Return);
        compare(pauses.count, 0);
        compare(starts.count, 0);
    }

    function test_unknown_progress_and_checking() {
        view.jobs = [
            {id: "open", title: "Open size", state: "downloading", availableActions: ["pause"]},
            {id: "check", title: "Verify", state: "verifying", progress: 0.9},
            {id: "over", title: "Over", state: "paused", progress: 2, availableActions: ["resume"]}
        ];
        focused("job-open");
        compare(child("status-open").text, "Downloading");
        verify(!child("progress-open").visible);
        compare(child("status-check").text, "Checking…");
        verify(!child("progress-check").visible);
        verify(child("progress-over").visible);
        compare(child("progress-over").fraction, 1);
        compare(child("status-over").text, "Paused · 100%");
    }

    function test_back_requested_data() {
        return [
            {tag: "escape", key: Qt.Key_Escape, state: "populated"},
            {tag: "backspace", key: Qt.Key_Backspace, state: "populated"},
            {tag: "back", key: Qt.Key_Back, state: "populated"},
            {tag: "escape-error", key: Qt.Key_Escape, state: "error"},
            {tag: "backspace-unavailable", key: Qt.Key_Backspace, state: "unavailable"},
            {tag: "back-loading", key: Qt.Key_Back, state: "loading"},
            {tag: "escape-empty", key: Qt.Key_Escape, state: "empty"}
        ];
    }
    function test_back_requested(data) {
        view.viewState = data.state;
        if (data.state === "populated") focused("job-active");
        else if (data.state === "error" || data.state === "unavailable") focused("statusAction");
        else verify(insideView(view.Window.window.activeFocusItem));
        keyClick(data.key);
        compare(backs.count, 1);
        compare(pauses.count, 0);
        compare(refreshes.count, 0);
        compare(view.viewState, data.state);
        verify(insideView(view.Window.window.activeFocusItem));
        if (data.state === "populated") focused("job-active");
    }

    function test_dpad_stays_inside() {
        focused("job-active");
        keyClick(Qt.Key_Up); focused("job-active");
        keyClick(Qt.Key_Left); focused("job-active");
        keyClick(Qt.Key_Right); focused("job-active");
        keyClick(Qt.Key_Down); focused("job-waiting");
        keyClick(Qt.Key_Up); focused("job-active");
        for (let i = 0; i < 8; ++i) keyClick(Qt.Key_Down);
        focused("job-extra");
        keyClick(Qt.Key_Down); focused("job-extra");
        keyClick(Qt.Key_Tab); focused("job-active");
        keyClick(Qt.Key_Backtab); focused("job-extra");
        verify(insideView(view.Window.window.activeFocusItem));
        compare(view.pointerMode, false);
    }

    function test_repeat_hover_keeps_dpad_mode() {
        const row = child("job-active");
        mouseMove(row, 40, 30);
        tryCompare(view, "pointerMode", true);
        keyClick(Qt.Key_Down);
        compare(view.pointerMode, false);
    }

    function test_removal_and_reorder() {
        keyClick(Qt.Key_Down); keyClick(Qt.Key_Down); focused("job-held");
        view.jobs = [
            {id: "active", title: "Feature", state: "downloading", progress: 0.82, statusText: "82%", availableActions: ["pause"]},
            {id: "waiting", title: "Queued item", state: "queued", availableActions: ["start_now"]},
            {id: "failed", title: "Failed item", state: "error", availableActions: ["retry"]}
        ];
        focused("job-waiting");
        view.jobs = [
            {id: "failed", title: "Failed item", state: "error", availableActions: ["retry"]},
            {id: "waiting", title: "Queued item", state: "queued", availableActions: ["start_now"]}
        ];
        focused("job-waiting");
        keyClick(Qt.Key_Up); focused("job-failed");
    }

    function test_busy_and_disabled_do_not_activate() {
        view.jobs = [
            {id: "active", title: "Feature", state: "downloading", progress: 0.2, availableActions: ["pause"], busy: true},
            {id: "held", title: "Held item", state: "paused", progress: 0.4, availableActions: ["resume"], enabled: false}
        ];
        focused("job-active");
        keyClick(Qt.Key_Return);
        compare(pauses.count, 0);
        keyClick(Qt.Key_Down); focused("job-held");
        keyClick(Qt.Key_Return);
        compare(resumes.count, 0);
    }

    function test_completion_toast_only_after_import() {
        compare(view.toastMessage, "");
        view.jobs = [
            {id: "active", title: "Feature", subtitle: "Part two", state: "downloading", progress: 0.82, statusText: "82%", availableActions: ["pause"], importState: "pending"},
            {id: "waiting", title: "Queued item", state: "queued", availableActions: ["start_now"], importState: "pending"},
            {id: "held", title: "Held item", state: "paused", progress: 0.4, availableActions: ["resume"], importState: "pending"},
            {id: "failed", title: "Failed item", state: "error", errorText: "Could not download", availableActions: ["retry"], importState: "pending"},
            {id: "ready", title: "Ready item", state: "completed", importState: "pending"},
            {id: "extra", title: "Extra file", state: "completed", importState: "unsupported"}
        ];
        focused("job-active");
        compare(view.toastMessage, "");
        compare(child("action-ready").text, "");
        view.jobs = [
            {id: "active", title: "Feature", state: "downloading", progress: 1, availableActions: ["pause"], importState: "pending"},
            {id: "ready", title: "Ready item", state: "completed", importState: "imported"},
            {id: "extra", title: "Extra file", state: "completed", importState: "unsupported"}
        ];
        tryCompare(view, "toastMessage", "Ready item is ready to watch");
        verify(child("completionToast").visible);
        compare(child("completionToastText").text, "Ready item is ready to watch");
        focused("job-active");
        keyClick(Qt.Key_Down);
        focused("job-ready");
        compare(child("action-ready").text, "Watch");
        view.jobs = [{id: "extra", title: "Extra file", state: "completed", importState: "unsupported"}];
        focused("job-extra");
        compare(view.toastMessage, "Ready item is ready to watch");
        // The toast timer follows the animation clock, which can run past a
        // fixed 2700 ms wait when the process is busy.
        tryCompare(view, "toastMessage", "");
        tryCompare(child("completionToast"), "visible", false);
    }

    // Review of #310: notices that arrive together are shown one after another.
    function test_toasts_queue_instead_of_replacing() {
        view.showToast("First is ready to watch");
        view.showToast("Second is ready to watch");
        compare(view.toastMessage, "First is ready to watch");
        tryCompare(view, "toastMessage", "Second is ready to watch", view.toastDurationMs * 3);
        tryCompare(view, "toastMessage", "", view.toastDurationMs * 3);
    }

    // Review of #310: a notice raised while the screen is hidden waits for it.
    function test_hidden_view_keeps_toasts() {
        view.visible = false;
        view.showToast("Hidden is ready to watch");
        compare(view.toastMessage, "");
        wait(view.toastDurationMs + 200);
        view.visible = true;
        compare(view.toastMessage, "Hidden is ready to watch");
        // Leaving mid-notice keeps it for the next visit.
        view.visible = false;
        compare(view.toastMessage, "");
        view.visible = true;
        compare(view.toastMessage, "Hidden is ready to watch");
        tryCompare(view, "toastMessage", "", view.toastDurationMs * 3);
    }

    function test_non_media_completion_has_no_toast() {
        view.jobs = [{id: "extra", title: "Extra file", state: "downloading", progress: 0.2, availableActions: ["pause"], importState: "pending"}];
        focused("job-extra");
        view.jobs = [{id: "extra", title: "Extra file", state: "completed", importState: "unsupported"}];
        focused("job-extra");
        compare(view.toastMessage, "");
        compare(child("status-extra").text, "Done");
        compare(child("action-extra").text, "");
    }

    function test_states_data() {
        return [
            {tag: "empty", state: "empty", action: false},
            {tag: "loading", state: "loading", action: false},
            {tag: "error", state: "error", action: true},
            {tag: "unavailable", state: "unavailable", action: true}
        ];
    }
    function test_states(data) {
        view.viewState = data.state;
        if (data.state === "loading") {
            tryCompare(child("downloadsSkeletons"), "visible", true);
            verify(child("skeleton-0").visible);
            verify(child("skeleton-3").visible);
            verify(!child("downloadsStatus").visible);
            verify(!child("downloadsQueue").visible);
        } else {
            tryCompare(child("downloadsStatus"), "visible", true);
            verify(!child("downloadsSkeletons").visible);
            verify(!child("downloadsQueue").visible);
            const pane = child("downloadsStatus");
            verify(pane.title.length > 0);
            verify(!/transmission|peer|seed|ratio|tracker/i.test(pane.title + " " + pane.description + " " + pane.actionText));
            compare(child("statusAction").visible, data.action);
        }
        if (data.action) {
            focused("statusAction");
            keyClick(Qt.Key_Up); focused("statusAction");
            keyClick(Qt.Key_Down); focused("statusAction");
            keyClick(Qt.Key_Left); focused("statusAction");
            keyClick(Qt.Key_Right); focused("statusAction");
            keyClick(Qt.Key_Return);
            compare(refreshes.count, 1);
        } else {
            verify(insideView(view.Window.window.activeFocusItem));
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Tab);
            verify(insideView(view.Window.window.activeFocusItem));
        }
        view.viewState = "populated";
        focused("job-active");
    }

    // #360: the summary counts active downloads, says "N done" when every
    // row is finished, and is hidden otherwise.
    function test_summary_line_data() {
        return [
            {tag: "active", jobs: [
                {id: "a", title: "A", state: "downloading", progress: 0.2},
                {id: "b", title: "B", state: "downloading", progress: 0.4},
                {id: "c", title: "C", state: "completed", importState: "imported"}
            ], text: "2 downloading"},
            {tag: "all done", jobs: [
                {id: "a", title: "A", state: "completed", importState: "imported"},
                {id: "b", title: "B", state: "completed", importState: "unsupported"}
            ], text: "2 done"},
            {tag: "one done", jobs: [
                {id: "a", title: "A", state: "completed", importState: "imported"}
            ], text: "1 done"},
            {tag: "nothing active", jobs: [
                {id: "a", title: "A", state: "queued", availableActions: ["start_now"]},
                {id: "b", title: "B", state: "completed", importState: "imported"}
            ], text: ""},
            {tag: "paused and failed", jobs: [
                {id: "a", title: "A", state: "paused", progress: 0.5},
                {id: "b", title: "B", state: "error"}
            ], text: ""}
        ];
    }
    function test_summary_line(data) {
        view.jobs = data.jobs;
        focused("job-a");
        compare(view.summaryLine, data.text);
        compare(child("downloadsSummary").text, data.text);
        compare(child("downloadsSummary").visible, data.text.length > 0);
        verify(!/0 downloading/.test(child("downloadsSummary").text));
    }
    function test_empty_queue_keeps_the_empty_state() {
        view.jobs = [];
        view.viewState = "empty";
        tryCompare(child("downloadsStatus"), "visible", true);
        compare(child("downloadsStatus").title, "No downloads");
        verify(!child("downloadsSummary").visible);
        verify(!child("downloadsQueue").visible);
    }

    // grabImage() crops the window at the item's parent-relative x/y, so
    // grab the window and read the item's scene position instead.
    function pixelAt(pixels, item, x, y) {
        const at = item.mapToItem(suite, x, y);
        return {r: pixels.red(at.x, at.y), g: pixels.green(at.x, at.y), b: pixels.blue(at.x, at.y)};
    }
    // A 20×30 portrait: blue top and bottom thirds, a red middle (#360).
    readonly property string posterFixture: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABQAAAAeCAIAAACjcKk8AAAAJUlEQVR42mPQ0LhDNmIY1TwyNN+hQPeo5lHNg1nzaGEwqpkQAgBlZb8/WLTFKQAAAABJRU5ErkJggg=="
    function test_artwork_poster_and_placeholder() {
        view.jobs = [
            {id: "ready", title: "Ready item", state: "completed", importState: "imported", artwork: posterFixture},
            {id: "plain", title: "Queued item", state: "queued", availableActions: ["start_now"]}
        ];
        focused("job-ready");
        const poster = child("artwork-ready");
        compare(poster.width, 214);
        compare(poster.height, 120);
        tryCompare(poster, "artworkReady", true);
        const posterPlate = findChild(poster, "artworkPlate");
        verify(posterPlate);
        tryCompare(posterPlate, "showsArtwork", true);
        // Centre crop: a stretched poster would show its blue top third at
        // the top of the slot; the crop shows the red middle there.
        tryVerify(() => {
            const pixels = grabImage(suite);
            const top = pixelAt(pixels, poster, 107, 10), middle = pixelAt(pixels, poster, 107, 60);
            return top.r > 150 && top.b < 100 && middle.r > 150 && middle.b < 100;
        });

        const plain = child("artwork-plain");
        compare(plain.source, "");
        verify(!plain.artworkReady);
        const plainPlate = findChild(plain, "artworkPlate");
        verify(plainPlate);
        compare(plainPlate.showsArtwork, false);
        // #756 B12: a title card on Charcoal, not the prototype's stripes:
        // the title in the content face, and a plain, stripe-free ground.
        const card = findChild(plain, "titleCard");
        verify(card);
        verify(card.visible);
        compare(findChild(plain, "titleCardTitle").text, "Queued item");
        compare(findChild(plain, "titleCardTitle").font.family, Ui.Theme.contentFontFamily);
        tryVerify(() => {
            const pixels = grabImage(suite);
            const tones = {};
            for (let x = 30; x < 190; x += 7) {
                const p = pixelAt(pixels, plain, x, 12);
                if (Math.abs(p.r - p.g) > 6 || Math.abs(p.g - p.b) > 6 || p.r > 60) return false;
                tones[p.r] = true;
            }
            return Object.keys(tones).length === 1;
        });
        verify(!findChild(poster, "titleCard").visible);

        // Losing the artwork falls back to the plate.
        view.jobs = [{id: "ready", title: "Ready item", state: "completed", importState: "imported"}];
        tryCompare(child("artwork-ready"), "artworkReady", false);
        tryCompare(findChild(child("artwork-ready"), "artworkPlate"), "showsArtwork", false);
    }

    // #756 B12: every state has its icon; Ember marks only a finished
    // import (the progress bar is the other Ember mark).
    function test_state_icons_and_colours() {
        focused("job-active");
        const expect = {
            active: ["downloading", Ui.Theme.textSecondary],
            waiting: ["schedule", Ui.Theme.textHint],
            held: ["pause_circle", Ui.Theme.textHint],
            failed: ["error", Ui.Theme.error],
            ready: ["check_circle", Ui.Theme.ember],
            extra: ["check_circle", Ui.Theme.textSecondary]
        };
        for (const id in expect) {
            const icon = child("statusIcon-" + id);
            compare(icon.name, expect[id][0], id);
            verify(icon.visible, id);
            verify(sameColor(icon.color, expect[id][1]), id);
            verify(sameColor(child("status-" + id).color, expect[id][1]), id);
        }
    }
    // Handoff 12: Watch is the white primary pill; other actions are plates.
    function test_watch_is_the_white_primary_pill() {
        focused("job-active");
        verify(sameColor(child("action-active").background.color, Ui.Theme.plateAction));
        verify(sameColor(child("actionLabel-active").color, Ui.Theme.textPrimary));
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Down);
        focused("job-ready");
        const watch = child("action-ready");
        tryCompare(watch, "visible", true);
        compare(watch.text, "Watch");
        verify(sameColor(watch.background.color, Ui.Theme.textPrimary));
        verify(sameColor(child("actionLabel-ready").color, Ui.Theme.ink));
    }
    // Handoff 12: "1 downloading · 32 MB/s".
    function test_summary_carries_the_rate() {
        view.transferRate = "32 MB/s";
        compare(child("downloadsSummary").text, "1 downloading · 32 MB/s");
        view.jobs = [{id: "a", title: "A", state: "completed", importState: "imported"}];
        compare(view.summaryLine, "1 done");
    }
    // #756 A8: nothing lies left of a row, so Left asks for navigation and
    // focus stays on the row.
    function test_left_asks_for_navigation() {
        const navigation = createTemporaryObject(spyFactory, suite,
                {target: view, signalName: "navigationRequested"});
        focused("job-active");
        keyClick(Qt.Key_Left);
        compare(navigation.count, 1);
        verify(child("job-active").activeFocus);
        keyClick(Qt.Key_Right);
        compare(navigation.count, 1);
        verify(child("job-active").activeFocus);
    }

    function test_explicit_summary_and_status_copy() {
        view.summaryText = "2 downloading";
        view.viewState = "unavailable";
        view.statusTitle = "Offline";
        view.statusDescription = "Try again shortly.";
        tryCompare(child("downloadsStatus"), "visible", true);
        compare(child("downloadsStatus").title, "Offline");
        compare(child("downloadsStatus").description, "Try again shortly.");
        compare(child("downloadsSummary").text, "2 downloading");
    }

    // #396: pointer mode can turn on after the row under the pointer checked
    // its hover (the view's handler and the row's see the same move in either
    // order). The row must take focus then, without another hover event.
    function test_pointer_mode_turning_on_focuses_the_hovered_row() {
        focused("job-active");
        tryCompare(view, "hoverFocusEnabled", true);
        // D-pad cooldown: the move onto the row cannot enter pointer mode.
        Ui.InputMode.keyPressed();
        mouseMove(child("job-waiting"), 40, 40);
        // Hover delivery follows Qt's event/render loop. Establish the
        // precondition before switching modes instead of assuming 50 ms
        // was enough on a loaded offscreen CI runner.
        tryCompare(child("job-waiting"), "pointerHovered", true);
        // Let the row's deferred hover check run in D-pad mode first;
        // changing modes below must trigger a fresh focus check (#396).
        wait(0);
        compare(view.pointerMode, false);
        focused("job-active");
        // Pointer mode turns on while the pointer rests on the row.
        Ui.InputMode.reset();
        Ui.InputMode.pointerMoved();
        compare(view.pointerMode, true);
        focused("job-waiting");
    }
    function test_pointer_moves_focus_and_scroll_suppresses_hover() {
        focused("job-active");
        tryCompare(view, "hoverFocusEnabled", true);
        mouseMove(child("job-waiting"), 40, 40);
        tryCompare(view, "pointerMode", true);
        focused("job-waiting");
        const tall = [];
        for (let i = 0; i < 8; ++i)
            tall.push({id: "row" + i, title: "Row " + i, state: "queued", availableActions: ["start_now"]});
        view.jobs = tall;
        // Navigation uses row.y/contentHeight to scroll. Wait for the new
        // Column layout instead of relying on focus delivery to yield a frame.
        verify(waitForRendering(view));
        focused("job-row0");
        for (let i = 0; i < 7; ++i) keyClick(Qt.Key_Down);
        focused("job-row7");
        verify(child("downloadsQueue").contentY > 0);
        compare(view.hoverFocusEnabled, false);
        mouseMove(child("job-row0"), 30, 30);
        focused("job-row7");
        tryCompare(view, "hoverFocusEnabled", true);
        verify(insideView(view.Window.window.activeFocusItem));
    }

    function test_large_queue_updates_rows_by_id_only_while_visible() {
        const rows = [];
        for (let i = 0; i < 100; ++i)
            rows.push({id: "test" + i, state: "downloading", progress: 0.1, availableActions: ["pause"]});
        view.jobs = rows;
        tryVerify(() => findChild(view, "job-test0") !== null);
        verify(view.focusJob(99));
        const last = child("job-test99");
        rows[0] = Object.assign({}, rows[0], {progress: 0.7});
        view.jobs = rows.slice();
        wait(0);
        compare(child("job-test99"), last);
        verify(last.activeFocus);
        compare(findChild(view, "job-test50"), null);
        view.visible = false;
        view.jobs = [{id: "hidden", state: "queued"}].concat(rows);
        wait(0);
        compare(findChild(view, "job-hidden"), null);
        view.visible = true;
        tryVerify(() => findChild(view, "job-test99")?.activeFocus === true);
        keyClick(Qt.Key_Return);
        compare(pauses.signalArguments[0][0], "test99");
    }

    function test_hovering_removed_row_does_not_run_in_destroyed_context() {
        failOnWarning(/.*(TypeError|ReferenceError|delayed function evaluation).*/);
        const row = child("job-waiting");
        mouseMove(row, 40, 40);
        view.pointerMode = true;
        view.jobs = [view.jobs[0]];
        wait(0);
        focused("job-active");
    }
}
