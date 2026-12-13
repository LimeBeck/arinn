# Roadmap

The single source of phase status ([ADR-0028](docs/adr/0028-documentation-governance.md)). Requirements are in the [specification](docs/specifications/arinn-specification.md); this file says **when** they are delivered and **how we know** they are done.

## Rules

- **Statuses:** `Planned` → `In progress` → `Done`. `Blocked` when waiting on a decision or an external dependency (say which).
- **Exit criteria** reference requirement IDs: acceptance criteria (AC-xx), gates (G-x.y), rules (R-xx), open questions (OQ-xx).
- **A phase is Done** only when every exit criterion holds with linked evidence (test, report or evidence file) **and** the documentation is synchronized: specification, ADRs, this file and changelog fragments. Items that are knowingly moved to a later phase are listed under *Carried over* with their target.
- **Open questions** listed under a phase must be decided before that phase starts the affected work.
- **Updating:** a pull request changes only the rows of the gates it closes or moves, and records the date; phase status is changed by the maintainer. This keeps parallel pull requests free of conflicts ([ADR-0036](docs/adr/0036-parallel-development.md)).
- **Tasks:** each phase is split into issues from the *Agent task* template before parallel work starts; issues name their zone and dependencies.
- **Every acceptance criterion** AC-01–AC-19 is assigned to exactly one phase below; `scripts/check-docs.py` enforces it.

## Overview

