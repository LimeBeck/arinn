// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import QtTest
import "../../apps/arinn-shell/ui/screens/browser" as Browser
import "../../apps/arinn-shell/ui" as Ui

TestCase {
    id: suite
    name: "BrowserTabs"
    width: 1920
    height: 1080
    visible: true
    when: windowShown

    property var view
    Component {
        id: factory
        Browser.BrowserView {
            tabs: [
                {id: "t1", windowId: "w1", title: "First", url: "loc-1", active: false, audible: false},
                {id: "t2", windowId: "w1", title: "Second", url: "loc-2", active: true, audible: true},
                {id: "t3", windowId: "w2", title: "Third", url: "loc-3", active: false, audible: false}
            ]
            shortcuts: [{id: "s1", title: "Known", url: "not-a-location"}]
        }
    }
    Component {
        id: focusedFactory
        Browser.BrowserView {
            windows: [
                {id: "w1", focused: false},
                {id: "w2", focused: true},
                {id: "w2", focused: true}
            ]
            tabs: [
                {id: "t1", windowId: "w1", title: "First", url: "loc-1", active: true, audible: false},
                {id: "t2", windowId: "w2", title: "Second", url: "loc-2", active: true, audible: false}
            ]
        }
    }
    SignalSpy { id: activates; signalName: "activateTab" }
    SignalSpy { id: closes; signalName: "closeTab" }
    SignalSpy { id: opens; signalName: "open" }
    SignalSpy { id: retries; signalName: "retryRequested" }
    SignalSpy { id: backs; signalName: "backRequested" }

    function child(name) {
        const item = findChild(view, name);
        verify(item !== null, name);
        return item;
    }
    function focused(name) {
        tryCompare(child(name), "activeFocus", true, 5000, name);
    }
    function focusInside() {
        tryVerify(() => {
            let item = suite.Window.activeFocusItem;
            while (item && item !== view)
                item = item.parent;
            return item === view;
        }, 5000);
    }
    function bind(next) {
        view = next;
        verify(view);
        activates.target = view; activates.clear();
        closes.target = view; closes.clear();
        opens.target = view; opens.clear();
        retries.target = view; retries.clear();
        backs.target = view; backs.clear();
    }
    function createView() {
        mouseMove(suite, 10, 10);
        bind(createTemporaryObject(factory, suite));
    }
    function init() { createView(); }
    function cleanup() {
        activates.target = null;
        closes.target = null;
        opens.target = null;
        retries.target = null;
        backs.target = null;
    }

    function test_clock_text_overrides_live_clock() {
        const clock = child("browserClock");
        compare(clock.text, view.liveClock);
        view.clockText = "22:57";
        compare(clock.text, "22:57");
        view.clockText = "";
        compare(clock.text, view.liveClock);
    }
    function test_row_uses_shared_activation_and_state_guards() {
        const row = child("row-t2");
        focused("row-t2");
        row.busy = true;
        keyClick(Qt.Key_Return);
        compare(activates.count, 0);
        row.busy = false;
        keyPress(Qt.Key_Return);
        compare(activates.count, 0);
        keyRelease(Qt.Key_Return);
        compare(activates.count, 1);
        keyRelease(Qt.Key_Return);
        compare(activates.count, 1);
        keyClick(Qt.Key_Space);
        compare(activates.count, 2);
        row.enabled = false;
        mouseClick(row, 100, 50);
        compare(activates.count, 2);
    }
    function test_focus_move_stays_inside() {
        focused("row-t2");
        compare(view.focusedWindowId, "w1");
        compare(view.activeTabId, "t2");
        compare(view.orderedTabs[0].id, "t2");
        compare(view.orderedTabs[1].id, "t1");
        compare(view.orderedTabs[2].id, "t3");
        compare(child("screenTitle").text, "Open services");
        compare(child("serviceCount").text, "3");
        verify(child("onscreen-t2").visible);
        verify(!child("onscreen-t1").visible);
        verify(child("sound-t2").visible);
        verify(!child("sound-t1").visible);
        verify(findChild(view, "shortcut-s1") === null);
        verify(findChild(view, "window-w1") === null);
        keyClick(Qt.Key_Left);
        focused("row-t2");
        keyClick(Qt.Key_Right);
        focused("bookmark-t2");
        keyClick(Qt.Key_Right);
        focused("close-t2");
        keyClick(Qt.Key_Right);
        focused("close-t2");
        keyClick(Qt.Key_Left);
        focused("bookmark-t2");
        keyClick(Qt.Key_Left);
        focused("row-t2");
        keyClick(Qt.Key_Down);
        focused("row-t1");
        keyClick(Qt.Key_Down);
        focused("row-t3");
        keyClick(Qt.Key_Down);
        focused("row-t3");
        keyClick(Qt.Key_Right);
        focused("bookmark-t3");
        keyClick(Qt.Key_Up);
        focused("bookmark-t1");
        keyClick(Qt.Key_Tab);
        focused("close-t1");
        keyClick(Qt.Key_Backtab);
        focused("bookmark-t1");
        for (let i = 0; i < 6; ++i) {
            keyClick(Qt.Key_Up);
            keyClick(Qt.Key_Left);
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Right);
        }
        focusInside();
    }

    function test_back_requested() {
        focused("row-t2");
        keyClick(Qt.Key_Escape);
        compare(backs.count, 1);
        focused("row-t2");
        keyClick(Qt.Key_Backspace);
        compare(backs.count, 2);
        focused("row-t2");
        keyClick(Qt.Key_Back);
        compare(backs.count, 3);
        focused("row-t2");
        focusInside();
    }

    function test_right_hint_describes_close_action() {
        const hint = child("browserCloseHint");
        verify(hint.visible);
        // #756 C32: → reaches Save first, then Close.
        compare(hint.text, "Save or close");
        focused("row-t2");
        keyClick(Qt.Key_Right);
        focused("bookmark-t2");
        keyClick(Qt.Key_Right);
        focused("close-t2");
        keyClick(Qt.Key_Return);
        compare(closes.count, 1);
    }

    function test_activate_and_close() {
        focused("row-t2");
        keyClick(Qt.Key_Return);
        compare(activates.count, 1);
        compare(activates.signalArguments[0][0], "t2");
        keyClick(Qt.Key_Right);
        focused("bookmark-t2");
        keyClick(Qt.Key_Right);
        focused("close-t2");
        keyClick(Qt.Key_Return);
        compare(closes.count, 1);
        compare(closes.signalArguments[0][0], "t2");
        focused("row-t1");
        tryCompare(child("closing-t2"), "visible", true);
        tryCompare(child("entry-t2"), "opacity", 0.5, 1000);
        keyClick(Qt.Key_Down);
        focused("row-t3");
        keyClick(Qt.Key_Right);
        focused("bookmark-t3");
        keyClick(Qt.Key_Right);
        focused("close-t3");
        keyClick(Qt.Key_Return);
        compare(closes.count, 2);
        compare(closes.signalArguments[1][0], "t3");
        focusInside();
    }

    function test_known_shortcut_signal() {
        verify(findChild(view, "shortcut-s1") === null);
        view.requestOpen("s1");
        compare(opens.count, 1);
        compare(opens.signalArguments[0][0], "s1");
        compare(opens.signalArguments[0].length, 1);
        view.requestOpen("missing");
        compare(opens.count, 1);
    }

    function test_one_active_tab() {
        compare(view.activeTabId, "t2");
        view.tabs = [
            {id: "a", windowId: "w", title: "Alpha", url: "loc-a", active: true, audible: false},
            {id: "b", windowId: "w", title: "Beta", url: "loc-b", active: true, audible: true}
        ];
        compare(view.activeTabId, "a");
        focused("row-a");
        verify(child("onscreen-a").visible);
        verify(!child("onscreen-b").visible);
        verify(child("sound-b").visible);
        verify(!child("sound-a").visible);
    }

    function test_one_focused_window() {
        view.destroy();
        bind(createTemporaryObject(focusedFactory, suite));
        compare(view.focusedWindowId, "w2");
        compare(view.windowIds.length, 2);
        compare(view.activeTabId, "t2");
        compare(view.orderedTabs[0].id, "t2");
        focused("row-t2");
        verify(child("onscreen-t2").visible);
        keyClick(Qt.Key_Down);
        focused("row-t1");
        compare(view.focusedWindowId, "w2");
        compare(view.activeTabId, "t2");
        verify(child("onscreen-t2").visible);
        verify(!child("onscreen-t1").visible);
    }

    function test_titles_and_letter() {
        view.tabs = [
            {id: "long", windowId: "w", title: "A very long service title that should stay on one line until it is focused and then may use a second line", url: "https://hd.videos.example/film/1", active: false, audible: false},
            {id: "blank", windowId: "w", title: "", url: "https://www.example.test/a/b", active: true, audible: false}
        ];
        focused("row-blank");
        compare(child("title-blank").text, "www.example.test");
        compare(child("sub-blank").text, "https://www.example.test/a/b");
        compare(child("letter-blank").text, "E");
        compare(child("title-long").maximumLineCount, 1);
        keyClick(Qt.Key_Down);
        focused("row-long");
        compare(child("title-long").maximumLineCount, 2);
        compare(child("sub-long").text, "hd.videos.example");
        compare(child("letter-long").text, "V");
    }

    function test_rows_and_header_follow_the_handoff() {
        // #565, handoff os-1-list / OS-8.
        focused("row-t2");
        // "On screen" and "Sound" follow the domain, not the row's right edge.
        const sub = child("sub-t2");
        compare(sub.width, sub.implicitWidth);
        const onScreen = child("onscreen-t2");
        compare(Math.round(onScreen.mapToItem(sub.parent, 0, 0).x), Math.round(sub.x + sub.width + 24));
        const sound = child("sound-t2");
        verify(sound.mapToItem(sub.parent, 0, 0).x > onScreen.mapToItem(sub.parent, 0, 0).x + onScreen.width);
        verify(sound.mapToItem(sub.parent, 0, 0).x + sound.width < sub.parent.width / 2);
        // #640: the Sound mark is the ember volume_up speaker of OS-1.
        const soundIcon = child("soundIcon-t2");
        compare(soundIcon.name, "volume_up");
        compare(soundIcon.color, Ui.Theme.ember);
        verify(soundIcon.visible && soundIcon.width >= 24);
        // The speaker body is painted: a filled pixel at (8, 14) of 28.
        tryVerify(() => grabImage(soundIcon).pixel(8, 14).a > 0.5);
        // The close button draws the thin 40 px close icon, not a text glyph.
        const closeIcon = child("closeIcon-t2");
        compare(closeIcon.name, "close");
        compare(closeIcon.width, 40);
        verify(closeIcon.visible);
        // "Site or search": an add icon before the label, the pill ending at x1800.
        const browse = child("browserBrowse");
        compare(browse.x + browse.width, 1800);
        compare(browse.height, 80);
        const icon = child("browserBrowseIcon");
        compare(icon.name, "add");
        verify(icon.x + icon.width < child("browserBrowseLabel").x);
        compare(child("browserBrowseLabel").text, "Site or search");
    }

    // #639: the first row starts at y 212 (handoff OS-1/OS-2), and its
    // focus scale and close plate stay inside the list's clip.
    function test_first_row_is_not_clipped() {
        const list = child("serviceList");
        const clipTop = list.mapToItem(suite, 0, 0).y;
        const firstId = view.orderedTabs[0].id;
        const top = item => item.mapToItem(suite, 0, 0).y;
        const plate = child("row-" + firstId);
        focused("row-" + firstId);
        tryVerify(() => Math.abs(plate.scale - 1.02) < 0.001);
        // Unscaled, the row starts at 212.
        tryVerify(() => Math.round(top(child("entry-" + firstId))) === 212, 5000,
                  "first row starts at y 212");
        // mapToItem includes the scale, so this is the drawn top edge.
        verify(top(plate) >= clipTop, "focused row top " + top(plate) + " is above the clip at " + clipTop);
        const close = child("close-" + firstId);
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Right);
        focused("close-" + firstId);
        tryVerify(() => Math.abs(close.scale - 1.06) < 0.001);
        verify(top(close) >= clipTop, "focused close top " + top(close) + " is above the clip at " + clipTop);
    }

    // #639: scrolling down and back keeps the top margin.
    function test_first_row_margin_after_scrolling_back() {
        const list = child("serviceList");
        const top = item => item.mapToItem(suite, 0, 0).y;
        const tabs = [];
        for (let i = 0; i < 12; ++i)
            tabs.push({id: "n" + i, windowId: "w", title: "Service " + i, url: "svc" + i + ".example/a", active: i === 0, audible: false});
        view.tabs = tabs;
        focused("row-n0");
        for (let i = 0; i < 8; ++i)
            view.move(Qt.Key_Down, false);
        focused("row-n8");
        tryVerify(() => list.contentY > 0);
        for (let i = 0; i < 8; ++i)
            view.move(Qt.Key_Up, false);
        focused("row-n0");
        tryVerify(() => Math.round(top(child("entry-n0"))) === 212, 5000,
                  "first row starts at y 212 after scrolling back");
    }

    function test_scroll_position_and_hold() {
        const tabs = [];
        for (let i = 0; i < 12; ++i)
            tabs.push({id: "n" + i, windowId: "w", title: "Service " + i, url: "svc" + i + ".example/a", active: i === 0, audible: false});
        view.tabs = tabs;
        focused("row-n0");
        compare(child("serviceCount").text, "12");
        tryCompare(child("listPosition"), "visible", true);
        compare(child("listPosition").text, "1 of 12");
        view.move(Qt.Key_Down, false);
        focused("row-n1");
        compare(child("listPosition").text, "2 of 12");
        for (let i = 0; i < 4; ++i)
            view.move(Qt.Key_Down, true);
        focused("row-n6");
        compare(child("listPosition").text, "7 of 12");
        focusInside();
    }

    // #200: snapshot updates change rows in place. Delegates and focus
    // survive, so many tabs with frequent title changes do not freeze the
    // screen by rebuilding every row.
    function test_update_keeps_the_row_and_its_focus() {
        focused("row-t2");
        const entry = child("entry-t2");
        const row = child("row-t2");
        view.tabs = [
            {id: "t1", windowId: "w1", title: "First", url: "loc-1", active: false, audible: false},
            {id: "t2", windowId: "w1", title: "Renamed", url: "loc-2", active: true, audible: false},
            {id: "t3", windowId: "w2", title: "Third", url: "loc-3", active: false, audible: false}
        ];
        verify(child("entry-t2") === entry, "the delegate was recreated");
        compare(child("title-t2").text, "Renamed");
        verify(!child("sound-t2").visible);
        verify(row.activeFocus);
    }

    function test_many_tabs_with_frequent_updates() {
        const make = round => {
            const tabs = [];
            for (let i = 0; i < 72; ++i)
                tabs.push({id: "n" + i, windowId: "w", title: "Service " + i + " (" + round + ")", url: "svc" + i + ".example/a", active: i === 0, audible: round % 2 === 1 && i === 40});
            return tabs;
        };
        view.tabs = make(0);
        focused("row-n0");
        for (let i = 0; i < 40; ++i)
            view.move(Qt.Key_Down, false);
        focused("row-n40");
        const entry = child("entry-n40");
        const row = child("row-n40");
        for (let round = 1; round <= 20; ++round) {
            view.tabs = make(round);
            verify(child("entry-n40") === entry, "round " + round);
            verify(row.activeFocus, "round " + round);
        }
        compare(child("title-n40").text, "Service 40 (20)");
        compare(child("listPosition").text, "41 of 72");
    }

    function test_reorder_moves_rows() {
        focused("row-t2");
        const first = child("entry-t1");
        const third = child("entry-t3");
        view.windows = [{id: "w1", focused: false}, {id: "w2", focused: true}];
        view.tabs = [
            {id: "t1", windowId: "w1", title: "First", url: "loc-1", active: false, audible: false},
            {id: "t2", windowId: "w1", title: "Second", url: "loc-2", active: true, audible: true},
            {id: "t3", windowId: "w2", title: "Third", url: "loc-3", active: true, audible: false}
        ];
        compare(view.orderedTabs[0].id, "t3");
        verify(child("entry-t1") === first);
        verify(child("entry-t3") === third);
    }

    function test_empty() {
        view.browserState = "empty";
        const pane = child("browserStatus");
        tryCompare(pane, "visible", true);
        compare(pane.kind, "empty");
        compare(pane.title, "No open services");
        compare(child("statusActionLabel").text, "Go to Home");
        compare(pane.description, "Services you open from Home will appear here.");
        verify(findChild(view, "row-t2") === null);
        focused("statusAction");
        compare(child("statusAction").width > 0, true);
        keyClick(Qt.Key_Return);
        compare(backs.count, 1);
        compare(retries.count, 0);
        keyClick(Qt.Key_Left);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Down);
        focused("statusAction");
        verify(findChild(view, "shortcut-s1") === null);
        focusInside();
    }

    function test_disconnected_is_normal_empty_without_save() {
        view.browserState = "disconnected";
        const pane = child("browserStatus");
        tryCompare(pane, "visible", true);
        compare(pane.kind, "empty");
        compare(pane.title, "No open services");
        compare(pane.description, "Services you open from Home will appear here.");
        compare(view.saveEnabled, false);
        verify(findChild(view, "row-t2") === null);
        focused("statusAction");
        keyClick(Qt.Key_Return);
        compare(backs.count, 1);
        compare(retries.count, 0);
        view.browserState = "populated";
        tryCompare(child("row-t2"), "visible", true);
        compare(view.saveEnabled, true);
    }

    function test_unavailable() {
        view.browserState = "unavailable";
        const pane = child("browserStatus");
        tryCompare(pane, "visible", true);
        compare(pane.kind, "unavailable");
        compare(pane.title, "Browser unavailable");
        compare(pane.description, "Online services cannot be opened right now. Library, downloads and games still work.");
        verify(findChild(view, "row-t2") === null);
        focused("statusAction");
        keyClick(Qt.Key_Return);
        compare(retries.count, 1);
        keyClick(Qt.Key_Left);
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Up);
        focused("browserBrowse");
        keyClick(Qt.Key_Down);
        focused("statusAction");
        focusInside();
    }

    function test_loading_and_error() {
        view.browserState = "loading";
        const pane = child("browserStatus");
        tryCompare(pane, "kind", "loading");
        compare(pane.title, "Loading tabs");
        compare(findChild(pane, "statusAction").visible, false);
        verify(findChild(view, "row-t2") === null);
        focusInside();
        view.browserState = "error";
        tryCompare(pane, "kind", "error");
        compare(pane.title, "Tabs unavailable");
        compare(pane.description, "The tab list could not be loaded.");
        focused("statusAction");
        keyClick(Qt.Key_Return);
        compare(retries.count, 1);
        focusInside();
    }

    function test_model_letter_and_icon() {
        view.tabs = [{
            id: "matched", windowId: "w", title: "Matched",
            url: "https://www.example.test/a", active: true, audible: false,
            letter: "Z", icon: "packaged:mark"
        }];
        focused("row-matched");
        compare(child("letter-matched").text, "Z");
        compare(child("chip-matched").iconSource, "packaged:mark");
        compare(child("letter-matched").visible, true);
    }

    function test_literal_site_title() {
        const title = "Learn <b> and <i> tags"
        view.tabs = [{id:"t1", windowId:"w1", title:title, url:"loc-1", active:true}]
        tryCompare(child("title-t1"), "text", title)
        compare(child("title-t1").textFormat, Text.PlainText)
    }
}
