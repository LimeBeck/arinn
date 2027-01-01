// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick
import QtTest
import "../../apps/arinn-shell/ui" as Ui
import "../../apps/arinn-shell/ui/screens/player" as Player

TestCase {
    id: suite
    name: "PlayerOsd"
    width: 1920
    height: 1080
    visible: true
    when: windowShown

    property var player
    Rectangle { anchors.fill: parent; color: "white" }
    Component {
        id: factory
        Player.PlayerView {
            width: 1920
            height: 1080
            title: "North"
            position: 30
            duration: 120
            playing: false
            seekSupported: true
            audioTracks: [{id: "a1", label: "One"}, {id: "a2", label: "Two"}]
            subtitleTracks: [{id: "s1", label: "Notes"}]
            audioTrackId: "a1"
            subtitleTrackId: "s1"
        }
    }

    SignalSpy { id: plays; signalName: "play" }
    SignalSpy { id: pauses; signalName: "pause" }
    SignalSpy { id: seeks; signalName: "seek" }
    SignalSpy { id: audioPicks; signalName: "selectAudio" }
    SignalSpy { id: subtitlePicks; signalName: "selectSubtitle" }
    SignalSpy { id: stops; signalName: "stop" }
    SignalSpy { id: leaves; signalName: "leave" }
    SignalSpy { id: previouses; signalName: "previous" }
    SignalSpy { id: nexts; signalName: "next" }

    function child(name) {
        const item = findChild(player, name)
        verify(item !== null, name)
        return item
    }
    function arm(spy) {
        spy.target = player
        spy.clear()
    }
    function assertNoCommands() {
        compare(plays.count, 0)
        compare(pauses.count, 0)
        compare(seeks.count, 0)
        compare(audioPicks.count, 0)
        compare(subtitlePicks.count, 0)
        compare(stops.count, 0)
        compare(leaves.count, 0)
    }
    function seekTarget(index) {
        return seeks.signalArguments[index][0]
    }

    function init() {
        mouseMove(suite, 10, 10)
        player = createTemporaryObject(factory, suite)
        verify(player)
        arm(plays); arm(pauses); arm(seeks)
        arm(audioPicks); arm(subtitlePicks); arm(stops); arm(leaves)
        arm(previouses); arm(nexts)
        player.forceActiveFocus()
        tryCompare(player, "activeFocus", true)
    }
    function cleanup() {
        plays.target = null
        pauses.target = null
        seeks.target = null
        audioPicks.target = null
        subtitlePicks.target = null
        stops.target = null
        previouses.target = null
        nexts.target = null
        leaves.target = null
    }

    function test_logical_surface_and_fixture_text() {
        compare(child("playbackSurface").width, 1920)
        compare(child("playbackSurface").height, 1080)
        compare(child("titleLabel").text, "North")
        compare(child("videoLabel").text, "video")
        compare(child("positionLabel").text, "0:30")
        compare(child("durationLabel").text, "2:00")
        compare(child("pausedMark").visible, true)
        compare(child("timelineKnob").visible, true)
        compare(child("timelineThumb").visible, true)
        compare(child("thumbnailLabel").text, "thumbnail")
        compare(child("thumbnailLabel").text.length, 9)
        compare(child("subtitlePillLabel").text, "Subtitles · Notes")
        compare(child("audioPillLabel").text, "Audio · One")
        // No More pill: the OSD row is play/pause, previous, next and the
        // track chips (#756 A5, C21).
        compare(findChild(player, "morePill"), null)
        compare(child("playpauseButton").visible, true)
        const surface = child("playbackSurface")
        const title = child("titleLabel").mapToItem(surface, 0, 0)
        verify(Math.abs(title.x - 120) < 2)
        verify(Math.abs(title.y - 72) < 2)
        const timeline = child("timelineRow")
        const timelineBottom = timeline.mapToItem(surface, 0, timeline.height)
        verify(Math.abs(timelineBottom.y - (1080 - 180)) < 2)
        const pills = child("pillRow")
        const pillBottom = pills.mapToItem(surface, 0, pills.height)
        verify(Math.abs(pillBottom.y - (1080 - 72)) < 2)
        verify(pillBottom.y > timelineBottom.y)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")
        compare(player.sheetKind, "")
        compare(player.osdIdleMs, 4000)
        compare(player.seekStepSeconds, 10)
        compare(child("statusPane").visible, false)
        compare(child("osd").visible, true)
        compare(child("trackSheet").visible, false)
    }

    function test_hint_tracks_the_command_under_focus() {
        const hint = child("osdHint")
        compare(hint.text, "Left/Right — 10 seconds · OK — resume")
        verify(hint.font.pixelSize >= 26)
        player.seekSupported = false
        compare(hint.text, "OK — resume")
        keyClick(Qt.Key_Return)
        compare(plays.count, 1)
        player.playing = true
        compare(hint.text, "OK — pause")
        player.seekSupported = true
        player.canPrevious = player.canNext = true
        keyClick(Qt.Key_Down)
        compare(hint.text, "OK — pause")
        keyClick(Qt.Key_Right)
        compare(hint.text, "OK — previous")
        keyClick(Qt.Key_Right)
        compare(hint.text, "OK — next")
        keyClick(Qt.Key_Right)
        compare(hint.text, "OK — select subtitles")
        keyClick(Qt.Key_Return)
        verify(!hint.visible)
        keyClick(Qt.Key_Escape)
        keyClick(Qt.Key_Right)
        compare(hint.text, "OK — select audio")
        player.audioTracks = []
        verify(!hint.visible)
        keyClick(Qt.Key_Left)
        player.subtitleTracks = []
        verify(!hint.visible)
    }

    function test_long_tracks_leave_room_for_hint_and_each_other() {
        player.canPrevious = player.canNext = true
        player.subtitleTracks = [{id:"s1", label:"Русские для слабослышащих"}]
        player.audioTracks = [{id:"a1", label:"Русский · Дубляж · Dolby Digital 5.1"}]
        const audio = child("audioPill")
        const subs = child("subtitlePill")
        const hint = child("osdHint")
        const row = child("pillRow")
        for (const focus of ["timeline", "subtitles", "audio"]) {
            player.osdFocus = focus
            verify(waitForPolish(audio.parent))
            const right = audio.mapToItem(row, audio.width, 0).x
            verify(right <= row.width)
            verify(subs.x + subs.width < audio.x)
            verify(right < hint.x || hint.y >= audio.y + audio.height)
            verify(!hint.truncated)
        }
        player.audioTracks = [{id:"a1", label:"Descriptive audio ".repeat(6)}]
        verify(waitForPolish(audio.parent))
        verify(child("audioPillLabel").truncated)
        verify(audio.mapToItem(row, audio.width, 0).x <= row.width)
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "audio")
        const label = child("sheetLabel")
        compare(label.text, player.audioTracks[0].label)
        verify(label.lineCount > 1)
        verify(!label.truncated)
    }

    function test_track_sheet_follows_focus_past_long_labels() {
        const tracks = [{ id: "a1", label: "Commentary".repeat(64), detail: "5.1 ".repeat(80) }]
        for (let n = 2; n <= 10; ++n)
            tracks.push({ id: "a" + n, label: "Track " + n })
        player.audioTracks = tracks
        player.osdFocus = "audio"
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "audio")
        const list = child("sheetTracks")
        const hint = child("sheetCloseHint")
        function visibleRow(index) {
            const row = list.currentItem
            return row && row.index === index && row.sheetRowFocused
                && row.mapToItem(list, 0, 0).y >= 0
                && row.mapToItem(list, 0, row.height).y <= list.height
                && list.y + list.height <= hint.y
                && hint.mapToItem(player, 0, hint.height).y <= player.height - 64
        }
        tryVerify(() => visibleRow(0))
        for (let i = 1; i < tracks.length; ++i) {
            keyClick(Qt.Key_Down)
            tryVerify(() => visibleRow(i))
        }
        for (let i = tracks.length - 2; i >= 0; --i) {
            keyClick(Qt.Key_Up)
            tryVerify(() => visibleRow(i))
        }
        keyClick(Qt.Key_Escape)
        player.subtitleTracks = tracks
        player.subtitleTrackId = tracks[tracks.length - 1].id
        player.osdFocus = "subtitles"
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "subtitles")
        tryVerify(() => visibleRow(tracks.length - 1))
        assertNoCommands()
    }

    function test_white_video_stays_dark_behind_text_only() {
        player.pictureStandIn = false
        player.episodeLine = "S1 E4 · In the fog"
        player.timelineSupported = false
        verify(waitForRendering(player))
        const pixels = grabImage(suite)
        for (const name of ["titleLabel", "episodeLabel", "clockLabel", "durationLabel", "osdHint"]) {
            const label = child(name)
            const y = Math.floor(label.mapToItem(suite, 0, label.height / 2).y)
            // #c1bdb8, the dimmest label, needs a grey of #4b4b4b or darker.
            verify(pixels.red(60, y) <= 75, name)
        }
        compare(pixels.red(60, 540), 255)
    }

    function test_picture_stand_in_and_plate_fills() {
        compare(player.pictureStandIn, true)
        compare(child("pictureStandIn").color, "#0b0c0f")
        compare(child("videoLabel").visible, true)
        compare(child("subtitlePill").color, Ui.Theme.plate)
        compare(child("audioPill").color, Ui.Theme.plate)
        tryCompare(child("playpauseButton").background, "color", Ui.Theme.plate)
        // Focus is the white fill with ink (#756 C21).
        player.osdFocus = "audio"
        compare(child("audioPill").color, Ui.Theme.textPrimary)
        compare(child("audioPillLabel").color, Ui.Theme.ink)
        compare(child("subtitlePill").color, Ui.Theme.plate)
        player.sheetKind = "subtitles"
        compare(child("trackSheet").visible, true)
        compare(child("sheetRow").color, Ui.Theme.textPrimary)
        player.pictureStandIn = false
        compare(child("pictureStandIn").color, "#00000000")
        compare(child("videoLabel").visible, false)
        assertNoCommands()
    }

    function test_startup_emits_nothing() {
        wait(50)
        assertNoCommands()
        compare(player.osdVisible, true)
        compare(player.playing, false)
    }

    function test_back_hides_then_leaves_data() {
        return [
            {tag: "escape", key: Qt.Key_Escape},
            {tag: "back", key: Qt.Key_Back},
            {tag: "backspace", key: Qt.Key_Backspace}
        ]
    }
    function test_back_hides_then_leaves(data) {
        keyClick(data.key)
        compare(player.osdVisible, false)
        compare(leaves.count, 0)
        compare(stops.count, 0)
        compare(player.playing, false)
        keyClick(data.key)
        compare(leaves.count, 1)
        compare(stops.count, 0)
        compare(plays.count, 0)
        compare(pauses.count, 0)
        compare(player.playing, false)
        compare(player.osdVisible, false)
    }

    function test_hidden_arrows_follow_section_64() {
        player.osdVisible = false
        keyClick(Qt.Key_Right)
        compare(seeks.count, 1)
        verify(Math.abs(seekTarget(0) - 40) < 0.001)
        compare(player.position, 30)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")
        compare(plays.count, 0)
        compare(pauses.count, 0)

        player.osdVisible = false
        keyClick(Qt.Key_Left)
        compare(seeks.count, 2)
        verify(Math.abs(seekTarget(1) - 20) < 0.001)
        compare(player.osdFocus, "timeline")

        player.position = 5
        player.osdVisible = false
        keyClick(Qt.Key_Left)
        verify(Math.abs(seekTarget(2) - 0) < 0.001)
        player.position = 115
        player.osdVisible = false
        keyClick(Qt.Key_Right)
        verify(Math.abs(seekTarget(3) - 120) < 0.001)

        player.osdVisible = false
        player.osdFocus = "audio"
        keyClick(Qt.Key_Return)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")
        compare(plays.count, 0)
        compare(pauses.count, 0)
        compare(seeks.count, 4)

        player.osdVisible = false
        keyClick(Qt.Key_Up)
        compare(seeks.count, 4)
        compare(plays.count, 0)
        compare(pauses.count, 0)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")

        player.osdVisible = false
        keyClick(Qt.Key_Down)
        compare(seeks.count, 4)
        compare(plays.count, 0)
        compare(player.osdFocus, "timeline")
    }

    function test_visible_ok_toggles_without_changing_fixture() {
        keyClick(Qt.Key_Return)
        compare(plays.count, 1)
        compare(pauses.count, 0)
        compare(seeks.count, 0)
        compare(player.playing, false)
        compare(player.osdVisible, true)
        player.playing = true
        keyClick(Qt.Key_Enter)
        compare(pauses.count, 1)
        compare(plays.count, 1)
        compare(player.playing, true)
        compare(child("pausedMark").visible, false)
        compare(stops.count, 0)
        compare(leaves.count, 0)
    }

    function test_seek_hidden_when_unsupported() {
        player.seekSupported = false
        player.osdVisible = false
        player.osdFocus = "audio"
        keyClick(Qt.Key_Right)
        compare(seeks.count, 0)
        compare(player.position, 30)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")
        keyClick(Qt.Key_Left)
        compare(seeks.count, 0)
        compare(player.osdVisible, true)
    }

    function test_track_intents_need_ok() {
        keyClick(Qt.Key_Down)
        compare(player.osdFocus, "playpause")
        compare(child("timelineKnob").visible, false)
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "subtitles")
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "audio")
        compare(seeks.count, 0)
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "audio")
        compare(child("trackSheet").visible, true)
        compare(audioPicks.count, 0)
        compare(player.osdFocus, "audio")
        keyClick(Qt.Key_Down)
        compare(player.sheetIndex, 1)
        compare(audioPicks.count, 0)
        compare(player.audioTrackId, "a1")
        keyClick(Qt.Key_Return)
        compare(audioPicks.count, 1)
        compare(audioPicks.signalArguments[0][0], "a2")
        compare(player.sheetKind, "")
        compare(player.osdFocus, "audio")
        compare(player.audioTrackId, "a1")
        keyClick(Qt.Key_Left)
        compare(player.osdFocus, "subtitles")
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "subtitles")
        compare(subtitlePicks.count, 0)
        keyClick(Qt.Key_Escape)
        compare(player.sheetKind, "")
        compare(player.osdVisible, true)
        compare(player.osdFocus, "subtitles")
        compare(leaves.count, 0)
        compare(stops.count, 0)
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "subtitles")
        keyClick(Qt.Key_Return)
        compare(subtitlePicks.count, 1)
        compare(subtitlePicks.signalArguments[0][0], "s1")
        compare(player.sheetKind, "")
        compare(player.subtitleTrackId, "s1")
        compare(seeks.count, 0)
    }

    // Play/pause, previous and next are round buttons on the OSD row; OK on
    // each acts at once (Hearth light brief, *Player OSD*; #756 A5, C21).
    function test_transport_buttons() {
        player.canPrevious = true
        player.canNext = true
        keyClick(Qt.Key_Down)
        compare(player.osdFocus, "playpause")
        tryCompare(child("playpauseButton").background, "color", Ui.Theme.textPrimary)
        const toggles = plays.count + pauses.count
        keyClick(Qt.Key_Return)
        compare(plays.count + pauses.count, toggles + 1)
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "previous")
        keyClick(Qt.Key_Return)
        compare(previouses.count, 1)
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "next")
        keyClick(Qt.Key_Return)
        compare(nexts.count, 1)
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "subtitles")
        player.canNext = false
        compare(child("nextButton").visible, false)
        compare(seeks.count, 0)
    }

    function test_shared_transport_buttons_keep_the_osd_keyboard_owner() {
        player.canPrevious = true
        player.canNext = true
        const previous = child("previousButton")
        const toggle = child("playpauseButton")
        // A zero-delay event turn need not run the positioner's polish on
        // every Qt version. Click only after the changed Row is laid out.
        verify(waitForPolish(previous.parent))
        verify(waitForRendering(previous))
        mouseClick(previous, previous.width / 2, previous.height / 2)
        compare(previouses.count, 1)
        compare(player.osdFocus, "previous")
        verify(player.activeFocus)
        verify(!previous.activeFocus)
        compare(toggle.Accessible.name, "Play")
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "next")
        keyClick(Qt.Key_Return)
        compare(nexts.count, 1)
        mouseClick(toggle, toggle.width / 2, toggle.height / 2)
        compare(plays.count, 1)
        player.playing = true
        compare(toggle.Accessible.name, "Pause")
        mouseClick(toggle, toggle.width / 2, toggle.height / 2)
        compare(pauses.count, 1)
        player.sheetKind = "audio"
        mouseClick(previous, previous.width / 2, previous.height / 2)
        compare(previouses.count, 1)
        compare(audioPicks.count, 0)
    }

    function test_missing_tracks_are_unavailable() {
        player.audioTracks = []
        player.subtitleTracks = []
        compare(player.audioListAvailable, false)
        compare(player.subtitleListAvailable, false)
        compare(player.audioCaption, "Audio unavailable")
        compare(player.subtitleCaption, "Subtitles unavailable")
        compare(child("audioPillLabel").text, "Audio unavailable")
        compare(child("subtitlePillLabel").text, "Subtitles unavailable")
        keyClick(Qt.Key_Down)
        compare(player.osdFocus, "playpause")
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "subtitles")
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "")
        compare(subtitlePicks.count, 0)
        keyClick(Qt.Key_Right)
        compare(player.osdFocus, "audio")
        keyClick(Qt.Key_Return)
        compare(player.sheetKind, "")
        compare(audioPicks.count, 0)
        compare(plays.count, 0)
        compare(pauses.count, 0)
    }

    function test_idle_hide_is_local_while_playing() {
        player.osdIdleMs = 80
        player.playing = true
        tryCompare(player, "osdVisible", false, 2000)
        assertNoCommands()
        compare(player.playing, true)
        compare(player.position, 30)
    }

    // #245: a film opened from the library becomes ready and playing after
    // the view opens; the OSD then hides without any input.
    function test_idle_hide_after_launch_without_input_data() {
        return [{tag: "ready-then-playing", playingFirst: false}, {tag: "playing-then-ready", playingFirst: true}]
    }
    function test_idle_hide_after_launch_without_input(data) {
        player.osdIdleMs = 80
        player.playbackState = "loading"
        player.playing = false
        player.osdVisible = true
        wait(150)
        if (data.playingFirst) {
            player.playing = true
            player.playbackState = "ready"
        } else {
            player.playbackState = "ready"
            player.playing = true
        }
        tryCompare(player, "osdVisible", false, 2000)
        assertNoCommands()
    }

    function test_paused_osd_does_not_hide() {
        player.osdIdleMs = 80
        player.playing = false
        player.osdVisible = true
        wait(200)
        compare(player.osdVisible, true)
        assertNoCommands()
    }

    function test_states_block_transport_intents_data() {
        return [
            {tag: "loading", state: "loading", heading: "Loading"},
            {tag: "error", state: "error", heading: "Playback failed"},
            {tag: "unavailable", state: "unavailable", heading: "Playback unavailable"}
        ]
    }
    function test_states_block_transport_intents(data) {
        player.playbackState = data.state
        compare(child("statusPane").visible, true)
        compare(child("osd").visible, false)
        compare(child("statusHeading").text, data.heading)
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_MediaPlay)
        compare(plays.count, 0)
        compare(pauses.count, 0)
        compare(seeks.count, 0)
        compare(stops.count, 0)
        keyClick(Qt.Key_Escape)
        compare(leaves.count, 1)
        compare(stops.count, 0)
        compare(player.playing, false)
    }

    // Qt Test keyClick aborts on media keys (no ASCII mapping). The same
    // handler serves real key events; this drives it with those key codes.
    function pressMedia(key) {
        const event = {key: key, isAutoRepeat: false, accepted: false}
        player.handleKey(event)
        verify(event.accepted)
    }
    function test_media_keys_emit_intents_while_osd_hidden() {
        player.osdVisible = false
        pressMedia(Qt.Key_MediaPlay)
        compare(plays.count, 1)
        compare(player.playing, false)
        compare(player.osdVisible, true)
        compare(player.osdFocus, "timeline")
        player.osdVisible = false
        player.playing = true
        pressMedia(Qt.Key_MediaPause)
        compare(pauses.count, 1)
        compare(player.playing, true)
        player.osdVisible = false
        pressMedia(Qt.Key_MediaStop)
        compare(stops.count, 1)
        compare(leaves.count, 0)
        compare(player.playing, true)
        player.osdVisible = false
        pressMedia(Qt.Key_MediaTogglePlayPause)
        compare(pauses.count, 2)
        compare(plays.count, 1)
    }

    function test_missing_track_flag_hides_sheets() {
        player.tracksSupported = false
        player.chapters = [10, 40]
        player.buffered = 20
        compare(child("subtitlePill").visible, false)
        compare(child("audioPill").visible, false)
        compare(child("playpauseButton").visible, true)
        compare(child("timelineThumb").visible, true)
        compare(player.chapterCount, 2)
        keyClick(Qt.Key_Down)
        compare(player.osdFocus, "playpause")
        compare(player.sheetKind, "")
        compare(audioPicks.count, 0)
        compare(subtitlePicks.count, 0)
        keyClick(Qt.Key_Left)
        compare(seeks.count, 0)
        compare(player.osdFocus, "playpause")
        keyClick(Qt.Key_Up)
        compare(player.osdFocus, "timeline")
        keyClick(Qt.Key_Right)
        compare(seeks.count, 1)
        compare(player.sheetKind, "")
    }

    function test_missing_timeline_flag_hides_plate_and_keeps_seek() {
        player.timelineSupported = false
        player.chapters = [10]
        player.buffered = 40
        compare(player.chapterCount, 0)
        compare(player.bufferFraction, 0)
        compare(child("timelineThumb").visible, false)
        compare(child("timelineKnob").visible, true)
        compare(child("audioPill").visible, true)
        keyClick(Qt.Key_Right)
        compare(seeks.count, 1)
        verify(Math.abs(seekTarget(0) - 40) < 0.001)
        compare(audioPicks.count, 0)
        compare(subtitlePicks.count, 0)
    }

    function test_changedTracks_data() {
        return [{tag: "audio", kind: "audio"}, {tag: "subtitles", kind: "subtitles"}]
    }
    function test_changedTracks(data) {
        const audio = data.kind === "audio"
        const tracks = audio ? "audioTracks" : "subtitleTracks"
        const picks = audio ? audioPicks : subtitlePicks
        const a = {id: "a", label: "First"}, b = {id: "b", label: "Second"}, c = {id: "c", label: "Third"}
        player[tracks] = [a, b, c]
        player.osdFocus = data.kind
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Down)
        const list = child("sheetTracks")
        tryVerify(() => list.currentItem && list.currentItem.entry.id === "c")
        player[tracks] = [a, c]
        tryCompare(list, "currentIndex", 1)
        tryVerify(() => list.currentItem && list.currentItem.entry.id === "c")
        player[tracks] = [c, a]
        compare(list.currentItem.entry.id, "c")
        keyClick(Qt.Key_Return)
        compare(picks.signalArguments[0][0], "c")
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Down)
        player[tracks] = [c]
        tryCompare(list, "currentIndex", 0)
        player[tracks] = []
        compare(player.sheetKind, "")
        compare(picks.count, 1)
    }

    function test_seek_burst_and_reset() {
        player.position = 65
        for (let i = 0; i < 3; i++) keyClick(Qt.Key_Right)
        tryVerify(() => seeks.count > 1)
        compare(seekTarget(seeks.count - 1), 95)
        player.seekSupported = false
        player.seekSupported = true
        keyClick(Qt.Key_Left)
        compare(seekTarget(seeks.count - 1), 55)
    }

    function test_pending_seek_is_scoped_to_registration() {
        player.sessionId = "session:before"
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        compare(seeks.count, 1)
        player.sessionId = "session:after"
        wait(300)
        compare(seeks.count, 1)
    }
}