| Phase | Goal | Status |
| --- | --- | --- |
| [0](#phase-0--architecture-spike) | Architecture spike on KDE/Wayland | **Done** (2026-09-27) |
| [1](#phase-1--core-skeleton) | Production core skeleton, protocol and SDK | **Done** (2026-09-28) |
| [2](#phase-2--applications) | Desktop applications, Steam, ES-DE | **Done** (2026-09-28) |
| [3](#phase-3--browser) | Chrome integration — first daily-usable build | In progress |
| [4](#phase-4--media) | MPRIS, local library and mpv | In progress |
| [5](#phase-5--product-mvp) | Downloads, full UI, persistence, packaging — MVP | In progress |
| [6](#phase-6--rich-integrations-post-mvp) | Rich integrations after the MVP | Planned |

## Current delivery snapshot — 2026-12-12

Phases 3–5 remain **In progress**. This snapshot covers
[master at `83425d6d`](https://github.com/LimeBeck/arinn/tree/83425d6d42873df7763ec89b5be6ff1cebc5666a)
since the [v0.2.0 release](https://github.com/LimeBeck/arinn/releases/tag/v0.2.0).
On 2026-11-07 the [owner's TV report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)
confirmed playback, Downloads and normal Quick menu use. The owner also accepted
the current TV design and navigation ([#756](https://github.com/LimeBeck/arinn/issues/756),
G-5.1). The report covers that TV and gives no exact build or per-scenario traces.

| Delivery | Implemented baseline | Remaining work |
| --- | --- | --- |
| Browser | Service shortcuts, tab catalogue and activation, Home and return to a tab | Verify launch, tab switching and Home/Return on KDE/Wayland and XFCE/X11 (AC-03–AC-06) |
| Media | MPRIS controls, library, mpv playback, OSD and resume. Playback input [#141](https://github.com/LimeBeck/arinn/issues/141) and Continue fixes [#581](https://github.com/LimeBeck/arinn/issues/581) and [#448](https://github.com/LimeBeck/arinn/issues/448) are closed | Exercise a real MPRIS player (AC-09) and repeat playback checks on XFCE/X11 (G-5.5) |
| Home | The New row includes recently discovered films and series, including series with new episodes ([#587](https://github.com/LimeBeck/arinn/issues/587), [#591](https://github.com/LimeBeck/arinn/pull/591)) | Repeat navigation checks on XFCE/X11 (G-5.5) and resolve [silent interface sounds](https://github.com/LimeBeck/arinn/issues/727) |
| Product shell | Downloads, settings, keyboards, Quick menu, dedicated session and desktop switching | Complete the remote, session and platform checks below (AC-18–AC-19, G-5.2–G-5.9) |

### Remaining MVP acceptance and stabilization

- Verify remote-only typing, keyboard visuals and focus in external applications
  (G-5.6, G-5.9). Exercise [Quick menu recovery after daemon loss](https://github.com/LimeBeck/arinn/issues/507)
  and [login, desktop switching and return](https://github.com/LimeBeck/arinn/issues/438).
- Complete [XFCE/X11 acceptance](https://github.com/LimeBeck/arinn/issues/186) and
  [suspend, wake, lock and ambient checks](https://github.com/LimeBeck/arinn/issues/148).
  Measure [background capture](https://github.com/LimeBeck/arinn/issues/149) and
  performance on the target device (G-5.2, G-5.4).
- Record clean package installation, startup and removal (G-5.3). Track
  [open CI alerts](https://github.com/LimeBeck/arinn/issues?q=is%3Aissue%20is%3Aopen%20label%3Aci-red)
  separately from package qualification and [documentation cleanup](https://github.com/LimeBeck/arinn/issues/615).

### Stabilization on master

| Closed task | Merged change |
| --- | --- |
| [Daemon load #605](https://github.com/LimeBeck/arinn/issues/605) | [#625](https://github.com/LimeBeck/arinn/pull/625) avoids rebuilding unchanged snapshots and writing unchanged counters |
| [Library probe deadlock #600](https://github.com/LimeBeck/arinn/issues/600) | [#699](https://github.com/LimeBeck/arinn/pull/699) fixed pipe handling in the media probe |
| [Unreported CI failures #614](https://github.com/LimeBeck/arinn/issues/614) | [#621](https://github.com/LimeBeck/arinn/pull/621) added alerts for failed master and nightly runs |

The [state synchronization plan](docs/architecture/state-synchronization.md#migration-plan)
now has a shared client in Downloads ([#929](https://github.com/LimeBeck/arinn/pull/929))
and music state signals in the SDK ([#935](https://github.com/LimeBeck/arinn/pull/935),
step 3a). New music features remain on hold through step 3c under ADR-0147.

### Regression work proposed after the master review

State synchronization has priority. [Master at `88331712`](https://github.com/LimeBeck/arinn/tree/883317125f570d3b3d3e28bab84a0b72b65c5408)
includes fixes for 11 of the 12 findings in #942–#953 and the prerequisite
resume extension. Phase statuses and acceptance criteria are unchanged.

| Merged work | Regression coverage |
| --- | --- |
| [Media reads #942](https://github.com/LimeBeck/arinn/pull/954) | A failed read or rejected revision breaks tracking continuity. A cached session cannot advance Continue during an outage or invent a stop on recovery. |
| [Resume publication #944](https://github.com/LimeBeck/arinn/pull/957) | A delayed write cannot undo a restart or drop another film's saved position from the published snapshot. |
| [Position-only writes #955](https://github.com/LimeBeck/arinn/pull/956) and [paused seeks #943](https://github.com/LimeBeck/arinn/pull/960) | The daemon and library use the optional [resume extension](docs/adr/0149-resume-position.md). A paused seek into the credits survives reopening without marking the film watched. Playback and confirmed EOF still count. |
| [Browser snapshots #945](https://github.com/LimeBeck/arinn/pull/958) | A delayed snapshot cannot restore closed tabs after a newer update or a reconnect. |
| [Music SDK #946](https://github.com/LimeBeck/arinn/pull/965) | A stalled read cannot block registration or overwrite newer state. A retried command keeps its committed result. |
| [Downloads #950](https://github.com/LimeBeck/arinn/pull/959) | The queue advances during a blocked import. The first page after restart restores matching Watch targets. Replaced providers and remapped outputs cannot publish stale results. |
| [Library imports #947–#949](https://github.com/LimeBeck/arinn/pull/960) | Replays check the current output path. A missing subtitle no longer suppresses a valid video. Hard links within a root keep one playable item and preserve resume history across rescans. |
| [Artwork #952](https://github.com/LimeBeck/arinn/pull/960) | The scan lists artwork once per directory for 1, 32 and 128 films and picks up changes on the next scan. |
| [Address and search #953](https://github.com/LimeBeck/arinn/pull/961) | Address previews skip settings. Search previews still read the current engine off the async runtime. A fixture with 12 of each reduced settings reads from 24 to 12. |

**Browser window reuse [#951](https://github.com/LimeBeck/arinn/issues/951).**
The [owner chose](https://github.com/LimeBeck/arinn/issues/951#issuecomment-7670690333)
same-window navigation for an explicit address or search. Shortcuts only
focus a matching window. The [decision record](https://github.com/LimeBeck/arinn/pull/968)
and [provider contract](https://github.com/LimeBeck/arinn/pull/967) are
separate from verification of the second destination in the running browser.

## Parallel UI work alongside Phase 1

On 2026-09-28 the owner approved starting presentation and local navigation
alongside the Phase 1 core and API work. The table records that initial split.
Production models and screen bindings are now in place. See
[Home and Applications](docs/architecture/ui-components.md#production-home-and-applications),
[Browser](docs/architecture/ui-browser.md#verification),
[Library](docs/architecture/ui-library.md), and the Phase 5 keyboard, quick-menu
and session rows for the remaining device checks.

| Workstream | Initial scope | Coordination boundary |
| --- | --- | --- |
| Core/API | Phase 1 daemon contracts, runtime, SDK, demo and shell transport migration | Own production D-Bus contracts and the shell C++ transport/model layer |
| UI presentation | QML design tokens, typography, reusable cards/buttons, Home and global navigation; loading, empty, error and unavailable states | Consume explicit presentation models; coordinate shared components before splitting screen work |
| Input and UI verification | Local D-pad/pointer handling, focus scopes and restoration, Qt Quick Test and visual comparison | Assign one owner for shared focus/input code; screen work uses that interface |

### First UI increment

- Implement the QML design system, Home and global navigation using the
  [design contract](docs/specifications/arinn-specification.md#15-design-contract)
  and its handoff references. The current specification governs behaviour,
  including Home/Back; the HTML prototype is a visual reference.
- Exercise populated, empty, loading, error and unavailable presentations with
  explicit development/test fixtures. Fixtures do not become a production backend
  or define new capability contracts.
- Keep focus, navigation and interaction state local to the shell. Production
  data and commands go through the daemon via asynchronous C++ models, respecting
  R-01–R-05 and AC-12. Provider business logic does not move into QML.
- Verify local navigation and focus restoration with Qt Quick Test, and compare
  the implemented states with the handoff at logical 1920×1080 and 4K scale.
  Record evidence for this subset without claiming full Phase 5 acceptance.

### Dependencies and integration

Visual components and fixture-based UI tests need not wait for all Phase 1 gates.
Production binding follows the reviewed versioned contracts (G-1.5), the required
daemon operations and demo fixtures; it is coordinated with the shell migration
to `org.arinn.Daemon1` (G-1.4). Use the demo provider through the daemon for
integration tests, including delayed/unavailable providers and reconnects.

Before parallel implementation, agree on presentation-model fields and actions,
and assign ownership of shared QML components, focus code, C++ models and build
files so separate changes do not compete for the same files.

Hidden-player input (OQ-01), global media/volume keys (OQ-04) and the New projection (OQ-05) were decided by the owner on 2026-09-28; the later owner request of 2026-10-29 enables New under [#587](https://github.com/LimeBeck/arinn/issues/587). These dependencies
do not block the first UI increment's generic components and fixture-based views.
Production Activity background capture, session actions and their performance
checks retain their existing phase gates. Real-desktop operator tests still
require explicit permission.

## Phase 0 — Architecture spike

**Status:** Done (2026-09-27). Evidence: [gate matrix](docs/architecture/phase-0-gate.md), [report](docs/architecture/phase-0-report.md), [runbook](docs/architecture/phase-0-runbook.md).

Goal: prove the architecture on KDE Plasma 6 / Wayland before significant UI work — Qt/QML shell, Rust daemon, D-Bus, external plugin process, global Home over Chrome and a game, focus return.

| Exit criterion | Result |
| --- | --- |
| G-0.1 Qt/QML ↔ Rust over D-Bus, no UI blocking | Pass |
| G-0.2 External demo process: register, snapshot, crash/restart with a new generation | Pass |
| G-0.3 Chrome Home/Return | Pass (window level) |
| G-0.4 Steam and a fullscreen game Home/Return | Pass |
| G-0.5 Removed target window handled | Pass |
| G-0.6 Repeated Home, no duplicate shell | Pass |
| G-0.7 Activity background feasibility | Pass (feasibility) |
| G-0.8 Lock/sleep/session shutdown | Deferred by the project owner → Phase 5 |

**Carried over:** production Activity matching after window remap (→ Phase 2); background capture lifecycle and performance (→ Phase 5); real lock/suspend/logout (→ Phase 5, AC-19); multi-monitor edge cases and compositor restart (→ Backlog).

## Phase 1 — Core skeleton

**Status:** Done (2026-09-28), under explicit owner authorization.

The production registry, systemd adapter, SDK, application API, operation lifecycle,
persistence, CLI and shell migration are implemented. Local private-bus contracts
cover the demo fixtures, recovery and limits; versioned XML is checked against live
introspection. See the [implementation record](docs/architecture/phase-1-progress.md)
for verification evidence. Real systemd/KDE checks also passed ([live evidence](docs/architecture/phase-1-live-evidence.json)).
CI and clean Arch package checks passed on 2026-09-28 ([CI evidence](docs/architecture/phase-1-progress.md#release-qualification)).
Branch protection is enabled and verified. The [v0.1.0 pre-release](https://github.com/LimeBeck/arinn/releases/tag/v0.1.0)
was published through the [successful release pipeline](https://github.com/LimeBeck/arinn/actions/runs/36416052425)
on 2026-09-28; all Phase 1 exit criteria are met.

**Decision resolved (2026-09-28):** OQ-06 uses SHA-256 of `provider_id`
([ADR-0034](docs/adr/0034-provider-data-directory-identity.md)); provisioning and
registry-reset recovery tests are implemented.

Goal: replace the spike interfaces with the production core, so every later phase adds providers instead of changing the core.

Scope:

- `arinnd`: `org.arinn.Daemon1` API; plugin registry with manifest discovery, transient units, registration and generations; snapshots with paging; asynchronous operations, errors and limits ([implementation baseline](docs/architecture/implementation-baseline.md), [plugin runtime](docs/architecture/plugin-runtime.md)).
- `arinn-protocol` and `arinn-plugin-sdk` (permissive license); `arinn-plugin-demo` rebuilt on the SDK with the fixtures of spec §17.
- `arinnctl`: `status`, `providers`, `capabilities`, `activities`, `diagnostics`, `provider restart`, `providers reload`, `--json`, exit codes.
- Shell receives all data only through the daemon.
- `config.toml` and `state.sqlite3` with migrations; structured JSON logging.
- CI/CD per [ADR-0033](docs/adr/0033-ci-cd-and-releases.md) is in place (pipeline, nightly, package install test, gated releases); Phase 1 extends the test suites it runs.

| Exit criterion | Evidence |
| --- | --- |
| G-1.1 Contract suite passes against the demo provider for its declared capabilities | Local and CI private-bus coverage passed (2026-09-28; [evidence](docs/architecture/phase-1-progress.md#release-qualification)) |
| G-1.2 Crash/restart, daemon restart, disappear/reappear and stale generation covered by integration tests | Local and CI private-bus coverage passed (2026-09-28; [evidence](docs/architecture/phase-1-progress.md#release-qualification)) |
| G-1.3 Limits, validation and timeouts rejected/handled as specified (malformed, oversized, slow provider) | Local and CI private-bus coverage passed (2026-09-28; [evidence](docs/architecture/phase-1-progress.md#release-qualification)) |
| G-1.4 Shell application/provider integration data and commands use `org.arinn.Daemon1` and its daemon-owned endpoints; no executable `Spike1` interfaces remain. Independent session observation follows ADR-0041 | Source review passes the clarified boundary (2026-09-28; [review](docs/architecture/phase-1-shell-review.md), [owner decision](docs/adr/0041-independent-session-lifecycle-guard.md)); prior Qt/private-bus [CI evidence](docs/architecture/phase-1-progress.md#release-qualification). R-05 lifecycle transport extraction was merged in [#32](https://github.com/LimeBeck/arinn/pull/32), closing [#29](https://github.com/LimeBeck/arinn/issues/29) |
| G-1.5 Versioned introspection XML for the application capability and the daemon API | [XML contracts](docs/plugin-api/README.md), live introspection comparison |
| AC-11 Dynamic provider: install/remove a manifest and reload without core changes | Local and CI manifest remove/reinstall and reload tests passed (2026-09-28; [evidence](docs/architecture/phase-1-progress.md#release-qualification)) |
| AC-12 No product-specific conditions in the shell | Production shell source review passed (2026-09-28; [review](docs/architecture/phase-1-shell-review.md)); prior local/CI test evidence remains in the [implementation record](docs/architecture/phase-1-progress.md#release-qualification) |
| G-1.6 Branch protection on `master` requires all CI checks and the CLA; the first `v0.1.0` pre-release is published through the release pipeline | Pass (2026-09-28): required checks and CLA enforced by verified branch protection; `v0.1.0` published by the successful release pipeline, with downloaded asset checksums verified ([evidence](docs/architecture/phase-1-progress.md#release-qualification)) |

## Phase 2 — Applications

OQ-03 was resolved by the owner on 2026-09-28:
the desktop provider launches the browser; the Chrome provider declares only
`browser` ([ADR-0038](docs/adr/0038-browser-launch-ownership.md)).
Implementation is tracked in [issue #20](https://github.com/LimeBeck/arinn/issues/20);
the provider and platform backend are implemented with [isolated verification](docs/architecture/desktop-provider.md).

**Status:** Done (2026-09-28), by owner decision: the owner's manual checks of
the v0.1 package on their KDE Plasma 6 / Wayland machine (commit `e97879b`)
count as the real KDE qualification for [#35](https://github.com/LimeBeck/arinn/issues/35).
The owner reported that every check below passed; no agent-run operator test and
no evidence JSON exist for them. Kernel cgroup separation was not inspected
directly; only application survival across a provider restart was checked.

Goal: launch and return to ordinary applications, Steam and ES-DE through `arinn-plugin-desktop`.

| Exit criterion | Evidence |
| --- | --- |
| AC-07 Steam launches from its own tile | Passed, owner's manual check (2026-09-28) |
| AC-08 EmulationStation launches from its own tile | Passed, owner's manual check (2026-09-28) |
| G-2.1 Applications → Chrome/Steam/ES-DE → Home → Back → the same application | Passed, owner's manual check (2026-09-28): launch from Applications puts the window above the shell ([#72](https://github.com/LimeBeck/arinn/pull/72)), switching to an open window works ([#73](https://github.com/LimeBeck/arinn/pull/73)), Home → Return reaches the same application; Steam and ES-DE from their tiles |
| G-2.2 Restarting or removing the desktop plugin does not kill launched applications (separate scopes) | Private-bus fixture lifetime passed (2026-09-28; [evidence](docs/architecture/desktop-provider.md#verification-status)); on the owner's KDE session a launched application survived `arinnctl provider restart desktop` (owner's manual check, 2026-09-28). Kernel cgroups not inspected |
| G-2.3 Production Activity matching survives window remap (carried over from Phase 0) | Daemon/provider and adapter remap fixtures passed (2026-09-28; [evidence](docs/architecture/desktop-provider.md#verification-status)); on real KDE, activation of an open window and Home → Return passed with a stable adapter connection (owner's manual check, 2026-09-28). A window remap was not specifically exercised |

## Phase 3 — Browser

**Status:** In progress (2026-10-31). Browser launch ownership (OQ-03) was resolved by
[ADR-0038](docs/adr/0038-browser-launch-ownership.md); online-service tiles (OQ-02)
were resolved on 2026-09-28 as Arinn-owned web shortcuts ([ADR-0043](docs/adr/0043-web-shortcuts.md)).

Goal: the main daily scenario — Arinn becomes usable every day.

| Exit criterion | Evidence |
| --- | --- |
| AC-03 Chrome or an online service opens from Home | Operator test |
| AC-04 Existing tabs are shown and switchable | Partial (evidence indexed 2026-10-31): [native-host/provider chain tests](plugins/chrome/tests/chain.rs), [browser model/UI verification](docs/architecture/ui-browser.md#verification). Full operator acceptance remains open |
| AC-05 Global Home over Chrome | Operator test |
| AC-06 Return to the same browser activity (tab level) | Operator test |
| AC-10 Chrome provider crash does not crash shell or daemon | Pass (integration, CI): `plugins/chrome/tests/isolation.rs` `chrome_provider_crash_does_not_crash_the_daemon` kills the provider with SIGKILL; the daemon stays up and the browser becomes unavailable. The shell shows the unavailable state without failing (`browser_catalog_test`, [#296](https://github.com/LimeBeck/arinn/pull/296)). Recorded 2026-10-06 ([#353](https://github.com/LimeBeck/arinn/issues/353)) |
| G-3.1 Minimal extension permissions follow specification §7.1; native host limits and reconnect as specified | **Historical baseline pass:** `tabs` and `nativeMessaging` only, recorded 2026-10-06 ([#353](https://github.com/LimeBeck/arinn/issues/353)). **Prepared amendment, owner review pending:** [#771/#776](https://github.com/LimeBeck/arinn/pull/776), proposed [ADR-0141](docs/adr/0141-temporary-browser-authorization.md), adds `storage` only for opaque temporary-authorization handles and a fail-closed flag in `storage.session`; no content scripts/host permissions or authorization/browsing content storage. Current manifest/installed-permission assertions and 38 authorization regressions cover this implementation; this is not a new gate/phase pass. Native framing remains 1 MiB to/8 MiB from the browser (`frames_round_trip_and_enforce_limits`), real host-chain tests cover routing, and reconnect uses capped backoff without command replay. |

## Phase 4 — Media

**Status:** In progress (2026-10-31). OQ-01 and OQ-05 were resolved by the owner on 2026-09-28 ([ADR-0046](docs/adr/0046-shell-input-layer-during-playback.md); the later New request is tracked in [#587](https://github.com/LimeBeck/arinn/issues/587)).

Goal: MPRIS media control, the local library and playback in external mpv with Arinn's OSD.

| Exit criterion | Evidence |
| --- | --- |
| AC-09 MPRIS session shown and controlled | Partial (evidence indexed 2026-10-31): [synthetic-player integration suite](plugins/mpris/tests/players.rs), [MPRIS contract](docs/architecture/media-mvp.md#mpris). Real-player/operator qualification remains open |
| AC-15 Library scan of local and mounted folders, fallback metadata, unavailable mount, film and episode start | Pass (integration, CI). Scan, names, NFO and artwork: `plugins/library/tests/catalogue.rs` (`scans_films_series_artwork_and_hostile_nfo`, `tv_season_folders_form_one_series`). Fallback metadata: `missing_ffprobe_keeps_the_catalogue_and_unknown_duration`. Unavailable root keeps entries: `missing_file_and_unavailable_root_keep_the_uuid`. Film and episode start through the daemon: `crates/arinnd/src/runtime/library_tests.rs` `a_launch_opens_the_item_in_the_media_provider`; in the shell, `library_catalog_test` `seriesLaunchResolvesToAnEpisode`. A mounted folder is an ordinary configured root; no network mount was exercised. Recorded 2026-10-06 ([#353](https://github.com/LimeBeck/arinn/issues/353)) |
| AC-16 Play/pause/seek, audio/subtitle selection, resume after restart, Continue | Owner reports video/playback works on the TV, 2026-11-07 ([report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)); no new per-scenario trace or exact build was supplied. Automated evidence: [mpv playback tests](plugins/mpv/tests/playback.rs), [bus integration](plugins/mpv/tests/bus.rs), [media contract](docs/architecture/media-mvp.md). Additional-platform acceptance remains under G-5.5 |
| G-4.1 Media integration gate: OSD over video without losing playback, shell input layer per ADR-0046, Home/Return | Owner confirms video works on the TV, 2026-11-07 ([report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)); this replaces the blanket pending current-TV playback statement. Existing managed input/Home/Return coverage is recorded under #141/#309. No new operator trace is claimed; the nested-compositor production architecture choice in #433 remains separate |

## Phase 5 — Product MVP

**Status:** In progress (2026-10-31). OQ-04 was resolved by the owner on 2026-09-28 (Plasma handles media/volume keys outside the shell). OQ-06 was resolved by [ADR-0034](docs/adr/0034-provider-data-directory-identity.md).

Goal: everything needed to use Arinn as the HTPC shell — the full design, Downloads, persistence, diagnostics, error UX, power and packaging.

The [parallel UI workstream](#parallel-ui-work-alongside-phase-1) starts with a
bounded presentation/navigation increment alongside Phase 1. This phase integrates
and accepts the full UI; early component work does not close its criteria.

| Exit criterion | Evidence |
| --- | --- |
| AC-01 Autostart after login shows Home | Passed on KDE Plasma 6 / Wayland, owner's manual check on the target HTPC (reported 2026-10-06, [#353](https://github.com/LimeBeck/arinn/issues/353)). No agent-run operator test and no evidence JSON exist for it. Opt-in session units: [ADR-0042](docs/adr/0042-opt-in-session-autostart.md), [#52](https://github.com/LimeBeck/arinn/issues/52); offline unit and loader checks run in the package test. XFCE/X11 remains under G-5.5 |
| AC-02 Full D-pad navigation | Owner accepted the current TV interface/navigation on 2026-11-07 ([#756](https://github.com/LimeBeck/arinn/issues/756), [report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)); existing UI tests cover the shell. Global external-keyboard acceptance remains separate under G-5.9 |
| AC-13 No profile selection or login | Pass (review, 2026-10-06, [#353](https://github.com/LimeBeck/arinn/issues/353)): the shell starts at Home. The QML and C++ sources of `apps/arinn-shell` contain no profile, account, login or password flow |
| AC-14 Focus and primary actions readable from 3 m | Owner accepted the current TV interface on 2026-11-07 after the TV-design check was listed ([report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)); qualitative owner acceptance, not an agent-run distance measurement |
| AC-17 Downloads with Transmission, import into Library exactly once | Owner confirms Downloads works on the TV, 2026-11-07 ([report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)). Earlier detailed evidence (2026-10-06, snapshot `1bd20d6`) confirms the real queue, completed-series Watch/playback and exactly one series with 8 distinct episode files. [Provider tests](plugins/transmission/tests/provider.rs) and [routing/import tests](crates/arinnd/src/runtime/download_tests.rs) remain the automated evidence; no new individual control/error-state traces are claimed |
| AC-18 Home/Back table with standard keyboard input, Esc/Backspace exception | Partial overall (updated 2026-10-31): the 2026-10-06 evidence below covers the original shell rows only. The later external-keyboard scope remains subject to G-5.9 operator acceptance. Pass (UI tests, CI) for the original rows inside the shell. `tests/ui/tst_home_back.qml` (`HomeBackTable`) covers modal/sheet/navigation, nested screen, Home with and without a return Activity, and Backspace in a field. Home and Menu on every screen, including from a focused text field and an open Settings editor, are covered by `library_catalog_test` `menuOpensNavigationOverSectionScreens` and `SettingsView::test_home_from_editors_and_sheets` ([#334](https://github.com/LimeBeck/arinn/pull/334)). The external-application row is platform behaviour, covered by AC-05/G-0.3–G-0.4. Recorded 2026-10-06 ([#353](https://github.com/LimeBeck/arinn/issues/353)) |
| AC-19 Suspend, wake, lock screen and ambient (carried over G-0.8) | Operator test |
| G-5.1 UI matches the design handoff states and the 22 screenshots | Current TV interface accepted by the owner on 2026-11-07, explicitly requesting closure of the design review ([#756](https://github.com/LimeBeck/arinn/issues/756), [report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)). [Current public captures](docs/design/showcase/README.md) document implemented screens; independent bugs and the interface-sound failure #727 remain separate |
| G-5.2 Activity background capture lifecycle and budget (carried over G-0.7) | Partial (updated 2026-10-31): KDE/X11 producer/runtime implementation merged (#490–#493); [#149](https://github.com/LimeBeck/arinn/issues/149) remains open for device measurements. Per-card capture is separate (#362) |
| G-5.3 Arch/EndeavourOS package installs, starts and uninstalls cleanly | Partial (evidence indexed 2026-10-31): [package smoke](tests/package/smoke.py), [session checks](tests/package/session.py), [uninstall checks](tests/package/uninstall.py), wired in [package CI](.github/workflows/package.yml). The [CI alerting change](https://github.com/LimeBeck/arinn/pull/621) closed [#614](https://github.com/LimeBeck/arinn/issues/614). The 2026-12-12 review adds no new package qualification run. |
| G-5.4 Performance budgets of spec §6.5 measured on the target device | [Measurement harness](docs/architecture/performance-harness.md) with offscreen/private-bus smoke checks; target-device measurement report remains pending |
| G-5.5 Operator acceptance of AC-01–AC-19 repeated on an X11/EWMH desktop (XFCE) in addition to KDE Plasma 6/Wayland (P-09, [ADR-0080](docs/adr/0080-mvp-platforms.md)) | Operator test on each platform |
| G-5.6 On-screen keyboard: every text field can be filled with the remote alone (spec §6.2, [ADR-0103](docs/adr/0103-on-screen-keyboard.md), [#418](https://github.com/LimeBeck/arinn/issues/418)) | Partial (UI and C++ tests, 2026-10-09 and 2026-10-21, [ui-keyboard.md](docs/architecture/ui-keyboard.md)): Site or search, both shortcut editor fields, string settings and, since 2026-10-21, the Settings path editors (KB-5 context row without subfolder suggestions, which wait for DR-27; [#426](https://github.com/LimeBeck/arinn/issues/426)) type with the panel. Open: the pixel comparison with `kb-*.png` at 1080p and 4K, and the operator test with the remote |
| G-5.7 Quick menu: a global key (`quick_menu_shortcut` and the remote's Menu key) opens a side sheet over the current Activity with Now playing, volume and mute, network status, Sleep and the power menu, Open Home and Close Arinn; Back returns to the same Activity; degraded without the daemon (spec §5.7, §6.2, §6.3, [#439](https://github.com/LimeBeck/arinn/issues/439)) | Owner confirms the Quick menu works on the TV, 2026-11-07 ([report](https://github.com/LimeBeck/arinn/issues/866#issuecomment-6704400452)); current-TV normal-use acceptance is recorded. Existing UI/model/adapter tests cover the implementation. Special daemon-loss/KGlobalAccel release and remaining XFCE/X11 matrix stay under [#507](https://github.com/LimeBeck/arinn/issues/507) / G-5.5; those scenarios were not reported as tested |
| G-5.8 Dedicated Arinn session: the Arinn login entries start Arinn on KDE Plasma 6/Wayland and on XFCE/X11; **Switch to desktop** in the power menu (live list of applications that will close, Cancel as the default focus) makes the next login the plain desktop; **Return to Arinn** reverses it; opt-in autostart keeps working (spec §4.2, §5.7, §18, [#438](https://github.com/LimeBeck/arinn/issues/438)) | Open: the operator test on the HTPC (log in to Arinn, switch to the desktop, return; owner permission) and the ADR-0107 open point (a logout an application cancels later). Session entries, the switch path and their package tests: [#476](https://github.com/LimeBeck/arinn/pull/476). Daemon action: `SystemControl1.GetSessionSwitch`/`SwitchToDesktop` ([system control](docs/architecture/system-control.md#switch-to-desktop)), unit and private-bus tests only ([#438](https://github.com/LimeBeck/arinn/issues/438)). Power-menu entry ([power menu](docs/architecture/ui-power.md)): offscreen QML, model and production-`Main.qml` tests only ([#510](https://github.com/LimeBeck/arinn/pull/510)) |
| G-5.9 Global on-screen keyboard: the keyboard key (`keyboard_shortcut` and the remote's microphone button) opens the on-screen keyboard over the focused external application, which keeps focus; text reaches only that window, never while the session is locked, and is never logged; works on KDE Plasma 6/Wayland and on X11/EWMH (spec §6.2, §12.5, AC-02, AC-18, [#434](https://github.com/LimeBeck/arinn/issues/434)) | Open. Implemented in [#484](https://github.com/LimeBeck/arinn/pull/484) on the contract of ADR-0105, offscreen only: daemon routing and trust rules (`keyboard_routing` tests on private buses, no typed text in logs); the keyboard key next to Home and the quick menu on KDE (`global_home`, `window_tests`, `kwin_adapter.test.cjs`) and on EWMH; X11 delivery through XTest with the target keeping focus (Xvfb tests, ASCII and Cyrillic on an English keymap); the KDE input method against a fake `zwp_input_method_v1` compositor; the shell's external mode (`external-keyboard`, `external-keyboard-x11`: Back, Home, the shell on screen and a lock close it, Menu changes nothing, the panel never takes focus); `phase1.py` wire checks. Remaining: the operator test with the remote, a YouTube search in managed Chrome on KDE/Wayland and on XFCE, and the hwdb remap of the microphone (owner permission) |

## Phase 6 — Rich integrations (post-MVP)

**Status:** Planned. Starts after the Plugin API is declared stable (specification 1.0).

Candidates: Steam provider (library, artwork, recent games), ES-DE provider, Jellyfin provider, TV/webOS control, gamepad input, adding torrents from Arinn. Each must fit existing capabilities or go through an API review (R-09, R-10).

### Music

**Status:** Native local/Yandex implementation and selected single-row layout B merged in [MR #710](https://github.com/LimeBeck/arinn/pull/710) on 2026-11-03. Follow-up [#771](https://github.com/LimeBeck/arinn/issues/771) implements CloudMus-compatible browser confirmation and verifies the Music API before connecting, following the owner's 2026-11-04 choice to permit the SDK registration and its embedded secret. The own Arinn registration completed OAuth but failed Music API access on the owner's TV. Compatibility does not yet establish live account/audio qualification. Parent tasks [#707](https://github.com/LimeBeck/arinn/issues/707) and [#677](https://github.com/LimeBeck/arinn/issues/677) retain that qualification. The [research](docs/architecture/music-discovery.md), [design brief](docs/design/music-design-brief.md) and [prototype](docs/design/prototypes/music/README.md) remain the design references; #700 is superseded. No provider qualification, MVP acceptance, phase status or stable Plugin API gate is changed by this entry.

On 2026-12-03 the owner put new music features on hold until step 3c of the [state synchronization plan](docs/architecture/state-synchronization.md#migration-plan) lands ([ADR-0147](docs/adr/0147-one-state-synchronization-model-on-every-boundary.md)).

Goal: browse and play music through one native Arinn interface, with tracks, albums, playlists and search supplied by separate providers. Opening service websites is not the intended music experience.

Initial provider candidates (support is subject to feasibility checks):

- Yandex Music;
- Spotify;
- SoundCloud;
- YouTube Music;
- local music library.

Work proceeds in this order:

1. Define requirements and check each service's API, authentication, playback and subscription restrictions. Record supported features and blockers before promising provider support; define local library scanning and metadata requirements.
2. Design the shared music experience: source selection, search, artists, albums, playlists, track lists, playback queue and player controls. Include remote navigation and focus, account connection, loading, empty, unavailable and error states. Review the design before implementation.
3. Specify the provider contract and playback ownership through an API review (R-09, R-10). Keep service-specific integration in providers and route shell commands through the daemon.
4. Implement the shared interface and providers that pass the feasibility checks after their contracts and dependencies are ready. The owner authorized one combined design/API/UI/local/Yandex MR (#710); other providers remain separately scoped. Keep blocked candidates tracked with their restrictions and evidence; the owner decides whether to defer them or approve an alternative. Do not treat a blocked candidate as implemented or silently remove it from the requested scope.
5. Verify browsing, search, playback and queue behaviour, account and service failures, local file availability and remote navigation. Qualify each provider separately; require explicit permission for real-desktop operator tests.

The design scope also includes provider-owned personal selections and continuous
radio (My Wave, personal mixes and radio from a track), station pins and supported
feedback. The prototype distinguishes finite playlists from replenished queues
and covers refill/loading/retry, exhausted-buffer and feedback failure states;
see [MU-11–MU-15](docs/architecture/music-discovery.md#proposed-common-requirements).
Recommendations remain provider-owned; this is not an Arinn recommendation engine
or evidence of a qualified streaming integration.
The owner selected player layout B (balanced groups with centered transport) on
2026-11-01; it is the [prototype](docs/design/prototypes/music/README.md) default.

## Backlog

- Multi-monitor edge cases: hot unplug, mirrored outputs, moving the Activity while Home is open.
- KWin compositor restart while Arinn runs.
- Live compositor texture instead of the last frame.

### Feature backlog and decision dependencies

These are existing requests, not a newly committed delivery order or release date.

| Feature | Current state / dependency |
| --- | --- |
| Library metadata enrichment, folder and season navigation ([#242](https://github.com/LimeBeck/arinn/issues/242)) | Offline folder/season navigation approved on 2026-11-01; implementation [#629](https://github.com/LimeBeck/arinn/issues/629) follows merged hierarchy contract [#627](https://github.com/LimeBeck/arinn/pull/627). Online enrichment/source precedence remain planning work |
| Web-service screenshots on Continue cards ([#362](https://github.com/LimeBeck/arinn/issues/362)) | Per-window cache/transport increment still required; Home background capture alone does not deliver it |
| Embedded playback via nested Wayland compositor ([#433](https://github.com/LimeBeck/arinn/issues/433)) | Spike measured synthetic 4K30/60; owner review and production architecture decision pending. [libmpv #244](https://github.com/LimeBeck/arinn/issues/244) is a separate conditional fallback |
| Input assignment UI, per-device bindings and gamepads ([#64](https://github.com/LimeBeck/arinn/issues/64)) | Basic shell bindings already delivered; remaining scope unscheduled, gamepads a Phase 6 candidate |
| Steam game library, artwork and game-level Activities ([#435](https://github.com/LimeBeck/arinn/issues/435)) | Post-MVP; waits for stable Plugin API / Phase 6 |
| Notifications over external applications ([#440](https://github.com/LimeBeck/arinn/issues/440)) | Post-MVP proposal; event policy and design pending |
| Android TV home screen / launcher and AAOS head-unit variant ([#198](https://github.com/LimeBeck/arinn/issues/198)) | Post-MVP; Linux MVP first. [Specification, staged PoC plan and verification criteria](docs/architecture/android-tv-plan.md) prepared; TV and AAOS qualified separately; Android builds/device tests not run, production decisions pending |
| Voice control ([#85](https://github.com/LimeBeck/arinn/issues/85)) | Unscheduled post-MVP request; recognition, microphone and activation choices pending |

The other Phase 6 candidates above (ES-DE, Jellyfin, TV/webOS and torrent addition)
remain candidates, not started implementations.
