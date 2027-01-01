// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import QtQuick.Window
import QtTest
import "../../apps/arinn-shell/ui" as Ui
import "../../apps/arinn-shell/ui/screens/settings" as Settings

TestCase {
    id: suite
    name: "SettingsView"
    width: 1920
    height: 1080
    visible: true
    when: windowShown
    property var view
    // Keys the view leaves unhandled reach the suite, as they reach Main.qml.
    property int menuKeys: 0
    Keys.onPressed: event => { if (event.key === Qt.Key_Menu) ++menuKeys; }

    Component {
        id: factory
        Settings.SettingsView {
            categories: [
                { id: "media", title: "Media", icon: "video_library" },
                { id: "playback", title: "Playback", icon: "play_circle" },
                { id: "sound", title: "Sound", icon: "volume_up" },
                { id: "network", title: "Network", icon: "wifi" },
                { id: "applications", title: "Applications", icon: "apps" },
                { id: "appearance", title: "Appearance", icon: "palette" },
                { id: "system", title: "System", icon: "memory" }
            ]
            rows: [
                { providerId: "library", providerName: "Library", id: "scan", categoryId: "media",
                  title: "Scan folders", description: "Look for new files", type: "boolean",
                  currentValue: false, constraints: {}, enabled: true },
                { providerId: "library", providerName: "Library", id: "roots", categoryId: "media",
                  title: "Folders", description: "Places to read", type: "path",
                  currentValue: ["/videos"], constraints: { directory: false, multiple: true, maxItems: 3 },
                  enabled: true },
                { providerId: "library", providerName: "Library", id: "folder", categoryId: "media",
                  title: "Download location", description: "Where files go", type: "path",
                  currentValue: "", constraints: { directory: true, multiple: false }, enabled: true },
                { providerId: "audio", providerName: "Audio", id: "output", categoryId: "sound",
                  title: "Output", description: "Audio output", type: "enum", currentValue: "stereo",
                  constraints: { options: [{ value: "stereo", title: "Stereo" }, { value: "surround", title: "Surround" }] },
                  enabled: true },
                { providerId: "shell", providerName: "Shell", id: "label", categoryId: "applications",
                  title: "Label", description: "Shown under the icon", type: "string", currentValue: "note",
                  constraints: { maxLength: 40 }, enabled: true },
                { providerId: "shell", providerName: "Shell", id: "locked", categoryId: "applications",
                  title: "Locked", description: "Cannot be changed", type: "string", currentValue: "fixed",
                  constraints: { maxLength: 40 }, enabled: false },
                { providerId: "shell", providerName: "Shell", id: "held", categoryId: "appearance",
                  title: "Theme", description: "Appearance name", type: "string", currentValue: "dark",
                  constraints: { maxLength: 20 }, enabled: true, pending: true },
                { providerId: "shell", providerName: "Shell", id: "broken", categoryId: "appearance",
                  title: "Scale", description: "Interface scale", type: "integer", currentValue: 1,
                  constraints: { min: 1, max: 3 }, enabled: true, error: "InvalidArgument" },
                { providerId: "shell", providerName: "Shell", id: "idle", categoryId: "system",
                  title: "Idle minutes", description: "Wait before the ambient screen", type: "integer",
                  currentValue: 10, constraints: { min: 1, max: 60 }, enabled: true }
            ]
        }
    }

    SignalSpy { id: changes; signalName: "valueChangeRequested" }
    SignalSpy { id: dismissals; signalName: "dismissRequested" }
    SignalSpy { id: homes; signalName: "homeRequested" }
    SignalSpy { id: translationReloads; signalName: "translationsReloadRequested" }

    function child(name) {
        const item = findChild(view, name);
        verify(item !== null, name);
        return item;
    }
    function focused(name) {
        tryCompare(child(name), "activeFocus", true, 5000, name);
    }
    function insideView(item) {
        let current = item;
        while (current) {
            if (current === view) return true;
            current = current.parent;
        }
        return false;
    }
    function windowFocus() {
        const window = view.Window.window;
        verify(window !== null);
        return window.activeFocusItem;
    }
    function createView() {
        mouseMove(suite, 10, 10);
        view = createTemporaryObject(factory, suite);
        verify(view);
        changes.target = view;
        changes.clear();
        dismissals.target = view;
        dismissals.clear();
        homes.target = view;
        homes.clear();
        focused("category-media");
    }
    function init() { createView(); }
    function test_row_uses_shared_activation_and_state_guards() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        const row = child("setting-library-scan");
        row.busy = true;
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        row.busy = false;
        keyPress(Qt.Key_Return);
        compare(changes.count, 0);
        keyRelease(Qt.Key_Return);
        compare(changes.count, 1);
        keyRelease(Qt.Key_Return);
        compare(changes.count, 1);
    }
    function cleanup() {
        changes.target = null;
        dismissals.target = null;
        homes.target = null;
        view = null;
    }
    function down(steps) {
        for (let i = 0; i < steps; ++i) keyClick(Qt.Key_Down);
    }
    function copyRows(mutate) {
        const next = [];
        for (let i = 0; i < view.rows.length; ++i) {
            const row = Object.assign({}, view.rows[i]);
            if (mutate) mutate(row);
            next.push(row);
        }
        return next;
    }

    function test_category_focus() {
        focused("category-media");
        keyClick(Qt.Key_Down);
        focused("category-playback");
        keyClick(Qt.Key_Right);
        focused("category-playback");
        compare(child("emptyPane").visible, true);
        keyClick(Qt.Key_Down);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        focused("setting-audio-output");
        compare(child("category-dot-sound").opacity, 1);
        compare(child("category-dot-sound").color, Ui.Theme.ember);
        verify(insideView(windowFocus()));
        keyClick(Qt.Key_Left);
        focused("category-sound");
        keyClick(Qt.Key_Left);
        focused("category-sound");
        down(4);
        focused("category-system");
        keyClick(Qt.Key_Down);
        focused("category-system");
        keyClick(Qt.Key_Right);
        focused("setting-shell-idle");
        keyClick(Qt.Key_Right);
        focused("setting-shell-idle");
        keyClick(Qt.Key_Down);
        focused("setting-shell-idle");
        keyClick(Qt.Key_Left);
        focused("category-system");
        for (let step = 0; step < 8; ++step) keyClick(Qt.Key_Up);
        focused("category-media");
        keyClick(Qt.Key_Up);
        focused("category-media");
        verify(insideView(windowFocus()));
    }

    function texts(item) {
        let found = [];
        if (!item) return found;
        if (item.text !== undefined && item.visible) found.push(String(item.text));
        for (let i = 0; i < item.children.length; ++i)
            found = found.concat(texts(item.children[i]));
        return found;
    }

    // #566: handoff 14 / se-lf-1.
    function test_rows_hints_and_icons_follow_the_handoff() {
        // At rest a row is title and description; the provider shows on focus.
        const provider = child("provider-library-scan");
        compare(provider.visible, false);
        compare(child("settingsHints").visible, false);
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        tryCompare(provider, "visible", true);
        compare(provider.text, "Library");
        // The key hints show while a row has focus.
        const hints = child("settingsHints");
        tryCompare(hints, "visible", true);
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
        compare(texts(child("settingsHint-1")), ["Back", "To sections"]);
        compare(Math.round(hints.mapToItem(view, 0, 0).x), 120);
        keyClick(Qt.Key_Left);
        focused("category-media");
        tryCompare(provider, "visible", false);
        tryCompare(hints, "visible", false);
        // Category icons are filled: inside play_circle, left of its cut-out
        // triangle, the icon is ink, where the old outline was hollow.
        const icon = child("categoryIcon-playback");
        compare(icon.width, 38);
        verify(waitForRendering(icon));
        tryVerify(() => {
            const at = icon.mapToItem(suite, 12, 19);
            const pixels = grabImage(suite);
            return pixels.red(Math.round(at.x), Math.round(at.y)) > 120;
        }, 5000, "the playback icon is not filled");
    }

    // ED-2: on a row that cannot be changed now the hint says so.
    function test_locked_row_hint() {
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
        keyClick(Qt.Key_Down);
        focused("setting-shell-locked");
        tryCompare(child("settingsHints"), "visible", true);
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
        // A row that is still saving cannot be edited either.
        view.rows = copyRows(row => { if (row.id === "label") row.pending = true; });
        keyClick(Qt.Key_Up);
        focused("setting-shell-label");
        tryCompare(child("settingsHint-0"), "visible", true);
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
        view.rows = copyRows(row => { if (row.id === "label") row.pending = false; });
        keyClick(Qt.Key_Down);
        focused("setting-shell-locked");
        keyClick(Qt.Key_Up);
        focused("setting-shell-label");
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
    }

    // OK does nothing on an unsupported value or an unknown type.
    function test_unsupported_value_hint() {
        view.rows = [
            {providerId: "p", providerName: "P", id: "flag", categoryId: "media", title: "Flag",
             type: "boolean", currentValue: "maybe", constraints: {}, enabled: true},
            {providerId: "p", providerName: "P", id: "count", categoryId: "media", title: "Count",
             type: "integer", currentValue: "many", constraints: {min: 0, max: 9}, enabled: true},
            {providerId: "p", providerName: "P", id: "mode", categoryId: "media", title: "Mode",
             type: "enum", currentValue: "gone", constraints: {options: [{value: "a", title: "A"}]}, enabled: true},
            {providerId: "p", providerName: "P", id: "odd", categoryId: "media", title: "Odd",
             type: "colour", currentValue: "red", constraints: {}, enabled: true}
        ];
        keyClick(Qt.Key_Right);
        focused("setting-p-flag");
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
        keyClick(Qt.Key_Down);
        focused("setting-p-count");
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
        // An enum with an unknown value still opens its options.
        keyClick(Qt.Key_Down);
        focused("setting-p-mode");
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
        keyClick(Qt.Key_Down);
        focused("setting-p-odd");
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
    }

    // LF-5: Add on a full path list stays focusable but does nothing.
    function test_full_path_list_add_hint() {
        view.rows = [{providerId: "library", providerName: "Library", id: "roots", categoryId: "media",
                      title: "Folders", description: "Places to read", type: "path",
                      currentValue: ["/a", "/b"], constraints: {directory: false, multiple: true, maxItems: 2},
                      enabled: true}];
        keyClick(Qt.Key_Right);
        tryVerify(() => view.detailFocused);
        compare(view.partName, "path:0");
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
        // path:0 → remove:0 → path:1 → remove:1 → add
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Right);
        compare(view.partName, "add");
        compare(texts(child("settingsHint-0")), ["OK", "Unavailable"]);
        keyClick(Qt.Key_Left);
        compare(view.partName, "remove:1");
        compare(texts(child("settingsHint-0")), ["OK", "Edit"]);
    }

    // A path list taller than the viewport scrolls to the focused field.
    function test_tall_path_list_reveals_the_focused_control() {
        const paths = [];
        for (let i = 0; i < 12; ++i) paths.push("/srv/media/folder-" + i);
        view.rows = [{providerId: "library", providerName: "Library", id: "roots", categoryId: "media",
                      title: "Folders", description: "Places to read", type: "path", currentValue: paths,
                      constraints: {directory: false, multiple: true, maxItems: 64}, enabled: true}];
        const top = child("rowFadeTop");
        const bottom = child("rowFadeBottom");
        tryCompare(bottom, "visible", true);
        keyClick(Qt.Key_Right);
        tryVerify(() => view.detailFocused);
        // path:0, remove:0, ... path:11, remove:11, add.
        for (let step = 0; step < 24; ++step) {
            keyClick(Qt.Key_Right);
            const item = windowFocus();
            verify(insideView(item));
            const itemTop = item.mapToItem(top.parent, 0, 0).y;
            const itemBottom = item.mapToItem(top.parent, 0, item.height).y;
            verify(itemTop >= top.y - 3, "step " + step + ": the focused control is above the list");
            verify(itemBottom <= bottom.y + bottom.height + 3, "step " + step + ": the focused control is below the list");
        }
        compare(view.partName, "add");
        tryCompare(bottom, "visible", false);
    }

    function test_long_rows_fade_at_the_edges() {
        const rows = [];
        for (let i = 0; i < 14; ++i)
            rows.push({providerId: "library", providerName: "Library", id: "r" + i, categoryId: "media",
                       title: "Setting " + i, description: "Row " + i, type: "boolean",
                       currentValue: false, constraints: {}, enabled: true});
        view.rows = rows;
        const top = child("rowFadeTop");
        const bottom = child("rowFadeBottom");
        keyClick(Qt.Key_Right);
        focused("setting-library-r0");
        compare(top.visible, false);
        tryCompare(bottom, "visible", true);
        compare(bottom.height, 72);
        // Moving down keeps the focused row clear of a visible mask.
        for (let i = 1; i < rows.length; ++i) {
            keyClick(Qt.Key_Down);
            focused("setting-library-r" + i);
            const row = child("setting-library-r" + i);
            const rowTop = row.mapToItem(bottom.parent, 0, 0).y;
            const rowBottom = row.mapToItem(bottom.parent, 0, row.height).y;
            if (bottom.visible)
                verify(rowBottom <= bottom.y + 3, "row " + i + " under the bottom fade");
            if (top.visible)
                verify(rowTop >= top.y + top.height - 3, "row " + i + " under the top fade");
        }
        // At the end of the list only the top mask remains.
        tryCompare(bottom, "visible", false);
        compare(top.visible, true);
    }

    // #641: a row title without a description is centred on the row, and a
    // title with a description keeps its top inset.
    function test_title_without_description_is_centred() {
        view.rows = [
            {providerId: "p", providerName: "P", id: "size", categoryId: "media", title: "Text size",
             type: "enum", currentValue: "m", constraints: {options: [{value: "m", title: "Regular"}]}, enabled: true},
            {providerId: "p", providerName: "P", id: "light", categoryId: "media", title: "Light field",
             description: "Artwork colour lights the background", type: "boolean", currentValue: true,
             constraints: {}, enabled: true}
        ];
        const row = child("setting-p-size");
        const title = child("title-p-size");
        tryVerify(() => title.height > 0 && row.height >= 112);
        const centre = title.mapToItem(row, 0, title.height / 2).y;
        verify(Math.abs(centre - row.height / 2) <= 2,
               "title centre " + centre + " in a row of " + row.height);
        const described = child("title-p-light");
        compare(Math.round(described.mapToItem(child("setting-p-light"), 0, 0).y), 20);
    }

    // #734: a long description in a toggle row wraps at least 24 px before
    // the toggle, never under it.
    function test_toggle_row_text_keeps_clear_of_the_toggle() {
        view.rows = [{providerId: "arinn", providerName: "", id: "follows", categoryId: "media",
                      title: "Light follows the time of day",
                      description: "In the evening and at night the glow is dimmer and the screen a little warmer. Off keeps the daytime look and a long tail of words to force wrapping",
                      type: "boolean", currentValue: true, constraints: {}, enabled: true}];
        keyClick(Qt.Key_Right);
        focused("setting-arinn-follows");
        const detail = child("detail-arinn-follows");
        const toggle = child("toggle-arinn-follows");
        const textRight = detail.mapToItem(view, detail.width, 0).x;
        const toggleLeft = toggle.mapToItem(view, 0, 0).x;
        verify(toggleLeft - textRight >= 24, "gap " + (toggleLeft - textRight));
        verify(detail.lineCount > 1);
        // #756 B16: Arinn's own settings have no source line.
        compare(findChild(view, "provider-arinn-follows"), null);
    }

    // Review of #779: when a reload drops a category, the selected one is
    // kept by id, or the nearest stays selected.
    function test_selected_category_survives_a_shorter_list() {
        const all = view.categories;
        verify(all.length >= 3);
        view.categoryIndex = 2;
        const kept = all[2].id;
        view.categories = all.filter((category, index) => index !== 0);
        compare(view.categories[view.categoryIndex].id, kept);
        view.categories = [all[0]];
        compare(view.categoryIndex, 0);
        verify(view.categories[view.categoryIndex] !== undefined);
        view.categories = all;
    }

    // Review of #779: the category of the focused row leaves the list; focus
    // goes to the nearest category, not to nowhere.
    function test_focus_survives_its_category_leaving() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        verify(view.detailFocused);
        const all = view.categories;
        view.rows = view.rows.filter(row => row.categoryId !== "media");
        view.categories = all.filter(category => category.id !== "media");
        tryVerify(() => !view.detailFocused);
        compare(view.focusedRowKey, "");
        focused("category-playback");
        keyClick(Qt.Key_Down);
        focused("category-sound");
    }
    // #764 C24: a list of folders is a plain row that opens the Library
    // folders screen; other path lists keep the inline list (fixture
    // `roots` is not a folder list).
    Component { id: foldersSpyFactory; SignalSpy { signalName: "foldersRequested" } }
    function test_folder_list_opens_the_library_folders_screen() {
        view.rows = [{providerId: "library", providerName: "Library", id: "dirs", categoryId: "media",
                      title: "Library folders", description: "", type: "path",
                      currentValue: ["/a", "/b"], unavailablePaths: ["/b"],
                      constraints: {directory: true, multiple: true}, enabled: true}];
        const spy = createTemporaryObject(foldersSpyFactory, suite, {target: view});
        keyClick(Qt.Key_Right);
        focused("setting-library-dirs");
        compare(findChild(view, "path-library-dirs-0"), null);
        verify(child("value-library-dirs").text.indexOf("2") >= 0);
        verify(child("value-library-dirs").text.indexOf("1 unavailable") >= 0);
        keyClick(Qt.Key_Return);
        compare(spy.count, 1);
        compare(spy.signalArguments[0][0].id, "dirs");
    }

    function test_boolean_toggle() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        compare(child("provider-library-scan").text, "Library");
        verify(findChild(view, "value-library-scan") === null);
        compare(child("knob-library-scan").x, 5);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][0], "library");
        compare(changes.signalArguments[0][1], "scan");
        compare(changes.signalArguments[0][2], true);
        compare(child("knob-library-scan").x, 5);
        compare(view.rows[0].currentValue, false);
    }

    // #329: Home leaves an editor or sheet without committing the draft.
    function test_home_from_editors_and_sheets() {
        down(6);
        focused("category-system");
        keyClick(Qt.Key_Right);
        focused("setting-shell-idle");
        keyClick(Qt.Key_Return);
        focused("integerStepper");
        keyClick(Qt.Key_Left);
        compare(child("integerValue").text, "9");
        keyClick(Qt.Key_Home);
        compare(homes.count, 1);
        compare(view.editingKey, "");
        compare(changes.count, 0);

        createView();
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        const editor = child("editor-shell-label");
        tryCompare(editor, "activeFocus", true);
        keyClick(Qt.Key_Backspace);
        keyClick(Qt.Key_Home);
        compare(homes.count, 1);
        compare(view.editingKey, "");
        compare(changes.count, 0);

        createView();
        down(2);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        focused("setting-audio-output");
        keyClick(Qt.Key_Return);
        tryCompare(view, "choosingKey", "audio-output");
        keyClick(Qt.Key_Home);
        compare(homes.count, 1);
        compare(view.choosingKey, "");
        compare(changes.count, 0);
    }

    function test_integer_sheet_bounds_unit_and_hold() {
        down(6);
        focused("category-system");
        keyClick(Qt.Key_Right);
        focused("setting-shell-idle");
        compare(child("value-shell-idle").text, "10");
        keyClick(Qt.Key_Return);
        focused("integerStepper");
        compare(child("integerValue").text, "10");
        compare(child("integerBounds").text, "min. 1 · was 10 · max. 60");
        compare(child("integerUnit").visible, false);
        keyClick(Qt.Key_Left);
        compare(child("integerValue").text, "9");
        compare(changes.count, 0);
        keyClick(Qt.Key_1);
        keyClick(Qt.Key_5);
        compare(child("integerValue").text, "15");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][0], "shell");
        compare(changes.signalArguments[0][1], "idle");
        compare(changes.signalArguments[0][2], 15);
        focused("setting-shell-idle");
        changes.clear();
        view.rows = copyRows(row => {
            if (row.id === "idle") row.constraints = { min: 1, max: 60, unit: "min", step: 5 };
        });
        compare(child("value-shell-idle").text, "10 min");
        keyClick(Qt.Key_Return);
        focused("integerStepper");
        compare(child("integerUnit").text, "min");
        view.holdMark = Date.now() - 1100;
        view.nudgeInteger(1, true);
        compare(child("integerValue").text, "60");
        compare(child("integerNote").text, "This is the maximum");
        compare(child("integerPlus").opacity, 0.3);
        view.nudgeInteger(1, false);
        compare(child("integerValue").text, "60");
        compare(changes.count, 0);
        keyClick(Qt.Key_Escape);
        focused("setting-shell-idle");
        compare(changes.count, 0);
        verify(insideView(windowFocus()));
    }

    function test_language_reload_is_a_local_action_without_a_settings_write() {
        const row = { providerId: "arinn", id: "ui_language", categoryId: "appearance", title: "Language",
            type: "enum", currentValue: "en", enabled: true,
            constraints: { options: [{ value: "en", title: "English" }, { value: "ru", title: "Русский" }] } };
        view.rows = [row];
        view.translationsAvailable = true;
        translationReloads.target = view;
        translationReloads.clear();
        view.categoryIndex = 5;
        view.focusPart(0, "main");
        focused("setting-arinn-ui_language");
        keyClick(Qt.Key_Return);
        focused("option-0");
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("option-2");
        keyClick(Qt.Key_Return);
        compare(translationReloads.count, 1);
        compare(changes.count, 0);
        compare(view.choosingKey, "arinn-ui_language");
        focused("option-2");
        // A newly discovered locale moves Reload; focus follows its identity.
        row.constraints.options.push({ value: "de", title: "Deutsch" });
        view.rows = [Object.assign({}, row)];
        focused("option-3");
        keyClick(Qt.Key_Return);
        compare(translationReloads.count, 2);
        compare(changes.count, 0);
        row.constraints.options = row.constraints.options.slice(0, 2);
        view.rows = [Object.assign({}, row)];
        focused("option-2");
        keyClick(Qt.Key_Escape);
        focused("setting-arinn-ui_language");
        compare(row.currentValue, "en");
    }

    function test_enum_option_list() {
        down(2);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        focused("setting-audio-output");
        compare(child("value-audio-output").text, "Stereo");
        verify(child("chevron-audio-output").visible);
        keyClick(Qt.Key_Return);
        focused("option-0");
        keyClick(Qt.Key_Down);
        focused("option-1");
        keyClick(Qt.Key_Down);
        focused("option-1");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][0], "audio");
        compare(changes.signalArguments[0][1], "output");
        compare(changes.signalArguments[0][2], "surround");
        focused("setting-audio-output");
        compare(child("value-audio-output").text, "Stereo");
        changes.clear();
        keyClick(Qt.Key_Return);
        focused("option-0");
        keyClick(Qt.Key_Escape);
        compare(changes.count, 0);
        focused("setting-audio-output");
        verify(insideView(windowFocus()));
    }

    function test_string_and_path_text() {
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        const editor = child("editor-shell-label");
        tryCompare(editor, "visible", true);
        tryCompare(editor, "activeFocus", true);
        compare(editor.text, "note");
        keyClick(Qt.Key_Backspace);
        compare(editor.text, "not");
        compare(view.editingKey, "shell-label");
        compare(changes.count, 0);
        compare(dismissals.count, 0);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][2], "not");
        focused("setting-shell-label");
        changes.clear();
        keyClick(Qt.Key_Left);
        focused("category-applications");
        for (let step = 0; step < 4; ++step) keyClick(Qt.Key_Up);
        focused("category-media");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        compare(child("value-library-folder").text, "Not set");
        keyClick(Qt.Key_Return);
        const pathEditor = child("editor-library-folder");
        tryCompare(pathEditor, "activeFocus", true);
        keyClick(Qt.Key_Slash);
        keyClick(Qt.Key_A);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "folder");
        compare(changes.signalArguments[0][2], "/a");
        verify(insideView(windowFocus()));
    }

    function test_path_list() {
        focused("category-media");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Right);
        focused("remove-library-roots-0");
        keyClick(Qt.Key_Right);
        focused("add-library-roots");
        keyClick(Qt.Key_Return);
        const editor = child("editor-library-roots-add");
        tryCompare(editor, "activeFocus", true);
        keyClick(Qt.Key_Slash);
        keyClick(Qt.Key_E);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][0], "library");
        compare(changes.signalArguments[0][1], "roots");
        compare(changes.signalArguments[0][2].length, 2);
        compare(changes.signalArguments[0][2][0], "/videos");
        compare(changes.signalArguments[0][2][1], "/e");
        focused("path-library-roots-0");
        changes.clear();
        keyClick(Qt.Key_Right);
        focused("remove-library-roots-0");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][2].length, 0);
        keyClick(Qt.Key_Left);
        keyClick(Qt.Key_Left);
        focused("category-media");
        verify(insideView(windowFocus()));
    }

    // #540 (spec §5.6, ADR-0071, handoff LF-4): a folder the library provider
    // reports unavailable stays in place with its note, is still removable,
    // and returns to normal when the provider reports it again.
    function test_unavailable_folder() {
        view.rows = copyRows(row => {
            if (row.id === "roots") {
                row.currentValue = ["/videos", "/mnt/share"];
                row.unavailablePaths = ["/mnt/share"];
            }
        });
        focused("category-media");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        verify(!child("pathNote-library-roots-0").visible);
        compare(child("path-library-roots-0").height, 72);
        const note = child("pathNote-library-roots-1");
        verify(note.visible);
        compare(note.text, "Unavailable. Its titles stay in the library as unavailable.");
        compare(note.color, Ui.Theme.error);
        verify(child("path-library-roots-1").height > 72);
        compare(child("remove-library-roots-1").height, child("path-library-roots-1").height);
        // Remove still works; it only takes the folder out of the setting.
        keyClick(Qt.Key_Right);
        focused("remove-library-roots-0");
        keyClick(Qt.Key_Right);
        focused("path-library-roots-1");
        keyClick(Qt.Key_Right);
        focused("remove-library-roots-1");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "roots");
        compare(changes.signalArguments[0][2].length, 1);
        compare(changes.signalArguments[0][2][0], "/videos");
        // The share is back: the provider no longer reports it.
        view.rows = copyRows(row => { if (row.id === "roots") row.unavailablePaths = []; });
        tryCompare(child("pathNote-library-roots-1"), "visible", false);
        compare(child("path-library-roots-1").height, 72);
    }

    function test_disabled_pending_and_error() {
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("setting-shell-locked");
        compare(child("value-shell-locked").text, "fixed");
        compare(child("detail-shell-locked").text, "Cannot be changed now");
        compare(child("lock-shell-locked").visible, true);
        verify(findChild(view, "chevron-shell-locked") === null);
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        keyClick(Qt.Key_Left);
        focused("category-applications");
        keyClick(Qt.Key_Down);
        focused("category-appearance");
        keyClick(Qt.Key_Right);
        focused("setting-shell-held");
        compare(child("pending-shell-held").text, "Saving…");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        keyClick(Qt.Key_Down);
        focused("setting-shell-broken");
        compare(child("error-shell-broken").text, "This value is not accepted.");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        compare(child("error-shell-broken").color, Ui.Theme.error);
        verify(insideView(windowFocus()));
    }

    function test_string_rejects_overlong_draft() {
        down(4);
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        const editor = child("editor-shell-label");
        tryCompare(editor, "activeFocus", true);
        for (let i = 0; i < 40; ++i) keyClick(Qt.Key_A);
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        tryCompare(editor, "activeFocus", true);
        keyClick(Qt.Key_Escape);
        focused("setting-shell-label");
        compare(child("value-shell-label").text, "note");
    }

    function test_back_key() {
        focused("category-media");
        keyClick(Qt.Key_Back);
        compare(dismissals.count, 1);
        focused("category-media");
        dismissals.clear();
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Back);
        focused("category-media");
        compare(dismissals.count, 0);
        verify(insideView(windowFocus()));
    }

    function test_focus_survives_row_republish() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        view.rows = copyRows(row => { if (row.id === "scan") row.pending = true; });
        focused("setting-library-scan");
        verify(windowFocus() !== view);
        view.rows = copyRows(row => { if (row.id === "scan") row.pending = false; });
        focused("setting-library-scan");
        verify(windowFocus() !== view);
        keyClick(Qt.Key_Return);
        compare(changes.count, 2);
    }

    function test_pending_boolean_select_does_nothing() {
        view.rows = copyRows(row => { if (row.id === "scan") row.pending = true; });
        focused("category-media");
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        compare(child("pending-library-scan").text, "Saving…");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
    }

    function test_unavailable_screen() {
        view.screenState = "unavailable";
        tryCompare(child("screenStatus"), "visible", true);
        compare(child("screenStatus").kind, "unavailable");
        // #742: categories stay so System → About can be opened. The cover
        // sits on the detail area of every section except System.
        compare(child("category-media").parent.visible, true);
        const action = findChild(child("screenStatus"), "statusAction");
        verify(action !== null);
        compare(action.visible, true);
        keyClick(Qt.Key_Back);
        compare(dismissals.count, 1);
        verify(insideView(windowFocus()));
    }

    function test_enum_paging() {
        down(2);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        const options = [];
        for (let i = 0; i < 8; ++i)
            options.push({
                value: "o" + i,
                title: i === 2 ? "A long option title that wraps onto a second line instead of being cut off" : ("Option " + i)
            });
        view.rows = copyRows(row => {
            if (row.id === "output") {
                row.currentValue = "o0";
                row.constraints = { options: options };
            }
        });
        focused("setting-audio-output");
        keyClick(Qt.Key_Return);
        focused("option-0");
        compare(child("optionPosition").text, "1 of 8");
        verify(child("option-2").height > 104);
        keyClick(Qt.Key_PageDown);
        focused("option-6");
        compare(child("optionPosition").text, "7 of 8");
        realKeys.send(view, Qt.Key_ChannelUp);
        focused("option-0");
        keyClick(Qt.Key_Escape);
        compare(changes.count, 0);
        focused("setting-audio-output");
        verify(insideView(windowFocus()));
    }

    // The Flickable that scrolls an option: the nearest ancestor with contentY.
    function optionViewport(item) {
        let current = item.parent;
        while (current && current.contentY === undefined)
            current = current.parent;
        verify(current !== null, "option viewport");
        return current;
    }
    // The option lies wholly inside the sheet's visible part. Returns how far
    // its middle is from the viewport's middle.
    function optionShown(index) {
        const item = child("option-" + index);
        const flick = optionViewport(item);
        const top = item.mapToItem(flick, 0, 0).y;
        verify(top >= 0 && top + item.height <= flick.height,
               "option-" + index + " at " + top + " in a viewport of " + flick.height
               + " (contentY " + flick.contentY + ")");
        return top + item.height / 2 - flick.height / 2;
    }

    // #537 (handoff EN-2): a long choice sheet opens on the current option,
    // scrolled so it is on screen and centred, not at the top of the list
    // with the focused option out of sight. Moving keeps it on screen.
    function test_long_enum_opens_on_the_current_option() {
        down(2);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        const options = [];
        for (let i = 0; i < 64; ++i)
            options.push({ value: "o" + i, title: "Option " + i });
        view.rows = copyRows(row => {
            if (row.id === "output") {
                row.currentValue = "o44";
                row.constraints = { options: options };
            }
        });
        focused("setting-audio-output");
        keyClick(Qt.Key_Return);
        focused("option-44");
        compare(child("optionPosition").text, "45 of 64");
        // Centred: the option's middle is within one option of the middle.
        verify(Math.abs(optionShown(44)) <= child("option-44").height);
        // The remote's arrows and paging keep the focused option on screen.
        keyClick(Qt.Key_Down);
        focused("option-45");
        optionShown(45);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        focused("option-43");
        optionShown(43);
        for (let i = 0; i < 4; ++i)
            keyClick(Qt.Key_PageDown);
        focused("option-63");
        optionShown(63);
        compare(child("optionPosition").text, "64 of 64");
        for (let i = 0; i < 11; ++i)
            keyClick(Qt.Key_PageUp);
        focused("option-0");
        optionShown(0);
        keyClick(Qt.Key_Escape);
        focused("setting-audio-output");
        compare(changes.count, 0);
        // Opened again on another value, it goes straight to that option.
        view.rows = copyRows(row => { if (row.id === "output") row.currentValue = "o20"; });
        focused("setting-audio-output");
        keyClick(Qt.Key_Return);
        focused("option-20");
        verify(Math.abs(optionShown(20)) <= child("option-20").height);
        keyClick(Qt.Key_Escape);
        focused("setting-audio-output");
        compare(changes.count, 0);
    }

    function keyAt(row, column) { return child("keyboardKey-" + row + "-" + column); }

    // STR-2 is no longer a dead end: without a hardware keyboard, the remote
    // types through the on-screen keyboard (KB-4, ADR-0103).
    function test_string_without_keyboard() {
        view.keyboardAvailable = false;
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        focused("stringKeyboard");
        verify(child("stringSave").visible);
        child("stringOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "stringTyping", true);
        focused("keyboardKeys");
        compare(child("stringTypingInput").text, "note");
        // No context row: the fifth key of the middle letter row.
        tryCompare(keyAt(1, 4), "focused", true);
        keyClick(Qt.Key_Return);
        compare(child("editor-shell-label").text, "noteg");
        // Back returns to the sheet's keyboard button without saving.
        keyClick(Qt.Key_Escape);
        tryCompare(view, "stringTyping", false);
        focused("stringKeyboard");
        compare(changes.count, 0);
        // A key from a hardware keyboard still wakes the field.
        keyClick(Qt.Key_A);
        focused("editor-shell-label");
        compare(child("editor-shell-label").text, "notega");
        verify(insideView(windowFocus()));
    }

    function test_string_panel_saves_with_its_main_key() {
        down(4);
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        focused("editor-shell-label");
        keyClick(Qt.Key_End);
        keyClick(Qt.Key_Right);
        focused("stringKeyboard");
        child("stringOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "stringTyping", true);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        for (let i = 0; i < 8; ++i) keyClick(Qt.Key_Right);
        tryCompare(keyAt(3, 7), "focused", true);
        compare(keyAt(3, 7).modelData.label, "Save");
        keyClick(Qt.Key_Escape);
        tryCompare(view, "stringTyping", false);
        compare(changes.count, 0);
        keyClick(Qt.Key_Return);
        tryCompare(view, "stringTyping", true);
        tryCompare(keyAt(3, 7), "focused", true);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][2], "note");
        tryCompare(view, "stringTyping", false);
    }

    function test_string_panel_counter_and_limit() {
        down(4);
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        focused("editor-shell-label");
        keyClick(Qt.Key_End);
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Return);
        tryCompare(view, "stringTyping", true);
        const input = child("stringTypingInput");
        const counter = child("stringTypingCounter");
        // The fixture allows 40 characters: the counter shows from 30.
        input.text = "a".repeat(29);
        verify(!counter.visible);
        const fullWidth = input.width;
        input.text = "a".repeat(30);
        verify(counter.visible);
        compare(counter.text, "30 / 40");
        // The field ends before the counter, so the caret is never under it.
        verify(input.width < fullWidth);
        verify(input.mapToItem(null, input.width, 0).x
               <= counter.mapToItem(null, 0, 0).x);
        // The limit counts characters, as the settings contract does: an
        // emoji outside the BMP is one character, not two UTF-16 units.
        input.text = "a".repeat(39);
        child("stringOnScreenKeyboard").insertText("\u{1F600}");
        compare([...input.text].length, 40);
        compare(counter.color, Qt.color("#E8474F"));
        // Input past the limit is ignored.
        child("stringOnScreenKeyboard").insertText("b");
        compare([...input.text].length, 40);
        compare([...view.editingDraft].length, 40);
        // Key text outside the BMP counts as typed text for every handler in
        // the sheet and the layer (QtTest cannot send it as a key).
        verify(view.printable("\u{1F600}"));
        verify(view.printable("a"));
        verify(!view.printable("\u0001"));
        verify(!view.printable(""));
        // Menu is left to the shell's navigation, as on every screen.
        suite.menuKeys = 0;
        keyClick(Qt.Key_Menu);
        compare(suite.menuKeys, 1);
        verify(view.stringTyping);
        keyClick(Qt.Key_Home);
        tryCompare(view, "stringTyping", false);
        compare(changes.count, 0);
    }

    // The path panel's own items: the string panel uses the same names.
    function pathKeyAt(row, column) {
        const item = findChild(child("pathOnScreenKeyboard"), "keyboardKey-" + row + "-" + column);
        verify(item !== null, row + "-" + column);
        return item;
    }
    function pathKeysFocused() {
        const keys = findChild(child("pathOnScreenKeyboard"), "keyboardKeys");
        verify(keys !== null);
        tryCompare(keys, "activeFocus", true);
    }
    // Moves the path panel's focus along its current row to a labelled key.
    function moveToPathKey(label) {
        const model = child("pathOnScreenKeyboard").model;
        const keys = model.rows[model.row];
        let column = -1;
        for (let i = 0; i < keys.length; ++i)
            if (keys[i].label === label) column = i;
        verify(column >= 0, label);
        for (let step = 0; step < 12 && model.column > column; ++step) keyClick(Qt.Key_Left);
        for (let step = 0; step < 12 && model.column < column; ++step) keyClick(Qt.Key_Right);
        tryCompare(pathKeyAt(model.row, column), "focused", true);
    }

    // KB-5 (#426): without a hardware keyboard a single path opens on its
    // keyboard pill, and the remote types and saves it through the panel.
    function test_path_without_keyboard_types_with_the_panel() {
        view.keyboardAvailable = false;
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        keyClick(Qt.Key_Return);
        focused("keyboard-library-folder");
        verify(child("editor-library-folder").visible);
        compare(child("keyboard-library-folder").text, "Keyboard");
        child("pathOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        pathKeysFocused();
        compare(child("pathTypingInput").text, "");
        compare(child("pathTypingKeyboard").text, "Hide");
        // The path context row on top; English letters below it, focus on
        // the fifth key of the middle letter row.
        const context = child("pathOnScreenKeyboard").model.rows[0].map(key => key.label);
        // ADR-0140 §4: no character the letter rows already have.
        compare(context, ["/", "~/", "/media/", "/run/media/", "/mnt/", ".."]);
        tryCompare(pathKeyAt(2, 4), "focused", true);
        compare(pathKeyAt(2, 4).modelData.label, "g");
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        moveToPathKey("/media/");
        keyClick(Qt.Key_Return);
        compare(child("pathTypingInput").text, "/media/");
        compare(child("editor-library-folder").text, "/media/");
        keyClick(Qt.Key_Down);
        moveToPathKey("e");
        keyClick(Qt.Key_Return);
        compare(child("pathTypingInput").text, "/media/e");
        compare(changes.count, 0);
        // The main key of an inline editor is Save; it proposes the path.
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Down);
        moveToPathKey("Save");
        compare(child("pathOnScreenKeyboard").model.row, 4);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "folder");
        compare(changes.signalArguments[0][2], "/media/e");
        tryCompare(view, "pathTyping", false);
        compare(view.editingKey, "");
        focused("setting-library-folder");
        verify(insideView(windowFocus()));
    }

    // KB-5: a path list item keeps Back, Home, Menu and a hardware keyboard
    // working while the panel is open, and the panel never covers the field.
    function test_path_panel_keys_and_layout() {
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Return);
        focused("editor-library-roots-0");
        compare(child("editor-library-roots-0").text, "/videos");
        // Right at the end of the text reaches the pill; Left goes back.
        keyClick(Qt.Key_Right);
        focused("keyboard-library-roots-0");
        keyClick(Qt.Key_Left);
        focused("editor-library-roots-0");
        keyClick(Qt.Key_Right);
        focused("keyboard-library-roots-0");
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        pathKeysFocused();
        compare(child("pathTypingInput").text, "/videos");
        const field = child("pathTypingField");
        const panel = child("pathOnScreenKeyboard");
        verify(field.y + field.height <= panel.y, "field ends at " + (field.y + field.height) + ", panel at " + panel.y);
        // A hardware keyboard types into the field and keeps the panel open.
        keyClick(Qt.Key_Slash);
        keyClick(Qt.Key_A);
        compare(child("pathTypingInput").text, "/videos/a");
        compare(child("editor-library-roots-0").text, "/videos/a");
        keyClick(Qt.Key_Backspace);
        compare(child("pathTypingInput").text, "/videos/");
        verify(view.pathTyping);
        // Menu is left to the shell's navigation.
        suite.menuKeys = 0;
        keyClick(Qt.Key_Menu);
        compare(suite.menuKeys, 1);
        verify(view.pathTyping);
        // A catalog publish rebuilds the rows; typing goes on in the panel.
        view.rows = copyRows();
        pathKeysFocused();
        verify(view.pathTyping);
        // Back hides the panel and returns to the pill; the text stays.
        keyClick(Qt.Key_Escape);
        tryCompare(view, "pathTyping", false);
        focused("keyboard-library-roots-0");
        compare(child("editor-library-roots-0").text, "/videos/");
        compare(view.editingDraft, "/videos/");
        compare(changes.count, 0);
        // Reopened, Home leaves without proposing the draft.
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        pathKeysFocused();
        keyClick(Qt.Key_Home);
        compare(homes.count, 1);
        tryCompare(view, "pathTyping", false);
        compare(view.editingKey, "");
        compare(changes.count, 0);
        // A second Back on the pill closes the editor.
        createView();
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Return);
        keyClick(Qt.Key_Right);
        focused("keyboard-library-roots-0");
        keyClick(Qt.Key_Escape);
        compare(view.editingKey, "");
        focused("path-library-roots-0");
        compare(changes.count, 0);
        verify(insideView(windowFocus()));
    }

    // Review of #472: a keyboard pill is not a text field, so Backspace (a
    // remote's Back on some devices) is Back there (§6.2, AC-18).
    function test_backspace_on_a_keyboard_pill_is_back() {
        // A single path without a hardware keyboard opens on its pill.
        view.keyboardAvailable = false;
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        keyClick(Qt.Key_Return);
        focused("keyboard-library-folder");
        keyClick(Qt.Key_Backspace);
        compare(view.editingKey, "");
        focused("setting-library-folder");
        // A path list item, from the pill after Back from the panel.
        keyClick(Qt.Key_Up);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Return);
        focused("keyboard-library-roots-0");
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        keyClick(Qt.Key_Escape);
        tryCompare(view, "pathTyping", false);
        focused("keyboard-library-roots-0");
        keyClick(Qt.Key_Backspace);
        compare(view.editingKey, "");
        focused("path-library-roots-0");
        // The string sheet's pill, which predates KB-5, behaves the same.
        keyClick(Qt.Key_Left);
        focused("category-media");
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        focused("stringKeyboard");
        keyClick(Qt.Key_Backspace);
        compare(view.editingKey, "");
        focused("setting-shell-label");
        compare(changes.count, 0);
        compare(dismissals.count, 0);
        verify(insideView(windowFocus()));
    }

    // KB-5: Add path through the panel; an empty entry is not proposed.
    function test_add_path_with_the_panel() {
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Right);
        focused("add-library-roots");
        keyClick(Qt.Key_Return);
        focused("editor-library-roots-add");
        keyClick(Qt.Key_Right);
        focused("keyboard-library-roots-add");
        child("pathOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Down);
        moveToPathKey("Save");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        verify(view.pathTyping);
        pathKeysFocused();
        keyClick(Qt.Key_Slash);
        keyClick(Qt.Key_E);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "roots");
        compare(changes.signalArguments[0][2].length, 2);
        compare(changes.signalArguments[0][2][0], "/videos");
        compare(changes.signalArguments[0][2][1], "/e");
        tryCompare(view, "pathTyping", false);
        focused("path-library-roots-0");
        verify(insideView(windowFocus()));
    }

    // #479 (§6.2: a format error blocks the main key until it is fixed): a
    // path editor checks the rules of `arinn_protocol::settings::path` while
    // typing. A path the daemon would reject shows why and Enter saves
    // nothing; `~/` is relative, as in the contract.
    function test_path_format_blocks_save() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        keyClick(Qt.Key_Return);
        const editor = child("editor-library-folder");
        tryCompare(editor, "activeFocus", true);
        const hint = child("pathHint-library-folder");
        verify(!hint.visible);
        // 2048 Cyrillic letters are 4096 bytes: with the leading / one over
        // the byte limit, though far under the 4096-character bound.
        const overLimit = "/" + "я".repeat(2048);
        const cases = [
            ["media/films", "The path must start with /"],
            // No home folder is known in this view: `~` stays relative.
            ["~/films", "The path must start with /"],
            ["/media/../etc", "The path cannot contain . or .. folders"],
            ["/media/./films", "The path cannot contain . or .. folders"],
            ["/media/..", "The path cannot contain . or .. folders"],
            ["/media//films", "The path cannot contain //"],
            ["//server/share", "The path cannot contain //"],
            ["/media/a\tb", "The path cannot contain control characters"],
            // C1 controls count too, as in `char::is_control` (#558).
            ["/media/a\u0085b", "The path cannot contain control characters"],
            ["/media/a\u009fb", "The path cannot contain control characters"],
            [overLimit, "The path is too long"]
        ];
        // A short name for a case in failure messages.
        const label = text => text.length > 40 ? text.length + " characters" : text;
        for (const [text, reason] of cases) {
            editor.text = text;
            verify(view.editingDraft === text, label(text));
            compare(hint.text, reason, label(text));
            verify(hint.visible, label(text));
            keyClick(Qt.Key_Return);
            compare(changes.count, 0, label(text));
            compare(view.editingKey, "library-folder", label(text));
        }
        compare([...overLimit].length, 2049);
        // Exactly 4096 bytes, trailing slashes and the root are valid.
        for (const text of ["/" + "я".repeat(2047) + "a", "/media/films/", "/"]) {
            editor.text = text;
            compare(hint.text, "", label(text));
            verify(!hint.visible, label(text));
        }
        editor.text = "/media/films";
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "folder");
        compare(changes.signalArguments[0][2], "/media/films");
        focused("setting-library-folder");
        verify(insideView(windowFocus()));
    }

    // #479 with the panel (KB-5): Save, the main key, does nothing while the
    // typed path has a format error, which shows under the field; the
    // corrected path is saved.
    function test_path_panel_save_waits_for_a_valid_path() {
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Down);
        focused("path-library-roots-0");
        keyClick(Qt.Key_Right);
        keyClick(Qt.Key_Right);
        focused("add-library-roots");
        keyClick(Qt.Key_Return);
        focused("editor-library-roots-add");
        keyClick(Qt.Key_Right);
        focused("keyboard-library-roots-add");
        child("pathOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        const error = child("pathTypingError");
        verify(!error.visible);
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Down);
        moveToPathKey("Save");
        const input = child("pathTypingInput");
        for (const [text, reason] of [["~/films", "The path must start with /"],
                                      ["/media/..", "The path cannot contain . or .. folders"]]) {
            input.text = text;
            compare(view.editingDraft, text);
            compare(error.text, reason);
            verify(error.visible);
            keyClick(Qt.Key_Return);
            compare(changes.count, 0, text);
            verify(view.pathTyping, text);
            compare(child("pathHint-library-roots").text, reason);
        }
        input.text = "/media/films";
        verify(!error.visible);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "roots");
        compare(changes.signalArguments[0][2].length, 2);
        compare(changes.signalArguments[0][2][1], "/media/films");
        tryCompare(view, "pathTyping", false);
        focused("path-library-roots-0");
        verify(insideView(windowFocus()));
    }

    // #479, owner decision of 2026-10-26: `~` names the home folder. A leading
    // `~/` is replaced in the field as it is typed; a bare `~` is expanded
    // when proposed. `~user/` stays relative, and `~/../x` still breaks the
    // `..` rule after the expansion. Without a known home folder, `~` stays
    // relative (test_path_format_blocks_save).
    function test_home_folder_expands_in_a_path() {
        view.homeFolder = "/home/viewer";
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        keyClick(Qt.Key_Return);
        const editor = child("editor-library-folder");
        tryCompare(editor, "activeFocus", true);
        const hint = child("pathHint-library-folder");
        editor.text = "~/films";
        compare(editor.text, "/home/viewer/films");
        compare(view.editingDraft, "/home/viewer/films");
        verify(!hint.visible);
        editor.text = "~/../x";
        compare(editor.text, "/home/viewer/../x");
        compare(hint.text, "The path cannot contain . or .. folders");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        editor.text = "~viewer/films";
        compare(editor.text, "~viewer/films");
        compare(hint.text, "The path must start with /");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
        // A bare `~` may still become `~user/`: it stays until proposed.
        editor.text = "~";
        compare(editor.text, "~");
        verify(!hint.visible);
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][1], "folder");
        compare(changes.signalArguments[0][2], "/home/viewer");
        focused("setting-library-folder");
        // A home folder that is not an absolute path is unknown.
        changes.clear();
        view.homeFolder = "viewer";
        keyClick(Qt.Key_Return);
        tryCompare(editor, "activeFocus", true);
        editor.text = "~/films";
        compare(editor.text, "~/films");
        compare(hint.text, "The path must start with /");
        keyClick(Qt.Key_Return);
        compare(changes.count, 0);
    }

    // #479 with the panel (KB-5): the `~/` context key types the home folder.
    function test_home_folder_expands_in_the_panel() {
        view.homeFolder = "/home/viewer/";
        view.keyboardAvailable = false;
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        focused("setting-library-folder");
        keyClick(Qt.Key_Return);
        focused("keyboard-library-folder");
        child("pathOnScreenKeyboard").model.forget();
        keyClick(Qt.Key_Return);
        tryCompare(view, "pathTyping", true);
        pathKeysFocused();
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        moveToPathKey("~/");
        keyClick(Qt.Key_Return);
        compare(child("pathTypingInput").text, "/home/viewer/");
        compare(child("pathTypingInput").cursorPosition, "/home/viewer/".length);
        compare(child("editor-library-folder").text, "/home/viewer/");
        verify(!child("pathTypingError").visible);
        keyClick(Qt.Key_Down);
        moveToPathKey("e");
        keyClick(Qt.Key_Return);
        compare(child("pathTypingInput").text, "/home/viewer/e");
        for (let i = 0; i < 4; ++i) keyClick(Qt.Key_Down);
        moveToPathKey("Save");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][2], "/home/viewer/e");
        tryCompare(view, "pathTyping", false);
        focused("setting-library-folder");
    }

    // #546: the typing layers' fields set weight 500 in the bundled Onest, a
    // variable font; FontWeightAxis carries it to the wght axis, so it
    // renders at 500, not 400.
    function test_typing_fields_render_their_weight() {
        for (const name of ["stringTypingInput", "pathTypingInput"]) {
            const input = child(name);
            compare(input.font.weight, 500, name);
            compare(input.font.variableAxes["wght"], 500, name);
        }
    }

    function test_saving_feedback() {
        down(2);
        focused("category-sound");
        keyClick(Qt.Key_Right);
        focused("setting-audio-output");
        keyClick(Qt.Key_Return);
        focused("option-0");
        keyClick(Qt.Key_Down);
        focused("option-1");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        compare(changes.signalArguments[0][2], "surround");
        view.rows = copyRows(row => { if (row.id === "output") row.pending = true; });
        tryVerify(() => {
            const spinner = findChild(view, "optionSpinner");
            return spinner !== null && spinner.visible;
        });
        keyClick(Qt.Key_Escape);
        focused("setting-audio-output");
        view.rows = copyRows(row => {
            if (row.id === "output") {
                row.pending = false;
                row.currentValue = "surround";
                row.deferred = true;
            }
        });
        tryCompare(child("settingsToastTitle"), "text", "Saved");
        compare(child("settingsToastDetail").text, "Applies after Arinn restarts");
        compare(child("detail-audio-output").text, "Applies after Arinn restarts");
        compare(child("value-audio-output").text, "Surround");
        verify(insideView(windowFocus()));
    }

    function test_rejected_text_stays_in_the_sheet() {
        down(4);
        focused("category-applications");
        keyClick(Qt.Key_Right);
        focused("setting-shell-label");
        keyClick(Qt.Key_Return);
        focused("editor-shell-label");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        view.rows = copyRows(row => { if (row.id === "label") row.pending = true; });
        view.rows = copyRows(row => {
            if (row.id === "label") {
                row.pending = false;
                row.error = "PermissionDenied";
            }
        });
        tryCompare(child("stringError"), "text", "This setting cannot be changed.");
        compare(view.editingKey, "shell-label");
        focused("editor-shell-label");
        keyClick(Qt.Key_X);
        tryCompare(child("stringError"), "visible", false);
        compare(changes.count, 1);
        verify(insideView(windowFocus()));
    }

    function test_boolean_rejection_until_focus_leaves() {
        keyClick(Qt.Key_Right);
        focused("setting-library-scan");
        keyClick(Qt.Key_Return);
        compare(changes.count, 1);
        view.rows = copyRows(row => { if (row.id === "scan") row.pending = true; });
        view.rows = copyRows(row => {
            if (row.id === "scan") {
                row.pending = false;
                row.error = "Internal";
            }
        });
        // The code word never reaches the screen (§15).
        tryCompare(child("settingsToastDetail"), "text", "Something went wrong. Try again.");
        compare(child("settingsToastTitle").text, "Could not save");
        compare(child("detail-library-scan").text, "Something went wrong. Try again.");
        keyClick(Qt.Key_Down);
        tryCompare(child("detail-library-scan"), "text", "Look for new files");
        verify(insideView(windowFocus()));
    }

    function test_interfaceSoundsUnavailableStatus() {
        interfaceSounds.available = false;
        const rows = copyRows();
        rows.push({
            providerId: "arinn", providerName: "Arinn", id: "interface_sounds",
            categoryId: "sound", title: "Interface sounds",
            description: "Short sounds for focus, OK, Back and panels; never over video or music",
            type: "enum", currentValue: "quiet",
            constraints: { options: [
                { value: "off", title: "Off" },
                { value: "quiet", title: "Quiet" },
                { value: "normal", title: "Normal" }
            ] },
            enabled: true
        });
        view.rows = rows;
        view.focusCategory(2);
        verify(view.focusPart(view.activeRowIndex("arinn-interface_sounds"), "main"));
        focused("setting-arinn-interface_sounds");
        const status = child("interface-sounds-unavailable");
        verify(status.visible);
        const title = child("interface-sounds-unavailable-title").text;
        const english = title === "Interface sounds unavailable";
        verify(english || title === "Звуки интерфейса недоступны");
        const detail = child("interface-sounds-unavailable-detail");
        compare(detail.text, english ? "Restart Arinn after audio starts"
                                      : "Перезапустите Arinn после появления звука");
        compare(detail.color.toString(), Ui.Theme.textSecondary.toString());
        compare(status.activeFocus, false);
        keyClick(Qt.Key_Down);
        verify(windowFocus().objectName !== "interface-sounds-unavailable");
        if (captureSoundsStatusDir && String(captureSoundsStatusDir).length) {
            let saved = false;
            view.grabToImage(function(result) {
                saved = result.saveToFile(String(captureSoundsStatusDir));
            });
            tryVerify(function() { return saved; }, 5000);
        }
        interfaceSounds.available = true;
        tryCompare(status, "visible", false);
        focused("setting-arinn-interface_sounds");
    }
}
