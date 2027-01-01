# State synchronization

Status: the rules are accepted in [ADR-0147](../adr/0147-one-state-synchronization-model-on-every-boundary.md) (2026-12-02). The audit below describes `master` at `80ff0ec` on 2026-12-02. Progress on the migration plan is recorded in the *Status* column of its table.

The rules this document builds on are in the [implementation baseline](implementation-baseline.md#snapshots-and-reconnect), [ADR-0006](../adr/0006-snapshots-subscriptions.md), [ADR-0020](../adr/0020-dbus-contract-baseline.md) and [ADR-0122](../adr/0122-revision-aware-provider-polling.md).

## Why

State crosses three process boundaries: an external application or service → provider, provider or platform adapter → daemon, daemon → shell. The baseline rules (subscribe before read, monotonic revisions, coalescing, stale-reply rejection, keep the last complete snapshot, generation reset) are implemented once in the plugin SDK and then re-implemented by hand, partly or differently, on the other boundaries. Each re-implementation makes its own choices about retries, failures and which changes deserve a signal. Defects found later are usually one of those choices made differently in one place.

## Audit

### Layers

| Boundary | Shared implementation | Gaps |
| --- | --- | --- |
| Provider internals (SDK) | `Store` and `RowStore` in `crates/arinn-plugin-sdk`: revision only on content change, atomic commit then signal, coalescing, paging leases. Used by desktop, chrome, mpris, mpv, transmission and library | Music providers (`music-local`, `yandex-music`) bypass it: `MusicService` never sends a state update after registration, and the state revision is a sum computed at read time |
| Provider → daemon | One watcher pattern for application, browser, media, library and download: subscribe, one-second fallback tick, generation gate, bounded read, SDK import | Music watcher is poll-only. Backend state, read errors and recovery change daemon memory without any signal unless the catalogue revision also moves |
| Platform → daemon | One inventory import in the daemon | The KWin adapter publishes inventory from its watchdog timer, not from window events. Activation reports success on dispatch. Focus arrives through `ReportWindow` and inventory separately, so they can disagree for up to a second |
| Daemon → shell | None. Five models (next table) | `Status.revision` is always 0. Operation results carry no revision. Music has no change signal |
| Shell | None. At least eleven hand-written clients (`Backend`, `MediaCatalog`, `LibraryCatalog`, `SettingsCatalog`, `DownloadCatalog`, `BrowserCatalog`, `BrowseCatalog`, `MusicCatalog`, `MusicRoom`, `ReturnAssociation`, `SystemControl`) plus smaller readers (`SystemStatus`, `ActivityBackground`, `InputBindings`, `SystemAbout`) | Each has its own epoch counter, stale-reply ticket, pending map, retry timer and failure policy |

### Daemon interfaces read by the shell

| Model | Interfaces |
| --- | --- |
| Provider generation + revision, aggregated through `Daemon1.StateChanged(provider, capability, generation, revision)` | `Application1`, `Browser1`, `Media1`, `Library1` and its sub-interfaces, `Downloads1` |
| Epoch + revision in the read and in `Changed(epoch, revision)` | `SystemStatus1`, `Background1`, `MediaAssociation1`, `ReturnAssociation1`; `WebShortcutIcons1` has epoch and revision without a signal |
| Revision only, `Changed(revision)` | `Favorites1`, `WebShortcuts1`; `MusicPins1` has a revision without a signal |
| Signal without revision | `Daemon1.Changed` (status; the read carries a revision since step 1d, the signal none), `Daemon1.ProvidersChanged`, `Browse1.RecentChanged`, `Settings1.SettingsChanged(provider)`, `MediaWindow1.Changed(generation)`, `Operation1.Changed` |
| Pull only | `Music1`, `MusicController1`, `SystemControl1` |

### Confirmed defects

Each item was checked against the code at the audited commit. IDs are local to this document.

| ID | Where | What happens | Rule broken |
| --- | --- | --- | --- |
| SY-01 | `crates/arinn-plugin-sdk/src/runtime/music.rs` (`MusicService`) | Music providers emit `StateChanged` once at registration and never again | Producer signals every change |
| SY-02 | `crates/arinnd/src/runtime/music_routing.rs` (`watch_music`) | The daemon polls `GetState` every second, installs no `StateChanged` match, and emits only `ProvidersChanged`, never `Daemon1.StateChanged` for `music`. The active session is chosen from caches polled at different moments | Subscribe before read; one aggregate signal |
| SY-03 | `apps/arinn-shell/music_catalog.cpp`, `music_room.cpp` | The shell polls music every 1 s and 2 s. With SY-01 and SY-02, a change can take two to three seconds to reach the screen | Polling is recovery only |
| SY-04 | `crates/arinnd/src/runtime.rs` (`watch_browser`, `watch_applications`), `runtime/media_routing.rs` (`watch_media`) | Signals are sent only when the catalogue revision changes. A backend flip to `degraded`, a read error (`failed` records `last_error`) or recovery at the same revision reaches no client | Every visible change is signalled |
| SY-05 | `platform/kde/bridge.rs` (`Platform::status`) | `Status.revision` is always 0 and `Daemon1.Changed` has no arguments, so a client cannot order status reads | Monotonic revision |
| SY-06 | `docs/plugin-api/operation1.xml` (`Get` result `a(sss)`) | A finished operation does not say from which revision its effect is visible; clients schedule extra reads and guess | Commands report visibility (ADR-0147) |
| SY-07 | `apps/arinn-shell/library_catalog.cpp` (`LibraryCatalog::finishCatalog`) | A failed refresh clears items, hierarchies and collections. `DownloadCatalog` does the same, and its tests assert it; it changes with its migration in step 2 | Keep the last complete snapshot |
| SY-08 | `apps/arinn-shell/music_catalog.cpp` (`MusicCatalog::choose`) | Switching the music source resets the page, state and active flags but not `m_commandBusy`; `readState` then returns early, and the new source's state and transport stay blocked until the old command settles (up to about 5.5 s) | Generation change resets pending work |
| SY-09 | `apps/arinn-shell/music_catalog.cpp` (`MusicCatalog::readActive`) | A refresh requested while a read is in flight is dropped instead of being coalesced into a follow-up read; the post-command refresh waits for the next timer tick | Coalesce, do not drop |
| SY-10 | `plugins/desktop/src/main.rs` (discovery loop) | A discovery error becomes an empty application map (`unwrap_or_default`) and is published as a new revision | Failures never erase state |
| SY-11 | `platform/kde/phase0.js` (`inventoryTick`, `pollControl`) | Inventory is published from the watchdog timer although `windowAdded`, `windowActivated` and `windowRemoved` handlers exist; `activate` completes successfully right after `handOff`, before the window is observed active | Event-driven publication; success means observed effect |
| SY-12 | `crates/arinnd/src/runtime.rs` (`normalize_error`) | A provider `org.arinn.Error1.Internal` becomes `Unavailable`, which clients treat as retryable | Normalized errors keep their meaning |

Further findings that need confirmation before they become tasks: the daemon does not end pending operations on shutdown (`crates/arinnd/src/main.rs`); the media progress map is not cleared when a media provider becomes unavailable (`crates/arinnd/src/runtime/progress.rs`); the mpv provider may restore a persisted session after an external mpv restart before new content is confirmed (`plugins/mpv/src/player.rs`).

Checked and not defects: `MediaCatalog` clears links on a failed association read on purpose ([media association](media-association.md)); MPRIS keeps the last published session of a player whose read failed while the player is still on the bus.

## Target model

[ADR-0147](../adr/0147-one-state-synchronization-model-on-every-boundary.md) states the rules. The components that implement them:

### Providers

The SDK store stays as it is. Music gets the same treatment: the provider tells `MusicService` about every change through `MusicPublisher`, the SDK publishes the state with a new revision when its content changed and emits `StateChanged`, and playback position is an anchor (position, timestamp, rate) so that progress does not bump the revision. The SDK owns the music revision as the store owns the capability revision ([music protocol](../plugin-api/music.md#state-publication)).

### Daemon

- **One provider watcher.** Music joins the shared watcher: subscribe, read, import, then emit `Daemon1.StateChanged(provider, "music", generation, revision)`. The active music session is recomputed on each signal.
- **Provider info is published state.** A change to backend state, features, runtime state, last error or recovery emits `ProvidersChanged` at minimum, and later carries a revision (contract step below).
- **One published-state helper for daemon-owned state.** A small type holding epoch, revision and content. Updating it compares content, bumps the revision, commits, then emits the interface's change signal after the lock is released. Status, Home, browse recents, settings, favorites, web shortcuts, return association and system status move onto it.
- **Operation visibility.** When a provider reports the revision at which a command's effect is published, the operation exposes it. Providers that publish before replying (library, music) report it directly; providers that depend on an external poll (transmission, chrome) report "unknown", and clients fall back to snapshot reconciliation.

### Shell

- **`PublishedStateClient`**, one C++ class driving one published state: install the signal match, read (with paging), track epoch or generation and revision, drop stale replies, coalesce signals that arrive during a read into one follow-up read, reset on epoch or owner change, keep the last complete snapshot on failure with a stale flag and the error, retry with backoff (1 s doubling to 30 s, immediate on a new signal), and fall back to a slow poll only for lost signals. Catalogues provide the decoder and the model update; they no longer own timers, tickets or epochs.
- **`CommandTracker`**: send a command, follow its operation, and on success wait until the matching `PublishedStateClient` reports the visible revision, or treat the result as unknown until the next snapshot after a timeout.
- `DownloadCatalog` is the reference for the first migration because its current handling is the closest to the target.
- `MediaCatalog` uses the same client for the owner, status, provider pages and session pages. A complete empty answer removes the rows. On a failed refresh, cached rows of an unchanged provider generation remain visible with a stale flag and disabled actions. Owner loss clears the rows and invalidates outstanding commands. Track and timeline reads are separate from the session snapshot. A failed read retains the previous data only for the same session and generation, blocks stale track selection and schedules another read. Association links still use the stricter invalidation policy documented above.

### Platform

The KWin adapter publishes inventory on window events, coalesced, and keeps the watchdog as recovery. `activate` completes after `windowActivated` reports the target, or fails with `Timeout`. The X11 adapter follows the same rules.

## Migration plan

Each step is one or more ordinary tasks (one issue, one branch, one pull request). Steps 1 and 2 need no contract change and can start as soon as the ADR is accepted. Contract steps run one at a time.

| Step | Scope | Contract change | Depends on | Status |
| --- | --- | --- | --- | --- |
| 0 | Accept ADR-0147; update specification §9.3–§9.5 and the implementation baseline; add *Amended by* links to ADR-0020 and ADR-0122 | No | Owner | Done in [#914](https://github.com/LimeBeck/arinn/pull/914) |
| 1a | SY-07: `LibraryCatalog` keeps the last complete snapshot on failure | No | 0 | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 1b | SY-08, SY-09: only a command for the shown source holds `MusicCatalog`'s state read back, and session reads are coalesced. Transport stays busy while an earlier command is in flight, because the daemon settles one transport at a time | No | 0 | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 1c | SY-04: daemon signals provider info changes at an unchanged revision | No | 0 | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 1d | SY-05: a real, monotonic status revision in `Platform::status`; signalling status changes stays in step 5a | No | 0 | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 1e | SY-10: desktop provider keeps the last good catalogue on discovery failure; reporting a degraded backend needs an SDK change and is not included | No | 0 | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 1f | SY-12: map provider `Internal` to `Internal` | No | 0; a trivial test-file merge with 1c | Done in [#921](https://github.com/LimeBeck/arinn/pull/921) |
| 2 | `PublishedStateClient` and its tests; migrate `DownloadCatalog`, then one catalogue per pull request (media, library, browser, settings, browse, return association, system status, backend status) | No | 0 | In progress: `PublishedStateClient` and `DownloadCatalog` done in [#929](https://github.com/LimeBeck/arinn/pull/929); `MediaCatalog` migrated in [#977](https://github.com/LimeBeck/arinn/issues/977). The remaining catalogues are pending |
| 3a | Music state signals in the SDK and the music protocol document; position as anchor | Yes (SDK, pre-stable music protocol) | 0; owner decision 2 | In review in [#935](https://github.com/LimeBeck/arinn/pull/935) |
| 3b | Daemon music watcher on the shared pattern with `Daemon1.StateChanged` for `music` | No | 3a | Not started |
| 3c | `MusicCatalog` and `MusicRoom` on `PublishedStateClient`; polling timers removed except recovery | No | 2, 3b | Not started |
| 4a | Operation visibility: additive `Operation1` method and SDK command results with the published revision | Yes | 3a merged | Not started |
| 4b | `CommandTracker` in the shell; remove timed post-command reads | No | 2, 4a | Not started |
| 5a | Epochs, revisions and signals for daemon-owned state that lacks them, as additive methods or signals: status, providers, browse recents, settings, system control where displayed, the `Operation1` lifecycle (revision in `Get` and `Changed`), `Favorites1` and `WebShortcuts1` (epoch), `MediaWindow1` (revision in the read and `Changed`), and `MusicPins1` and `WebShortcutIcons1` (change signal) | Yes | 4a merged | Not started |
| 5b | Daemon published-state helper and migration of daemon-owned interfaces and their shell consumers (favorites, web shortcuts and their icons, music pins, media window, operations) | No | 5a | Not started |
| 6 | Event-driven inventory and confirmed activation in the KWin and X11 adapters | Yes: `PlatformWindows1.Activate` success changes from dispatch to observed activation in `platform-windows.md` (amends ADR-0039); a target that is already active counts as observed at once, and the wait for activation starts before dispatch; the adapter transport is internal | 0; operator tests need owner permission | Not started |
| 7 | Shared fault-scenario suite for every published state on a private bus; architecture check that flags new hand-written D-Bus state readers in the shell | No | 2, 5b | Not started |

### Exit criteria

- No shell catalogue owns an epoch counter, stale-reply ticket or retry timer outside `PublishedStateClient` and `CommandTracker`, except recorded exceptions.
- Every interface in the audit tables reports epoch or generation and revision in its read and its change signal, or is recorded as demand-only.
- A music provider state change reaches `Daemon1.StateChanged` without waiting for the fallback poll (private-bus test).
- Every SY item has a regression test that fails without its fix.
- The fault-scenario suite runs in CI for every published state.

### Measurements

Measured on the development machine before step 1 and after steps 3 and 6, recorded in this document: time from a provider change to the shell model update for music, media and browser; number of D-Bus calls per minute with the shell idle on Home; number of timers in the shell. These are engineering measurements, not acceptance thresholds.

## Risks

- **More signals.** Signalling provider info changes and music state increases traffic. Coalescing in the producer and in `PublishedStateClient` bounds it; ADR-0122 paging-lease limits still apply.
- **Migration regressions.** Each catalogue migration replaces working code. Existing catalogue tests must pass unchanged; migrate one catalogue per pull request.
- **Contract slot contention.** Three contract steps compete with other contract work, notably the open music task [#707](https://github.com/LimeBeck/arinn/issues/707). Folding step 3a into #707 or running it right after is a scheduling decision.
- **Platform behaviour.** Confirmed activation can turn today's silent focus failures into visible `Timeout` errors. That is intended, but the shell must present them.

## Owner decisions

The owner accepted ADR-0147 on 2026-12-02 and decided the remaining questions on 2026-12-03:

1. Priority relative to post-MVP music features: no new music features until step 3c lands.
2. Step 3a is a separate pull request, not part of [#707](https://github.com/LimeBeck/arinn/issues/707). On 2026-12-04 the owner moved its start forward: it does not wait for #707 to close, because the native music protocol it changes landed in [#710](https://github.com/LimeBeck/arinn/pull/710).
3. Operator tests for step 6 are permitted.
4. The remaining catalogues of step 2 start after the `DownloadCatalog` migration that introduces `PublishedStateClient` is merged, one catalogue per pull request.
