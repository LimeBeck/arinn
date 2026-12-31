// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import QtQuick

// A provider may not publish a new position between two key presses.
// Send the first step immediately, then at most one accumulated target per
// interval, including the last step of a held key. All values use seconds.
Timer {
    id: steps
    property string sessionId: ""
    property bool available: true
    property bool failed: false
    property real position: 0
    property real duration: 0
    property real target: -1
    property real sent: -1
    signal requested(real seconds)

    interval: 200
    onSessionIdChanged: reset()
    onAvailableChanged: reset()
    onFailedChanged: if (failed) reset()

    function reset() {
        stop()
        target = sent = -1
    }
    function nudge(delta) {
        if (!available) return
        const from = target >= 0 ? target : (isFinite(position) && position > 0 ? position : 0)
        const limit = isFinite(duration) && duration > 0 ? duration : Infinity
        const next = Math.max(0, Math.min(limit, from + delta))
        if (next === from) return
        target = next
        if (!running) flush()
    }
    function flush() {
        sent = target
        restart()
        requested(sent)
    }
    onTriggered: {
        if (target !== sent) flush()
        else reset()
    }
}
