# ADR-0148: Confirmed activation and event-driven inventory in platform adapters

<!-- SPDX-FileCopyrightText: 2026 Arinn contributors -->
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->

- **Status:** Accepted
- **Date:** 2026-12-03
- **Deciders:** Delegated technical choice implementing step 6 of the [state synchronization plan](../architecture/state-synchronization.md), within owner-accepted [ADR-0147](0147-one-state-synchronization-model-on-every-boundary.md)
- **Amends / Supersedes:** amends [ADR-0040](0040-kwin-inventory-transport.md) and [ADR-0078](0078-x11-ewmh-adapter.md) (an `activate` acknowledgement reports observed activation, not dispatch)
- **Amended by / Superseded by:** —
- **Specification:** §9.5, §10, §12; R-05, R-10

## Context

ADR-0147 rule 7 requires adapters to publish window inventory on compositor events, with the timer only as recovery. Window activation succeeds only when the target is observed active, and otherwise fails with `Timeout`. ADR-0147 changes the public `PlatformWindows1.Activate` meaning accordingly (ADR-0039). The internal adapter transport still says an acknowledgement means dispatch ([ADR-0040](0040-kwin-inventory-transport.md); for EWMH, [ADR-0078](0078-x11-ewmh-adapter.md)). The daemon forwards that acknowledgement as the public operation result, so the adapters decide what success means. Audit finding SY-11 records the KWin adapter's state: inventory comes from a one-second watchdog, and `activate` reports success right after `handOff`.

## Decision

The wire stays as it is: same methods, arguments and error names. Only the meaning of an empty `CompleteControl` error for `activate` changes.

- **Activation.** An adapter acknowledges `activate` with success only after it observes the target active. If it does not within 2 seconds, it acknowledges `Timeout`; a target that disappears meanwhile gives `NotFound`.
  - A target that is already active counts as observed at once.
  - The wait begins before the request is dispatched.
  - The success acknowledgement waits until the committed inventory is current. A client that reads the inventory after the acknowledgement sees the window state at that moment or later, never an inventory that the observation has made stale. If focus has already moved on, that inventory shows the later active window: the target was observed active, so the activation succeeded, and `Timeout` would be false. An observed activation no longer times out while that publication completes.
  - The 2-second wait stays well inside the daemon's 5-second execution budget and the 5-second `NextControl` heartbeat.
  - `close` still reports accepted dispatch.
- **KWin observation.** The KWin adapter observes activation through `windowActivated` for the target, or `workspace.activeWindow` being the target after dispatch. KWin changes `activeWindow` only when it has activated a window, so this reads compositor state rather than echoing the request. A `windowActivated` reported while the adapter is still dispatching counts.
- **X11 observation.** The EWMH adapter observes activation through `_NET_ACTIVE_WINDOW`. A snapshot naming the target counts, and so does a value the window watch recorded after the mark taken before dispatch. The watch is a second, listen-only X connection, and it keeps the last 64 activations. A value the watch records only after the latest published snapshot is acknowledged after the next refresh and publication.
- **KWin inventory.** The KWin adapter publishes inventory on these events, without waiting for the watchdog:
  - window added, removed or activated;
  - per-window fullscreen, output, class and desktop-file changes.

  Publications are serialized. A change during a publication is published right after its commit, so several events coalesce into the next revision. The one-second watchdog stays as recovery.
- **X11 inventory.** The window watch wakes the EWMH adapter's loop on changes to the root's `_NET_ACTIVE_WINDOW` and `_NET_CLIENT_LIST`. It also wakes the loop on changes to these properties of each listed client:
  - `_NET_WM_STATE` and `_NET_WM_WINDOW_TYPE`;
  - `WM_CLASS`;
  - `_NET_WM_DESKTOP_FILE`, `_KDE_NET_WM_DESKTOP_FILE` and `_GTK_APPLICATION_ID`.

  Title changes do not wake it. The 0.5-second tick stays, because it also reads the global keys.

## Consequences

A focus request the window manager refuses or delays now fails visibly with `Timeout` instead of reporting false success. The shell already shows failed operations through its result message. The application provider forwards the failure unchanged.

Inventory reaches the daemon within one event round trip instead of up to one second. The cost is one publication per relevant event burst, and the timers remain as a safety net.

Real compositor behaviour still needs operator qualification on KWin and on an EWMH window manager. The owner permitted operator tests for this step on 2026-12-03.

## Alternatives considered

- **Keep dispatch semantics in the transport and confirm in the daemon** by waiting for an inventory revision that shows the target active. The daemon would then infer focus from a second channel, and the inventory and the acknowledgement can disagree. The adapter is the only component that sees the compositor's own activation event.
- **Add a new transport method for confirmed activation.** This needs a wire change and a version negotiation for no gain: the error vocabulary already contains `Timeout`.
- **Wait for the daemon's 5-second deadline instead of 2 seconds.** A late acknowledgement then races the deadline and gets `Conflict`, which the KWin adapter cannot observe, because KWin drops error callbacks.

## Verification

The deterministic tests below cover this decision. Real KWin and xfwm4 behaviour is operator qualification work and is not established by this ADR.

- **KWin.** Adapter tests in `tests/integration/kwin_adapter.test.cjs` cover:
  - confirmation only after `windowActivated`;
  - the acknowledgement only after the commit that shows the target active;
  - `Timeout` after 2 s without losing the platform generation;
  - an already active target, a removed target and a reset generation;
  - event-driven publication;
  - coalescing during a publication.
- **X11.** Tests in `platform/x11` cover the window watch (Xvfb), the activation outcome and the activation wait for accepted commands only. End-to-end tests on Xvfb cover the acknowledgement order, also against a window manager that activates at once.
