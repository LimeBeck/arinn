// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import QtTest
import "../../apps/arinn-shell/ui" as Ui

TestCase {
    id: suite
    name: "HomeNavigation"
    width: 1920; height: 1080
    visible: true
    when: windowShown
    property var home
    Component {
        id: factory
        Ui.HomeView {
            continueEntries: [
                {id: "a", title: "Activity", subtitle: "Return", running: true},
                {id: "b", title: "Second"}, {id: "c", title: "Third"},
                {id: "d", title: "Fourth"}, {id: "e", title: "Fifth"}
            ]
            favoriteEntries: [{id: "f", title: "Favorite", monogram: "F"}, {id: "g", title: "Another", monogram: "A"}]
            newEntries: [{id: "n", title: "New"}]
        }
    }
    SignalSpy { id: returns; signalName: "returnRequested" }
    SignalSpy { id: libraryEntries; signalName: "libraryEntryRequested" }
    SignalSpy { id: libraryResumes; signalName: "libraryResumeRequested" }
    SignalSpy { id: entries; signalName: "entryRequested" }
    SignalSpy { id: retry; signalName: "retryRequested" }
    SignalSpy { id: closes; signalName: "closeShellRequested" }
    SignalSpy { id: services; signalName: "openServicesRequested" }
    SignalSpy { id: serviceCard; signalName: "serviceRequested" }
    function child(name) { const item = findChild(home, name); verify(item !== null, name); return item; }
    function focused(name) { tryCompare(child(name), "activeFocus", true, 5000, name); }
    function createHome() {
        // Qt Quick Test retains the pointer between fixtures. Park it outside
        // controls before creating Home so a queued hover cannot steal focus.
        mouseMove(suite, 10, 10);
        // The input mode is shell-wide; start in D-pad mode without the key
        // cooldown (ADR-0095).
        Ui.InputMode.reset();
        home = createTemporaryObject(factory, suite);
        verify(home);
        closes.target = home; closes.clear();
        returns.target = home; returns.clear();
        entries.target = home; entries.clear();
        retry.target = home; retry.clear();
        services.target = home; services.clear();
        serviceCard.target = home; serviceCard.clear();
        focused("entry-a");
    }
    SignalSpy { id: pins; signalName: "favoriteRequested" }
    function test_saved_favorite_actions_and_focus_removal() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "f", title: "Favorite", pinned: true, providerId: "fixture"},
                                {id: "g", title: "Another", pinned: true, providerId: "fixture"}];
        pins.target = home; pins.clear();
        const tile = child("entry-f");
        tile.forceActiveFocus(); focused("entry-f");
        keyPress(Qt.Key_Return); wait(750); keyRelease(Qt.Key_Return);
        tryCompare(home,"tileActionsOpen",true);
        focused("favoriteAction");
        compare(entries.count,0); // Holding Select must not launch.
        keyClick(Qt.Key_Return);
        compare(pins.count,1); compare(pins.signalArguments[0][0],"f"); compare(pins.signalArguments[0][1],false);
        home.favoriteEntries = [{id: "g", title: "Another", pinned: true, providerId: "fixture"}];
        tryCompare(home,"tileActionsOpen",false);
        tryCompare(child("entry-g"),"activeFocus",true);
        pins.target = null;
    }
    function test_unavailable_favorite_can_be_removed() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "missing", title: "Unavailable favorite", pinned: true,
                                providerId: "fixture", launchable: false, unavailable: true}];
        child("entry-missing").forceActiveFocus(); focused("entry-missing");
        compare(child("favoritesHint").text, "OK — actions");
        keyClick(Qt.Key_Return);
        tryCompare(home,"tileActionsOpen",true); focused("favoriteAction");
        compare(entries.count,0);
        keyClick(Qt.Key_Escape); tryCompare(home,"tileActionsOpen",false);
        focused("entry-missing");
    }
    SignalSpy { id: closes2; signalName: "closeRequested" }
    // #759, CL-1/CL-2: the right sheet; Close hands over to the shell's
    // confirmation (CloseFlow) and the sheet gives back the tile's focus.
    function test_tile_sheet_close_hands_over_to_the_close_flow() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "f", title: "Favorite", pinned: true, providerId: "fixture",
                                 running: true, runningId: "running"}];
        closes2.target = home; closes2.clear();
        child("entry-f").forceActiveFocus(); focused("entry-f");
        home.openTileActions("f"); focused("favoriteAction");
        const sheet = child("tileActionSheet");
        compare(sheet.width, 720);
        compare(sheet.x, home.width - 720);
        compare(child("tileActionsTitle").text, "Favorite");
        compare(child("tileActionsStatus").text, "Running now");
        verify(child("tileActionsRunningDot").visible);
        compare(child("tileActionsEyebrow").text, home.favoritesTitle);
        verify(child("closeAppAction").visible);
        compare(child("closeAppActionDescription").text, "Arinn will ask Favorite to close");
        keyClick(Qt.Key_Down); focused("closeAppAction");
        keyClick(Qt.Key_Up); focused("favoriteAction");
        keyClick(Qt.Key_Down); focused("closeAppAction");
        keyClick(Qt.Key_Return);
        compare(closes2.count, 1); compare(closes2.signalArguments[0][0], "running");
        tryCompare(home, "tileActionsOpen", false);
        focused("entry-f");
        // Back returns to the tile; a web shortcut gets no Close.
        home.favoriteEntries = [{id: "w", title: "Site", pinned: true, providerId: "fixture",
                                 webShortcut: true, running: true, runningId: "tab"}];
        child("entry-w").forceActiveFocus(); focused("entry-w");
        home.openTileActions("w"); focused("favoriteAction");
        verify(!child("closeAppAction").visible);
        compare(child("tileActionsStatus").text, "Running now");
        keyClick(Qt.Key_Back);
        tryCompare(home, "tileActionsOpen", false);
        focused("entry-w");
        closes2.target = null;
    }
    // #756 A4, spec §6.2: a long Menu opens the sheet; a short Menu
    // still toggles navigation.
    function test_long_menu_opens_the_tile_sheet_and_o_does_not() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "f", title: "Favorite", pinned: true, providerId: "fixture"}];
        child("entry-f").forceActiveFocus(); focused("entry-f");
        keyPress(Qt.Key_Menu); wait(750); keyRelease(Qt.Key_Menu);
        tryCompare(home, "tileActionsOpen", true);
        verify(!home.navOpen);
        focused("favoriteAction");
        keyClick(Qt.Key_Back); tryCompare(home, "tileActionsOpen", false);
        focused("entry-f");
        // Review of #777: a plain letter is not a product key (spec §6.2).
        keyClick(Qt.Key_O);
        wait(50);
        verify(!home.tileActionsOpen);
        focused("entry-f");
        const hint = child("favoritesHint");
        verify(hint.visible);
        compare(hint.text, "OK — open · Hold OK for actions");
        verify(hint.font.pixelSize >= 26);
        const label = child("favoritesLabel");
        verify(hint.x > label.x + label.contentWidth);
        verify(hint.mapToItem(home, 0, hint.height).y < child("entry-f").mapToItem(home, 0, 0).y);
        verify(hint.mapToItem(home, 0, hint.height).y < child("newLabel").mapToItem(home, 0, 0).y);
        keyClick(Qt.Key_Menu);
        tryCompare(home, "navOpen", true);
        verify(!hint.visible);
        verify(!home.tileActionsOpen);
        keyClick(Qt.Key_Escape); tryCompare(home, "navOpen", false);
        focused("entry-f");
    }
    function test_shortcut_hint_only_advertises_available_actions() {
        home.shortcutManagement = true;
        home.applicationEntries = [{id: "site", title: "Site", group: "online", webShortcut: true, providerId: "fixture"}];
        home.selectSection(3);
        focused("entry-site");
        const hint = child("group-onlineHint");
        compare(hint.text, "Menu — edit shortcut");
        home.actionsEnabled = true;
        compare(hint.text, "Hold OK for actions · Menu — edit shortcut");
        home.shortcutManagement = false;
        compare(hint.text, "OK — open · Hold OK for actions");
        home.actionsEnabled = false;
        verify(!hint.visible);
    }

    // CL-3a: Close beside an application's Continue card, 16 px from it;
    // → reaches it, the next → the first media card.
    function test_continue_close_button_beside_the_application_card() {
        home.returnActivityId = "a";
        home.activityWindowId = "window-a";
        home.activityTerminable = true;
        home.activityWindowTitle = "Activity";
        closes2.target = home; closes2.clear();
        focused("entry-a");
        const close = child("entry-close:window-a");
        compare(close.width, 128);
        compare(close.height, 225);
        const card = child("entry-a");
        // Slot geometry, unaffected by the focused card's scale; the row
        // lays a new slot out on its next polish.
        const slotOf = item => item.parent.parent.parent;
        tryVerify(() => {
            const closeLeft = slotOf(close).x + close.mapToItem(slotOf(close), 0, 0).x;
            return Math.abs(closeLeft - (slotOf(card).x + 400) - 16) < 1;
        }, 2000, "Close sits 16 px right of the card");
        keyClick(Qt.Key_Right); focused("entry-close:window-a");
        compare(child("heroMeta").text, "Close Activity");
        keyClick(Qt.Key_Return);
        compare(closes2.count, 1); compare(closes2.signalArguments[0][0], "window-a");
        keyClick(Qt.Key_Right); focused("entry-b");
        // A web-service card has none.
        home.returnIsWebService = true;
        tryVerify(() => findChild(home, "entry-close:window-a") === null);
        closes2.target = null;
    }
    function test_favorite_read_failure_preserves_visible_action_focus() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "f", title: "Favorite", pinned: true, providerId: "fixture"}];
        home.openTileActions("f"); focused("favoriteAction");
        home.favoriteError = "Favorites unavailable. Refresh the list before editing.";
        home.actionsEnabled = false;
        focused("favoriteRefresh");
        verify(child("favoriteRefresh").visible && child("favoriteRefresh").enabled);
        home.actionsEnabled = true; home.favoriteError = "";
        focused("favoriteAction");
        keyClick(Qt.Key_Back); tryCompare(home,"tileActionsOpen",false);
    }
    function init() { createHome(); }
    function test_persisted_resume_and_new_card_have_distinct_actions() {
        libraryResumes.target = home; libraryResumes.clear();
        libraryEntries.target = home; libraryEntries.clear();
        home.continueEntries = [{id: "resume:film", title: "Film", kind: "media", resumeContentId: "film", progress: 0.5}];
        home.newEntries = [{id: "film", title: "Film"}];
        home.activate("resume:film");
        compare(libraryResumes.count, 1);
        compare(libraryResumes.signalArguments[0][0], "film");
        compare(libraryEntries.count, 0);
        home.activate("film");
        compare(libraryEntries.count, 1);
        compare(libraryResumes.count, 1);
        libraryResumes.target = null;
    }
    function cleanup() {
        closes.target = null;
        returns.target = null; entries.target = null; retry.target = null;
        services.target = null; serviceCard.target = null;
    }

    function test_close_shell_action_data() {
        return [{tag: "keyboard", pointer: false}, {tag: "pointer", pointer: true}];
    }
    function test_close_shell_action(data) {
        // The exit is local even when the daemon cannot supply Home content.
        home.homeState = "unavailable";
        home.returnActivityId = "a";
        home.currentServiceTitle = "Synthetic service";
        home.openNavigation();
        focused("nav-0");
        const close = child("nav-8");
        compare(close.text, "Close Arinn");
        verify(close.visible && close.enabled);
        const navigation = child("navigation");
        const bottom = close.mapToItem(navigation, 0, close.height);
        verify(bottom.y > 1000 && bottom.y <= navigation.height,
               "Close Arinn sits at the bottom of the edge panel, y " + bottom.y);
        if (data.pointer) {
            home.pointerMode = true;
            mouseClick(close, close.width / 2, close.height / 2);
        } else {
            for (let i = 0; i < 10; ++i) keyClick(Qt.Key_Down);
            focused("nav-8");
            keyClick(Qt.Key_Return);
        }
        compare(closes.count, 1);
        compare(returns.count, 0);
    }
    function test_back_from_close_action_does_not_exit() {
        home.openNavigation();
        focused("nav-0");
        for (let i = 0; i < 10; ++i) keyClick(Qt.Key_Down);
        focused("nav-8");
        keyClick(Qt.Key_Escape);
        compare(home.navOpen, false);
        compare(closes.count, 0);
        focused("entry-a");
    }

    function test_fixture_resets_pointer_data() {
        return [{tag: "second", entry: "b"}, {tag: "third", entry: "c"}];
    }
    function test_fixture_resets_pointer(data) {
        mouseMove(child("entry-" + data.entry), 100, 100);
        focused("entry-" + data.entry);
        home.destroy();
        wait(0);
        createHome();
        verify(waitForRendering(home));
        wait(0);
        focused("entry-a");
        keyClick(Qt.Key_Right); focused("entry-b");
        keyClick(Qt.Key_Right); focused("entry-c");
        home.continueEntries = [{id: "a", title: "Activity"}, {id: "b", title: "Second"}, {id: "d", title: "Fourth"}];
        focused("entry-b");
    }

    function test_brand_mark_in_header_and_navigation() {
        const header = child("headerBrand");
        tryCompare(header, "markReady", true);
        const mark = findChild(header, "brandMark");
        verify(mark);
        verify(waitForRendering(mark));
        const pixels = grabImage(home);
        const ember = mark.mapToItem(home, mark.width / 2, mark.height * 0.7);
        const apex = mark.mapToItem(home, mark.width / 2, mark.height * 0.24);
        verify(pixels.red(Math.floor(ember.x), Math.floor(ember.y)) > 230);
        verify(pixels.green(Math.floor(ember.x), Math.floor(ember.y)) > 100);
        verify(pixels.blue(Math.floor(ember.x), Math.floor(ember.y)) < 100);
        verify(pixels.red(Math.floor(apex.x), Math.floor(apex.y)) > 220);
        child("menuButton").forceActiveFocus();
        focused("menuButton");
        verify(child("menuButton").focusedColor !== Ui.Theme.textPrimary);
        keyClick(Qt.Key_Return); focused("nav-0");
        const navBrand = child("navigationBrand");
        verify(navBrand.visible);
        tryCompare(navBrand, "markReady", true);
        keyClick(Qt.Key_Escape); focused("menuButton");
    }

    function test_brand_button_has_a_plate_only_on_focus() {
        // Handoff 01: at rest the mark and "Arinn" stand without a plate,
        // the mark at x 120 (#564). Focus adds the plate.
        const button = child("menuButton");
        const plate = findChild(button, "brandPlate");
        verify(plate);
        verify(!button.activeFocus);
        compare(plate.color.a, 0);
        const mark = findChild(child("headerBrand"), "brandMark");
        compare(mark.width, 36);
        compare(Math.round(mark.mapToItem(home, 0, 0).x), 120);
        button.forceActiveFocus();
        focused("menuButton");
        tryVerify(() => Math.abs(plate.color.a - Ui.Theme.plateContainer.a) < 0.02);
        const ring = findChild(button, "focusRing");
        tryCompare(ring, "opacity", 1);
        compare(ring.thickness, Ui.Theme.rimThickness);
        keyClick(Qt.Key_Down);
        tryVerify(() => plate.color.a === 0);
    }

    function test_distinct_sessions_keep_identical_titles() {
        home.currentServiceId = "service";
        home.currentServiceTitle = "Same title";
        home.continueEntries = [
            {id: "session-a", title: "Same title", kind: "media"},
            {id: "session-b", title: "Same title", kind: "media"}
        ];
        const ids = home.continuePresentation.map(entry => entry.id);
        verify(ids.includes("current-service"));
        verify(ids.includes("session-a"));
        verify(ids.includes("session-b"));
    }
    function test_return_is_not_suppressed_by_a_browser_presentation() {
        const returned = "{aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa}";
        home.currentServiceId = "{bbbbbbbb-bbbb-5bbb-8bbb-bbbbbbbbbbbb}";
        home.currentServiceTitle = "Page";
        home.continueEntries = [{id: returned, title: "Return to activity"}];
        verify(home.continuePresentation.some(entry => entry.id === returned));
        home.currentServiceTitle = "";
        compare(home.continuePresentation[0].id, returned);
    }
    function test_verified_service_replaces_return_without_losing_media_or_focus() {
        home.returnActivityId = "a";
        home.continueEntries = [{id: "a", title: "Return"}, {id: "media", title: "Page", kind: "media"}];
        home.showHome(); focused("entry-a");
        home.currentServiceId = "tab";
        home.currentServiceTitle = "Page";
        home.returnIsWebService = true;
        home.continueEntries = [{id: "media", title: "Page", kind: "media"}];
        focused("entry-current-service");
        verify(!home.continuePresentation.some(entry => entry.id === "a"));
        verify(home.continuePresentation.some(entry => entry.id === "media"));
        keyClick(Qt.Key_Return); compare(serviceCard.count, 1);
        keyClick(Qt.Key_Right); focused("entry-media");
        home.currentServiceTitle = "";
        home.returnIsWebService = false;
        home.continueEntries = [{id: "a", title: "Return"}, {id: "media", title: "Page", kind: "media"}];
        focused("entry-media");
        keyClick(Qt.Key_Home); focused("entry-a");
        keyClick(Qt.Key_Backspace); compare(returns.count, 1);
    }
    function test_home_back_activity() {
        home.returnActivityId = "a";
        keyClick(Qt.Key_Right); focused("entry-b");
        keyClick(Qt.Key_Home); focused("entry-a");
        compare(returns.count, 0);
        keyClick(Qt.Key_Home); focused("entry-a");
        keyClick(Qt.Key_Backspace);
        compare(returns.count, 1); compare(returns.signalArguments[0][0], "a");
        compare(home.navOpen, false);
        keyClick(Qt.Key_Return); compare(returns.count, 2);
    }
    function test_navigation_restores_opener_and_traps_focus() {
        keyClick(Qt.Key_Right); focused("entry-b");
        keyClick(Qt.Key_Escape); focused("nav-0");
        for (let i = 0; i < 10; ++i) keyClick(Qt.Key_Up);
        focused("nav-0");
        keyClick(Qt.Key_Left); keyClick(Qt.Key_Right); focused("nav-0");
        for (let i = 0; i < 10; ++i) keyClick(Qt.Key_Tab);
        focused("nav-8");
        keyClick(Qt.Key_Escape); focused("entry-b");
    }
    function test_section_back_and_home_close_navigation() {
        keyClick(Qt.Key_Menu); keyClick(Qt.Key_Down); keyClick(Qt.Key_Return);
        compare(home.screen, "library"); focused("sectionBack");
        keyClick(Qt.Key_Backspace); compare(home.screen, "home"); focused("entry-a");
        keyClick(Qt.Key_Menu); keyClick(Qt.Key_Down); keyClick(Qt.Key_Home);
        compare(home.screen, "home"); compare(home.navOpen, false); focused("entry-a");
    }
    function test_rows_and_horizontal_scroll() {
        keyClick(Qt.Key_Down); focused("entry-f");
        tryCompare(home, "hoverFocusEnabled", true);
        keyClick(Qt.Key_Down); focused("entry-n");
        compare(home.hoverFocusEnabled, false);
        keyClick(Qt.Key_Up); focused("entry-f");
        keyClick(Qt.Key_Up); focused("entry-a");
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Right);
        focused("entry-e");
        verify(child("continueViewport").contentX > 0);
        compare(home.hoverFocusEnabled, false);
        tryCompare(home, "hoverFocusEnabled", true);
        keyClick(Qt.Key_Return); compare(entries.count, 1); compare(entries.signalArguments[0][0], "e");
    }
    function test_removed_entry_focus_previous() {
        keyClick(Qt.Key_Right); keyClick(Qt.Key_Right); focused("entry-c");
        home.continueEntries = [{id: "a", title: "Activity"}, {id: "b", title: "Second"}, {id: "d", title: "Fourth"}];
        focused("entry-b");
    }
    function test_reordered_snapshot_keeps_id() {
        keyClick(Qt.Key_Right); focused("entry-b");
        home.continueEntries = [{id: "b", title: "Second"}, {id: "a", title: "Activity"}];
        focused("entry-b");
        keyClick(Qt.Key_Right); focused("entry-a");
    }
    function test_removed_activity_and_row_fallback() {
        home.returnActivityId = "a";
        home.returnActivityId = "";
        home.continueEntries = [];
        focused("entry-f");
        keyClick(Qt.Key_Escape); compare(home.navOpen, true); compare(returns.count, 0);
    }
    function test_model_update_while_navigation_open() {
        keyClick(Qt.Key_Right); keyClick(Qt.Key_Menu); focused("nav-0");
        home.continueEntries = [{id: "a", title: "Activity"}];
        wait(20); focused("nav-0");
        keyClick(Qt.Key_Escape); focused("entry-a");
    }
    function test_busy_disabled_entries() {
        home.continueEntries = [{id: "a", title: "Busy", busy: true}, {id: "b", title: "Disabled", enabled: false}, {id: "c", title: "Available"}];
        focused("entry-a"); keyClick(Qt.Key_Return); compare(entries.count, 0);
        keyClick(Qt.Key_Right); focused("entry-c");
    }
    function test_application_section_navigation_and_updates() {
        home.applicationEntries = [{id: "app-one", title: "First"}, {id: "app-two", title: "Second"}];
        home.selectSection(3);
        focused("entry-app-one");
        keyClick(Qt.Key_Right); focused("entry-app-two");
        keyClick(Qt.Key_Return);
        compare(entries.count, 1); compare(entries.signalArguments[0][0], "app-two");
        keyClick(Qt.Key_Menu); focused("nav-3");
        keyClick(Qt.Key_Escape); focused("entry-app-two");
        home.applicationEntries = [{id: "app-one", title: "First"}];
        focused("entry-app-one");
        home.applicationEntries = [];
        focused("sectionBack");
        keyClick(Qt.Key_Backspace); compare(home.screen, "home"); focused("entry-a");
    }
    function test_running_windows_and_restoration() {
        home.applicationEntries = [{id: "app", title: "Launch"}];
        home.runningEntries = [{id: "window1", title: "First window"}, {id: "window2", title: "Second window"}];
        const spy = createTemporaryObject(runningSpy, suite, {target: home});
        home.selectSection(3); focused("entry-app");
        keyClick(Qt.Key_Down); focused("entry-window1");
        keyClick(Qt.Key_Right); focused("entry-window2");
        keyClick(Qt.Key_Return); compare(spy.count, 1); compare(spy.signalArguments[0][0], "window2");
        keyClick(Qt.Key_Menu); keyClick(Qt.Key_Escape); focused("entry-window2");
        home.runningEntries = [{id: "window1", title: "First window"}]; focused("entry-window1");
        home.runningEntries = []; focused("entry-app");
    }
    Component { id: runningSpy; SignalSpy { signalName: "runningRequested" } }
    function test_application_groups() {
        // Online, Games, Media, Other; empty groups hidden; unknown -> Other.
        home.applicationEntries = [
            {id: "other1", title: "Editor"},
            {id: "game1", title: "Game", group: "games"},
            {id: "web1", title: "Browser", group: "online"},
            {id: "game2", title: "Second game", group: "games"}
        ];
        home.runningEntries = [{id: "window1", title: "Window"}];
        home.selectSection(3);
        focused("entry-web1");
        verify(child("group-online").visible);
        verify(child("group-games").visible);
        verify(!child("group-media").visible);
        verify(child("group-other").visible);
        compare(child("group-games").count, 2);
        keyClick(Qt.Key_Down); focused("entry-game1");
        keyClick(Qt.Key_Right); focused("entry-game2");
        keyClick(Qt.Key_Down); focused("entry-other1");
        keyClick(Qt.Key_Down); focused("entry-window1");
        keyClick(Qt.Key_Down); focused("sectionBack");
        keyClick(Qt.Key_Up); focused("entry-window1");
        keyClick(Qt.Key_Up); focused("entry-other1");
        keyClick(Qt.Key_Up); focused("entry-game1");
        // The group row is remembered across navigation.
        keyClick(Qt.Key_Menu); focused("nav-3");
        keyClick(Qt.Key_Escape); focused("entry-game1");
        // Removing the focused group moves focus to a neighbouring group.
        home.applicationEntries = [{id: "other1", title: "Editor"}, {id: "web1", title: "Browser", group: "online"}];
        focused("entry-web1");
        keyClick(Qt.Key_Up); focused("menuButton");
    }
    function test_states_data() {
        return [{tag: "loading"}, {tag: "empty"}, {tag: "error"}, {tag: "unavailable"}, {tag: "updated"}];
    }
    function test_states(data) {
        home.homeState = data.tag;
        home.statusTitle = data.tag;
        focused("menuButton");
        verify(child("homeStatus").visible);
        keyClick(Qt.Key_Menu); focused("nav-0");
        keyClick(Qt.Key_Escape); focused("menuButton");
    }
    function test_pointer_and_dpad() {
        tryCompare(home, "hoverFocusEnabled", true);
        mouseMove(home, 10, 10);
        keyClick(Qt.Key_Up);
        // Pointer motion enters pointer mode only after the key cooldown.
        tryCompare(Ui.InputMode, "cooldownActive", false, 3000);
        mouseMove(child("entry-b"), 100, 100);
        tryCompare(home, "pointerMode", true);
        focused("entry-b");
        mouseClick(child("entry-b"), 100, 100);
        compare(entries.count, 1);
        keyClick(Qt.Key_Left);
        compare(home.pointerMode, false);
        focused("entry-a");
        child("continueViewport").contentX = 80;
        compare(home.hoverFocusEnabled, false);
        mouseMove(child("entry-c"), 100, 100);
        focused("entry-a");
        tryCompare(home, "hoverFocusEnabled", true);
        tryCompare(Ui.InputMode, "cooldownActive", false, 3000);
        mouseMove(child("entry-c"), 101, 100);
        focused("entry-c");
    }
    function test_new_without_other_rows() {
        home.continueEntries = [];
        home.favoriteEntries = [];
        focused("entry-n");
        const card = child("entry-n");
        const position = card.mapToItem(home, 0, 0);
        verify(position.y > 108);
        verify(position.y + card.height < home.height);
    }
    function test_all_entries_disabled() {
        home.continueEntries = [{id: "a", title: "Unavailable", enabled: false}];
        focused("entry-f");
    }
    function test_menu_button_opener() {
        keyClick(Qt.Key_Up); focused("menuButton");
        keyClick(Qt.Key_Return); focused("nav-0");
        keyClick(Qt.Key_Escape); focused("menuButton");
    }
    function test_retry_from_dpad() {
        home.homeState = "error";
        focused("menuButton");
        keyClick(Qt.Key_Down); focused("statusAction");
        keyClick(Qt.Key_Return); compare(retry.count, 1);
        keyClick(Qt.Key_Menu); focused("nav-0");
        keyClick(Qt.Key_Escape); focused("statusAction");
        keyClick(Qt.Key_Up); focused("menuButton");
    }
    // #357 (ADR-0098): the daemon runs another build. The state offers
    // Restart, not Retry, and navigation stays available.
    SignalSpy { id: restarts; signalName: "restartRequested" }
    function test_updated_state_offers_restart() {
        restarts.target = home; restarts.clear();
        home.homeState = "updated";
        focused("menuButton");
        verify(child("homeStatus").visible);
        compare(child("statusAction").text, "Restart");
        keyClick(Qt.Key_Down); focused("statusAction");
        keyClick(Qt.Key_Return);
        compare(restarts.count, 1);
        compare(retry.count, 0);
        keyClick(Qt.Key_Menu); focused("nav-0");
        keyClick(Qt.Key_Escape); focused("statusAction");
        restarts.target = null;
    }
    function test_new_opens_library_instead_of_launching_an_application() {
        libraryEntries.target = home; libraryEntries.clear();
        keyClick(Qt.Key_Down); keyClick(Qt.Key_Down); focused("entry-n");
        keyClick(Qt.Key_Return);
        compare(libraryEntries.count, 1);
        compare(libraryEntries.signalArguments[0][0], "n");
        compare(entries.count, 0);
        libraryEntries.target = null;
    }
    function test_last_row_removed() {
        keyClick(Qt.Key_Down); keyClick(Qt.Key_Down); focused("entry-n");
        home.newEntries = [];
        focused("entry-f");
    }
    // CL-7: Running replaces the activity row and stays when the activity
    // goes; its count follows the running windows.
    function test_running_navigation_item_stays_when_the_activity_goes() {
        home.returnActivityId = "a";
        home.activityWindowTitle = "Activity";
        home.runningEntries = [{id: "w1", title: "Activity"}, {id: "w2", title: "Other"}];
        keyClick(Qt.Key_Menu);
        for (let i = 0; i < 6; ++i) keyClick(Qt.Key_Down);
        focused("nav-6");
        compare(child("nav-6").text, "Running");
        compare(findChild(child("nav-6"), "runningCountBadge").text, "2");
        compare(findChild(child("nav-6"), "runningSubline").text, "On screen: Activity");
        verify(findChild(child("nav-6"), "navCurrentDot").visible);
        home.returnActivityId = "";
        home.activityWindowTitle = "";
        home.runningEntries = [];
        focused("nav-6");
        verify(child("nav-6").visible);
        verify(!findChild(child("nav-6"), "runningBadge").visible);
        keyClick(Qt.Key_Return);
        compare(home.screen, "running");
        compare(home.navOpen, false);
    }
    function test_scrim_restores_focus() {
        keyClick(Qt.Key_Right); keyClick(Qt.Key_Menu); focused("nav-0");
        mouseClick(home, 1800, 500);
        compare(home.navOpen, false); focused("entry-b");
    }
    function test_backspace_in_editor() {
        const editor = Qt.createQmlObject('import QtQuick; TextInput { text: "abc"; width: 200; height: 50 }', home);
        editor.forceActiveFocus(); editor.cursorPosition = 3;
        keyClick(Qt.Key_Backspace); compare(editor.text, "ab"); compare(home.navOpen, false);
        keyClick(Qt.Key_Escape); compare(home.navOpen, true);
        editor.destroy();
    }
    function openTabs(count) {
        const rows = [];
        for (let i = 1; i <= count; ++i)
            rows.push({id: "tab-" + i, title: "Page " + i, letter: String.fromCharCode(64 + i)});
        return rows;
    }
    SignalSpy { id: tabs; signalName: "tabRequested" }
    function test_single_open_tab_without_return_or_media() {
        home.continueEntries = [];
        home.openServices = openTabs(1);
        compare(home.continuePresentation.length, 1);
        const card = home.continuePresentation[0];
        compare(card.kind, "tab");
        compare(card.serviceId, "tab-1");
        compare(card.title, "Page 1");
        tabs.target = home; tabs.clear();
        home.activate(card.id);
        compare(tabs.count, 1);
        compare(tabs.signalArguments[0][0], "tab-1");
        compare(returns.count, 0);
        compare(serviceCard.count, 0);
        // The hero never reads `undefined`: the card carries the domain, and
        // without one the meta is Return alone (#756 A1).
        child("entry-open-service").forceActiveFocus(); focused("entry-open-service");
        compare(child("heroMeta").text, "Return");
        home.openServices = [{id: "tab-1", title: "Page 1", domain: "video.example"}];
        focused("entry-open-service");
        compare(child("heroMeta").text, "video.example · Return");
        home.openServices = [{id: "replacement", title: "Another page"}];
        home.activate(home.continuePresentation[0].id);
        compare(tabs.signalArguments[1][0], "replacement");
        home.openServices = [];
        compare(home.continuePresentation.length, 0);
        tabs.target = null;
    }
    function test_single_open_tab_keeps_media_dedup_and_card_bound() {
        home.openServices = openTabs(1);
        home.continueEntries = [{id: "session", title: "Video", kind: "media", serviceId: "tab-1"}];
        compare(home.continuePresentation.length, 1);
        compare(home.continuePresentation[0].id, "session");
        home.continueEntries = [{id: "activity", title: "Application", running: true}].concat(
            [1, 2, 3, 4, 5].map(i => ({id: "film" + i, title: "Film " + i, kind: "media"})));
        compare(home.continuePresentation.length, 5);
        compare(home.continuePresentation[0].id, "activity");
        compare(home.continuePresentation[1].serviceId, "tab-1");
        compare(home.continuePresentation.filter(entry => entry.serviceId === "tab-1").length, 1);
        // A linked tab below the visible limit must not disappear either.
        home.continueEntries = [1, 2, 3, 4, 5].map(i => ({id: "film" + i, title: "Film " + i, kind: "media"}))
            .concat([{id: "late-session", title: "Video", kind: "media", serviceId: "tab-1"}]);
        compare(home.continuePresentation.length, 4);
        compare(home.continuePresentation[0].id, "late-session");
        compare(home.continuePresentation[0].mediaId, "late-session");
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        compare(home.continuePresentation[0].kind, "service");
        compare(home.continuePresentation.filter(entry => entry.serviceId === "tab-1").length, 1);
    }
    function test_continue_open_services_cards() {
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page";
        home.currentServiceSubtitle = "example.test · Return";
        home.openServices = openTabs(1);
        const current = child("entry-current-service");
        compare(current.text, "Page");
        verify(findChild(home, "entry-open-services-more") === null);
        current.forceActiveFocus();
        focused("entry-current-service");
        keyClick(Qt.Key_Return);
        compare(serviceCard.count, 1);
        compare(serviceCard.signalArguments[0][0], "tab-1");
        home.openServices = openTabs(3);
        const more = child("entry-open-services-more");
        compare(more.text, "2 more open");
        compare(more.subtitle, "All open services");
        more.forceActiveFocus();
        focused("entry-open-services-more");
        keyClick(Qt.Key_Return);
        compare(services.count, 1);
        compare(entries.count, 0);
        home.openServices = openTabs(1);
        verify(findChild(home, "entry-open-services-more") === null);
    }
    // #358: a service with its own Continue card is not counted again.
    function test_open_services_count_excludes_represented_services() {
        home.continueEntries = [{id: "activity", title: "Video", running: true, serviceId: "tab-2"},
                                {id: "b", title: "Second"}];
        home.openServices = openTabs(2);
        compare(child("entry-open-services-more").text, "1 more open");
        // The one service left over is on screen: nothing more to open.
        home.continueEntries = [{id: "b", title: "Second"}];
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        home.openServices = openTabs(1);
        verify(findChild(home, "entry-open-services-more") === null);
        home.openServices = openTabs(2);
        compare(child("entry-open-services-more").text, "1 more open");
        // A card cut off by the Continue limit does not represent its service.
        const many = [];
        for (let i = 1; i <= 5; ++i)
            many.push({id: "m" + i, title: "Film " + i, kind: "media", serviceId: "tab-" + i});
        home.currentServiceTitle = "";
        home.currentServiceId = "";
        home.continueEntries = many;
        home.openServices = openTabs(5);
        compare(home.continuePresentation.map(entry => entry.id).join(","), "open-services-more,m1,m2,m3");
        compare(child("entry-open-services-more").text, "2 more open");
        home.continueEntries = [{id: "b", title: "Second"}];
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        home.openServices = openTabs(2);
        // Titles never identify a service.
        home.currentServiceTitle = "Page 2";
        compare(child("entry-open-services-more").text, "1 more open");
        // No service has a card of its own.
        home.currentServiceTitle = "";
        home.currentServiceId = "";
        compare(child("entry-open-services-more").text, "Open: 2");
    }
    // #366: stacked chips of up to three services that have no card.
    function test_open_services_card_stacks_chips() {
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        home.openServices = openTabs(5);
        const more = child("entry-open-services-more");
        compare(more.text, "4 more open");
        const stack = findChild(more, "cardStack");
        verify(stack.visible);
        compare(more.stack.length, 3);
        compare(more.stack.map(chip => chip.letter).join(""), "BCD");
        verify(findChild(more, "stackChip-2") !== null);
        verify(findChild(more, "stackChip-3") === null);
        more.forceActiveFocus(); focused("entry-open-services-more");
        compare(child("heroEyebrow").text, "Open services");
        compare(child("heroTitle").text, "4 more open");
        compare(child("heroMeta").text, "Page 2 · Page 3 · Page 4 · Page 5");
    }
    // #365: one activity and at most four further cards; media cards carry
    // the time left and their progress.
    function test_continue_limits_and_media_cards() {
        const media = [];
        for (let i = 0; i < 6; ++i)
            media.push({id: "m" + i, title: "Film " + i, kind: "media", positionUs: 1800e6, durationUs: 7200e6});
        media[1].subtitle = "S1 E4 · Pilot";
        home.continueEntries = [{id: "a", title: "Activity", running: true}].concat(media);
        compare(home.continuePresentation.map(entry => entry.id).join(","), "a,m0,m1,m2,m3");
        const card = child("entry-m0");
        compare(card.subtitle, "1 h 30 min left");
        verify(card.showProgress);
        compare(card.progress, 0.25);
        compare(child("entry-m1").subtitle, "S1 E4 · Pilot");
        // Without an activity, media fill the row up to five cards.
        home.continueEntries = media;
        compare(home.continuePresentation.length, 4);
        compare(home.continuePresentation[0].id, "m0");
        // No duration: no progress and no invented subtitle.
        home.continueEntries = [{id: "x", title: "Stream", kind: "media"}];
        verify(!child("entry-x").showProgress);
        compare(child("entry-x").subtitle, "");
    }
    // #364: the hero describes the focused item and what OK does.
    // #722, ADR-0136: a long title takes the two-line step and the hero
    // box, meta line included, stays above the Continue row.
    function test_hero_long_title_fits_above_continue() {
        home.continueEntries = [
            {id: "short", title: "Film", kind: "media", positionUs: 0, durationUs: 2220e6},
            {id: "long", title: "A journey to the far edge of a long night and all the way back home again", kind: "media", positionUs: 0, durationUs: 2220e6}
        ];
        child("entry-short").forceActiveFocus(); focused("entry-short");
        tryCompare(child("heroTitle"), "fitStep", 0);
        compare(child("heroTitle").font.pixelSize, 96);
        compare(child("heroTitle").font.family, Ui.Theme.contentFontFamily);
        // Two lines at 68 px, line height 1.07: Math.round(72.76) * 2.
        compare(child("heroTitle").height, 146);
        const rowY = child("continue").y;
        keyClick(Qt.Key_Right); focused("entry-long");
        tryCompare(child("heroTitle"), "fitStep", 1);
        compare(child("heroTitle").font.pixelSize, 68);
        compare(child("continue").y, rowY);
        const meta = child("heroMeta");
        const bottom = meta.mapToItem(home, 0, meta.height).y;
        const rowTop = child("continue").mapToItem(home, 0, 0).y;
        verify(bottom <= rowTop, "hero bottom " + bottom + " is above the Continue row at " + rowTop);
    }
    // The hero reserves two lines at 68 px (146 px) and bottom-aligns the
    // title, so Continue, Favorites and New keep their y when focus moves
    // between a one-line title and a two-line title. The meta stays 44 px
    // above Continue, and the two-line title grows upward.
    function test_two_line_hero_keeps_the_row_gap() {
        home.continueEntries = [
            {id: "short", title: "Film", running: true},
            {id: "long", title: "A journey to the far edge of a long night and all the way back home again", running: true}
        ];
        function gap() {
            const meta = child("heroMeta");
            return child("continue").mapToItem(home, 0, 0).y - meta.mapToItem(home, 0, meta.height).y;
        }
        function textTop() {
            const title = child("heroTitle");
            return title.mapToItem(home, 0, title.height - title.implicitHeight).y;
        }
        child("entry-short").forceActiveFocus(); focused("entry-short");
        tryCompare(child("heroTitle"), "fitStep", 0);
        compare(child("heroTitle").font.pixelSize, 96);
        compare(child("heroTitle").height, 146);
        compare(child("heroMeta").text, "Return");
        tryVerify(() => Math.abs(gap() - 30) < 1, 2000, "one-line gap " + gap());
        const continueY = child("continue").y;
        const favoritesY = child("favorites").y;
        const newY = child("new").y;
        const oneLineTop = textTop();
        keyClick(Qt.Key_Right); focused("entry-long");
        tryCompare(child("heroTitle"), "fitStep", 1);
        compare(child("heroTitle").font.pixelSize, 68);
        compare(child("heroTitle").height, 146);
        compare(child("heroMeta").text, "Return");
        compare(child("continue").y, continueY);
        compare(child("favorites").y, favoritesY);
        compare(child("new").y, newY);
        tryVerify(() => Math.abs(gap() - 30) < 1, 2000, "two-line gap " + gap());
        verify(textTop() < oneLineTop - 20, "two-line title top " + textTop() + " grows up from " + oneLineTop);
        // Absolute layout, not the properties that produce it (#837): hero y
        // 150 and the brief's row labels, Continue at y 404 and Favourites at
        // y 836. The New label peeks at the bottom edge.
        compare(child("heroBox").y, 150);
        const menuBottom = child("menuButton").y + child("menuButton").height;
        compare(menuBottom, 108);
        verify(child("heroBox").y >= menuBottom,
               "hero top " + child("heroBox").y + " clears the menu that ends at " + menuBottom);
        verify(child("heroBox").y + child("heroBox").height <= child("continue").y,
               "hero bottom overlaps Continue");
        compare(child("continue").y, 404);
        compare(child("favorites").y, 836);
        compare(child("new").y, child("favorites").y + 149);
        compare(home.homeOffset, 0);
        const newTop = child("new").mapToItem(home, 0, 0).y;
        verify(newTop < home.height - 30, "the New label peeks: row top " + newTop);
    }

    // #837: a focused item stays in its row band and the safe area, its
    // caption stays put, and focusing New leaves no empty band.
    function rect(item) { return item.mapToItem(home, Qt.rect(0, 0, item.width, item.height)); }
    function test_focus_stays_in_its_band_and_the_safe_area() {
        home.continueEntries = [{id: "a", title: "Activity", subtitle: "Return", running: true},
                                {id: "b", title: "Second", subtitle: "S1"}];
        // The second card has no eyebrow: the rows still do not move.
        const continueTop = child("continue").mapToItem(home, 0, 0).y;
        child("entry-a").forceActiveFocus(); focused("entry-a");
        const label = rect(child("continueLabel"));
        const ring = findChild(child("entry-a"), "focusRing");
        tryVerify(() => {
            const r = rect(ring);
            return r.x >= Ui.Theme.safeLeft - 0.01 && r.y >= label.y + label.height;
        }, 2000, "the focused rim stays inside the safe area and below the row label: " + JSON.stringify(rect(ring)));
        // The caption does not move when focus comes and goes.
        const caption = findChild(child("entry-a"), "cardCaption");
        const focusedCaption = rect(caption);
        keyClick(Qt.Key_Right); focused("entry-b");
        compare(child("heroEyebrow").text, "");
        compare(child("continue").mapToItem(home, 0, 0).y, continueTop);
        tryVerify(() => Math.abs(rect(caption).y - focusedCaption.y) < 0.01 && Math.abs(rect(caption).x - focusedCaption.x) < 0.01,
                  2000, "caption moved: " + JSON.stringify(rect(caption)) + " from " + JSON.stringify(focusedCaption));
        // The focused Favourites name stays under its label.
        child("entry-f").forceActiveFocus(); focused("entry-f");
        const shelfLabel = rect(child("favoritesLabel"));
        tryVerify(() => rect(child("entry-f")).y >= shelfLabel.y + shelfLabel.height,
                  2000, "the focused name overlaps Favorites: " + JSON.stringify(rect(child("entry-f"))));
        // New moves the rows up: Favourites takes the first fully lit line
        // under the header, so nothing leaves a blank band above it.
        keyClick(Qt.Key_Down); focused("entry-n");
        tryVerify(() => Math.abs(child("favorites").mapToItem(home, 0, 0).y - (home.headerClearance + home.headerFade)) < 0.5,
                  3000, "Favorites under the header: " + child("favorites").mapToItem(home, 0, 0).y);
        compare(child("favorites").opacity, 1);
    }
    // #837: a web service without artwork is one layout: identity light,
    // the chip top-left and the running dot beside the caption.
    function test_service_card_without_artwork_is_an_identity_tile() {
        home.continueEntries = [{id: "svc", title: "Video", kind: "service", running: true, visualIdentity: "video.example"}];
        focused("entry-svc");
        const card = child("entry-svc");
        verify(findChild(card, "cardIdentityGlow").visible);
        const chip = findChild(card, "cardChip");
        verify(chip.visible);
        compare(chip.x, 24); compare(chip.y, 24);
        const dot = findChild(card, "cardRunningDot");
        verify(dot.visible);
        const title = findChild(card, "cardTitle");
        verify(rect(dot).y >= rect(findChild(card, "cardFrame")).y + findChild(card, "cardFrame").height,
               "the running dot sits by the caption, under the image");
        verify(rect(dot).x < rect(title).x, "the dot comes before the title");
    }
    // #837: the Russian "Open services" label fits the navigation on one line.
    Component { id: navProbe; Ui.UiText { role: "control"; font.pixelSize: 32; text: "Открытые сервисы" } }
    function test_navigation_label_fits_open_services() {
        keyClick(Qt.Key_Menu);
        tryCompare(home, "navOpen", true);
        const labels = [];
        for (let i = 0; i < 12; ++i) {
            const nav = findChild(home, "nav-" + i);
            if (nav) { const label = findChild(nav, "navLabel"); if (label) labels.push(label); }
        }
        verify(labels.length > 0);
        const probe = createTemporaryObject(navProbe, suite);
        for (const label of labels)
            verify(probe.implicitWidth <= label.width, "label " + label.width + " < " + probe.implicitWidth);
        // A count wide enough to grow the badge keeps the 12 px gap.
        const many = [];
        for (let i = 0; i < 1200; ++i) many.push({id: "s" + i, title: "S" + i, letter: "S"});
        home.openServices = many;
        const badge = child("openServicesBadge");
        tryVerify(() => badge.visible && badge.width > 36);
        const row = findChild(badge.parent, "navLabelRow");
        const rowRight = row.mapToItem(home, row.width, 0).x;
        const badgeLeft = badge.mapToItem(home, 0, 0).x;
        verify(rowRight + 12 <= badgeLeft + 0.5, "label row ends at " + rowRight + ", badge starts at " + badgeLeft);
        keyClick(Qt.Key_Escape);
    }
    function test_hero_describes_the_focused_item() {
        home.continueEntries = [
            {id: "a", title: "Player", running: true},
            {id: "film", title: "Film", kind: "media", mediaKind: "film", year: 2024,
             positionUs: 4422e6, durationUs: 9960e6},
            {id: "episode", title: "Show", subtitle: "Pilot", kind: "media", mediaKind: "series",
             season: 1, episode: 4, positionUs: 0, durationUs: 2220e6},
            {id: "live", title: "Song", kind: "media", running: true, positionUs: 10e6, durationUs: 200e6}
        ];
        home.favoriteEntries = [
            {id: "f", title: "Favorite", group: "online"},
            {id: "g", title: "Game", group: "games", running: true},
            {id: "s", title: "Search", hint: "Type an address or a search"},
            {id: "w", title: "Site", webShortcut: true},
            {id: "st", title: "Wave", musicStation: true}
        ];
        child("entry-a").forceActiveFocus(); focused("entry-a");
        compare(child("heroEyebrow").text, "Now running");
        verify(child("heroLiveDot").visible);
        compare(child("heroTitle").text, "Player");
        compare(child("heroMeta").text, "Return");
        // The eyebrow says what the item is, never the row label above it
        // (Hearth light brief, Home; #756 C20).
        keyClick(Qt.Key_Right); focused("entry-film");
        compare(child("heroEyebrow").text, "Film · 2024");
        verify(!child("heroLiveDot").visible);
        compare(child("heroTitle").text, "Film");
        compare(child("heroMeta").text, "1:13:42 of 2:46:00 · 1 h 32 min left");
        keyClick(Qt.Key_Right); focused("entry-episode");
        compare(child("heroEyebrow").text, "Series · S1 E4");
        compare(child("heroMeta").text, "Pilot · 37 min left");
        keyClick(Qt.Key_Right); focused("entry-live");
        compare(child("heroEyebrow").text, "Playing");
        compare(child("heroMeta").text, "Playing");
        child("entry-f").forceActiveFocus(); focused("entry-f");
        // The kind, never the row label "Favorites" (#837).
        compare(child("heroEyebrow").text, "Application · Online");
        compare(child("heroTitle").text, "Favorite");
        compare(child("heroMeta").text, "Opens full screen");
        home.openShortcutIds = ["f"];
        compare(child("heroMeta").text, "Running · Return");
        keyClick(Qt.Key_Right); focused("entry-g");
        compare(child("heroEyebrow").text, "Application · Games");
        compare(child("heroMeta").text, "Running · Return");
        keyClick(Qt.Key_Right); focused("entry-s");
        compare(child("heroEyebrow").text, "");
        compare(child("heroMeta").text, "Type an address or a search");
        keyClick(Qt.Key_Right); focused("entry-w");
        compare(child("heroEyebrow").text, "Web shortcut");
        keyClick(Qt.Key_Right); focused("entry-st");
        compare(child("heroEyebrow").text, "Station");
        // A Continue entry never says "Continue" either: a web service says
        // what it is, and Home without a focused item has no eyebrow.
        compare(home.describe("continue", {id: "svc", kind: "service", title: "Video"}).eyebrow, "Service");
        compare(home.describe("continue", {id: "other", title: "Other"}).eyebrow, "");
        compare(home.describe("continue", null).eyebrow, "");
        child("entry-s").forceActiveFocus(); focused("entry-s");
        // The hero follows the presented entry, not a stale snapshot.
        home.favoriteEntries = [{id: "f", title: "Favorite"}, {id: "g", title: "Game", group: "games"},
                                {id: "s", title: "Renamed", hint: "Type an address or a search"}];
        compare(child("heroTitle").text, "Renamed");
    }
    // #359 (ADR-0096): a browser's media session and its tab are one card.
    SignalSpy { id: tabRequests; signalName: "tabRequested" }
    SignalSpy { id: playPauses; signalName: "mediaActionRequested" }
    function test_linked_media_session_merges_into_its_tab() {
        tabRequests.target = home; tabRequests.clear();
        playPauses.target = home; playPauses.clear();
        home.openServices = openTabs(2);
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        home.currentServiceSubtitle = "video.example · Return";
        home.continueEntries = [
            {id: "m", title: "Same title", kind: "media", serviceId: "tab-1", running: true,
             positionUs: 60e6, durationUs: 240e6},
            {id: "song", title: "Song", kind: "media", running: true}
        ];
        // The session's own card is gone; the service card carries its state.
        compare(home.continuePresentation.map(entry => entry.id).join(","), "current-service,open-services-more,song");
        const card = child("entry-current-service");
        compare(card.subtitle, "Playing · video.example · Return");
        verify(card.showProgress);
        compare(card.progress, 0.25);
        verify(findChild(home, "entry-m") === null);
        card.forceActiveFocus(); focused("entry-current-service");
        keyClick(Qt.Key_MediaPlay);
        compare(playPauses.count, 1);
        compare(playPauses.signalArguments[0][0], "m");
        // Play stays Play (Pause: test_linked_card_pause_key_stays_pause).
        compare(playPauses.signalArguments[0][1], "play");
        keyClick(Qt.Key_Return);
        compare(serviceCard.count, 1);
        // Paused keeps the single card.
        home.continueEntries = [{id: "m", title: "Same title", kind: "media", serviceId: "tab-1", running: false}];
        compare(child("entry-current-service").subtitle, "Paused · video.example · Return");
        // A card without a session ignores the media key.
        child("entry-current-service").forceActiveFocus();
        home.continueEntries = [];
        keyClick(Qt.Key_MediaPlay);
        compare(playPauses.count, 1);
        tabRequests.target = null; playPauses.target = null;
    }
    function test_linked_card_pause_key_stays_pause() {
        playPauses.target = home; playPauses.clear();
        home.openServices = openTabs(2);
        home.currentServiceId = "tab-1";
        home.currentServiceTitle = "Page 1";
        home.currentServiceSubtitle = "video.example · Return";
        home.continueEntries = [{id: "m", title: "Same title", kind: "media", serviceId: "tab-1", running: true}];
        child("entry-current-service").forceActiveFocus();
        realKeys.send(home, Qt.Key_MediaPause);
        compare(playPauses.count, 1);
        compare(playPauses.signalArguments[0][0], "m");
        compare(playPauses.signalArguments[0][1], "pause");
        playPauses.target = null;
    }
    function test_linked_session_of_another_tab_is_that_tabs_card() {
        tabRequests.target = home; tabRequests.clear();
        home.openServices = openTabs(3);
        home.continueEntries = [
            {id: "a", title: "Activity", running: true},
            {id: "m", title: "Same title", kind: "media", serviceId: "tab-2", running: false},
            {id: "stale", title: "Stale", kind: "media", serviceId: "tab-9", running: true}
        ];
        const ids = home.continuePresentation.map(entry => entry.id);
        compare(ids.join(","), "a,open-services-more,m,stale");
        const tabCard = child("entry-m");
        compare(tabCard.text, "Page 2");
        compare(tabCard.subtitle, "Paused");
        // tab-2 has its card; tab-1 and tab-3 are left over.
        compare(child("entry-open-services-more").text, "2 more open");
        // A link to a tab that is not open keeps the media card.
        compare(child("entry-stale").text, "Stale");
        tabCard.forceActiveFocus(); focused("entry-m");
        compare(child("heroEyebrow").text, "Now running");
        compare(child("heroMeta").text, "Paused · Return");
        keyClick(Qt.Key_Return);
        compare(tabRequests.count, 1);
        compare(tabRequests.signalArguments[0][0], "tab-2");
        compare(entries.count, 0);
        tabRequests.target = null;
    }
    // #803 (brief *Presence*, MH-2): a playing or paused music session leads
    // Continue as variant 1: the blurred cover behind the centred cover, the
    // playing chip and the Ember line; its hero names the state and the keys.
    SignalSpy { id: musicOpens; signalName: "musicRequested" }
    SignalSpy { id: musicKeys; signalName: "musicKeyRequested" }
    // #831: the input device's media keys as real key events (QtTest's
    // keyClick cannot send them): Play and Pause keep their meaning, Next
    // and Previous reach the music session, and a held key acts once.
    function test_real_media_keys_reach_music_on_home() {
        musicKeys.target = home; musicKeys.clear();
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("playing")];
        child("entry-a").forceActiveFocus(); focused("entry-a");
        const item = child("entry-a");
        verify(!realKeys.send(item, Qt.Key_MediaPlay));
        compare(musicKeys.count, 0);
        verify(realKeys.send(item, Qt.Key_MediaPause));
        compare(musicKeys.signalArguments[0][0], "pause");
        verify(realKeys.send(item, Qt.Key_MediaNext));
        compare(musicKeys.signalArguments[1][0], "next");
        verify(realKeys.send(item, Qt.Key_MediaPrevious));
        compare(musicKeys.signalArguments[2][0], "previous");
        // A held toggle: one request for the press and its five repeats.
        verify(realKeys.send(item, Qt.Key_MediaTogglePlayPause, 5));
        compare(musicKeys.count, 4);
        compare(musicKeys.signalArguments[3][0], "toggle");
        verify(realKeys.send(item, Qt.Key_Play));
        compare(musicKeys.signalArguments[4][0], "toggle");
        focused("entry-a");
        // Paused: dedicated Pause passes on, Play resumes.
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("paused")];
        verify(!realKeys.send(item, Qt.Key_MediaPause));
        verify(realKeys.send(item, Qt.Key_MediaPlay));
        compare(musicKeys.signalArguments[musicKeys.count - 1][0], "play");
        // Without a music session, Next passes on.
        home.continueEntries = [{id: "a", title: "Activity", running: true}];
        const before = musicKeys.count;
        verify(!realKeys.send(item, Qt.Key_MediaNext));
        compare(musicKeys.count, before);
    }
    function musicEntry(state, extra) {
        return Object.assign({id: "arinn-music-session", kind: "music", live: state === "playing" || state === "paused",
                              musicState: state, title: "Fixture song", subtitle: "Fixture artist · Fixture wave",
                              station: "Fixture wave", artwork: Qt.resolvedUrl("fixture-glow.svg"), progress: 0.25,
                              playPause: state === "playing" || state === "paused",
                              secondaryIcon: state === "playing" ? "pause" : "play", secondaryText: "Pause"}, extra || {});
    }
    function test_music_card_is_variant_one() {
        musicOpens.target = home; musicOpens.clear();
        musicKeys.target = home; musicKeys.clear();
        home.continueEntries = [{id: "a", title: "Activity", running: true}, {id: "b", title: "Saved", kind: "media"},
                                musicEntry("playing")];
        compare(home.continuePresentation.map(entry => entry.id).slice(0, 2).join(","), "a,arinn-music-session");
        const card = child("entry-arinn-music-session");
        verify(findChild(card, "musicCardFace").visible);
        tryVerify(() => card.artworkReady);
        const cover = findChild(card, "musicCardCover");
        // Full height minus 22 px top and bottom (208 on the 448 × 252 card).
        compare(cover.width, card.frameHeight - 44); compare(cover.height, card.frameHeight - 44); compare(cover.y, 22);
        compare(cover.x + cover.width / 2, card.width / 2);
        verify(findChild(card, "musicCardHairline").visible);
        compare(findChild(card, "musicCardFallback").visible, false);
        // Codex review of #827: a new cover reaches the centred cover. The
        // resync on a source change also guards a cached cover that stays
        // Ready; this Qt build changes status on every switch, so the test
        // shows the result, not that path.
        const firstCover = cover.loadedSource;
        home.continueEntries = [{id: "a", title: "Activity", running: true}, {id: "b", title: "Saved", kind: "media"},
                                musicEntry("playing", {artwork: Qt.resolvedUrl("../../apps/arinn-shell/gallery/fixture-artwork.svg")})];
        tryVerify(() => cover.loadedSource.length > 0 && cover.loadedSource !== firstCover);
        home.continueEntries = [{id: "a", title: "Activity", running: true}, {id: "b", title: "Saved", kind: "media"},
                                musicEntry("playing")];
        tryCompare(cover, "loadedSource", firstCover);
        const chip = findChild(card, "musicCardChip");
        compare(chip.x, 16); compare(chip.y, 16); compare(chip.width, 56); compare(chip.height, 42);
        const bar = findChild(card, "musicCardBar");
        verify(Qt.colorEqual(bar.color, Ui.Theme.ember)); verify(bar.moving);
        // Codex review of #827: no legacy transport button on variant 1, and
        // the blurred backdrop is masked to the card's rounded outline.
        compare(findChild(card, "cardSecondaryAction").visible, false);
        const backdrop = findChild(card, "musicCardBackdrop");
        verify(backdrop.maskEnabled); compare(backdrop.maskSource, findChild(card, "musicCardBackdropMask"));
        // Review of #827: no padding past the frame, and the sharp cover gives
        // way to the backdrop wherever shader effects draw.
        compare(backdrop.autoPaddingEnabled, false);
        compare(findChild(card, "cardArtworkCanvas").visible, card.GraphicsInfo.api === GraphicsInfo.Software);
        compare(findChild(findChild(card, "musicCardBackdropMask"), "").radius, card.cornerRadius);
        const progress = findChild(card, "cardProgress");
        verify(progress.visible); compare(progress.value, 0.25);
        compare(findChild(card, "cardSubtitle").text, "Fixture artist · Fixture wave");
        // The ordinary status caption gives way to the chip.
        card.statusText = "Fixture source · Playing";
        compare(findChild(card, "cardStatus").visible, false);
        card.forceActiveFocus(); focused("entry-arinn-music-session");
        // Right goes on to the next card, not into a hidden button.
        keyClick(Qt.Key_Right); focused("entry-b");
        card.forceActiveFocus(); focused("entry-arinn-music-session");
        compare(child("heroEyebrow").text, "Fixture wave · playing");
        compare(child("heroMeta").text, "OK — open player · ⏯ — pause");
        verify(child("heroLiveDot").visible);
        // Play/Pause acts on music and focus stays (M3). The key handler's
        // function: QtTest cannot synthesise media keys in this Qt build.
        verify(home.mediaKey(Qt.Key_MediaTogglePlayPause));
        compare(musicKeys.count, 1); compare(musicKeys.signalArguments[0][0], "toggle");
        focused("entry-arinn-music-session");
        // From another card too, and dedicated Pause stays pause.
        child("entry-a").forceActiveFocus(); focused("entry-a");
        verify(home.mediaKey(Qt.Key_MediaPause));
        compare(musicKeys.count, 2);
        // Dedicated Play while playing asks nothing and passes on (Codex
        // review of #827).
        verify(!home.mediaKey(Qt.Key_MediaPlay)); compare(musicKeys.count, 2); compare(musicKeys.signalArguments[1][0], "pause");
        focused("entry-a");
        // A session that offers no pause: the key passes on and the hero names
        // only OK (Codex review of #827).
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("playing", {playPause: false})];
        verify(!home.mediaKey(Qt.Key_MediaTogglePlayPause)); compare(musicKeys.count, 2);
        card.forceActiveFocus(); focused("entry-arinn-music-session");
        compare(child("heroMeta").text, "OK — open player");
        // Paused: the bars stand still in text-3.
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("paused")];
        tryCompare(bar, "moving", false); verify(Qt.colorEqual(bar.color, Ui.Theme.textHint));
        // Paused: Pause passes on, Play resumes.
        verify(!home.mediaKey(Qt.Key_MediaPause));
        verify(home.mediaKey(Qt.Key_MediaPlay)); compare(musicKeys.signalArguments[musicKeys.count - 1][0], "play");
        card.forceActiveFocus(); focused("entry-arinn-music-session");
        compare(child("heroEyebrow").text, "Paused");
        compare(child("heroMeta").text, "OK — open player · ⏯ — play");
        // A missing cover: the music note in a neutral chip.
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("playing", {artwork: "", sourceIcon: "public"})];
        tryVerify(() => findChild(card, "musicCardFallback").visible);
        // No phantom cover shadow behind the chip (Codex review of #827).
        compare(findChild(card, "musicCardShadow").visible, false);
        // The source's mark, not a generic note (Codex review of #827).
        compare(findChild(card, "musicCardSourceIcon").name, "public");
        compare(findChild(card, "musicCardHairline").visible, false);
        // OK opens Now playing; Back from it returns to the card.
        keyClick(Qt.Key_Return);
        compare(musicOpens.count, 1);
        home.screen = "music";
        home.back();
        focused("entry-arinn-music-session");
        // A stopped session is an ordinary card.
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("", {live: false})];
        tryCompare(findChild(card, "musicCardFace"), "visible", false);
        musicOpens.target = null; musicKeys.target = null;
        // #837: the music card has no inner button; Right from it reaches the
        // next card, and the card keeps its rim.
        home.continueEntries = [{id: "a", title: "Activity", running: true}, musicEntry("playing"),
                                {id: "b", title: "Saved", kind: "media"}];
        const music = child("entry-arinn-music-session");
        music.forceActiveFocus(); focused("entry-arinn-music-session");
        compare(findChild(music, "cardSecondaryAction").visible, false);
        tryCompare(findChild(music, "focusRing"), "opacity", 1);
        keyClick(Qt.Key_Right); focused("entry-b");
    }
    // #803 (MH-4): while music plays, an Ember dot and "track · artist" sit
    // left of the network icon and the clock, at most 420 px.
    function test_status_area_music_line() {
        home.clockText = "20:42";
        home.wifi = true;
        const music = child("musicStatus"), line = child("musicStatusLine");
        compare(music.visible, false);
        home.musicStatusLine = "Fixture song · Fixture artist";
        verify(music.visible);
        compare(line.text, "Fixture song · Fixture artist");
        verify(Qt.colorEqual(child("musicStatusDot").color, Ui.Theme.ember));
        compare(line.font.pixelSize, 24); compare(line.font.weight, 500); // text-2 (the theme's tones shift with the time of day, so near enough).
        for (const part of ["r", "g", "b"]) verify(Math.abs(line.color[part] - Ui.Theme.textSecondary[part]) < 0.02, part);
        const wifi = child("wifiIcon"), clock = child("clock");
        tryVerify(() => music.x + music.width <= wifi.x && wifi.x < clock.x);
        home.musicStatusLine = "A very long synthetic track title that goes on and on · An equally long synthetic artist name";
        tryVerify(() => line.width <= 420); verify(line.truncated);
        home.musicStatusLine = "";
        compare(music.visible, false);
        home.wifi = false;
    }
    // #367: the download chip shows only while something downloads.
    function test_status_area_download_chip() {
        home.clockText = "20:42";
        const chip = child("downloadChip");
        verify(!chip.visible);
        home.downloadActive = true;
        home.downloadProgress = 0.826;
        verify(chip.visible);
        compare(child("downloadChipLabel").text, "82%");
        home.downloadProgress = -1;
        compare(child("downloadChipLabel").text, "Downloading");
        const clock = child("clock");
        const area = child("statusArea");
        tryVerify(() => Math.abs(chip.x + chip.width + 24 - clock.x) < 1, 2000,
                  "chip " + chip.x + "+" + chip.width + " clock " + clock.x);
        compare(area.x + area.width, 1920 - 96);
        home.downloadActive = false;
        verify(!chip.visible);
    }
    // #387: mute and Wi-Fi show only while known, between the download chip
    // and the clock (handoff 01).
    function test_status_area_mute_and_wifi() {
        home.clockText = "20:42";
        const mute = child("muteIcon");
        const wifi = child("wifiIcon");
        const clock = child("clock");
        verify(!mute.visible);
        verify(!wifi.visible);
        home.wifi = true;
        verify(wifi.visible);
        verify(!mute.visible);
        compare(wifi.lit, 4); // Level unknown: the full glyph.
        home.wifiLevel = 2;
        compare(wifi.lit, 2);
        tryVerify(() => Math.abs(wifi.x + wifi.width + 24 - clock.x) < 1, 2000,
                  "wifi " + wifi.x + " clock " + clock.x);
        home.muted = true;
        verify(mute.visible);
        tryVerify(() => Math.abs(mute.x + mute.width + 24 - wifi.x) < 1, 2000,
                  "mute " + mute.x + " wifi " + wifi.x);
        home.downloadActive = true;
        const chip = child("downloadChip");
        tryVerify(() => Math.abs(chip.x + chip.width + 24 - mute.x) < 1, 2000,
                  "chip " + chip.x + " mute " + mute.x);
        compare(mute.Accessible.name, "Sound muted");
        compare(wifi.Accessible.name, "Wi-Fi connected");
        home.downloadActive = false;
        home.muted = false;
        home.wifi = false;
        home.wifiLevel = 0;
        verify(!mute.visible);
        verify(!wifi.visible);
    }
    // #659: with the New row focused the rows move up; none of them may
    // show inside the header band of the menu button and the status area.
    function test_new_row_focus_keeps_rows_out_of_the_header() {
        const menu = child("menuButton");
        const headerBottom = menu.mapToItem(home, 0, menu.height).y;
        const rows = ["continue", "favorites", "new"].map(name => child(name));
        const overlapping = () => rows.filter(row => row.visible && row.opacity > 0.01
                                                 && row.mapToItem(home, 0, 0).y < headerBottom)
                                      .map(row => row.objectName + "@" + Math.round(row.mapToItem(home, 0, 0).y));
        // Sample the frames of a transition: the translation animates, so a
        // row must stay out of the header while it moves, not only after.
        const sampleTransition = () => {
            for (let i = 0; i < 40; ++i) {
                const bad = overlapping();
                verify(bad.length === 0, "during the transition: " + bad.join(", "));
                wait(16);
            }
        };
        // Down twice: Continue → Favorites → New.
        keyClick(Qt.Key_Down);
        focused("entry-f");
        keyClick(Qt.Key_Down);
        sampleTransition();
        focused("entry-n");
        tryVerify(() => home.homeOffset < 0);
        // The translation animates: wait until the rows reach their offset.
        const continueRow = child("continue");
        tryVerify(() => Math.abs(continueRow.mapToItem(home, 0, 0).y - (continueRow.y + home.homeOffset)) < 0.5,
                  3000, "the rows reach the New row offset");
        verify(continueRow.mapToItem(home, 0, 0).y < headerBottom, "this fixture moves Continue into the header band");
        // Then no row that is still shown may overlap the header.
        tryVerify(() => {
            for (const row of rows) {
                const top = row.mapToItem(home, 0, 0).y;
                const shown = row.visible && row.opacity > 0.01;
                if (shown && top < headerBottom)
                    return false;
            }
            return true;
        }, 3000, "a shown row overlaps the header");
        verify(child("new").opacity === 1);
        verify(child("entry-n").mapToItem(home, 0, 0).y >= headerBottom);
        // Back up: the Continue row returns at full opacity, without
        // crossing the header visibly on the way.
        keyClick(Qt.Key_Up);
        sampleTransition();
        focused("entry-f");
        keyClick(Qt.Key_Up);
        focused("entry-a");
        tryCompare(child("continue"), "opacity", 1);
        tryCompare(home, "homeOffset", 0);
        // Down to New again for the pointer checks.
        keyClick(Qt.Key_Down);
        focused("entry-f");
        keyClick(Qt.Key_Down);
        focused("entry-n");
        tryVerify(() => Math.abs(continueRow.mapToItem(home, 0, 0).y - (continueRow.y + home.homeOffset)) < 0.5, 3000);
        // The faded Continue cards still lie over the header and below it;
        // they must not take the pointer. A click on an invisible card does
        // nothing, and a click on the menu button reaches the menu button.
        const hidden = child("entry-a");
        // Its caption's last line is the part still below the header once
        // the rows move up for New (#837).
        const spot = hidden.mapToItem(home, hidden.width / 2, hidden.height - 2);
        verify(spot.y > headerBottom, "the hidden card reaches below the header");
        mouseClick(home, spot.x, spot.y);
        wait(50);
        compare(returns.count + entries.count, 0, "a click on a faded card activated it");
        verify(!home.navOpen);
        const menuSpot = menu.mapToItem(home, menu.width / 2, menu.height / 2);
        mouseClick(home, menuSpot.x, menuSpot.y);
        tryCompare(home, "navOpen", true);
        keyClick(Qt.Key_Escape);
        tryCompare(home, "navOpen", false);
    }
    // #408 (owner decision 2026-11-01): a cable glyph on a wired link, a
    // crossed-out Wi-Fi while disconnected, nothing for another link or an
    // unknown state.
    function test_status_area_wired_and_no_network() {
        home.clockText = "20:42";
        const wifi = child("wifiIcon");
        const wired = child("wiredIcon");
        const offline = child("noNetworkIcon");
        const clock = child("clock");
        const shown = () => [wifi.visible, wired.visible, offline.visible];
        compare(shown(), [false, false, false]);
        home.network = "wired";
        compare(shown(), [false, true, false]);
        compare(wired.Accessible.name, "Connected by cable");
        tryVerify(() => Math.abs(wired.x + wired.width + 24 - clock.x) < 1, 2000,
                  "wired icon sits 24 px before the clock");
        tryVerify(() => grabImage(wired).pixel(16, 7).a > 0.5);
        home.network = "disconnected";
        compare(shown(), [false, false, true]);
        compare(offline.Accessible.name, "No network");
        tryVerify(() => Math.abs(offline.x + offline.width + 24 - clock.x) < 1, 2000,
                  "no-network icon sits 24 px before the clock");
        home.network = "other";
        compare(shown(), [false, false, false]);
        home.network = "wifi";
        home.wifi = true;
        compare(shown(), [true, false, false]);
        home.network = "";
        home.wifi = false;
        compare(shown(), [false, false, false]);
    }
    // §12.3: the Activity's last frame replaces the plain background behind
    // Home, near while its own card has focus and far otherwise. Focus never
    // waits for it; a missing frame keeps the normal background.
    function test_activity_background_near_and_far() {
        const layer = child("activityBackground");
        verify(!layer.visible);
        home.returnActivityId = "a";
        keyClick(Qt.Key_Right); focused("entry-b");
        keyClick(Qt.Key_Left); focused("entry-a");
        verify(!layer.visible);
        home.activitySource = Qt.resolvedUrl("fixture-glow.svg");
        verify(layer.visible);
        compare(layer.near, true);
        keyClick(Qt.Key_Right); focused("entry-b");
        compare(layer.near, false);
        keyClick(Qt.Key_Left); focused("entry-a");
        compare(layer.near, true);
        keyClick(Qt.Key_Menu); focused("nav-0");
        compare(layer.near, false);
        keyClick(Qt.Key_Down); keyClick(Qt.Key_Return);
        compare(home.screen, "library");
        verify(!layer.visible);
        home.screen = "home";
        home.activitySource = "";
        verify(!layer.visible);
    }
    // A Return Activity verified as a browser service is the current-service
    // card: focusing it brings the background near too.
    function test_activity_background_near_for_a_web_service() {
        const layer = child("activityBackground");
        home.returnActivityId = "a";
        home.activitySource = Qt.resolvedUrl("fixture-glow.svg");
        home.continueEntries = [{id: "a", title: "Return"}, {id: "b", title: "Second"}];
        home.showHome(); focused("entry-a");
        // As in Main.qml: the verified service replaces the opaque entry.
        home.currentServiceId = "tab";
        home.currentServiceTitle = "Page";
        home.returnIsWebService = true;
        home.continueEntries = [{id: "b", title: "Second"}];
        focused("entry-current-service");
        compare(layer.near, true);
        keyClick(Qt.Key_Right); focused("entry-b");
        compare(layer.near, false);
        keyClick(Qt.Key_Left); focused("entry-current-service");
        compare(layer.near, true);
        // Not a verified Return service: the card is not the Activity.
        home.returnIsWebService = false;
        compare(layer.near, false);
    }
    function test_open_services_navigation_item() {
        keyClick(Qt.Key_Menu);
        focused("nav-0");
        for (let i = 0; i < 5; ++i) keyClick(Qt.Key_Down);
        focused("nav-5");
        compare(child("nav-5").text, "Open services");
        const hiddenBadge = findChild(home, "openServicesBadge");
        verify(hiddenBadge !== null);
        compare(hiddenBadge.visible, false);
        home.openServices = openTabs(4);
        home.currentServiceTitle = "Page";
        compare(child("openServicesBadge").visible, true);
        compare(child("openServicesCount").text, "4");
        compare(child("openServicesSubline").text, "On screen: Page");
        keyClick(Qt.Key_Return);
        compare(services.count, 1);
        compare(home.navOpen, false);
        home.openServices = [];
        home.currentServiceTitle = "";
        keyClick(Qt.Key_Menu);
        for (let i = 0; i < 5; ++i) keyClick(Qt.Key_Down);
        focused("nav-5");
        compare(child("openServicesBadge").visible, false);
    }
    // Review of #777: a held Menu on a web shortcut keeps Menu's meaning
    // (navigation here, the editor in Applications), not the tile sheet.
    function test_long_menu_on_a_web_shortcut_keeps_menu() {
        home.actionsEnabled = true;
        home.favoriteEntries = [{id: "w", title: "Site", pinned: true, providerId: "fixture", webShortcut: true}];
        child("entry-w").forceActiveFocus(); focused("entry-w");
        keyPress(Qt.Key_Menu); wait(750); keyRelease(Qt.Key_Menu);
        tryCompare(home, "navOpen", true);
        verify(!home.tileActionsOpen);
    }
    // Review of #777, CL-9: a tile whose window is closing shows the busy
    // mark in place of the running dot.
    function test_closing_tile_replaces_the_running_dot() {
        home.favoriteEntries = [{id: "f", title: "Favorite", providerId: "fixture", running: true, runningId: "w9"}];
        const tile = child("entry-f");
        verify(findChild(tile, "emberDot").visible);
        verify(!findChild(tile, "closingMark").visible);
        home.closingIds = ["w9"];
        verify(!findChild(tile, "emberDot").visible);
        verify(findChild(tile, "closingMark").visible);
        home.closingIds = [];
        verify(findChild(tile, "emberDot").visible);
    }
    function test_web_shortcut_open_dot_and_unavailable() {
        home.favoriteEntries = [
            {id: "f", title: "Favorite", monogram: "F", webShortcut: true},
            {id: "g", title: "App", monogram: "A"}
        ];
        home.openShortcutIds = ["f"];
        keyClick(Qt.Key_Down);
        focused("entry-f");
        const dot = findChild(child("entry-f"), "emberDot");
        verify(dot !== null);
        compare(dot.visible, true);
        compare(findChild(child("entry-g"), "emberDot").visible, false);
        home.browserUnavailable = true;
        compare(child("browserStatusChip").visible, true);
        compare(child("entry-f").opacity, 0.4);
        compare(child("entry-f").subtitle, "Unavailable");
        // The neighbour is in the lit shelf row, so it recedes to 0.82
        // without a plate (#725, #741).
        compare(child("entry-g").opacity, Ui.Theme.rowLitBrightness);
        keyClick(Qt.Key_Return);
        compare(services.count, 1);
        compare(entries.count, 0);
        keyClick(Qt.Key_Right);
        focused("entry-g");
        keyClick(Qt.Key_Return);
        compare(entries.count, 1);
        compare(entries.signalArguments[0][0], "g");
    }

    function test_favorites_shelf_and_new_title_card() {
        home.favoriteEntries = [
            {id: "f", title: "Northwind", running: true, iconSource: ""},
            {id: "long", title: "A very long favourite name that must stay on one line and ellipsize past the shelf"}
        ];
        keyClick(Qt.Key_Down);
        focused("entry-f");
        const tile = child("entry-f");
        compare(tile.height, 88);
        compare(tile.focusLift, -4);
        compare(tile.shapeRole, "container");
        // Focus gives this name a container plate. The name beside it stays
        // plateless and only recedes with the lit row.
        tryVerify(() => Math.abs(tile.background.color.a - Ui.Theme.plateContainer.a) < 0.02);
        const beside = child("entry-long");
        // The plate fades out; wait until the resting colour is clear.
        tryVerify(() => beside.background.color.a < 0.01);
        tryVerify(() => findChild(beside, "rowShade").opacity < 0.01);
        compare(beside.opacity, Ui.Theme.rowLitBrightness);
        compare(findChild(tile, "applicationFallback").visible, false);
        compare(findChild(tile, "applicationChip").visible, false);
        const dot = findChild(tile, "emberDot");
        const title = findChild(tile, "tileTitle");
        verify(dot.visible);
        verify(dot.x >= title.x + title.width - 1);
        const name = findChild(child("entry-long"), "tileTitle");
        verify(name.width <= 360);
        // Left at the first shelf name still opens navigation.
        keyClick(Qt.Key_Left);
        focused("nav-0");
        keyClick(Qt.Key_Escape);
        focused("entry-f");
        const card = child("entry-n");
        const plateTitle = findChild(card, "titleCardTitle");
        compare(plateTitle.text, "New");
        tryCompare(Ui.Theme.playfair, "status", FontLoader.Ready);
        compare(plateTitle.font.family, "Playfair Display");
        compare(plateTitle.font.weight, 600);
        compare(plateTitle.font.features["lnum"], 1);
    }

    // Over an Activity the floor takes its identity hue instead of switching
    // off, and the near state darkens the header band and the bottom edge
    // (owner decisions on #756, ADR-0140).
    function test_floor_and_bands_over_an_activity() {
        home.ambientEnabled = true;
        home.continueEntries = [{id: "a", title: "Player", running: true}];
        home.returnActivityId = "a";
        home.activitySource = Qt.resolvedUrl("../../apps/arinn-shell/gallery/fixture-artwork.svg");
        home.ambientSuppressed = true;
        const glow = child("ambientGlow");
        verify(glow.lit);
        // Without the owning application the warm hearth stays: the opaque
        // Return token is never hashed into a hue.
        compare(glow.floorTint.a, 0);
        home.returnActivityIdentity = "provider:player";
        verify(glow.floorTint.a > 0);
        verify(Math.abs(glow.floorBaseHue - Ui.Theme.toOklch(Qt.tint(Ui.Theme.identityColor("provider:player"), "transparent")).h) < 0.5);
        child("entry-a").forceActiveFocus(); focused("entry-a");
        tryCompare(home, "activityNear", true);
        const background = child("activityBackground");
        compare(findChild(background, "activityTopBand").visible, true);
        compare(findChild(background, "activityBottomBand").visible, true);
        home.ambientSuppressed = false;
        compare(glow.floorTint.a, 0);
    }

    // An icon that never loads leaves no empty square on the shelf; one that
    // loads gets its chip (D-10, #756 C18).
    function test_shelf_chip_only_for_a_loaded_icon() {
        home.favoriteEntries = [
            {id: "missing", title: "Missing", iconSource: Qt.resolvedUrl("does-not-exist.png")},
            {id: "loaded", title: "Loaded", iconSource: Qt.resolvedUrl("../../apps/arinn-shell/gallery/fixture-artwork.svg")}
        ];
        const missing = child("entry-missing");
        const loaded = child("entry-loaded");
        tryCompare(loaded, "iconReady", true);
        compare(findChild(loaded, "applicationChip").visible, true);
        wait(50);
        compare(missing.iconReady, false);
        compare(findChild(missing, "applicationChip").visible, false);
        compare(findChild(missing, "tileTitle").x, 16);
    }

    function test_navigation_is_a_full_height_edge_panel() {
        home.openNavigation();
        focused("nav-0");
        const panel = child("navigationPanel");
        compare(panel.width, 660);
        compare(panel.height, home.height);
        verify(child("nav-1").background.color.a < 0.01);
        const dot = findChild(child("nav-0"), "navCurrentDot");
        verify(dot.visible);
        verify(dot.x < 0);
        compare(findChild(child("nav-1"), "navCurrentDot").visible, false);
        verify(child("navigationHairline").y > child("nav-4").y);
        verify(child("navigationHairline").y < child("nav-5").y);
        const power = child("nav-7");
        const close = child("nav-8");
        verify(power.y > child("nav-5").y);
        verify(close.y > power.y);
        verify(close.mapToItem(panel, 0, close.height).y <= panel.height);
    }

    function test_application_tiles_have_identity_light() {
        home.applicationEntries = [
            {id: "app", title: "Northwind", visualIdentity: "north"},
            {id: "app2", title: "Harbor", visualIdentity: "harbor"}
        ];
        home.selectSection(3);
        focused("entry-app");
        const tile = child("entry-app");
        compare(tile.width, 300);
        compare(tile.height, 168);
        compare(findChild(tile, "applicationChip").width, 64);
        const lit = findChild(tile, "identityGlow");
        const dim = findChild(child("entry-app2"), "identityGlow");
        verify(lit !== null && dim !== null);
        tryCompare(lit, "opacity", 1);
        compare(dim.opacity, 0.5);
        compare(findChild(tile, "applicationFallback").visible, true);
        verify(Qt.colorEqual(findChild(tile, "applicationChip").color, Ui.Theme.chip));
    }
    // Review of #777: navigation opened from the Running screen focuses
    // Running; the tile sheet opens for Close while favourites are off.
    function test_running_screen_navigation_and_sheet_without_favorites() {
        home.showRunning();
        compare(home.screen, "running");
        home.openNavigation();
        focused("nav-6");
        home.closeNavigation();
        home.showHome();
        home.actionsEnabled = false;
        home.favoriteEntries = [{id: "f", title: "Favorite", providerId: "fixture", running: true, runningId: "w"}];
        child("entry-f").forceActiveFocus(); focused("entry-f");
        home.openTileActions("f");
        verify(home.tileActionsOpen);
        focused("closeAppAction");
        verify(!child("favoriteAction").enabled);
        keyClick(Qt.Key_Escape);
        // Review of #777: with favourites unavailable too, Close comes
        // before Refresh list, in the sheet's order.
        home.favoriteError = "Favorites unavailable. Refresh the list before editing.";
        home.openTileActions("f");
        verify(child("favoriteRefresh").visible);
        focused("closeAppAction");
        keyClick(Qt.Key_Escape);
        home.favoriteError = "";
        // Nothing to offer: no sheet.
        home.favoriteEntries = [{id: "g", title: "Plain", providerId: "fixture"}];
        home.openTileActions("g");
        verify(!home.tileActionsOpen);
    }
    // Review of #777: the "no longer available" notice is skipped only for
    // the window the close flow closed, not for any other activity.
    function test_activity_notice_skipped_only_for_the_closed_window() {
        home.returnActivityId = "a";
        home.activityWindowId = "w-a";
        home.closedWindowIds = ["w-other"];
        home.returnActivityId = "";
        verify(child("activityNotice").visible);
        child("activityNotice").visible = false;
        home.returnActivityId = "a";
        home.activityWindowId = "w-a";
        home.closedWindowIds = ["w-a"];
        home.returnActivityId = "";
        verify(!child("activityNotice").visible);
        // A window Arinn cannot close comes on screen after the closed one:
        // it has no Close, and its own disappearance still gets the notice.
        home.returnActivityId = "a";
        home.activityTerminable = false;
        home.activityWindowId = "w-b";
        verify(findChild(home, "entry-close:w-b") === null);
        home.returnActivityId = "";
        verify(child("activityNotice").visible);
        child("activityNotice").visible = false;
        // Return moves on to a browser activity after the closed window:
        // its disappearance still gets the notice.
        home.returnActivityId = "a";
        home.activityTerminable = true;
        home.activityWindowId = "w-a";
        home.closedWindowIds = ["w-a"];
        home.activityWindowId = "";
        home.returnActivityId = "tab";
        home.returnActivityId = "";
        verify(child("activityNotice").visible);
    }

    // #756 C17: the page under the navigation is darkened, not made
    // see-through. The software renderer keeps the veil without the blur.
    function test_navigation_dims_the_page_instead_of_fading_it() {
        const stage = child("homeStage");
        const dim = child("navigationDim");
        compare(dim.opacity, 0);
        home.openNavigation();
        focused("nav-0");
        compare(stage.opacity, 1);
        tryCompare(dim, "opacity", 0.55);
        verify(dim.visible);
        compare(home.navBlurAvailable, false);
        compare(stage.layer.enabled, false);
        home.closeNavigation();
        tryCompare(dim, "opacity", 0);
        verify(!dim.visible);
    }
    function sectionFixture() {
        home.shortcutManagement = true;
        const apps = [];
        for (const group of ["online", "games", "media", "other"])
            for (let i = 0; i < 3; ++i)
                apps.push({id: group + i, title: group + " " + i, group: group === "other" ? "" : group});
        home.applicationEntries = apps;
        home.runningEntries = [{id: "window1", title: "Window"}];
        home.selectSection(3);
        focused("entry-online0");
    }
    // #756 A9, C25, #740: every focusable in Applications is revealed
    // between the header band and the bottom edge, and nothing scrolls
    // under the lockup at full opacity.
    function test_applications_reveal_every_focusable_below_the_header() {
        sectionFixture();
        const names = ["entry-games0", "entry-media0", "entry-other0", "addApplication",
                       "entry-window1", "sectionBack"];
        for (const name of names) {
            keyClick(Qt.Key_Down);
            focused(name);
            const item = child(name);
            tryVerify(() => {
                const top = item.mapToItem(home, 0, 0).y;
                const bottom = item.mapToItem(home, 0, item.height).y;
                return top >= home.headerClearance + home.headerFade - 1 && bottom <= home.height - 48;
            }, 2000, name + " must be on screen below the header");
            // Whatever holds it is fully shown, so it is not inside the fade.
            tryVerify(() => {
                let cursor = item, value = 1;
                while (cursor && cursor !== home) { value *= cursor.opacity; cursor = cursor.parent; }
                return value > 0.99;
            }, 2000, name + " must be fully shown");
        }
        // Scrolled down, the title is out of the header band, not under it.
        verify(home.sectionOffset > 0);
        tryVerify(() => child("sectionTitle").opacity < 0.01);
        for (let i = 0; i < 6; ++i) keyClick(Qt.Key_Up);
        focused("entry-online0");
        tryCompare(child("sectionTitle"), "opacity", 1);
        tryCompare(child("sectionDescription"), "opacity", 1);
    }
    // #756 C25: the plus and the label sit centred in the pill.
    function test_add_application_pill_content_is_centred() {
        sectionFixture();
        const pill = child("addApplication");
        const content = child("addApplicationContent");
        const centre = content.mapToItem(pill, content.width / 2, content.height / 2);
        verify(Math.abs(centre.x - pill.width / 2) < 2, "x " + centre.x);
        verify(Math.abs(centre.y - pill.height / 2) < 2, "y " + centre.y);
        const icon = child("addApplicationIcon"), label = child("addApplicationLabel");
        const iconMid = icon.mapToItem(pill, 0, icon.height / 2).y;
        const labelMid = label.mapToItem(pill, 0, label.height / 2).y;
        verify(Math.abs(iconMid - labelMid) < 2);
        verify(icon.mapToItem(pill, 0, 0).x < label.mapToItem(pill, 0, 0).x);
    }
    // #756 C27: Applications rows run to the screen edge and fade there.
    function test_application_rows_fade_at_the_screen_edge() {
        sectionFixture();
        const row = child("group-online");
        verify(row.fadeRight);
        const fade = findChild(row, "rowRightFade");
        verify(fade.visible);
        const fadeStart = fade.mapToItem(home, 0, 0).x;
        const fadeEnd = fade.mapToItem(home, fade.width, 0).x;
        compare(Math.round(fadeStart), 1920 - Ui.Theme.edgeFadeEnd);
        compare(Math.round(fadeEnd), 1920 - Ui.Theme.edgeFadeStart);
        const viewport = findChild(row, "group-onlineViewport");
        compare(Math.round(viewport.mapToItem(home, viewport.width, 0).x), 1920 - Ui.Theme.edgeFadeStart);
        // Home rows keep the safe right edge.
        verify(!child("continue").fadeRight);
    }
    // Review of #775: a pill faded into the header band takes no pointer
    // input; D-pad focus still reaches it.
    function test_faded_pills_take_no_pointer_input() {
        sectionFixture();
        const pill = child("addApplication");
        const blocker = findChild(pill, "fadedPointerBlocker");
        verify(blocker !== null);
        verify(!blocker.enabled);
        verify(pill.hoverFocusEnabled);
        // Scroll the column until the pill's top is inside the header band,
        // once the column has laid the pill out.
        tryVerify(() => pill.y > 0);
        home.sectionOffset = pill.y + home.sectionTop - home.headerClearance - 10;
        tryVerify(() => pill.opacity < 1);
        verify(blocker.enabled);
        verify(!pill.hoverFocusEnabled);
    }
}
