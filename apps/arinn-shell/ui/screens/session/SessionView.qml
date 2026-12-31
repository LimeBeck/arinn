// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import "../.." as Ui

// One media session. Properties are a presentation snapshot. Signals are intents
// only: this screen does not talk to D-Bus and it does not log titles.
FocusScope {
    id: root
    width: 1920
    height: 1080
    // A closed session stays in the shell tree. It must not become the window's
    // focus item, or Home never sees Backspace.
    focus: visible && enabled

    // ready shows the session. empty and unavailable (and anything else) do not.
    property string sessionState: "ready"
    property string sessionId: ""
    property string title: ""
    property string subtitle: ""
    property string playbackState: "stopped"
    // Microseconds. Unknown duration is -1. Position is non-negative.
    property real durationUs: -1
    property real positionUs: 0
    // Neutral plate from the shared theme. Callers may override with a fixture hue.
    property color artworkHue: Ui.Theme.plate
    // Assets1 image URL. Empty, or a fetch that fails, leaves the plate.
    property url artwork: ""
    property var availableActions: ["play", "pause", "playPause", "seek", "next", "previous", "stop"]
    // Empty until a command is sent. pending waits; succeeded is quiet;
    // any other value is an error the banner shows.
    property string operationState: ""
    // The shell's input mode (ADR-0095); tests may assign it directly.
    property bool pointerMode: Ui.InputMode.pointerActive

    readonly property bool hasSession: sessionState === "ready"
    readonly property bool operationPending: operationState === "pending" || operationState === "queued" || operationState === "running"
    readonly property bool operationFailed: operationState !== "" && operationState !== "succeeded" && !operationPending
    readonly property string operationMessage: {
        if (operationState === "Unsupported") return qsTr("That control is not available.");
        if (operationState === "Timeout") return qsTr("The player did not answer in time.");
        if (operationState === "InvalidArgument") return qsTr("That position is not valid.");
        if (operationState === "Unavailable") return qsTr("The session is not available.");
        if (operationState === "NotFound") return qsTr("The session has ended.");
        if (operationState === "Conflict") return qsTr("The player changed. Try again.");
        if (operationState === "PermissionDenied") return qsTr("That is not allowed.");
        if (operationState === "Cancelled" || operationState === "cancelled") return qsTr("Cancelled.");
        // Internal, a failed state or a code this shell does not know (§15).
        return qsTr("Something went wrong. Try again.");
    }
    readonly property bool hoverFocusEnabled: !hoverDelay.running
    readonly property real progressFraction: {
        if (!(durationUs > 0) || !isFinite(positionUs)) return 0;
        return Math.max(0, Math.min(1, positionUs / durationUs));
    }
    readonly property string playbackLabelText: {
        if (playbackState === "playing") return qsTr("Playing");
        if (playbackState === "paused") return qsTr("Paused");
        if (playbackState === "stopped") return qsTr("Stopped");
        return qsTr("Unsupported");
    }
    readonly property string positionLabelText: formatUs(positionUs)
    readonly property string durationLabelText: formatUs(durationUs)
    // One stable focus target even when a snapshot changes play to pause.
    // Prefer an explicit direction. A toggle-only source still works, and a
    // one-way source keeps its only command even in an unusual state.
    readonly property string playbackAction: {
        const wanted = playbackState === "playing" ? "pause" : "play";
        if (allows(wanted)) return wanted;
        if (allows("playPause")) return "playPause";
        if (allows("play")) return "play";
        if (allows("pause")) return "pause";
        return "";
    }
    readonly property string playbackCommand: {
        if (playbackAction === "pause" || (playbackAction === "playPause" && playbackState === "playing"))
            return qsTr("Pause");
        if (playbackState === "paused") return qsTr("Resume");
        if (playbackAction === "playPause" && playbackState !== "stopped")
            return qsTr("Play/Pause");
        return qsTr("Play");
    }
    property Item actionAnchor: null

    component SessionAction: Ui.ActionButton {
        id: control
        required property string command
        visible: command !== "" && root.allows(command)
        enabled: visible
        busy: root.operationPending
        pointerMode: root.pointerMode
        hoverFocusEnabled: root.hoverFocusEnabled
        maximumWidth: transportRow.buttonLimit
        Keys.onPressed: event => root.acceptBack(event)
        onActivated: {
            if (!root.allows(command)) return;
            if (command === "seek") {
                root.actionAnchor = control;
                Ui.Focus.take(seekTrack);
            } else root.request(command);
        }
    }

    signal playRequested()
    signal pauseRequested()
    signal playPauseRequested()
    signal seekRequested(real targetUs)
    signal nextRequested()
    signal previousRequested()
    signal stopRequested()
    // Leave this screen. Esc, Backspace and the remote Back key share it.
    // Playback properties stay as the fixture supplied them.
    signal backRequested()

    function allows(name) {
        if (!hasSession || !availableActions) return false;
        for (let i = 0; i < availableActions.length; ++i)
            if (availableActions[i] === name) return true;
        return false;
    }
    function formatUs(microseconds) {
        if (!isFinite(microseconds) || microseconds < 0) return "—";
        const total = Math.floor(microseconds / 1000000);
        const seconds = total % 60;
        const minutes = Math.floor(total / 60) % 60;
        const hours = Math.floor(total / 3600);
        const pad = value => (value < 10 ? "0" : "") + value;
        if (hours > 0) return hours + ":" + pad(minutes) + ":" + pad(seconds);
        return minutes + ":" + pad(seconds);
    }
    function visualButtons() {
        return [previousButton, playButton, seekButton, nextButton, stopButton];
    }
    function enabledButtons() {
        return visualButtons().filter(button => button.enabled);
    }
    function preferredButton() {
        const preferred = [playButton, previousButton, seekButton, nextButton, stopButton];
        for (let i = 0; i < preferred.length; ++i)
            if (preferred[i].enabled) return preferred[i];
        return null;
    }
    function request(name) {
        if (!allows(name)) return;
        if (name === "play") playRequested();
        else if (name === "pause") pauseRequested();
        else if (name === "playPause") playPauseRequested();
        else if (name === "next") nextRequested();
        else if (name === "previous") previousRequested();
        else if (name === "stop") stopRequested();
    }
    Ui.SeekSteps {
        id: seekSteps
        sessionId: root.sessionId
        available: root.visible && root.enabled && root.allows("seek")
        failed: root.operationFailed
        position: root.positionUs / 1000000
        duration: root.durationUs / 1000000
        onRequested: seconds => root.seekRequested(Math.round(seconds * 1000000))
    }
    function restore() {
        if (!visible || !enabled)
            return;
        if (!hasSession) {
            Ui.Focus.take(root);
            return;
        }
        const button = preferredButton();
        if (button) Ui.Focus.take(button);
        else Ui.Focus.take(root);
    }
    function keepFocus() {
        if (!hasSession) return;
        if (seekTrack.activeFocus && allows("seek")) return;
        const row = visualButtons();
        for (let i = 0; i < row.length; ++i)
            if (row[i].activeFocus && row[i].enabled) return;
        restore();
    }
    function isBackKey(key) {
        return key === Qt.Key_Escape || key === Qt.Key_Backspace || key === Qt.Key_Back;
    }
    function acceptBack(event) {
        if (!isBackKey(event.key))
            return false;
        if (!event.isAutoRepeat)
            backRequested();
        event.accepted = true;
        return true;
    }
    function moveFocus(key) {
        // A hover delivery for the cursor's current point can land after this
        // key. Remember that point so it does not turn pointer mode back on.
        if (hoverPoint.hovered)
            hoverPoint.previousPosition = hoverPoint.point.scenePosition;
        Ui.InputMode.keyPressed();
        if (!hasSession) return;
        if (seekTrack.activeFocus && (key === Qt.Key_Left || key === Qt.Key_Right)) {
            seekSteps.nudge(key === Qt.Key_Left ? -10 : 10);
            return;
        }
        if (key === Qt.Key_Up) {
            if (!seekTrack.activeFocus && allows("seek")) {
                const row = visualButtons();
                for (let i = 0; i < row.length; ++i)
                    if (row[i].activeFocus) actionAnchor = row[i];
                Ui.Focus.take(seekTrack);
            }
            return;
        }
        if (key === Qt.Key_Down) {
            if (!seekTrack.activeFocus) return;
            const target = actionAnchor && actionAnchor.enabled ? actionAnchor : preferredButton();
            if (target) Ui.Focus.take(target);
            return;
        }
        const row = enabledButtons();
        if (!row.length) return;
        let index = -1;
        for (let i = 0; i < row.length; ++i)
            if (row[i].activeFocus) index = i;
        if (index < 0) return;
        if (key === Qt.Key_Left && index > 0) Ui.Focus.take(row[index - 1]);
        if (key === Qt.Key_Right && index + 1 < row.length) Ui.Focus.take(row[index + 1]);
    }

    Component.onCompleted: if (visible && enabled) Qt.callLater(restore)
    onVisibleChanged: if (visible && enabled) Qt.callLater(restore)
    onEnabledChanged: if (visible && enabled) Qt.callLater(restore)
    onSessionStateChanged: if (visible && enabled) Qt.callLater(restore)
    onAvailableActionsChanged: if (visible && enabled) Qt.callLater(keepFocus)
    Timer { id: hoverDelay; interval: 500 }
    HoverHandler {
        id: hoverPoint
        property point previousPosition: Qt.point(-1, -1)
        onPointChanged: {
            const next = point.scenePosition;
            if (next.x === previousPosition.x && next.y === previousPosition.y)
                return;
            previousPosition = next;
            Ui.InputMode.pointerMoved(next);
        }
    }
    Keys.onPressed: event => {
        if (acceptBack(event))
            return;
        const key = event.key;
        // Media keys, including a configured play_pause binding (ADR-0079).
        if (key === Qt.Key_MediaTogglePlayPause || key === Qt.Key_MediaPlay
                || key === Qt.Key_MediaPause || key === Qt.Key_MediaStop) {
            if (!event.isAutoRepeat) {
                if (key === Qt.Key_MediaPlay) request("play");
                else if (key === Qt.Key_MediaPause) request("pause");
                else if (key === Qt.Key_MediaStop) request("stop");
                else if (allows("playPause")) request("playPause");
                else request(playbackState === "playing" ? "pause" : "play");
            }
            event.accepted = true;
            return;
        }
        if (key === Qt.Key_Left || key === Qt.Key_Right || key === Qt.Key_Up || key === Qt.Key_Down
                || key === Qt.Key_Tab || key === Qt.Key_Backtab) {
            const direction = key === Qt.Key_Backtab ? Qt.Key_Left : key === Qt.Key_Tab ? Qt.Key_Right : key;
            moveFocus(direction);
            event.accepted = true;
        } else if (!hasSession && (key === Qt.Key_Return || key === Qt.Key_Enter || key === Qt.Key_Space)) {
            event.accepted = true;
        }
    }

    Rectangle { anchors.fill: parent; color: Ui.Theme.background }
    Ui.LogicalCanvas {
        anchors.fill: parent
        Item {
            id: page
            anchors.fill: parent
            anchors.leftMargin: Ui.Theme.safeLeft
            anchors.rightMargin: Ui.Theme.safeRight
            anchors.topMargin: 72
            anchors.bottomMargin: 64

            Column {
                id: sessionBody
                objectName: "sessionBody"
                width: parent.width
                spacing: 36
                visible: root.hasSession

                Row {
                    spacing: 48
                    Rectangle {
                        id: artworkPlate
                        objectName: "artworkPlate"
                        width: 640
                        height: 360
                        radius: Ui.Theme.cardRadius
                        color: root.artworkHue
                        clip: true
                        Image {
                            id: artworkImage
                            objectName: "artworkImage"
                            anchors.fill: parent
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            cache: false
                            sourceSize: Qt.size(Math.ceil(width), Math.ceil(height))
                            source: root.artwork
                            visible: status === Image.Ready
                        }
                    }
                    Column {
                        width: sessionBody.width - artworkPlate.width - 48
                        spacing: 12
                        anchors.verticalCenter: artworkPlate.verticalCenter
                        Ui.UiText {
                            objectName: "sessionHeading"
                            text: qsTr("Now playing")
                            role: "eyebrow"
                            color: Ui.Theme.textHint
                        }
                        Ui.UiText {
                            objectName: "sessionTitle"
                            textFormat: Text.PlainText
                            width: parent.width
                            text: root.title
                            role: "title"
                            maximumLineCount: 2
                            elide: Text.ElideRight
                        }
                        Ui.UiText {
                            objectName: "sessionSubtitle"
                            textFormat: Text.PlainText
                            width: parent.width
                            text: root.subtitle
                            role: "body"
                            color: Ui.Theme.textSecondary
                            maximumLineCount: 2
                            elide: Text.ElideRight
                        }
                        Ui.UiText {
                            objectName: "playbackLabel"
                            text: root.playbackLabelText
                            role: "meta"
                            color: Ui.Theme.textSecondary
                        }
                    }
                }

                Item {
                    id: seekTrack
                    objectName: "seekTrack"
                    width: parent.width
                    height: 88
                    enabled: root.allows("seek")
                    opacity: enabled ? 1 : 0.4
                    Accessible.role: Accessible.Slider
                    Accessible.name: qsTr("Seek")
                    Keys.onPressed: event => root.acceptBack(event)
                    Ui.UiText {
                        text: seekTrack.activeFocus ? qsTr("Left/Right — 10 seconds") : qsTr("Seek")
                        role: seekTrack.activeFocus ? "control" : "meta"
                        color: Ui.Theme.textSecondary
                    }
                    Ui.UiText {
                        objectName: "positionLabel"
                        anchors.right: durationLabel.left
                        anchors.rightMargin: 24
                        text: root.positionLabelText
                        role: "meta"
                    }
                    Ui.UiText {
                        id: durationLabel
                        objectName: "durationLabel"
                        anchors.right: parent.right
                        text: root.durationLabelText
                        role: "meta"
                        color: Ui.Theme.textSecondary
                    }
                    Ui.ProgressTrack {
                        objectName: "progressTrack"
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        height: seekTrack.activeFocus ? 14 : 6
                        value: root.progressFraction
                        Rectangle {
                            visible: seekTrack.activeFocus
                            width: 32; height: 32; radius: 16
                            anchors.verticalCenter: parent.verticalCenter
                            x: (parent.width - width) * parent.fraction
                            color: Ui.Theme.textPrimary
                        }
                    }
                }

                Row {
                    id: transportRow
                    objectName: "transportRow"
                    // Leave room for the focus scale at both safe edges.
                    x: 8
                    width: parent.width - 16
                    spacing: 16
                    readonly property int count: Math.max(1, visibleChildren.length)
                    readonly property real buttonLimit: (width - (count - 1) * spacing) / count
                    visible: root.hasSession
                    SessionAction {
                        id: previousButton
                        objectName: "action-previous"
                        command: "previous"
                        text: qsTr("Previous")
                    }
                    SessionAction {
                        id: playButton
                        objectName: "action-play"
                        command: root.playbackAction
                        text: root.playbackCommand
                        labels: [qsTr("Play"), qsTr("Pause"), qsTr("Resume")]
                    }
                    SessionAction {
                        id: seekButton
                        objectName: "action-seek"
                        command: "seek"
                        text: qsTr("Seek")
                    }
                    SessionAction {
                        id: nextButton
                        objectName: "action-next"
                        command: "next"
                        text: qsTr("Next")
                    }
                    SessionAction {
                        id: stopButton
                        objectName: "action-stop"
                        command: "stop"
                        text: qsTr("Stop")
                    }
                }

                Ui.UiText {
                    objectName: "operationPending"
                    visible: root.hasSession && root.operationPending
                    text: qsTr("Waiting…")
                    role: "meta"
                    color: Ui.Theme.textSecondary
                }
                Rectangle {
                    id: operationBanner
                    objectName: "operationBanner"
                    visible: root.hasSession && root.operationFailed
                    width: parent.width
                    implicitHeight: operationBannerText.implicitHeight + 28
                    height: implicitHeight
                    radius: 18
                    color: Qt.rgba(0.91, 0.28, 0.31, 0.16)
                    Ui.UiText {
                        id: operationBannerText
                        objectName: "operationBannerText"
                        width: parent.width - 28
                        anchors.left: parent.left
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 14
                        text: root.operationMessage
                        role: "body"
                        color: Ui.Theme.error
                    }
                }
            }

            Ui.StatusPane {
                id: statusPane
                objectName: "sessionStatus"
                anchors.centerIn: parent
                width: 820
                visible: !root.hasSession
                kind: root.sessionState === "empty" ? "empty"
                      : root.sessionState === "loading" ? "loading" : "unavailable"
                title: root.sessionState === "empty" ? qsTr("Nothing playing")
                       : root.sessionState === "loading" ? qsTr("Loading the session…")
                       : qsTr("Session unavailable")
                description: root.sessionState === "empty"
                             ? qsTr("No media session is active.")
                             : root.sessionState === "loading"
                               ? qsTr("The media session is being read.")
                               : qsTr("The media session cannot be shown.")
                actionText: ""
            }
        }
    }
}
