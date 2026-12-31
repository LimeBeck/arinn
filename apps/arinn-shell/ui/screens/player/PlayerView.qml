// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import "../../" as Ui

// Fixture playback surface. The picture belongs to a media provider; this
// screen only draws the OSD and emits intents. It does not start a player,
// open a socket or talk to the daemon.
FocusScope {
    id: root
    implicitWidth: Ui.Theme.canvasWidth
    implicitHeight: Ui.Theme.canvasHeight
    focus: true

    property string title: ""
    property string episodeLine: ""
    property string clockText: ""
    property string liveClock: Qt.formatTime(new Date(), "hh:mm")
    readonly property string clockLabel: clockText !== "" ? clockText : liveClock
    property real position: 0
    property real duration: 0
    property real buffered: 0
    property var chapters: []
    property bool playing: false
    property bool seekSupported: true
    property var audioTracks: []
    property var subtitleTracks: []
    property string audioTrackId: ""
    property string subtitleTrackId: ""
    property string playbackState: "ready" // ready, loading, error, unavailable
    // Missing MediaTracks1 / MediaTimeline1 hides those controls (ADR-0054).
    // Defaults keep the fixture OSD, including an empty list labelled unavailable.
    property bool tracksSupported: true
    property bool timelineSupported: true
    // Fixture picture. False leaves this layer transparent for a video window.
    property bool pictureStandIn: true
    property string statusTitle: ""
    property string statusDescription: ""
    property bool osdVisible: true
    // Assets1 image URL for the focused timeline. Empty leaves the plate.
    property url thumbnail: ""
    // Local hide delay from specification §6.4. Not a provider result.
    property int osdIdleMs: 4000
    property string osdFocus: "timeline" // timeline, playpause, previous, next, subtitles, audio
    // Previous and next items of the session (Hearth light brief, *Player
    // OSD*); off hides their buttons.
    property bool canPrevious: false
    property bool canNext: false
    property string sheetKind: "" // "", audio, subtitles
    property string sessionId: ""
    property bool operationFailed: false
    property string sheetId: ""
    property int sheetIndex: -1
    readonly property int audioIndex: sheetKind === "audio" ? sheetIndex : -1
    readonly property int seekStepSeconds: 10
    readonly property bool transportReady: playbackState === "ready"
    readonly property bool timelineFocused: osdFocus === "timeline" && sheetKind === ""
    readonly property int audioCount: audioTracks && audioTracks.length !== undefined ? audioTracks.length : 0
    readonly property int subtitleCount: subtitleTracks && subtitleTracks.length !== undefined ? subtitleTracks.length : 0
    readonly property int chapterCount: timelineSupported && chapters && chapters.length !== undefined ? chapters.length : 0
    readonly property int openSheetCount: sheetKind === "audio" ? audioCount : (sheetKind === "subtitles" ? subtitleCount : 0)
    readonly property bool audioListAvailable: audioCount > 0
    readonly property bool subtitleListAvailable: subtitleCount > 0
    readonly property real progressFraction: duration > 0 ? Math.max(0, Math.min(1, position / duration)) : 0
    readonly property real bufferFraction: timelineSupported && duration > 0 && buffered > 0 ? Math.max(0, Math.min(1, buffered / duration)) : 0
    readonly property string audioCaption: selectedCaption(audioTracks, audioCount, audioTrackId, qsTr("Audio unavailable"))
    readonly property string subtitleCaption: selectedCaption(subtitleTracks, subtitleCount, subtitleTrackId, qsTr("Subtitles unavailable"))
    readonly property string audioPillText: audioListAvailable ? qsTr("Audio") + " · " + audioCaption : audioCaption
    readonly property string subtitlePillText: subtitleListAvailable ? qsTr("Subtitles") + " · " + subtitleCaption : subtitleCaption
    readonly property string playHint: playing ? qsTr("OK — pause") : qsTr("OK — resume")
    readonly property string commandHint: {
        if (sheetKind !== "")
            return ""
        switch (osdFocus) {
        case "timeline":
            return seekSupported ? qsTr("Left/Right — %1 seconds · %2").arg(seekStepSeconds).arg(playHint) : playHint
        case "playpause": return playHint
        case "previous": return qsTr("OK — previous")
        case "next": return qsTr("OK — next")
        case "subtitles": return subtitleListAvailable ? qsTr("OK — select subtitles") : ""
        case "audio": return audioListAvailable ? qsTr("OK — select audio") : ""
        default: return ""
        }
    }
    readonly property string statusHeading: {
        if (statusTitle !== "")
            return statusTitle
        if (playbackState === "loading")
            return qsTr("Loading")
        if (playbackState === "error")
            return qsTr("Playback failed")
        return qsTr("Playback unavailable")
    }
    readonly property string statusBody: {
        if (statusDescription !== "")
            return statusDescription
        if (playbackState === "loading")
            return qsTr("Waiting for playback.")
        if (playbackState === "error")
            return qsTr("Playback could not be shown.")
        return qsTr("Playback is not available.")
    }

    // A round transport button of the OSD row: plate at rest, the white fill
    // with ink in focus (Hearth light brief, *Player OSD*; #756 C21).
    component TransportButton: Ui.IconButton {
        required property string key
        readonly property bool focusedButton: root.osdFocus === key && root.sheetKind === ""
        objectName: key + "Button"
        width: 76; height: 76
        iconSize: 36
        // The OSD keeps its existing virtual focus model and keyboard owner.
        highlighted: focusedButton
        focusPolicy: Qt.NoFocus
        hoverFocusEnabled: false
        focusScale: 1
        focusLift: 0
        restingColor: focusedButton ? Ui.Theme.textPrimary : Ui.Theme.plate
        enabled: root.transportReady && root.sheetKind === ""
        opacity: 1
        text: key === "playpause" ? (root.playing ? qsTr("Pause") : qsTr("Play"))
              : key === "previous" ? qsTr("Previous") : qsTr("Next")
        onActivated: {
            root.osdFocus = key;
            root.onOk();
        }
    }

    component TrackPill: Rectangle {
        required property string key
        required property string caption
        required property bool available
        required property real widthLimit
        readonly property real naturalWidth: label.implicitWidth + 64
        readonly property bool focusedPill: root.osdFocus === key && root.sheetKind === ""
        objectName: key === "subtitles" ? "subtitlePill" : "audioPill"
        visible: root.tracksSupported
        height: 76
        radius: 38
        width: Math.min(naturalWidth, widthLimit)
        color: focusedPill ? Ui.Theme.textPrimary : Ui.Theme.plate
        Ui.UiText {
            id: label
            objectName: parent.objectName + "Label"
            anchors.centerIn: parent
            width: parent.width - 64
            text: parent.caption
            textFormat: Text.PlainText
            wrapMode: Text.NoWrap
            elide: Text.ElideRight
            font.pixelSize: 28
            font.weight: 600
            color: !parent.available ? Ui.Theme.error
                    : parent.focusedPill ? Ui.Theme.ink : Ui.Theme.textPrimary
        }
    }

    signal play()
    signal pause()
    signal previous()
    signal next()
    signal seek(real targetSeconds)
    signal selectAudio(string trackId)
    signal selectSubtitle(string trackId)
    signal stop()
    signal leave()
    // Home shows the shell Home. It is not leave, and it does not stop playback.
    signal homeRequested()

    function selectedCaption(tracks, count, selectedId, unavailable) {
        if (count <= 0)
            return unavailable
        for (let i = 0; i < count; i++) {
            const track = tracks[i]
            if (track && String(track.id) === selectedId && track.label !== undefined && String(track.label) !== "")
                return String(track.label)
        }
        const first = tracks[0]
        if (first && first.label !== undefined && String(first.label) !== "")
            return String(first.label)
        return qsTr("Track")
    }

    Ui.SeekSteps {
        id: seekSteps
        sessionId: root.sessionId
        available: root.visible && root.enabled && root.transportReady && root.seekSupported
        failed: root.operationFailed
        position: root.position
        duration: root.duration
        onRequested: seconds => root.seek(seconds)
    }

    function formatTime(seconds) {
        if (!isFinite(seconds) || seconds < 0)
            seconds = 0
        const total = Math.floor(seconds)
        const hours = Math.floor(total / 3600)
        const minutes = Math.floor((total % 3600) / 60)
        const secs = total % 60
        const padded = (secs < 10 ? "0" : "") + secs
        if (hours > 0)
            return hours + ":" + (minutes < 10 ? "0" : "") + minutes + ":" + padded
        return minutes + ":" + padded
    }

    function chapterFraction(index) {
        if (!(duration > 0) || !chapters || chapters[index] === undefined)
            return 0
        const entry = chapters[index]
        let seconds = 0
        if (typeof entry === "number")
            seconds = entry
        else if (entry && entry.at !== undefined)
            seconds = Number(entry.at)
        else if (entry && entry.position !== undefined)
            seconds = Number(entry.position)
        if (!isFinite(seconds))
            return 0
        return Math.max(0, Math.min(1, seconds / duration))
    }

    function sheetTrack(index) {
        const tracks = sheetKind === "audio" ? audioTracks : subtitleTracks
        return tracks && tracks[index] ? tracks[index] : null
    }

    function armIdle() {
        if (transportReady && osdVisible && playing)
            idle.restart()
        else
            idle.stop()
    }

    function showTimeline() {
        sheetKind = ""
        osdFocus = "timeline"
        osdVisible = true
        armIdle()
    }

    // One play/pause control, previous and next as round buttons, then the
    // subtitle and audio chips. The capability-dump row and its More pill
    // are gone (Hearth light brief, *Player OSD*; #756 A5, C21).
    function visiblePills() {
        const order = ["playpause"]
        if (canPrevious)
            order.push("previous")
        if (canNext)
            order.push("next")
        if (tracksSupported) {
            order.push("subtitles")
            order.push("audio")
        }
        return order
    }

    function movePill(delta) {
        const order = visiblePills()
        let index = order.indexOf(osdFocus)
        if (index < 0)
            index = 0
        osdFocus = order[Math.max(0, Math.min(order.length - 1, index + delta))]
    }

    function selectRow(index) {
        const track = sheetTrack(index)
        if (!track) {
            sheetKind = ""
            return
        }
        sheetId = String(track.id)
        sheetIndex = index
        sheetTracks.currentIndex = index
    }
    function reconcileSheet() {
        if (sheetKind === "") return
        // A derived count or array binding may still hold the previous
        // snapshot while its change handler is running.
        const entries = sheetKind === "audio" ? audioTracks : subtitleTracks
        selectRow(Ui.Focus.indexAfterChange(entries, sheetId, sheetIndex))
    }
    function moveSheet(delta) {
        selectRow(Math.max(0, Math.min(sheetIndex + delta, openSheetCount - 1)))
    }
    function confirmSheet() {
        const track = sheetTrack(sheetTracks.currentIndex)
        if (!track || !track.id || String(track.id) !== sheetId) return
        const kind = sheetKind
        const id = sheetId
        sheetKind = ""
        if (kind === "audio") selectAudio(id)
        else if (kind === "subtitles") selectSubtitle(id)
    }

    function onHome() {
        // Close the sheet without selecting a track. Opening Home never
        // pauses or stops playback (specification §6.3).
        if (sheetKind !== "")
            sheetKind = ""
        homeRequested()
        armIdle()
    }

    function onBack() {
        if (sheetKind !== "") {
            sheetKind = ""
            armIdle()
            return
        }
        if (transportReady && osdVisible) {
            osdVisible = false
            return
        }
        leave()
    }

    function onOk() {
        if (!transportReady)
            return
        if (!osdVisible) {
            showTimeline()
            return
        }
        if (sheetKind !== "") {
            confirmSheet()
            armIdle()
            return
        }
        if (osdFocus === "timeline" || osdFocus === "playpause") {
            if (playing)
                pause()
            else
                play()
        } else if (osdFocus === "previous" && canPrevious) {
            previous()
        } else if (osdFocus === "next" && canNext) {
            next()
        } else if (tracksSupported && osdFocus === "audio" && audioListAvailable) {
            sheetKind = "audio"
        } else if (tracksSupported && osdFocus === "subtitles" && subtitleListAvailable) {
            sheetKind = "subtitles"
        }
        armIdle()
    }

    function onHorizontal(delta) {
        if (!transportReady)
            return
        if (sheetKind !== "") {
            moveSheet(delta)
            armIdle()
            return
        }
        if (!osdVisible || osdFocus === "timeline") {
            if (seekSupported)
                seekSteps.nudge(delta * seekStepSeconds)
            if (!osdVisible)
                showTimeline()
            else
                armIdle()
            return
        }
        movePill(delta)
        armIdle()
    }

    function onVertical(delta) {
        if (!transportReady)
            return
        if (!osdVisible) {
            showTimeline()
            return
        }
        if (sheetKind !== "") {
            moveSheet(delta)
            armIdle()
            return
        }
        if (osdFocus === "timeline") {
            if (delta > 0) {
                const order = visiblePills()
                if (order.length > 0)
                    osdFocus = order[0]
            }
        } else if (delta < 0) {
            osdFocus = "timeline"
        }
        armIdle()
    }

    function onMedia(kind) {
        if (!transportReady)
            return
        if (kind === "play")
            play()
        else if (kind === "pause")
            pause()
        else if (kind === "toggle") {
            if (playing)
                pause()
            else
                play()
        } else if (kind === "stop")
            stop()
        if (!osdVisible)
            showTimeline()
        else
            armIdle()
    }

    function handleKey(event) {
        const key = event.key
        const ok = key === Qt.Key_Return || key === Qt.Key_Enter || key === Qt.Key_Select
        const back = key === Qt.Key_Escape || key === Qt.Key_Back || key === Qt.Key_Backspace
        const home = key === Qt.Key_Home
        const horizontal = key === Qt.Key_Left || key === Qt.Key_Right
        const vertical = key === Qt.Key_Up || key === Qt.Key_Down
        const media = key === Qt.Key_MediaPlay || key === Qt.Key_MediaPause
                || key === Qt.Key_MediaTogglePlayPause || key === Qt.Key_MediaStop
        if (!ok && !back && !home && !horizontal && !vertical && !media)
            return
        if (event.isAutoRepeat && !horizontal && !vertical) {
            event.accepted = true
            return
        }
        if (back)
            onBack()
        else if (home)
            onHome()
        else if (ok)
            onOk()
        else if (key === Qt.Key_Left)
            onHorizontal(-1)
        else if (key === Qt.Key_Right)
            onHorizontal(1)
        else if (key === Qt.Key_Up)
            onVertical(-1)
        else if (key === Qt.Key_Down)
            onVertical(1)
        else if (key === Qt.Key_MediaPlay)
            onMedia("play")
        else if (key === Qt.Key_MediaPause)
            onMedia("pause")
        else if (key === Qt.Key_MediaTogglePlayPause)
            onMedia("toggle")
        else if (key === Qt.Key_MediaStop)
            onMedia("stop")
        event.accepted = true
    }

    Keys.onPressed: event => handleKey(event)
    onPlayingChanged: armIdle()
    onOsdVisibleChanged: {
        if (!osdVisible) {
            sheetKind = ""
            seekSteps.reset()
        }
        armIdle()
    }
    onPlaybackStateChanged: armIdle()
    // The transport binding may update after onPlaybackStateChanged ran with
    // its old value; re-arm on the binding itself so the OSD hides after a
    // launch without input (#245).
    onTransportReadyChanged: armIdle()
    onOsdIdleMsChanged: armIdle()
    onSessionIdChanged: sheetKind = ""
    onAudioTracksChanged: if (sheetKind === "audio") reconcileSheet()
    onSubtitleTracksChanged: if (sheetKind === "subtitles") reconcileSheet()
    onSheetKindChanged: {
        sheetIndex = -1
        sheetId = sheetKind === "audio" ? audioTrackId : subtitleTrackId
        reconcileSheet()
        armIdle()
    }
    // A button that goes away hands its focus to play/pause.
    onCanPreviousChanged: if (!canPrevious && osdFocus === "previous") osdFocus = "playpause"
    onCanNextChanged: if (!canNext && osdFocus === "next") osdFocus = "playpause"
    onTracksSupportedChanged: {
        if (tracksSupported)
            return
        if (sheetKind === "audio" || sheetKind === "subtitles")
            sheetKind = ""
        if (osdFocus === "audio" || osdFocus === "subtitles")
            osdFocus = "playpause"
    }
    Component.onCompleted: armIdle()

    Timer {
        id: idle
        interval: Math.max(0, root.osdIdleMs)
        repeat: false
        onTriggered: {
            // Local chrome only. This must not emit a playback intent.
            if (root.transportReady && root.osdVisible && root.playing)
                root.osdVisible = false
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.clockText === ""
        onTriggered: root.liveClock = Qt.formatTime(new Date(), "hh:mm")
    }

    Ui.LogicalCanvas {
        anchors.fill: parent
        Item {
            id: surface
            objectName: "playbackSurface"
            width: Ui.Theme.canvasWidth
            height: Ui.Theme.canvasHeight

            Rectangle {
                objectName: "pictureStandIn"
                anchors.fill: parent
                color: root.pictureStandIn ? "#0b0c0f" : "transparent"
            }
            Rectangle {
                visible: root.pictureStandIn
                width: 980
                height: 720
                radius: width / 2
                anchors.centerIn: parent
                anchors.verticalCenterOffset: -40
                color: Qt.rgba(0.22, 0.18, 0.14, 0.28)
            }
            Ui.UiText {
                objectName: "videoLabel"
                visible: root.pictureStandIn
                anchors.centerIn: parent
                text: qsTr("video")
                font.pixelSize: 22
                font.weight: 500
                font.letterSpacing: 1.8
                color: Qt.rgba(1, 1, 1, 0.35)
            }

            Rectangle {
                objectName: "pausedMark"
                visible: root.transportReady && !root.playing
                width: 160
                height: 160
                radius: 80
                anchors.centerIn: parent
                color: Qt.rgba(0.12, 0.12, 0.13, 0.62)
                Rectangle {
                    width: 14
                    height: 56
                    radius: 4
                    color: Ui.Theme.textPrimary
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.horizontalCenterOffset: -16
                }
                Rectangle {
                    width: 14
                    height: 56
                    radius: 4
                    color: Ui.Theme.textPrimary
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.horizontalCenterOffset: 16
                }
            }

            Column {
                objectName: "statusPane"
                visible: !root.transportReady
                width: 820
                spacing: 24
                anchors.centerIn: parent
                z: 3
                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 160
                    height: 160
                    radius: 48
                    color: Ui.Theme.plate
                    Ui.UiText {
                        anchors.centerIn: parent
                        text: root.playbackState === "loading" ? "…" : "!"
                        font.pixelSize: 88
                        color: root.playbackState === "loading" ? Ui.Theme.textSecondary : Ui.Theme.error
                    }
                }
                Ui.UiText {
                    objectName: "statusHeading"
                    width: parent.width
                    role: "title"
                    font.pixelSize: 52
                    text: root.statusHeading
                    horizontalAlignment: Text.AlignHCenter
                }
                Ui.UiText {
                    width: parent.width
                    text: root.statusBody
                    color: Ui.Theme.textSecondary
                    horizontalAlignment: Text.AlignHCenter
                }
            }

            Item {
                objectName: "osd"
                anchors.fill: parent
                visible: root.transportReady && root.osdVisible
                z: 2

                Rectangle {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    // Keep the secondary text legible even over a white frame.
                    // Fade only below the last line, leaving the picture clear.
                    height: 320
                    gradient: Gradient {
                        GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.76) }
                        GradientStop { position: 0.6; color: Qt.rgba(0, 0, 0, 0.73) }
                        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0) }
                    }
                }
                Rectangle {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    height: 420 + pillRow.extraHeight
                    gradient: Gradient {
                        GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0) }
                        GradientStop { position: 0.36; color: Qt.rgba(0, 0, 0, 0.73) }
                        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.82) }
                    }
                }

                Column {
                    x: 120
                    y: 72
                    spacing: 10
                    Ui.UiText {
                        objectName: "titleLabel"
                        text: root.title
                        maximumLineCount: 1
                        textFormat: Text.PlainText
                        // Content title (ADR-0136, D-2). The OSD keeps 48 px;
                        // the hero role supplies Playfair Display, weight 600 and lining figures.
                        role: "hero"
                        font.pixelSize: 48
                        elide: Text.ElideRight
                        width: 1400
                    }
                    Ui.UiText {
                        objectName: "episodeLabel"
                        visible: root.episodeLine !== ""
                        text: root.episodeLine
                        width: 1400
                        textFormat: Text.PlainText
                        maximumLineCount: 1
                        elide: Text.ElideRight
                        font.pixelSize: 28
                        font.weight: 500
                        color: Ui.Theme.textSecondary
                    }
                }

                Ui.UiText {
                    objectName: "clockLabel"
                    anchors.right: parent.right
                    anchors.rightMargin: 120
                    y: 80
                    text: root.clockLabel
                    font.pixelSize: 30
                    font.weight: 500
                    color: Ui.Theme.textSecondary
                }

                Item {
                    id: timelineRow
                    objectName: "timelineRow"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: 120
                    anchors.rightMargin: 120
                    anchors.bottomMargin: 180 + pillRow.extraHeight
                    height: 60

                    Ui.UiText {
                        objectName: "positionLabel"
                        width: 130
                        height: parent.height
                        text: root.formatTime(root.position)
                        font.pixelSize: 28
                        font.weight: 600
                        verticalAlignment: Text.AlignVCenter
                    }

                    Item {
                        id: track
                        objectName: "timeline"
                        x: 162
                        width: parent.width - 324
                        height: parent.height
                        readonly property bool focused: root.timelineFocused
                        readonly property int trackHeight: focused ? 14 : 8

                        Rectangle {
                            id: trackBody
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            height: track.trackHeight
                            radius: 8
                            color: Qt.rgba(1, 1, 1, 0.24)
                            Rectangle {
                                width: parent.width * root.bufferFraction
                                height: parent.height
                                radius: parent.radius
                                color: Qt.rgba(1, 1, 1, 0.18)
                            }
                            Rectangle {
                                width: parent.width * root.progressFraction
                                height: parent.height
                                radius: parent.radius
                                color: Ui.Theme.ember
                            }
                            Repeater {
                                model: root.chapterCount
                                delegate: Rectangle {
                                    required property int index
                                    width: 4
                                    height: parent.height
                                    x: parent.width * root.chapterFraction(index) - 2
                                    color: Qt.rgba(0, 0, 0, 0.6)
                                }
                            }
                        }
                        Rectangle {
                            objectName: "timelineKnob"
                            visible: track.focused
                            width: 40
                            height: 40
                            radius: 20
                            color: Ui.Theme.textPrimary
                            y: (parent.height - height) / 2
                            x: Math.max(0, Math.min(track.width - width, root.progressFraction * track.width - width / 2))
                        }
                        Item {
                            objectName: "timelineThumb"
                            visible: track.focused && root.timelineSupported
                            width: 336
                            height: 249
                            y: -height - 20
                            x: Math.max(0, Math.min(track.width - width, root.progressFraction * track.width - width / 2))
                            Rectangle {
                                width: 336
                                height: 189
                                radius: 18
                                color: "#1a1c20"
                                border.width: 3
                                border.color: Ui.Theme.textPrimary
                                clip: true
                                Image {
                                    id: thumbImage
                                    objectName: "thumbnailImage"
                                    anchors.fill: parent
                                    anchors.margins: 3
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                    cache: false
                                    sourceSize: Qt.size(Math.ceil(width), Math.ceil(height))
                                    source: root.thumbnail
                                    visible: status === Image.Ready
                                }
                                Text {
                                    objectName: "thumbnailLabel"
                                    visible: thumbImage.status !== Image.Ready
                                    x: 14
                                    y: 12
                                    text: qsTr("thumbnail")
                                    // Placeholder caption from the handoff. This face is not a UI text role.
                                    font.family: "JetBrains Mono"
                                    font.pixelSize: 20
                                    font.letterSpacing: 2
                                    color: Qt.rgba(1, 1, 1, 0.92)
                                }
                            }
                            Rectangle {
                                anchors.horizontalCenter: parent.horizontalCenter
                                anchors.bottom: parent.bottom
                                width: timeChip.implicitWidth + 36
                                height: 48
                                radius: 20
                                color: Ui.Theme.textPrimary
                                Ui.UiText {
                                    id: timeChip
                                    anchors.centerIn: parent
                                    text: root.formatTime(root.position)
                                    font.pixelSize: 28
                                    font.weight: 700
                                    color: Ui.Theme.ink
                                }
                            }
                        }
                    }

                    Ui.UiText {
                        objectName: "durationLabel"
                        anchors.right: parent.right
                        width: 130
                        height: parent.height
                        text: root.formatTime(root.duration)
                        font.pixelSize: 28
                        font.weight: 500
                        color: Ui.Theme.textSecondary
                        horizontalAlignment: Text.AlignRight
                        verticalAlignment: Text.AlignVCenter
                    }
                }

                Item {
                    id: pillRow
                    objectName: "pillRow"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: 120
                    anchors.rightMargin: 120
                    anchors.bottomMargin: 72
                    // Reserve a full timeline hint even on a chip so moving
                    // focus does not make a long row jump up and down.
                    readonly property int extraHeight: controls.width + 32 + Math.max(620, osdHint.implicitWidth) > width ? 52 : 0
                    height: controls.height + extraHeight

                    Row {
                        id: controls
                        height: 76
                        spacing: 16
                        // Split the track budget evenly and let a long label
                        // take the unused space of the shorter one.
                        readonly property real trackBudget: pillRow.width - transport.width - 2 * spacing
                        Row {
                            id: transport
                            spacing: controls.spacing
                            TransportButton { key: "playpause"; iconName: root.playing ? "pause" : "play" }
                            TransportButton { key: "previous"; iconName: "skip_previous"; visible: root.canPrevious }
                            TransportButton { key: "next"; iconName: "skip_next"; visible: root.canNext }
                        }
                        TrackPill {
                            id: subtitles
                            key: "subtitles"
                            caption: root.subtitlePillText
                            available: root.subtitleListAvailable
                            widthLimit: Math.max(parent.trackBudget / 2, parent.trackBudget - audio.naturalWidth)
                        }
                        TrackPill {
                            id: audio
                            key: "audio"
                            caption: root.audioPillText
                            available: root.audioListAvailable
                            widthLimit: Math.max(parent.trackBudget / 2, parent.trackBudget - subtitles.naturalWidth)
                        }
                    }

                    Ui.UiText {
                        id: osdHint
                        objectName: "osdHint"
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: parent.extraHeight ? 0 : (parent.height - height) / 2
                        visible: text !== ""
                        text: root.commandHint
                        role: "meta"
                        width: Math.min(implicitWidth, parent.width)
                        wrapMode: Text.NoWrap
                        elide: Text.ElideRight
                    }
                }
            }

            Item {
                objectName: "trackSheet"
                visible: root.sheetKind !== ""
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.right: parent.right
                width: 720
                z: 4
                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(0.08, 0.08, 0.09, 0.55)
                }
                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(0.13, 0.14, 0.15, 0.88)
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.08)
                    Column {
                        anchors.fill: parent
                        anchors.leftMargin: 56
                        anchors.rightMargin: 56
                        anchors.topMargin: 112
                        anchors.bottomMargin: 64
                        spacing: 8
                        Ui.UiText {
                            text: qsTr("Playback")
                            role: "eyebrow"
                            color: Ui.Theme.textSecondary
                        }
                        Ui.UiText {
                            objectName: "sheetTitle"
                            text: root.sheetKind === "audio" ? qsTr("Audio") : qsTr("Subtitles")
                            font.pixelSize: 52
                            font.weight: 700
                            font.letterSpacing: -1
                            bottomPadding: 32
                        }
                        ListView {
                            id: sheetTracks
                            objectName: "sheetTracks"
                            width: parent.width
                            height: Math.min(contentHeight, parent.height - y - closeHint.implicitHeight - parent.spacing)
                            spacing: parent.spacing
                            clip: true
                            interactive: false
                            highlightMoveDuration: 0
                            highlightResizeDuration: 0
                            model: root.openSheetCount
                            onCountChanged: if (root.sheetIndex >= 0 && root.sheetIndex < count)
                                currentIndex = root.sheetIndex
                            delegate: Rectangle {
                                id: sheetRow
                                objectName: "sheetRow"
                                required property int index
                                width: sheetTracks.width
                                height: Math.max(104, sheetLabel.implicitHeight + (sheetDetail.visible ? sheetDetail.implicitHeight + 4 : 0) + 36)
                                radius: 28
                                color: sheetRowFocused ? Ui.Theme.textPrimary : Ui.Theme.plate
                                readonly property var entry: root.sheetTrack(index)
                                readonly property bool sheetRowFocused: ListView.isCurrentItem
                                readonly property bool current: entry && (
                                    (root.sheetKind === "audio" && String(entry.id) === root.audioTrackId)
                                    || (root.sheetKind === "subtitles" && String(entry.id) === root.subtitleTrackId))
                                // The current option carries a check: Ember at
                                // rest, ink on the white focus fill (handoff 10/11).
                                Ui.LineIcon {
                                    objectName: "sheetCheck"
                                    width: 32
                                    height: 32
                                    anchors.left: parent.left
                                    anchors.leftMargin: 22
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: sheetRow.current
                                    name: "check"
                                    color: sheetRow.sheetRowFocused ? Ui.Theme.ink : Ui.Theme.ember
                                }
                                Column {
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.leftMargin: 68
                                    anchors.rightMargin: 28
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: 4
                                    Ui.UiText {
                                        id: sheetLabel
                                        objectName: "sheetLabel"
                                        width: parent.width
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        // Keep even unbroken provider metadata within one viewport.
                                        maximumLineCount: 10
                                        elide: Text.ElideRight
                                        text: sheetRow.entry && sheetRow.entry.label !== undefined ? String(sheetRow.entry.label) : ""
                                        font.pixelSize: 32
                                        font.weight: 600
                                        color: sheetRow.sheetRowFocused ? Ui.Theme.ink : Ui.Theme.textPrimary
                                    }
                                    Ui.UiText {
                                        id: sheetDetail
                                        width: parent.width
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        maximumLineCount: 3
                                        elide: Text.ElideRight
                                        visible: sheetRow.entry && sheetRow.entry.detail !== undefined && String(sheetRow.entry.detail) !== ""
                                        text: visible ? String(sheetRow.entry.detail) : ""
                                        font.pixelSize: 26
                                        font.weight: 500
                                        color: sheetRow.sheetRowFocused ? Ui.Theme.ink : Ui.Theme.textSecondary
                                    }
                                }
                            }
                        }
                        Ui.UiText {
                            id: closeHint
                            objectName: "sheetCloseHint"
                            text: qsTr("Back closes")
                            font.pixelSize: 26
                            font.weight: 500
                            color: Ui.Theme.textHint
                        }
                    }
                }
            }
        }
    }
}
