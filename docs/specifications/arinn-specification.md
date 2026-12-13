# Arinn Specification

| | |
| --- | --- |
| **Version** | 0.7 |
| **Status** | Current — the single source of current requirements ([ADR-0028](../adr/0028-documentation-governance.md)) |
| **Date** | 2026-10-30 |
| **Supersedes** | [Developer Specification v0.3](developer-specification-v0.3.md) (Russian, kept unchanged as history) |
| **Target platform** | Linux HTPC: KDE Plasma 6 on Wayland and X11 desktops with an EWMH window manager (XFCE first) |
| **Primary UX** | TV-first, D-pad-first, air mouse supported |
| **Architecture principle** | Plugin-first, capability-based API |

---

## 1. Document control

### 1.1. How this document is used

This specification states **what** Arinn must do and the architectural constraints it must respect. The reasons behind decisions are recorded in [Architecture Decision Records](../adr/README.md); detailed technical contracts live in [`docs/architecture`](../architecture) and [`docs/plugin-api`](../plugin-api); phase status and exit criteria live in the [roadmap](../../ROADMAP.md).

If this document conflicts with any other living document, this document wins and the conflict is a bug to be fixed. Historical sources (v0.3, the design handoff and its archive, the brand guide) are never edited; where they differ from this document, this document applies.

The key words **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** are used as in RFC 2119. Plain descriptive text is informative.

### 1.2. Changing this document

- Every change goes through a pull request.
- A change to an architectural decision (see [ADR-0028](../adr/0028-documentation-governance.md) for the list) needs an ADR in the same pull request.
- Pull requests change the text but not the version, so parallel pull requests do not conflict ([ADR-0036](../adr/0036-parallel-development.md)). Each change is recorded in a changelog fragment (`changes/`).
- The maintainer bumps the version when preparing a release: **minor** (0.4 → 0.5) if requirements were added or changed since the last version, **patch** (0.4 → 0.4.1) for clarifications and errata only, and summarises the changes in [§22](#22-changes-from-v03) or its successor change log. Version 1.0 is declared together with a stable Plugin API v1.

Implementation fixes that restore an existing requirement reference that requirement;
they do not rewrite an already accurate specification. Changes to intended product
behaviour and corrections within product-behaviour sections receive owner review.
Agent task scope, verification and coordination are defined in
[AGENTS.md](../../AGENTS.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md);
[ADR-0068](../adr/0068-agent-instruction-clarifications.md) records the proposed
process clarification. This does not change product requirements or phase status.

### 1.3. Requirement identifiers

| Prefix | Meaning | Defined in |
| --- | --- | --- |
| AC-xx | Acceptance criterion of the MVP | [§19](#19-acceptance-criteria) |
| R-xx | Mandatory architecture rule | [§20](#20-architecture-rules) |
| OQ-xx | Open question awaiting a decision | [§21](#21-open-questions) |
| P-xx | Product decision by the project owner | [§4.4](#44-product-decisions) |
| DR-xx | Design reconciliation item | [integration review](../design/integration-review.md) |
| G-x.y | Phase gate check | [roadmap](../../ROADMAP.md) |

---

## 2. Product overview

**Arinn** is a TV-first shell for a Linux home theatre PC. One interface brings together:

- web services and the browser;
- local and network media;
- Steam;
- EmulationStation / ES-DE;
- other external applications;
- system actions;
- the state of the current activity.

Arinn does not replace the browser, Steam, the media player or emulators. It provides one home interface on top of the existing Linux system and hides the regular desktop UX where it is not needed.

The main usage scenario is a **Balanced HTPC**:

- the browser and online video are the main scenario — about **70% of usage time**, so browser integration is part of the MVP;
- local media is a full scenario;
- Steam and ES-DE are full entry points;
- ordinary Linux applications can be connected without changing Arinn itself.

Architecturally Arinn is **TV UX + Activity orchestrator + capability aggregator + plugin platform** over an existing Linux HTPC. It is not a launcher, a media centre or a desktop shell in the traditional sense.

---

## 3. Product principles

### 3.1. TV-first

The interface MUST be usable from about 3 metres (the design targets 2–4 m on a 55–75″ 4K TV). The primary controls are the D-pad/arrows, Enter/Select, Back, Home and media buttons. An air mouse is supported, especially in the browser, but MUST NOT be required to navigate Arinn. Every primary shell action MUST be available without a mouse.

### 3.2. A shell, not an ecosystem

Arinn MUST NOT build its own browser, Steam client, media player, EmulationStation or desktop environment. It orchestrates existing applications.

### 3.3. External applications are first-class citizens

A running Chrome, Steam, ES-DE or media player is not something the user must "exit back to the launcher" from. Arinn lives **on top of activities**: global Home opens Arinn over the current application, and closing Home returns to the same place.

### 3.4. Plugin-first

The core MUST NOT know what Chrome, Steam, ES-DE, Jellyfin, mpv, Transmission, webOS or a particular streaming service is. The core knows only **capabilities** ([§9.1](#91-capabilities)). Integrations are external plugin processes.

---

## 4. Users and target environment

### 4.1. User model

Arinn is a **shared household device** used by two people. Version 1 has no login screen, no user selection and no per-user favorites, history or settings; one shared space is used. Support for separate profiles MUST NOT be built into the UX in a way that complicates the MVP.

### 4.2. Target environment

- **Operating system:** Arch Linux / EndeavourOS (first official target); the architecture MUST NOT depend on pacman.
- **Desktop:** the MVP runs on two platforms: KDE Plasma 6 on Wayland, and an X11 session with an EWMH window manager, XFCE first (P-09, [ADR-0080](../adr/0080-mvp-platforms.md)). Arinn MUST NOT depend on a particular desktop environment outside its platform adapters; GNOME and wlroots Wayland adapters are post-MVP.
- **Session:** Arinn runs either as a dedicated **Arinn** login session or inside an ordinary desktop session through opt-in autostart. The Arinn session starts the platform's desktop (KDE Plasma on Wayland, or XFCE on X11) with Arinn on top, so the desktop's services, applications and window management stay available. The power menu switches to the plain desktop and a desktop launcher returns to Arinn ([§5.7](#57-system-ui-power-and-ambient)). Owner decision on 2026-10-10 ([#438](https://github.com/LimeBeck/arinn/issues/438)).
- **Display:** the target HTPC has **one screen** ([ADR-0031](../adr/0031-single-screen-target.md)). Multi-monitor behaviour ([§12.2](#122-overlay-and-output-selection)) is implementation robustness verified on the development machine, not a product requirement.
- **Input:** keyboard-compatible remote and air mouse. The Air Mouse G60S Pro (BT/2.4G, Russian layout) emits standard keyboard and mouse events (P-05, P-07); no dedicated remote integration is needed ([ADR-0030](../adr/0030-phase0-machine-and-standard-input.md)).
- **Development and Phase 0 verification** run on the development machine, which is technically equivalent to the HTPC (P-06). Final acceptance is repeated on the target HTPC at deployment.

### 4.2.1. Android TV and Automotive OS exploration (post-MVP)

Android TV / Google TV home-screen support and an Android Automotive OS head-unit
variant ([#198](https://github.com/LimeBeck/arinn/issues/198))
is post-MVP planning, not a current supported platform or an extension of AC-01–AC-19.
The [Android TV and Automotive OS specification and PoC plan](../architecture/android-tv-plan.md)
records proposed Home/app modes, D-pad and touchscreen input adaptation,
platform constraints, staged experiments and verification criteria. AAOS has separate
app-category, OEM Home, rotary input, lifecycle and driving-restriction checks;
phone-projected Android Auto is outside this scope. Production UI, transport and device support remain undecided;
reviewed specification/ADR work precedes implementation. Linux MVP scope and
D-Bus contracts remain unchanged. Real-device/operator tests need separate
explicit owner permission.

### 4.3. Distribution targets

Binary components: `arinnd`, `arinn-shell`, `arinnctl`, `arinn-plugin-*` and `arinn-chrome-host`. The packaging layer installs the Chrome Native Messaging manifest. See [§18](#18-packaging-distribution-and-licensing).

### 4.4. Product decisions

Explicit answers of the project owner on 2026-09-27. They were recorded as ADR-0023, ADR-0024, ADR-0025, ADR-0026, ADR-0030 and ADR-0031 and are reflected throughout this document.

| ID | Decision |
| --- | --- |
| P-01 | Back on Home returns to the active application; without one it opens navigation ([§6.3](#63-home-and-back)). |
| P-02 | The MVP includes a catalogue of local and mounted network folders, metadata and an external player with audio and subtitle selection ([§7.4](#74-local-library-and-mpv)). |
| P-03 | Transmission is part of the MVP ([§7.5](#75-downloads-and-transmission)). |
| P-04 | "Sleep" sends the computer to OS suspend; the screensaver (ambient) is a separate feature ([§5.7](#57-system-ui-power-and-ambient)). |
| P-05 | Acceptance on a KDE/Wayland HTPC with the Air Mouse G60S Pro, which emulates a mouse and keyboard. |
| P-06 | The development machine is technically equivalent to the HTPC and is used for the technical spike; it has two monitors. |
| P-07 | The remote maps to standard keys, including Backspace and Esc. |
| P-08 | The target HTPC has one screen; two monitors belong to the development machine. |
| P-09 | Arinn runs on any Linux desktop environment through platform adapters. The MVP is accepted on KDE Plasma 6/Wayland and on an X11/EWMH desktop (XFCE first); owner decision on 2026-10-03 ([ADR-0080](../adr/0080-mvp-platforms.md)). |

---

## 5. Information architecture

Top-level sections:

```text
Home
Library
Downloads
Applications
Settings
```

Global navigation also lists **Open services** directly below the top-level sections: the screen of open browser activities ([§7.1](#71-browser-chromechromium)). The item stays when nothing is open; its count is then hidden. Owner decision on 2026-09-29 ([#104](https://github.com/LimeBeck/arinn/issues/104)).

Directly below Open services, global navigation lists **Running applications** (short label *Running*). It is the screen of running application windows, one row per window, each with a close action ([§5.5](#55-applications)). It is a separate screen from Open services and never lists browser windows. The Open services item takes the place of the bottom activity row while a web service is on screen, and the Running item takes it while an application is on screen, so navigation has no separate activity row. The item stays when nothing runs; its count is then hidden. Owner decision on 2026-10-01 ([#205](https://github.com/LimeBeck/arinn/issues/205)).

Home is both the main screen and the main overlay. Layout, sizes and visuals of every screen are defined by the [design handoff](../design/handoff/README.md) as amended by the *Hearth light* brief ([§15](#15-design-contract)).

### 5.1. Home

Home answers "What do I want to do right now?", not "Which application do I need to start?". It fits one screen without a long vertical feed.

**Continue.** One merged section that may contain an unfinished film, a series, a local video, the current browser activity, a running game or other resumable content. If an Activity exists right now, it is shown here too. There MUST NOT be competing concepts such as "Now running", "Continue watching" and "Recent apps" as separate sections. The initial projection is one foreground or last running Activity plus up to four resumable content entries; this UI limit MUST NOT limit the registry ([§10](#10-activity-model)). When more browser activities are open than the one shown, one of the four further entries is an **"N more open"** summary that opens the Open services screen; it is part of Continue, not a separate section, and is hidden when only one browser activity is open. Owner decision on 2026-09-29 ([#104](https://github.com/LimeBeck/arinn/issues/104)). The summary counts only browser activities that have no Continue card of their own, matched by identity, and is hidden when none is left over; while no open service has its own card it reads **"Open: N"** instead. Owner decision on 2026-10-07 ([#358](https://github.com/LimeBeck/arinn/issues/358), [#366](https://github.com/LimeBeck/arinn/issues/366)). A browser's own media session and the tab that plays it are one entry: while the daemon verifies the link ([ADR-0096](../adr/0096-browser-media-session-association.md)), Continue shows the tab with the session's playing or paused state; Return opens that exact tab and play/pause goes to the session. Without a verified link both entries stay. Before association, a browser-native MPRIS endpoint takes precedence over a Plasma Browser Integration proxy whose browser-parent identity is verified; the proxy remains the fallback when the native endpoint is absent. This source preference also applies when the endpoints select different tabs; ambiguous or unverified sources remain separate. Owner decision on 2026-10-29 ([#581](https://github.com/LimeBeck/arinn/issues/581), [ADR-0117](../adr/0117-native-browser-media-precedence.md)). Owner decision on 2026-10-07 ([#359](https://github.com/LimeBeck/arinn/issues/359)). An application activity card has a **Close** action next to it ([§5.5](#55-applications)); a web-service card has none. Continue has no summary entry for further running applications; they are on the Running applications screen ([§5](#5-information-architecture)). Owner decision on 2026-10-01 ([#205](https://github.com/LimeBeck/arinn/issues/205)). A media session that is stopped and has no title is neither resumable content nor the current activity, so Continue omits it; the player screen still sees it. Owner decision on 2026-11-01 ([#448](https://github.com/LimeBeck/arinn/issues/448)). The rule covers every untitled session that is not playing, so an idle player that only announced itself adds no blank card. Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756)). A native music session ([§5.3.1](#531-native-music-owner-requested-extension)) that is playing or paused is the first Continue entry: its card shows the cover, the track and the artist with the station or album, and its playing or paused state. Opening it shows Now playing; Play/Pause acts on it without moving focus. Owner decision on 2026-11-06 ([ADR-0142](../adr/0142-music-in-hearth-light.md)).

**Favorites / Online.** Quick entry points such as *Site or search* ([§7.1](#71-browser-chromechromium)), Kinopoisk, IVI, YouTube, Steam and EmulationStation. Streaming services may technically open in Chrome, but for the user they MUST exist as separate tiles; the user never goes Browser → Bookmark → Kinopoisk. The user pins and unpins favorites. Online-service tiles are Arinn-owned **web shortcuts** (title, URL, optional icon) that open in the default BrowserProvider. URLs are `https`, or plain `http` for a local-network host such as a media server or NAS ([ADR-0045](../adr/0045-local-http-web-shortcuts.md)); a default set ships as packaging data, and the user adds, edits and removes shortcuts from the TV. Text is entered with a hardware keyboard (for example the keyboard of a keyboard-compatible remote) or with the shell's on-screen keyboard ([§6.2](#62-keys)); the CLI (§14.3) stays a fallback. Owner decisions on 2026-09-28 ([#68](https://github.com/LimeBeck/arinn/issues/68)) and 2026-10-09 ([ADR-0103](../adr/0103-on-screen-keyboard.md)). This resolves OQ-02 by owner decision on 2026-09-28 ([ADR-0043](../adr/0043-web-shortcuts.md)). The user can also pin a music station from Now playing; it appears on the favourites shelf and starts that station, with the usual confirmation before it replaces another queue. Owner decision on 2026-11-06 ([ADR-0142](../adr/0142-music-in-hearth-light.md)).

**New.** Home shows up to 12 most recently added available films and series across library providers that support `LibraryAdditions1` ([ADR-0118](../adr/0118-library-additions-contract.md), [ADR-0120](../adr/0120-home-recent-library-additions.md)). A film uses its persisted first-discovery time; a series uses its newest episode's first-discovery time and occupies one card. Rescans, metadata edits, playback and temporary unavailability do not reset discovery dates. Unknown dates are omitted, including legacy catalogue entries whose date was never stored. Hide the row when there are no dated entries. Selecting a card opens its existing library detail; Back restores the Home card or the usual neighbouring-row fallback if it disappeared. Playback remains an explicit action in library detail. The owner requested this projection on 2026-10-29, superseding the 2026-09-28 OQ-05 exclusion. Arinn has no recommendation engine.

**Status area.** Home's status area shows network connectivity from the daemon's `SystemStatus1` snapshot ([ADR-0100](../adr/0100-system-status.md)): the Wi-Fi icon with its signal level while connected over Wi-Fi, a cable icon while connected by cable, and a "no network" icon (a crossed-out Wi-Fi icon) while disconnected. Another link type or an unknown state shows no network icon. Owner decision on 2026-11-01 ([#408](https://github.com/LimeBeck/arinn/issues/408)). While native music plays, the status area also shows an Ember dot with the track and the artist; it disappears on pause, over the video player and on Ambient. Owner decision on 2026-11-06 ([ADR-0142](../adr/0142-music-in-hearth-light.md)).

### 5.2. Global Home overlay

Home MUST be available whatever application is active — Chrome, Steam, a game, ES-DE or a media player:

```text
Chrome  ──Home──▶  Arinn overlay  ──Back──▶  Chrome
```

Opening Home MUST NOT terminate the application, MUST NOT pause it unless the provider requires that, and MUST NOT destroy its state. The shell appears visually over the Activity; the Activity is shown as a receded background ([§12.3](#123-activity-background)).

### 5.3. Library

A catalogue of films and series from LibraryProviders, with tabs, a poster grid, detail screens, missing-file badges, loading skeletons and an empty state ([§7.4](#74-local-library-and-mpv)).

The owner-approved offline navigation uses a **Catalogue / Folders** view switch
([ADR-0124](../adr/0124-offline-folder-and-season-navigation.md)). Catalogue keeps
Films/Series categories; Folders follows configured roots and nested directories,
including known unavailable entries. Both views use the same content identities,
progress and launch actions. From the season/episode rail, Back first restores
the detail's primary action; another Back leaves detail, then one folder level, restoring
the opener and scroll position; Back at the root follows the existing Library rule.
Series use numeric season/episode order. When known and unknown seasons coexist,
a separate **Without season** group keeps the latter reachable without repeating
them in known seasons; an entirely unknown-season series keeps its direct list.
Focusing seasons or episodes raises their rail so episode captions stay visible.
A physical episode opens its existing series at that episode when its parent
series is present, and returning from detail restores the physical file card.
No online metadata source is selected by this increment.

### 5.3.1. Native music (owner-requested extension)

The music extension provides one native interface with provider selection,
track/album/artist/playlist browsing, search and an independent background audio
session. The Music section is one room for all connected sources, laid out like
Home: a hero over shelves of stations, personal playlists, albums, artists and
recent tracks. Each entry shows its source with a small mark. Browsing never
selects a source: personal selections of every source come first, then the rest
by date, newest first, once entries carry a date (#806); until then the rest
keeps each provider's own order, taking one entry from each provider in turn.
Search covers every connected source. Identical items from two
sources are not merged, and a queue never mixes sources. The player row holds previous, play/pause and next, plus
Like, Queue and More; More opens a sheet with the other actions. Owner decision on 2026-11-06
([ADR-0142](../adr/0142-music-in-hearth-light.md)), replacing the single-row
layout B selected in #707/#710. Browsing
another source MUST preserve the active session; replacing its queue MUST ask
for confirmation. A source can be turned off from the *Sources* sheet and
turned on again from its *Turned off* group. Turning off differs from *Disconnect*: it
keeps the account. A turned-off source contributes nothing to the shelves, the
*All* lists, search or the music presence on Home, and its pinned stations leave
Favourites until it is turned on again; they stay stored. Turning off the
source that plays asks first and then stops its session. With every source
off, the room points to the *Sources* sheet. The choice persists by provider
ID; the provider keeps running. Owner decision on 2026-11-06
([#842](https://github.com/LimeBeck/arinn/issues/842)). Local music and Yandex
account connection are the first implementation slice. The roadmap retains Spotify, SoundCloud and YouTube Music
as candidates subject to their own integration qualification.

The [music Hearth light brief](../design/briefs/music-hearth-light/README.md)
defines its screens; the [music design brief](../design/music-design-brief.md)
keeps its behaviour rules and the [proposed protocol](../plugin-api/music.md)
its interface. Provider
processes own playback and credentials; no user token, stream URL or local media
path may cross the shell interface. Yandex uses provider-hosted device-code
sign-in and configurable credential storage. The `credential_storage` provider
setting selects a provider-private file (the default) or Secret Service/KDE
Wallet. The credential file is accessible only to its owning user. Changing the
backend applies after the provider restarts; tokens are not migrated between
backends. Signing in is required when the selected backend has no approved saved
connection. A device-code prompt shows a QR code
for its public HTTPS verification address alongside the written address and
short code. The short code is entered separately on the verification page.
When Secret Service is selected and a saved connection cannot be read because
its credential storage is locked, *Sources* offers **Unlock credential storage**.
The system's prompt handles the password. After unlock, the provider attempts
to restore the saved connection and verify music access. Dismissing the prompt
keeps the saved connection and lets the user retry
([ADR-0146](../adr/0146-restore-music-connections-from-locked-credential-storage.md)).
The owner authorized the CloudMus-compatible
SDK application registration (including its embedded secret) on 2026-11-04,
superseding the own-public-client-only constraint. The browser confirms the short
code; the provider receives and stores the user's token automatically, closes the
owned temporary browser window, and returns to Arinn. A source MUST verify Music
API access before reporting connected; denied access MUST show an explicit error
instead of an empty connected library. See [ADR-0141](../adr/0141-temporary-browser-authorization.md).
This extension does not change MVP acceptance criteria, phase status or the
Plugin API stability gate; the follow-up #771 remains owner-gated.

### 5.4. Downloads

A working MVP section backed by DownloadProvider ([§7.5](#75-downloads-and-transmission)): queue, progress, pause/resume/start now/retry, error and service-unavailable states, completion toast, and a "Watch" action once the media is imported into the library.

### 5.5. Applications

Online services, games and other applications as tiles; pin/unpin to Home ([§7.2](#72-applications-steam-and-es-de)).

Tiles are grouped, in this order: **Online** (browsers and web shortcuts), **Games**, **Media** and **Other**; empty groups are hidden. This extends the handoff's Online · Games · Other layout with Media, by owner decision on 2026-09-28 ([#62](https://github.com/LimeBeck/arinn/issues/62)). The provider sets each application's group; the core and the shell never infer it from titles, IDs or product names, and an unknown group is shown as Other.

An application record may include an icon reference ([ADR-0059](../adr/0059-application-icon-references.md)): empty, a theme icon name, or an absolute local file path. It is not image bytes and not a remote address. An empty reference, or one the shell cannot load as a local image, keeps the existing neutral placeholder. The shell does not call the provider to obtain an icon (R-03). Web-shortcut icons use a separate optional provider-owned discovery path ([ADR-0075](../adr/0075-web-shortcut-site-icons.md)); this does not alter installed-application icon loading.

**Closing applications.** A running application can be closed from three places:
- the **tile action sheet** on an application tile in Applications or in Home favorites. It offers pin/unpin first and, while the application runs, Close. It replaces the direct pin toggle ([§6.2](#62-keys));
- the Close action next to its Continue card ([§5.1](#51-home));
- the **Running applications** screen ([§5](#5-information-architecture)).

Closing always asks for confirmation, with Cancel as the default focus. It requests a graceful close only; there is no force close ([§7.2](#72-applications-steam-and-es-de)). Each running window is closed on its own. A window that the provider cannot close stays listed and explains that Arinn cannot close it. A closed window disappears with a short confirmation. If the application does not close, Arinn offers to switch to it, and offers no retry. Web-shortcut tiles and web-service cards get no Close: browser activities close only on Open services ([§7.1](#71-browser-chromechromium)). Layout and strings come from the design handoff (*Closing applications*). Owner decisions on 2026-10-01 ([#205](https://github.com/LimeBeck/arinn/issues/205)).

### 5.6. Settings

Categories as in the design: Media, Playback, Sound, Network, Applications, Appearance, System. UI preferences belong to the daemon configuration. Provider settings use a typed schema (id, title, description, type, current value, constraints, enabled; types boolean, enum, string, integer, path reference); plugins MUST NOT supply QML widgets or raw RPC. The wire contract is [ADR-0065](../adr/0065-provider-settings-contract.md); values are stored in `config.toml` ([ADR-0064](../adr/0064-provider-settings-in-config.md)). A provider may ship translations of its setting texts (title, description, option titles, unit) per locale next to its schema; the shell shows the translation for its locale and otherwise the provider's English source text. Owner decision on 2026-11-01 ([#683](https://github.com/LimeBeck/arinn/issues/683), [ADR-0129](../adr/0129-provider-setting-translations.md)). The core settings UI shows only registered capabilities; a missing playback, download or network function never pretends to succeed. A category with no settings is not listed, except System, which stays listed so About can be opened, and Settings opens on the first category that has one. While the daemon is unreachable every category stays listed: only System shows About, and the other sections stay covered. Arinn's own settings show no source line; a provider's source line shows its name in the interface language when the shell knows it. Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756) B16, [#764](https://github.com/LimeBeck/arinn/issues/764)). Details: [Activity and interaction](../architecture/activity-and-interaction.md).

**Value editors.** Every kind has one generic editor, drawn by the shell from the design handoff (*Settings editors*):
- a toggle in place for `boolean`;
- a sheet with options for `enum`, a stepper for `integer` and a text field for `string`;
- a full list with add and remove for a `path` setting with several folders, and a folder picker that shows folders only.

Owner decisions of 2026-09-30:
- A setting with `enabled = false` stays visible and focusable. It shows a generic "cannot be changed now" text; the contract carries no reason.
- An integer may declare a short unit in its constraints, and the shell shows it next to the value.
- A value that applies at the next start shows a toast and a row note until the provider restarts. There is no *Restart now* action.
- A library folder that is unavailable is shown as unavailable only when the library provider reports it.

A `path` setting with several folders (`multiple` and `directory`), such as the library folders, opens the handoff's Library folders screen (LF-1…8): the folders in the order added, Add folder, and Remove with a confirmation. Add opens the folder picker (PK-1…10), which shows the home folder, the mounted drives and network folders, and the whole computer as start points, and lists folders only through the daemon (`org.arinn.Folders1`, [ADR-0071](../adr/0071-settings-editor-contract.md)). Other `path` lists keep the inline list. Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756) C24, [#764](https://github.com/LimeBeck/arinn/issues/764)); it replaces the owner decision of 2026-11-01 ([#566](https://github.com/LimeBeck/arinn/issues/566)) that kept an inline list for the MVP.

**Interface language.** Appearance › Language uses `ui_language`, default `system`. A valid saved locale remains selected if its local files are removed; invalid hand-edited values read as the default under the ordinary preference warning policy. Local translation files in XDG data directories may override individual shell and provider setting strings, with an expected-source guard for settings. The language picker has a local *Reload translations* action. Switching or reloading retains screens, focus, editor drafts and playback; it changes presentation, never content or provider state. See [ADR-0144](../adr/0144-live-interface-language-and-local-overlays.md) and [Shell translations](../architecture/ui-translations.md).

**Presentation settings.** Besides *Light field* and the ambient timeout ([ADR-0112](../adr/0112-shell-preferences-as-core-settings.md)), the daemon's own settings include *Sound › Interface sounds* (Off, Quiet, Normal; default Quiet) and *Appearance › Light follows the time of day* (on by default). Interface sounds accompany focus moves, OK, Back, panels, the startup and Arinn coming back. They never play while video or music plays, OSD navigation included; error sounds are the only exception. They follow the system output and its mute and never delay the action they accompany. If no audio output is present when the shell starts, or none is present before the first interface sound decodes, interface sounds stay unavailable for the life of that process. An output that appears later does not restore them and does not hide the status. Settings › Sound shows a read-only status under *Interface sounds* (*Interface sounds unavailable*, *Restart Arinn after audio starts*) until Arinn is started again. The level control stays. The status is hidden only when an output was already present in time for playback. There is no Settings action that restarts Arinn for this. Owner decision on 2026-11-03 ([#730](https://github.com/LimeBeck/arinn/pull/730)). The time-of-day light changes only presentation (evening from 19:00, night from 23:00 by the shell's clock) and keeps text contrast. Owner decision on 2026-11-02 ([#721](https://github.com/LimeBeck/arinn/issues/721), [ADR-0136](../adr/0136-hearth-light-visual-direction.md)).

Removing a folder removes its items from the library and never deletes files. Arinn never mounts or browses network shares; when the folder picker is built, mounted folders appear as its start points.

A typed path that begins with `~/`, or is only `~`, means the user's home folder: the shell expands it before it proposes the value, so the stored setting and the contract stay absolute paths. `~user/` is not supported. Owner decision of 2026-10-26 ([#479](https://github.com/LimeBeck/arinn/issues/479)).

**About.** Settings › System ends with About. It shows the shell's version, commit, channel and build date; the arinnd service's version; the installed providers and their versions; the operating system, kernel, Plasma and Qt versions and the session; the display and the audio output; the connection and its IP address; and the free space on the disk that holds Downloads. The device name is not repeated: it stays the editable System row. *Copy details* is the first row, so a bug report does not walk the whole list. The other rows are read-only. *Copy details* copies a report to the clipboard and writes `arinn-about-YYYY-MM-DD-HHMM.txt` in Downloads, then shows that the file is `Downloads/<name>`. The report includes the IP address, the connection and the device name only when the switch on the copy sheet is on. That switch is off each time the sheet opens. The shell's build id is its own ([ADR-0097](../adr/0097-build-identity.md)). The daemon's version and build id come from the existing `Daemon1.BuildInfo`, with no new D-Bus field. A daemon built from a different commit is marked on the arinnd row and asks for Arinn to be restarted. While arinnd is not answering, About stays visible and is not covered by the unavailable state; every other Settings section stays covered. Only the arinnd service and the providers say they are unavailable, the report says the same, and the rows the shell reads itself stay filled. Copying still works. If arinnd returns while the screen is open, those two rows fill in. A value the shell cannot read is shown as Unknown, never left blank. Owner decision on 2026-11-03 ([#742](https://github.com/LimeBeck/arinn/issues/742)).

### 5.7. System UI, power and ambient

Arinn provides one system overlay for Home, Back, Play/Pause, volume, mute, the power menu and Settings. Each action is executed by the platform layer or the matching provider. CEC is not part of the architecture; TV control (for example webOS) is added later through the same plugin mechanism, never in the core.

**Quick menu.** A second global key opens the quick menu: a side sheet over the
current Activity, without the fullscreen Home. Its keys are `quick_menu_shortcut`
in `config.toml` and the remote's Menu key, owned by the platform layer like the
Home keys ([§6.2](#62-keys)). The sheet holds, in this order:

- **Now playing:** the current media session (`Media1`) or native music session (§5.3.1) with play/pause. While one plays or is paused, the row is a media card with the artwork, the title, progress, previous, play/pause, next and *Open player*, focus on play/pause. Only sessions that are playing or paused take part. A stopped session, even one with a title, is not shown in the Quick menu, though Continue may still show it (§5.1). When no session is playing or paused, the plain row stays. When both a media session and the music session are playing or paused, one precedence order decides which session the card shows. A playing session ranks above a paused one. Between two sessions in the same state, the one whose playback state change the shell observed last ranks higher; if it observed none for either (after a start or reconnect), the native music session ranks higher until the next observed change. The card always shows the higher-ranked session; the time of a change matters only between sessions in the same state. The card's transport and *Open player* always act on the session it shows. The other session appears as one compact row under the card, with its title, state and its own play/pause. The card and the row change places only when the order changes. No product or provider is preferred. When the rows do not fit the sheet, the rows scroll with focus while the title and the hint line stay in place (owner decision on 2026-11-06, [ADR-0142](../adr/0142-music-in-hearth-light.md));
- **volume and mute** of the default audio output, executed by the platform layer;
- **network status** (`SystemStatus1`);
- **Sleep** and the **power menu**, as described under *Power* below;
- **Open Home**, which replaces the sheet with the fullscreen Home, focus on Return when there is a return Activity and otherwise where Home puts it ([§6.1](#61-focus));
- **Close Arinn**, as in global navigation.

The sheet is the *sheet* focus scope ([§6.1](#61-focus)); focus starts on its
first available row. The Activity stays visible behind it, as the live window or
its last frame ([§12.3](#123-activity-background)); opening the sheet never
pauses, stops or closes the Activity. Back closes the sheet and activates the
same Activity ([§6.3](#63-home-and-back)). Pressing the key again while the sheet
is open keeps it open; there is no toggle. A row whose source is unavailable says
so and never pretends to succeed. Without the daemon the sheet stays usable in a
degraded form: Open Home and Close Arinn remain available. Fullscreen Home and
its global key are unchanged. Owner decision on 2026-10-10
([#439](https://github.com/LimeBeck/arinn/issues/439)).

**Media and volume keys.** While an external application has focus, Arinn does not register media or volume keys globally: Plasma handles them with its own OSD. Arinn handles them, and shows its own volume HUD, only while the shell is visible. This resolves OQ-04 by owner decision on 2026-09-28. The quick menu does not change this: media and volume keys pressed outside the shell never open it (owner decision on 2026-10-10, [#439](https://github.com/LimeBeck/arinn/issues/439)).

**Power.**

- **Sleep** calls the platform's system suspend and respects inhibitors and permissions (P-04). On refusal an error is shown; the UI never reports a successful sleep based on a timer. After wake, the Home/Activity context is restored and providers reconnect.
- **Restart** and **Shut down** require confirmation, with Cancel as the default focus. The list of applications that will be closed comes from the live registry. Confirmation never hides inhibitor or permission errors.
- **Switch to desktop** is offered in the power menu while Arinn runs as the dedicated Arinn session. It ends the session and makes the next login of that user start the plain desktop session without Arinn. It requires the same confirmation as Restart and Shut down: the live list of applications that will be closed, Cancel as the default focus. A failed switch is shown as an error and the session continues. Inside an ordinary desktop session the action is not offered. Plugins never get this action ([§13](#13-security)).
- **Return to Arinn** is a launcher on the plain desktop (its application menu). It does the reverse: it ends the desktop session through the desktop's own logout confirmation and makes the next login start the Arinn session. Owner decision on 2026-10-10 ([#438](https://github.com/LimeBeck/arinn/issues/438)).

**Power button.** While Arinn runs, the remote's ⏻ power button (`KEY_POWER`) opens Arinn's power menu instead of the desktop's power dialog. The platform layer owns the key as a global key, like Global Home ([§12.1](#121-global-home)), so it works over an external Activity as well as inside the shell. Over an Activity the shell comes up as for Home, with the power menu open. Closing the menu with Back or Cancel leaves the shell where the request put it (§6.3). Pressing the key again while the menu is open keeps it open. Every action in the menu keeps its confirmation and its inhibitor and permission reporting above; the key itself never suspends or powers off. During ambient the key ends ambient and opens the menu. While the session is locked the shell stays hidden and the key opens nothing (see *Session lifecycle* below). The desktop's own power handling (Plasma PowerDevil, xfce4-power-manager) MUST NOT act on the key at the same time. Arinn arranges this only while it runs, through an inhibitor or a setting scoped to the running Arinn session, and never by a permanent change of the user's desktop settings; when Arinn stops, the desktop handles the key again. Owner decision on 2026-10-21 ([#481](https://github.com/LimeBeck/arinn/issues/481)). On XFCE, Arinn takes the key only in the dedicated Arinn session: there xfce4-power-manager's power-button action is "do nothing" while Arinn runs and the user's value is restored when it stops, while the ordinary XFCE desktop with opt-in autostart is not changed and keeps its own power dialog. Owner decision on 2026-10-24 ([#481](https://github.com/LimeBeck/arinn/issues/481)). On KDE Plasma, Arinn takes the key only on Plasma 6.7 or later; older Plasma keeps the desktop's power dialog, and Arinn changes none of its settings. Owner decision on 2026-10-25 ([#481](https://github.com/LimeBeck/arinn/issues/481)).

**Close Arinn.** Global navigation includes a **Close Arinn** action, reachable
with D-pad/Select or the pointer even when the daemon is unavailable. It closes
the shell through the same graceful window-close path as Alt+F4, without
confirmation. It does not request OS power actions or stop the daemon, providers
or external applications. Back never invokes it. Owner request on 2026-10-03
([#277](https://github.com/LimeBeck/arinn/issues/277)).

**Arinn was updated.** On connect and on every daemon owner change, the shell
compares the daemon's build id with its own (§8.6). A different build, or a
daemon without `BuildInfo`, gives the Home state "Arinn was updated" with a
**Restart** action instead of a vague load error; navigation stays available.
Restart closes the shell with exit status 75, and the platform restarts the
daemon and the shell from the installed binaries. A shell started without the
session units only closes. Owner request on 2026-10-06
([#357](https://github.com/LimeBeck/arinn/issues/357),
[ADR-0098](../adr/0098-restart-after-an-update.md)).

**Ambient (screensaver).** Started by an explicit action or an idle timeout (10 minutes by default; Settings › Appearance offers 5, 10, 15, 30 or 60 minutes, owner decision on 2026-10-21, [ADR-0112](../adr/0112-shell-preferences-as-core-settings.md)). Any key or pointer movement wakes the UI; the first wake event is consumed and triggers no action. Automatic ambient MUST NOT start while an external Activity is in the foreground **or** a media session is playing. Native music (§5.3.1) is the exception: automatic ambient MAY start while only music plays, and ambient then shows the current track, artist and artwork. Entering or leaving ambient never plays or pauses music, and the Play/Pause key acts on music without waking the screen. Owner decision on 2026-11-06 ([ADR-0142](../adr/0142-music-in-hearth-light.md), [#791](https://github.com/LimeBeck/arinn/issues/791)). The idle timer never triggers OS suspend. Ambient never stops applications.

**Session lifecycle.** On lock or before sleep the shell hides regardless of daemon state and keeps the Activity context; after wake it re-checks the lock state before showing anything. If the lock state is unknown, the shell treats the session as locked ([session lifecycle](../architecture/session-lifecycle.md)). Lock/sleep observation MUST remain independent of daemon availability through an asynchronous, fail-closed platform lifecycle guard ([ADR-0041](../adr/0041-independent-session-lifecycle-guard.md)). The guard observes session state; it does not execute power or application commands. The on-screen keyboard delivers nothing to an external application while the session is locked or its lock state is unknown ([§6.2](#62-keys)).

---

## 6. Navigation and input

### 6.1. Focus

Focus is first-class state. Every focusable component MUST have distinguishable states: default, focused, pressed, disabled and loading. From about three metres the user MUST see the current focus unambiguously; focus MUST NOT rely only on a small colour change, mouse hover or a thin border. Focus uses light, scale and a ring over artwork, never the Ember accent colour.

Focus scopes trap focus in the topmost scope: dialog › power › sheet › nav › screen. Each screen remembers its last focus. After an item disappears, focus moves to the nearest previous index; closing a modal or sheet returns focus to its opener, or to the nearest focusable in the parent scope if the opener is gone.

Input modes: **D-pad mode** (cursor hidden, full focus treatment) and **pointer mode** (air mouse; hover moves focus, lift is halved; hover is ignored for 500 ms after any scroll). Any key press in the shell returns to D-pad mode, hides the cursor and keeps its action. For 2 s after the latest key press, pointer motion and hover neither leave D-pad mode nor take focus. After that, the cursor stays hidden until the pointer genuinely moves; a resting pointer under scrolling, animations, model refreshes or a newly shown screen does not count. Owner request of 2026-10-04 ([#308](https://github.com/LimeBeck/arinn/issues/308), [ADR-0095](../adr/0095-shell-input-mode-ownership.md)). Spatial navigation rules are in the design handoff.

### 6.2. Keys

| Input | Inside the shell |
| --- | --- |
| Arrows | Move focus |
| Enter / OK | Select |
| Esc, Backspace | Back ([§6.3](#63-home-and-back)). In an editable text field Backspace deletes a character; Esc closes the topmost scope. |
| Global Home | Global shortcut owned by the platform layer: `home_shortcut` in `config.toml` (default Meta+F12) and the remote's HomePage key. Owner decision of 2026-10-07 ([#286](https://github.com/LimeBeck/arinn/issues/286), [ADR-0094](../adr/0094-configurable-global-home-keys.md)) |
| Quick menu | Global shortcut owned by the platform layer: `quick_menu_shortcut` in `config.toml` (default Meta+F11) and the remote's Menu key (≡ on the G60S PRO BT). The platform registers the Menu key only while a window other than the shell has focus, so the shell keeps receiving Menu. Until the code that key sends is captured on the HTPC, it registers both Qt Menu and MenuKB. Opens the quick menu ([§5.7](#57-system-ui-power-and-ambient)) over the active application or over the shell. Owner decisions of 2026-10-10 and 2026-10-21 ([#439](https://github.com/LimeBeck/arinn/issues/439)) |
| On-screen keyboard | Global shortcut owned by the platform layer: `keyboard_shortcut` in `config.toml` (default Meta+F10, distinct from the Home and quick-menu defaults Meta+F12 and Meta+F11) and the remote's microphone button. Over an external application it opens the on-screen keyboard for that application; pressing it again while the panel is open hides the panel. Inside the shell it does nothing: shell fields open the panel with their keyboard button. Owner decisions of 2026-10-11 and 2026-10-21, defaults confirmed on 2026-10-22 ([#434](https://github.com/LimeBeck/arinn/issues/434)) |
| Menu | Inside the shell: toggle global navigation. A long press on an application tile in Applications or in Home favorites opens the tile action sheet: pin/unpin and, while the application runs, Close ([§5.5](#55-applications)). The sheet replaces the direct pin/unpin. Owner decision on 2026-10-01 ([#205](https://github.com/LimeBeck/arinn/issues/205)). Outside the shell, Menu opens the quick menu and no longer reaches the active application (Quick menu row; owner decision of 2026-10-21, [#439](https://github.com/LimeBeck/arinn/issues/439)) |
| Media and volume keys | Media and volume actions; outside the shell Plasma handles them ([§5.7](#57-system-ui-power-and-ambient)) |
| Power (⏻) | Global key owned by the platform layer while Arinn runs: opens the power menu ([§5.7](#57-system-ui-power-and-ambient)) |

Outside the shell, keys belong to the active application. Arinn MUST NOT intercept Esc, Backspace or plain letters globally. The one exception is the open on-screen keyboard over an external application (below): while its panel is shown, arrows, OK and Back/Esc drive the panel instead of the application. The prototype's letter shortcuts (H, M, P, A, O) are development bindings, not product keys. The production mapping uses semantic actions and is configurable per device. First step, owner decision of 2026-10-03 ([#64](https://github.com/LimeBeck/arinn/issues/64)): extra keys per action are set in `config.toml` under `[input.bindings]` and apply inside the shell only; a Settings UI, per-device bindings and gamepads come later ([ADR-0079](../adr/0079-shell-input-bindings.md)).

**On-screen keyboard.** Every text field in the shell can be filled with the remote alone: the address and search field, the web shortcut address and name, a `string` setting and the folder picker path. A keyboard button in the field opens a panel at the bottom of the screen that never covers the field. The panel has a suggestion row, an optional row of characters for the field (for example `https://` or `/media/`), Russian (JCUKEN) or English (QWERTY) letters, a digits and symbols layer, and an action row with the field's main key. Arrows move between keys without wrapping; OK types; Back hides the panel and returns focus to the button, and a second Back follows the screen. Home and Menu work as on every screen. A hardware keyboard types into the field directly, never opens the panel and does not close it. Input past a field's maximum length is ignored, and a format error blocks the main key until it is fixed. The look and the per-field details follow the design handoff (*On-screen keyboard*, KB-1…5, KB-7, KB-8). Owner decision on 2026-10-09 ([ADR-0103](../adr/0103-on-screen-keyboard.md)).

**On-screen keyboard over external applications.** The same keyboard types into the focused external application, for example a site search or a login form in Chrome, with the remote alone. It opens only with the global keyboard key (table above), never automatically when a text field gets focus, and only while an external application window has focus and the session is unlocked. The panel appears at the bottom of the screen over the application and never takes keyboard focus from it. While the panel is open, arrows move between its keys, OK types and Back (or Esc) hides it; the application keeps focus. Other keys, Backspace and a hardware keyboard included, still reach the application. The suggestion row stays empty: nothing typed in another application is remembered. There is no context row, and the main key sends Enter to the application. Home opens Arinn Home and hides the panel; Menu opens the quick menu as it does over the application without the panel, and the panel closes as focus leaves the application. Text goes only into the window that had focus when the panel opened. When that window loses focus or disappears, the panel closes and nothing more is delivered. Nothing is delivered while the session is locked or its lock state is unknown ([§5.7](#57-system-ui-power-and-ambient)). Only the trusted platform layer delivers the text ([§12.5](#125-on-screen-keyboard-delivery)), never a plugin and never the shell itself. Typed text is never logged, persisted or sent to diagnostics ([§13](#13-security), [§14.4](#144-optional-remote-diagnostics)). Owner decisions on 2026-10-10, 2026-10-11 and 2026-10-21 ([#434](https://github.com/LimeBeck/arinn/issues/434)).

### 6.3. Home and Back

Back MUST behave predictably and MUST NOT close the active application just because the user pressed Back inside Home.

| State | Back | Home |
| --- | --- | --- |
| Modal / power confirmation / sheet / navigation | Close the topmost scope or go one step back; focus returns to the opener. | Show Home, closing transient UI without confirming a destructive action. |
| Nested screen | Go to the parent screen; at the top level of a section, go to Home. | Home. |
| Home with a return Activity | Close Home and activate the same Activity. | Stay on Home, focus on Return; no toggle. |
| Home without a return Activity | Open global navigation. | Stay on Home. |
| Quick menu over an Activity | Close the quick menu and activate the same Activity. | Replace the quick menu with Home, focus on Return. |
| External application | Back belongs to the external application. | The platform opens the Arinn overlay and remembers the return Activity. |

A Sleep, Restart or Shut down request that has been sent cannot be cancelled. Until the system answers or the request times out, Back and the confirmation's Cancel do nothing. Home still shows Home without cancelling the request, as for a slow application start ([§6.5](#65-performance-principles)): on success the system suspends, restarts or powers off, and a refusal or timeout that arrives later is still shown to the user. Owner decision on 2026-10-23 ([#148](https://github.com/LimeBeck/arinn/issues/148)).

The quick menu key ([§6.2](#62-keys)) works wherever the global Home key works. Over an external application the platform remembers the return Activity exactly as for Home, and the quick menu opens over that Activity. Over the shell it opens on top of the current screen like any sheet: Back closes it and focus returns to its opener. Without a return Activity, Back from the quick menu over an empty desktop shows Home. Repeating the key keeps the quick menu open.

If the saved Activity disappears, Home stays open, briefly shows an unavailable state and moves focus by the rules of [§6.1](#61-focus). The next Back behaves as "Home without a return Activity". Opening Home by itself never pauses or stops anything.

### 6.4. Player

- **OSD hidden:** Left/Right seek ±10 s (only if seek is supported) and show the OSD with focus on the timeline; OK/Up/Down only show the OSD.
- **OSD visible:** OK on the timeline toggles play/pause. The OSD hides 4 s after the last input while playing and never while paused.
- **Back** first hides the OSD; the next Back leaves the playback view of a managed mpv session, saves resume and the final video frame for the Continue tile, fully terminates the Arinn-owned player process, and returns to the Home or Detail screen where playback started. Continue launches a fresh process at the library resume position. Pause and global Home keep the live player and its state; Return reaches that same live session. It never terminates an arbitrary external application.
- **Input during managed playback:** the shell keeps keyboard focus as a transparent fullscreen input layer over the mpv window, including while the OSD is hidden. All keys are handled locally in the shell; only commands (seek, play/pause, stop) go to the provider. mpv never receives keys and never forwards them. This resolves OQ-01 by owner decision on 2026-09-28 ([ADR-0046](../adr/0046-shell-input-layer-during-playback.md)); the media integration gate verifies that the layer does not degrade playback.

### 6.5. Performance principles

UI interaction MUST NOT wait for provider IPC. Focus navigation MUST be fully local to the shell; provider data loads asynchronously. The chain *keypress → D-Bus request → plugin → response → focus change* is forbidden.

Initial engineering budgets on the target device: p95 input-to-focus ≤ 50 ms with a warm UI at 60 Hz; p95 frame time ≤ 16.7 ms outside heavy initial loads; a slow provider does not affect focus ([implementation baseline](../architecture/implementation-baseline.md)).

Visual animations are not results: the 1100 ms launch animation does not mean the launch succeeded; the UI switches when the target Activity actually exists and shows an error immediately on failure. The 1.9 s startup animation never delays a degraded Home.

**Slow application start.** An application launch succeeds when the application shows a window, not when its launcher returns ([§7.2](#72-applications-steam-and-es-de)). While the launch's application scope is still running and no window has appeared, the launch stays pending with no time limit: the launch animation keeps running, and after 8 s the screen shows "Starting <app>…" with a **Cancel** action. Cancel first asks for confirmation, with *Keep starting* as the default focus; Back on the confirmation also keeps starting. Confirming stops only the processes of that launch (its application scope) and ends the launch as cancelled. If the scope ends before a window appears, the launch fails at once with an error. Home hides the starting screen without cancelling the launch ([§6.3](#63-home-and-back)); choosing the same tile again shows it again. Owner decision on 2026-10-10 ([#436](https://github.com/LimeBeck/arinn/issues/436)).

---

## 7. MVP integrations

### 7.1. Browser (Chrome/Chromium)

Arinn MUST NOT implement its own WebView or browser engine; a regular Chrome/Chromium is used. The MVP browser integration MUST be able to:

- launch Chrome and open a URL;
- list windows and tabs and find the active tab;
- switch to, create and close a tab;
- show title, URL and favicon when available;
- return to an existing browser activity.

Chain ([ADR-0011](../adr/0011-chrome-integration.md), [ADR-0021](../adr/0021-plugin-runtime-ownership.md)):

```text
Chrome ──Extension API──▶ Arinn Chrome extension (Manifest V3)
       ──Native Messaging──▶ arinn-chrome-host (short-lived, started by Chrome)
       ──D-Bus──▶ arinn-plugin-chrome (systemd-supervised provider)
       ──Plugin API──▶ arinnd
```

The extension requests only `tabs`, `nativeMessaging` and `storage`; no content scripts and no host permissions. `storage` is limited to `chrome.storage.session` for opaque temporary authorization window/tab handles and a fail-closed recovery flag. The extension MUST NOT write authorization URLs, titles, codes, credentials, tokens, ordinary browsing history or web-shortcut data to extension storage; it MUST NOT use local/sync storage for authorization. This permission amendment accompanies the owner-requested browser sign-in in [#771](https://github.com/LimeBeck/arinn/issues/771) and remains subject to owner review in [proposed ADR-0141](../adr/0141-temporary-browser-authorization.md); it does not requalify a phase gate. Version 1 needs no page scraping, DOM automation, arbitrary JavaScript or content analysis. The plugin works only with windows, tabs, URL, title and active/audible state; version 1 transfers no favicon, because reading one would need a further extension permission ([ADR-0048](../adr/0048-browser-wire-contract.md)). Saved web shortcuts may independently obtain site icons through the browser provider, without extension permission changes, authenticated browser data or shell-side network access. Public HTTPS origins, redirects, DNS pinning, timeouts, image/request limits and a bounded local cache follow [ADR-0075](../adr/0075-web-shortcut-site-icons.md) and the [site-icon contract](../architecture/web-shortcut-icons.md). Manifest and apple-touch icons may supply higher-resolution raster candidates. Unsupported, missing or rejected images preserve the monogram. The owner authorized this exception to ADR-0043/0048 on 2026-10-01. Incognito is not connected by default. Several browser profiles may produce several connections without creating Arinn profiles.

Generic `open` accepts only `http` and `https`. The desktop ApplicationProvider launches the browser application; `arinn-plugin-chrome` declares only `browser`, not `application`. The application and browser entities are linked through a validated platform window token, never through titles or product-specific core logic. This resolves OQ-03 by owner decision on 2026-09-28 ([ADR-0038](../adr/0038-browser-launch-ownership.md)). Details: [plugin runtime](../architecture/plugin-runtime.md).

**TV presentation.** Every browser activity is its own fullscreen browser window without browser UI; Arinn, not the browser's tab strip, is the switcher between them. A web shortcut focuses an existing managed window whose active tab has the same origin (scheme, host and effective port). It leaves the current page unchanged. Returning to an open activity also leaves its page unchanged. Without a match, opening a shortcut creates a fullscreen window for the saved URL. A tab that appears in an occupied managed window moves into its own window, and a managed window that leaves fullscreen returns to it. A window the user opens as an ordinary browser window keeps the normal browser UI; it is reached as a secondary action of the address and search screen. The **Open services** screen lists the managed windows as a flat list, the one on screen first, with actions to switch to and to close each one; closing needs no confirmation. A web-shortcut tile whose origin is open is marked as open. If this model does not hold on a real desktop, Arinn falls back to launching the browser as an ordinary application. Owner decision on 2026-09-29 ([ADR-0050](../adr/0050-window-per-browser-activity.md)).

**Address and search.** The Home tile *Site or search* and a button on the Open services screen open a screen where the user types an address or a search query on a hardware keyboard or the on-screen keyboard. On Enter, Arinn navigates the active tab of a matching managed window to the full resolved address or search result and focuses that window. This includes a different path, query or fragment on the same origin. If no managed window matches, Arinn creates a fullscreen window for the result. Owner decision on 2026-12-13 ([ADR-0150](../adr/0150-typed-browser-navigation.md)). `http` and `https` are used as typed; an IPv4 address, `localhost`, a `*.local` host or a host with a port gets `http://`; a dotted host with a TLD of two or more letters and no spaces gets `https://`; any other scheme is rejected; everything else is a search with the configured engine (a URL template, selectable in Settings, default Google). Suggestions come from the recent entries and the open services that match the text, up to four, in the on-screen keyboard's suggestion row; web shortcuts are not suggested. Up to five recent entries are kept. An address is kept without its query and fragment, and an address on a loopback host (`localhost`, `127.0.0.0/8`, `::1`) is not kept at all; a search is kept as typed. Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756), [ADR-0139](../adr/0139-site-or-search-recents-privacy.md)). While the panel is hidden and the field is empty, the screen lists them with a *Clear* action that deletes them all (handoff V-2b). Owner decision on 2026-10-09 ([ADR-0103](../adr/0103-on-screen-keyboard.md)). An open page can be saved as a web shortcut from the Open services screen. The daemon resolves typed input through [Browse1](../adr/0066-address-and-search-contract.md). This screen is not part of the MVP acceptance criteria until the [roadmap](../../ROADMAP.md) assigns it. Owner decision on 2026-09-29 ([ADR-0051](../adr/0051-address-and-search-entry.md)).

### 7.2. Applications, Steam and ES-DE

Arinn works with ordinary Linux applications: discover, launch, activate, terminate and running state. `arinn-plugin-desktop` provides ApplicationProvider from `.desktop` entries; the core MUST NOT scan desktop files. Applications are launched by the session application launcher in their own application scope, never in the plugin's cgroup. A launch succeeds when a new window of the application appears. It fails at once when its application scope ends with no window of that application; a window that already existed counts when the scope ends, because the launch was handed to a running instance. Where the platform layer reports no window inventory, and for D-Bus activated applications that have no Arinn application scope, a launch succeeds when it has been dispatched. The starting state and Cancel are in [§6.5](#65-performance-principles). The window of a launched application goes full screen as Home hides; a browser opened as an application (the Online group) keeps an ordinary window with its own UI, and managed browser windows follow [§7.1](#71-browser-chromechromium). Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756), [ADR-0138](../adr/0138-launched-applications-go-full-screen.md)). Terminate requests a graceful close; force kill is not a regular MVP terminate. Each record may carry the optional icon reference in [§5.5](#55-applications) ([ADR-0059](../adr/0059-application-icon-references.md)). Reading a desktop file's `Icon` key is not part of that contract. Implementation and qualification status: [desktop provider](../architecture/desktop-provider.md).

Steam and EmulationStation MUST be available in the MVP as dedicated Home tiles, launched through the generic ApplicationProvider, without an own Steam library client. Game libraries, artwork, recent games, continue playing and metadata are post-MVP providers.

### 7.3. Media sessions (MPRIS)

`arinn-plugin-mpris` discovers current media sessions on Linux. A session reports title, subtitle/artist, artwork, playback state, duration, position and available actions, and supports play, pause, playPause, seek, next, previous and stop. The shell MUST NOT talk to MPRIS directly. Session selection, units and position anchors: [plugin runtime](../architecture/plugin-runtime.md). The wire contract is [ADR-0054](../adr/0054-media-and-library-wire-contract.md): sessions are a paged snapshot, and `MediaOpen1`, `MediaTracks1` and `MediaTimeline1` are optional. An MPRIS provider does not implement tracks or thumbnails.

### 7.4. Local library and mpv

([ADR-0024](../adr/0024-local-library-mpv.md), [media MVP](../architecture/media-mvp.md))

- `arinn-plugin-library` (LibraryProvider) scans configured local folders and already-mounted network folders. No SMB/NFS client, mount management or Jellyfin server. Scanning is asynchronous: initial, explicit rescan, filesystem hints and a periodic check every 10 minutes with autoscan. File-name parsing, the scan schedule, artwork ids and the provider's own configuration file are [ADR-0056](../adr/0056-local-library-scan-metadata-and-resume.md). Anime season markers (`TV1`, `TV-2`, `<Title> TVn` folders) and episode numbers inside season folders are [ADR-0085](../adr/0085-anime-tv-season-markers.md).
- Further season and episode markers are recognition rules in the library provider's settings in `config.toml`, so a new naming form needs no rebuild. Built-in defaults include the ordinal `2nd Season`. User rules add forms to the built-in markers and cannot override them; a default rule can be disabled. Invalid rules leave the defaults in force, with a diagnostic, and the library folders keep working. A rule change applies after a restart of the library provider alone, and its scan keeps content identities, resume, artwork and discovery times without renaming, moving or linking media. An offline dry run shows how sample names are read before rules are applied. Owner decision on 2026-11-01 ([#658](https://github.com/LimeBeck/arinn/issues/658), [ADR-0128](../adr/0128-configurable-library-recognition.md)).
- Metadata comes from file names, NFO sidecars, ffprobe and local artwork, with an honest fallback (file name, generic artwork, unknown fields). Online enrichment is optional. Local film/episode `<plot>` and series `tvshow.nfo` descriptions are optional plain text in Library details; missing text stays empty. The compatible, lazy and revision-fenced API is [ADR-0125](../adr/0125-library-descriptions.md).
- An unavailable mount marks the root unavailable and never deletes entries or resume. "Remove from library" hides the entry and never deletes the file.
- `arinn-plugin-mpv` (MediaProvider plus `MediaOpen1`, `MediaTracks1`, `MediaTimeline1`) controls an external mpv process over a private JSON IPC socket. The shell draws the OSD and track sheets; mpv draws video.
- The managed player exposes **Video decoding** in Settings › Playback through the existing provider settings interface: Automatic (hardware when available) or Software. Software remains the default. The selection is persisted and applies to the next video opened, including on an already-running player; changing it does not interrupt current playback. Automatic retains software fallback when hardware decoding cannot be used. Owner request on 2026-11-01 ([#673](https://github.com/LimeBeck/arinn/issues/673)); [Configuration example](../architecture/media-decoding-settings.md); implementation mechanism: [ADR-0127](../adr/0127-configurable-video-decoding.md).
- The library provider is the only persistent owner of resume and watched state (written every 5 s and on pause, seek, end and stop). A film is finished 90 s before its end when its duration exceeds 180 s; otherwise only on confirmed EOF.
- MPRIS remains the integration for other players and does not have to implement tracks or thumbnails.
- The wire contract is [ADR-0054](../adr/0054-media-and-library-wire-contract.md). `LibraryResume1` and `LibraryImport1` are optional. Launch resolves a local file for the daemon, which opens it through `MediaOpen1`. The shell never sees the file URI.

Optional provider-owned folder topology uses the additive
[LibraryHierarchy1 contract](../adr/0123-library-folder-hierarchy.md), scoped to
the catalogue generation/revision. It preserves content/series identity and
keeps filesystem traversal inside the provider. Offline provider persistence and
view navigation follow [ADR-0124](../adr/0124-offline-folder-and-season-navigation.md).

### 7.5. Downloads and Transmission

([ADR-0025](../adr/0025-downloads-mvp.md), [Transmission MVP](../architecture/transmission-mvp.md), [API review](../plugin-api/mvp-extensions.md))

- A generic DownloadProvider capability describes download jobs, not torrents. `arinn-plugin-transmission` adapts Transmission RPC (default loopback endpoint).
- The MVP manages jobs added with the regular Transmission client: pause, resume, start now, retry. Adding jobs from Arinn is not required.
- Completed media flows through `LibraryImport1` into the library exactly once; completed and imported are separate states. Non-media downloads show "Done" without "Watch".
- Torrent terminology (peers, seeds, ratio, trackers) MUST NOT appear in the default UI. The core never talks to Transmission directly.

---

## 8. Architecture

### 8.1. Components

```text
┌──────────────────────────────┐
│          arinn-shell         │  Qt 6 / QML
└──────────────┬───────────────┘
               │ session D-Bus (org.arinn.Daemon1)
┌──────────────▼───────────────┐      ┌───────────────────────┐
│            arinnd            │◀────▶│ Platform adapter       │
│             Rust             │      │ (KWin script, KDE)     │
│ Registry · Routing · State   │      └───────────────────────┘
│ Operations · Persistence     │
└──────────────┬───────────────┘
               │ session D-Bus (Plugin API v1)
   ┌───────────┼───────────┬───────────┬───────────┐
   ▼           ▼           ▼           ▼           ▼
 demo       desktop      chrome   mpris/mpv   library/transmission …
```

`arinnctl` uses the same public daemon API as the shell.

### 8.2. arinn-shell

Qt 6 Quick/QML with a small C++ layer for QtDBus and typed models. The shell is only the presentation layer: navigation, focus management, animations, rendering, overlays, screens, the design system and interaction state (focus scopes, input mode, OSD visibility, timeline preview).

The shell MUST NOT launch Chrome, read `.desktop` files, talk to MPRIS, control Steam, run shell commands or know the IPC of third-party applications. All application/provider integration data and commands go through `arinnd`. The daemon-independent lifecycle guard in §5.7 is limited to session-state observation and shell hiding; it does not authorize direct application integration. The UI thread never makes blocking D-Bus calls.

### 8.3. arinnd

The minimal core and orchestrator, written in Rust (Tokio, zbus). Responsibilities: plugin and capability registries, plugin lifecycle orchestration, state aggregation, command routing, subscriptions, snapshot/revision management, error normalization, the platform abstraction, configuration and a small amount of own persistent state.

> If functionality can be implemented as a provider without changing the core, it MUST be implemented as a provider.

### 8.4. Plugins

A plugin is a separate OS process. Loading integrations as `.so` or other native libraries into `arinnd` is forbidden: crash isolation, independent dependencies, any implementation language, independent updates, a stable IPC boundary and no ABI coupling with Rust. A plugin crash MUST NOT crash the shell, the daemon or other plugins.

Plugins supply data, metadata, actions and capabilities. They MUST NOT supply QML, HTML or any other UI; Arinn draws all UI (visual consistency, TV navigation, accessibility, security, API stability).

### 8.5. Platform layer

Platform-specific functions are behind `PlatformService`; the first implementation is `KdePlatformService` for KDE Plasma 6 on Wayland: global shortcuts, application/window activation, overlay and window integration, session state, text delivery for the on-screen keyboard ([§12.5](#125-on-screen-keyboard-delivery)) and system actions (volume, network, power). KDE-specific code MUST NOT be spread across the daemon, and window management MUST NOT be spread across plugins. Details: [§12](#12-platform-integration-kde-plasma-6--wayland). Mute and network connectivity for Home's status area reach the shell only as the daemon's read-only `org.arinn.SystemStatus1` snapshot ([ADR-0100](../adr/0100-system-status.md)). Power actions and volume changes go from the shell to the daemon's `org.arinn.SystemControl1`, which calls logind and the sound server in the platform layer ([ADR-0108](../adr/0108-system-control.md)); the dedicated session's **Switch to desktop** goes the same way to the unprivileged switch helper ([ADR-0107](../adr/0107-dedicated-arinn-session.md)).

The shell lifecycle guard uses platform-layer session observation independently of the daemon. Platform-specific transport stays in that layer; QML only consumes the resulting visibility guard. The existing shell-local transport is scheduled for extraction in [task #29](https://github.com/LimeBeck/arinn/issues/29).

### 8.6. IPC

Session D-Bus on both boundaries ([ADR-0020](../adr/0020-dbus-contract-baseline.md)): shell/CLI ↔ daemon under `org.arinn.Daemon1` at `/org/arinn/Daemon1`, and daemon ↔ plugins, each provider exporting `/org/arinn/Provider1` under its unique bus name. Interfaces carry a major version suffix (`…1`). Clients never call provider endpoints, MPRIS or KWin directly. The Chrome host ↔ Chrome provider link is a separate typed D-Bus interface that never reaches the core. The narrow session-observation exception in §5.7 is defined by [ADR-0041](../adr/0041-independent-session-lifecycle-guard.md).

Every binary of one build carries the same build id: `<workspace version>+g<first 12 hex of the commit>`, with `-dirty` for a modified checkout, or the bare version when the commit is unknown. `Daemon1.BuildInfo` returns the daemon's version and build id, so a client can tell whether it talks to the same build; two ids name the same build when they are equal without `-dirty`. A daemon without the method answers `UnknownMethod`, and a client treats that as a different build ([ADR-0097](../adr/0097-build-identity.md)).

---

## 9. Plugin API v1

Phase 1 fixes the application/daemon wire bindings in [ADR-0035](../adr/0035-phase1-application-wire-contract.md)
and the [versioned XML](../plugin-api/README.md). Installed and running application
entries share one paged snapshot. Public commands return daemon-owned operations;
private provider replies complete those operations. Media and library wire
bindings are fixed by [ADR-0054](../adr/0054-media-and-library-wire-contract.md);
the daemon routes `media` and `library` ([ADR-0058](../adr/0058-media-routing.md),
[ADR-0060](../adr/0060-library-routing.md)). Action and download still
receive concrete XML before their first provider. Plugin API major 1 remains pre-stable.

Plugin API v1 is not yet stable; wire XML, SDK and the contract suite are produced per capability before its first provider ([plugin API](../plugin-api/README.md)).

Providers MAY expose fixed interface messages through the additive
[ProviderTexts1 contract](../plugin-api/provider-texts.md)
([ADR-0135](../adr/0135-localized-provider-texts.md)). Message keys, revisions and
typed arguments distinguish fixed labels from content. A client selects the
language, can overlay local partial translations and retains the original plain
text when no compatible translation exists. Existing snapshot signatures stay
unchanged. The SDK export, daemon routing and shell lookup are implemented by
#853 and #863; validation and owner acceptance are tracked by #845/#846.

The daemon-owned Favorites wire contract is [ADR-0084](../adr/0084-favorites-contract.md)
and [Favorites1](../plugin-api/favorites1.xml); it implements the existing stable
launch-target persistence and pin/unpin requirements (§5.1, §5.5, §11).

### 9.1. Capabilities

A plugin declares capabilities, never a product type. One plugin may implement several.

| Capability | Manifest name | Conceptual operations |
| --- | --- | --- |
| ApplicationProvider | `application` | listApplications, getApplication, launch, activate, terminate, listRunning |
| BrowserProvider | `browser` | getTabs (windows and tabs in one snapshot), open (a new tab), activateTab, closeTab; Window = id, window token, focused; Tab = id, windowId, title, url, active, audible ([ADR-0048](../adr/0048-browser-wire-contract.md)) |
| MediaProvider | `media` | listSessions, getSession, play, pause, playPause, seek, next, previous, stop; extensions `MediaOpen1`, `MediaTracks1`, `MediaTimeline1`, `AssetProvider1` ([ADR-0054](../adr/0054-media-and-library-wire-contract.md), [ADR-0062](../adr/0062-asset-contract.md)) |
| LibraryProvider | `library` | listCollections, listItems, getItem, launch; extensions `LibraryResume1`, `LibraryResumePosition1`, `LibraryImport1`, `AssetProvider1` ([ADR-0054](../adr/0054-media-and-library-wire-contract.md), [ADR-0062](../adr/0062-asset-contract.md), [ADR-0149](../adr/0149-resume-position.md)) |
| ActionProvider | `action` | generic actions with a machine-readable id, title, icon and enabled flag (for example TV power, TV input, custom system actions) |
| DownloadProvider | `download` | GetSnapshot, GetJob, Pause, Resume, StartNow, Retry ([API review](../plugin-api/mvp-extensions.md)) |

Media and library operation lists are fixed by [ADR-0054](../adr/0054-media-and-library-wire-contract.md). Action and download stay conceptual until their wire XML is fixed. Extension interfaces are optional feature flags; a missing feature is hidden or disabled in the UI, never a no-op.

### 9.2. Identity and routing

- `plugin_id`: stable package ID from the manifest. `provider_id`: stable ID of a configured plugin instance (defaults to `plugin_id`).
- Entities are addressed by `EntityRef = (provider_id, capability, local_id)`. All IDs are opaque; the core MUST NOT parse `local_id`. Ephemeral entities also carry a `generation`; a stale generation gives `Conflict`.
- A command on an entity goes to its provider. A generic command (such as opening a URL) goes to the default provider of the capability; with exactly one provider it is chosen automatically, with several the user selects a default in Settings. There is no hidden product-specific priority.

### 9.3. State: snapshots and revisions

State is transferred as **snapshot + revision**, not as many imperative events. A revision is scoped to `(provider_id, capability)`, is a `uint64` starting at 1 and grows strictly within one `generation`; a generation is a UUID issued by the daemon at each registration. A consumer subscribes before reading, buffers notifications and re-reads when it sees a higher revision. Large lists are paged (≤ 200 entries or 256 KiB per page), bound to one generation/revision. A new generation invalidates the old snapshot and all pending operations.

The same model applies to all state that crosses a process boundary and is shown or tracked over time, including state owned by the daemon or a platform adapter: a read returns its epoch or generation and revision atomically with the content. Any change to a visible field, including backend state, last error and recovery, is a new revision; continuous progress such as playback position is published as an anchor and does not bump it. A failed, partial or timed-out read never replaces the last complete snapshot; the consumer keeps it, marks it stale and shows the error ([ADR-0147](../adr/0147-one-state-synchronization-model-on-every-boundary.md), [state synchronization](../architecture/state-synchronization.md)).

### 9.4. Events

Subscriptions deliver `StateChanged(provider_id, capability, generation, revision)`, provider availability changes and Activity changes. Events do not carry full state; after `StateChanged` the consumer fetches the snapshot. Events may be coalesced; stale replies are dropped. Every producer of such state emits its change signal after the internal commit; polling is only a fallback for lost signals.

### 9.5. Operations

Every operation that may touch an external application is asynchronous. Typed methods take a caller `request_id` (UUID) and return an operation object immediately after validation. Operation states: queued, running, succeeded, failed, cancelled. Default timeouts: IPC admission/read 3 s; controls, activate, seek 5 s; launch, open, createTab 30 s; handshake 10 s. The launch timeout covers dispatch; an application launch whose application scope is still starting stays running beyond it ([§7.2](#72-applications-steam-and-es-de)). After a timeout the outcome is unknown until reconciled with a snapshot. A successful operation that changes published state reports the generation and revision from which its effect is visible, or that this is unknown; clients wait for that revision rather than re-reading on a timer ([ADR-0147](../adr/0147-one-state-synchronization-model-on-every-boundary.md)). Cancellation is best effort and never rolls back side effects; an application launch is cancellable while it is running ([§6.5](#65-performance-principles)). The daemon never retries mutating commands; duplicate `(caller, request_id)` returns the same operation. Details: [implementation baseline](../architecture/implementation-baseline.md).

### 9.6. Errors

Errors are normalized by the core in the namespace `org.arinn.Error1.*`: `NotFound`, `Unavailable`, `Unsupported`, `PermissionDenied`, `Timeout`, `InvalidArgument`, `Conflict`, `Internal`, `Cancelled`. Error texts are safe for the UI; plugin stack traces MUST NOT reach the QML API.

### 9.7. Limits and validation

Message body ≤ 256 KiB; ID ≤ 256 bytes; text ≤ 8 KiB; URL ≤ 16 KiB; an application icon reference ≤ 1024 bytes; optional metadata ≤ 32 keys; ≤ 32 concurrent operations per provider. Artwork and application icons are passed as typed references, never inline in catalog records. The optional saved-shortcut icon method returns a separate PNG envelope of at most 128 KiB and 256×256 pixels ([ADR-0075](../adr/0075-web-shortcut-site-icons.md)); its body stays below the message limit. Every message is validated for type, length, provider ownership and command permission before use.

### 9.8. Extensibility and versioning

Core fields stay typed. Optional metadata MAY use a bounded `a{sv}` with scalar values and string arrays; the API MUST NOT become an untyped dictionary. Plugin API version is `1`; minor additions never change required fields or signatures. Unknown optional keys are ignored; unknown enum values are shown as unsupported. An incompatible plugin never becomes a working provider and is shown in diagnostics.

### 9.9. Manifest and discovery

```toml
id = "chrome"
name = "Chrome Integration"
version = "0.1.0"
api_version = 1
executable = "/usr/lib/arinn/plugins/arinn-plugin-chrome"
args = []
capabilities = ["browser"]
```

Required fields: `id`, `name`, `version`, `api_version`, `executable` (absolute path), `capabilities`; optional `args`. Neither `executable` nor `args` is a shell expression. Plugin IDs are stable. Discovery reads `$XDG_DATA_HOME/arinn/plugins`, then `arinn/plugins` of each `$XDG_DATA_DIRS` entry; a user manifest overrides a system manifest with the same ID; duplicates at one level are `Conflict`. The registry is re-read at startup and on `arinnctl providers reload`. System and user plugins use the same format.

### 9.10. Lifecycle and registration

`arinnd` orchestrates discover, start, handshake, monitor, restart and stop. When the session has a systemd user manager, each provider is a **transient user service** (`Restart=on-failure`, 2 s delay, at most 5 starts per 60 s, then failed until a manual restart). When no user manager is available, the daemon supervises the same manifest process in-process with the same restart budget and environment ([ADR-0089](../adr/0089-daemon-provider-supervisor-without-a-systemd-user-manager.md)). After start the plugin calls `Register` with a one-time token; the daemon verifies the D-Bus sender, UID, token and that the PID belongs to the supervised provider process, accepts only manifest capabilities and returns a generation. A provider is available only after registration and its first valid snapshot. Runtime states: discovered, starting, ready, restarting, failed, stopped, incompatible; backend states: available, unavailable, degraded. Details: [plugin runtime](../architecture/plugin-runtime.md).

---

## 10. Activity model

An **Activity** is what the user is doing right now: a Chrome tab, a Steam game, ES-DE, movie playback. An Activity is not necessarily an Application (Chrome is an application; a YouTube tab is an activity). Activities let Home show a meaningful Continue instead of a process list.

- Each provider owns its external entities and describes them with Activity descriptors (`id`, `owner EntityRef`, `generation`, `kind`, `title`, `artwork_ref`, `status`, `available_actions`, optional `parent_ref`, `related_refs`, `platform_window_token`, `last_interaction_at`).
- The daemon aggregates descriptors. Entities are grouped only by explicit ID links or a validated platform window token, never by matching titles or URLs. If the link is unknown, entities stay separate.
- The foreground Activity is the platform window plus the active provider entity in it. Display precedence inside a group: content playback → browser tab → generic application.
- Details: [Activity and interaction](../architecture/activity-and-interaction.md).

---

## 11. State ownership and persistence

Browser/media process evidence remains ephemeral provider/daemon state. The
compatible delegated-application interpretation of `MediaProcess1` is
[ADR-0126](../adr/0126-delegated-media-process.md); the existing strict association
policy in §5.1 is unchanged.

Each provider is the source of truth for its own state (browser tabs, playback, installed applications, library and resume, download jobs). The core aggregates state and MUST NOT duplicate it in its own database; Chrome history, a Steam library database or a media database are never copied when a provider can supply them.

Arinn persists only its own state:

| Location | Content |
| --- | --- |
| `$XDG_CONFIG_HOME/arinn/config.toml` | UI preferences, provider configuration and defaults, Home settings; atomic write, schema version and migration |
| `$XDG_STATE_HOME/arinn/state.sqlite3` | favorites and order, web shortcuts ([ADR-0043](../adr/0043-web-shortcuts.md)), provider-instance mapping, recent launch targets (≤ 100, 30 days), diagnostic counters |
| `$XDG_STATE_HOME/arinn/session-mode` | what the dedicated Arinn login session starts next for this user: `arinn` or `desktop` ([ADR-0107](../adr/0107-dedicated-arinn-session.md)) |
| `$XDG_CACHE_HOME/arinn/` | artwork cache (LRU, 512 MiB); clearing it loses nothing else |
| `$XDG_DATA_HOME/arinn/` | plugin manifests; provider-owned data in `providers/<digest>/` directories ([ADR-0034](../adr/0034-provider-data-directory-identity.md)) |

Provider data and state directories MUST be named by the full lowercase hexadecimal
SHA-256 digest of the exact UTF-8 bytes of the validated `provider_id`, without
normalization. They live under `$XDG_DATA_HOME/arinn/providers/<digest>/` and
`$XDG_STATE_HOME/arinn/providers/<digest>/`. Their location MUST remain independent
of `state.sqlite3`, registry UUIDs, plugin versions and registration generations.
Recreating Arinn state therefore preserves the directory location for an unchanged
provider ID; it does not restore lost instance configuration. This resolves OQ-06
by the project owner's confirmation on 2026-09-28 ([ADR-0034](../adr/0034-provider-data-directory-identity.md)).

Favorites survive removal of their provider and are marked unavailable. Browser tab titles, URLs and history are not archived. The only URLs Arinn stores are user-configured web shortcuts and up to five recent address and search entries, without query or fragment and without loopback addresses, which the user can clear ([ADR-0051](../adr/0051-address-and-search-entry.md), [ADR-0139](../adr/0139-site-or-search-recents-privacy.md)); neither may appear in logs or diagnostics. Secrets are never stored in TOML; credential references go to the system secret storage when an integration needs one.

---

## 12. Platform integration (KDE Plasma 6 / Wayland)

**Additional session mode (owner request, 2026-10-03).** KDE Plasma 6/X11 is an
optional implementation alongside the unchanged Wayland MVP target. It reuses
the KWin platform adapter, with Qt `xcb` and a per-launch X11 window instance
identity for managed playback. Real X11/TV qualification remains pending; this
does not mark an acceptance criterion passed. General EWMH support for other
desktops is implemented separately in #268 under parent #186. See [KDE/X11](../architecture/kde-x11.md) and
[ADR-0077](../adr/0077-kde-x11-session.md).

Wayland constraints: applications cannot control foreign windows, focus stealing is restricted, global hotkeys and overlay semantics depend on the compositor. Window management therefore stays in the platform layer.

The pre-stable provider-facing window enumeration and control bindings are defined
by [ADR-0039](../adr/0039-platform-window-contract.md) and the
[platform window contract](../architecture/platform-windows.md). Protocol/SDK
bindings and isolated fixtures exist; the production daemon/KDE implementation
and Phase 2 qualification remain pending. The internal trusted-adapter transport
and SDK registration context are specified by [ADR-0040](../adr/0040-kwin-inventory-transport.md)
and the [KWin transport contract](../architecture/kwin-transport.md).

**Additional generic adapter (owner request, 2026-10-03).** An opt-in X11/EWMH
backend supports normal window inventory, activation/close, global Home and
exact-target Return, plus managed playback presentation with compositing.
Wayland remains available. Since 2026-10-03 the X11/EWMH platform is an MVP
platform alongside KDE Plasma 6 on Wayland (P-09, [ADR-0080](../adr/0080-mvp-platforms.md)).
Output placement, background capture and XFCE/TV qualification remain pending;
no acceptance criteria or phase gates are declared passed. See
[EWMH implementation and limitations](../architecture/x11-ewmh.md) and
[ADR-0078](../adr/0078-x11-ewmh-adapter.md).

### 12.1. Global Home

The platform layer registers the global Home shortcut, which MUST work while focus is in Chrome, Steam, a game or ES-DE. Its keys are `home_shortcut` from `config.toml` and HomePage ([ADR-0094](../adr/0094-configurable-global-home-keys.md)); on KDE the daemon writes them to the KWin action through KGlobalAccel when the adapter connects. The shell MUST NOT rely on receiving ordinary key events while unfocused. The first mechanism is a packaged KWin script with a typed bridge to the daemon ([ADR-0032](../adr/0032-kwin-script-platform-adapter.md)); plugins can never submit scripts.

The explicit presentation transport is `Daemon1.ReportHomeRequest` →
`HomeRequested(epoch, target, output)` ([ADR-0069](../adr/0069-explicit-home-presentation-requests.md)).
The quick-menu key uses the same path with its own request,
`Daemon1.ReportQuickMenuRequest` → `QuickMenuRequested(epoch, target, output)`
([ADR-0106](../adr/0106-quick-menu-presentation.md)).
The power key does the same with `Daemon1.ReportPowerMenuRequest` →
`PowerMenuRequested(epoch, target, output)` ([ADR-0111](../adr/0111-power-key.md)).
Ordinary `ReportHome`/`Changed` updates remain state-only, including reconnect and
window remap. This implements the existing §6.3 distinction between Home intent
and state recovery; production shell consumption follows the contract separately.

### 12.2. Overlay and output selection

When Home opens, the platform remembers the Activity window and its output; the single shell window is shown fullscreen on that output (the only screen on the target HTPC). Without an Activity the active KWin screen is used. Return activates the same window without moving it. Arinn MUST NOT change resolution, scale, the primary screen or layout ([ADR-0026](../adr/0026-multiple-monitors.md), [ADR-0031](../adr/0031-single-screen-target.md)).

### 12.3. Activity background

The receded Activity behind Home uses the last frame of the Activity window, captured by the trusted KWin component with `WindowThumbnail`, handed off through the daemon as a bounded immutable sealed memfd and rendered by the shell (near: scale .95, blur 8, brightness .6; far: scale .90, blur 36, brightness .32). The snapshot is bound to generation + Activity + Home request and is invalidated on Return, Activity change, lock/sleep or provider/daemon loss. The UI never waits for the frame before local focus ([ADR-0027](../adr/0027-activity-background-snapshot.md), amended by [ADR-0087](../adr/0087-bounded-activity-background-frames.md) for the descriptor handoff). No runtime screenshot files are written or persisted.

Optional daemon-root `Background1` and trusted `BackgroundCapture1` define the
bounded frame handoff for this Activity background requirement.
They are not provider capabilities and change no existing method signatures.
See [ADR-0087](../adr/0087-bounded-activity-background-frames.md) and the
[background contract](../architecture/activity-background.md). Contract preparation
alone does not imply production capture or close G-5.2.

### 12.4. Session lifecycle

See [§5.7](#57-system-ui-power-and-ambient) and [session lifecycle](../architecture/session-lifecycle.md).

The dedicated Arinn login session entries and the unprivileged switch between Arinn and the plain desktop are specified in [ADR-0107](../adr/0107-dedicated-arinn-session.md) and the [session lifecycle](../architecture/session-lifecycle.md#dedicated-arinn-session).

### 12.5. On-screen keyboard delivery

The platform layer registers the keyboard key ([§6.2](#62-keys)), binds the panel to the application window that had focus when the panel opened, routes the panel's keys to the shell while the panel is open and delivers the typed text only into that window. On KDE Plasma 6/Wayland Arinn works as KWin's input method: text is committed through the Wayland text-input protocol, or as key events to an application without it. On X11/EWMH the platform adapter injects key events with XTest and checks before each character and each editing key that the window still has focus and the session is unlocked. The shell draws the panel and sends each typed key to the daemon, which passes it to the platform adapter; the shell never sends input to an application itself (R-03). The microphone button of the owner's remote sends a key that Qt and X11 cannot name, so the platform layer maps it to a key they can name. The mechanism is decided in the ADR of [#434](https://github.com/LimeBeck/arinn/issues/434).

---

## 13. Security

The MVP is **not** a hostile-plugin sandbox: plugins are locally installed trusted software. The architecture still enforces:

- process isolation of plugins;
- IPC and command validation with bounded message sizes and timeouts;
- no arbitrary shell execution from QML;
- no arbitrary code injection through the Plugin API;
- plugin registration bound to the systemd unit, UID and one-time token;
- minimal Chrome extension permissions and no page content access;
- private runtime directories (0700) and files (0600) for tokens, sockets and snapshots.

Regular logs MUST NOT contain cookies, authorization headers, passwords, session tokens, browser page content, URLs, tab titles, text typed with the on-screen keyboard or payloads — only IDs, operation, outcome and a safe error code. Debug logging does not lift this rule. Vulnerability reporting: [SECURITY.md](../../SECURITY.md).

---

## 14. Observability

### 14.1. Logging

All components write structured JSON logs to stderr, collected by journald, with at least `component`, `provider_id`, `request_id`, `operation`, `duration_ms` and `error` (missing values are `null`). Levels: error, warn, info (default), debug.

### 14.2. Diagnostics

Diagnostics show the daemon status and, per provider: runtime and backend state, generation, plugin and API version, registered capabilities, manifest source path, last safe error with code and time (and recovery time), restarts since daemon start and cumulative restarts. Integration errors MUST NOT turn into "the tile just does nothing": an unavailable provider, a degraded daemon connection and a timeout each have an explicit UI state.

### 14.3. CLI

`arinnctl` uses the same public daemon API as the shell and provides at least `status`, `providers`, `capabilities`, `activities`, `diagnostics`, `provider restart <id>` and `providers reload`. Human-readable output by default and `--json` for read commands. `--version` prints the CLI's build id without connecting, and `status` adds `build_id` and the daemon's `daemon_build_id` (`null` for a daemon without `BuildInfo`, §8.6). Exit codes: 0 success, 1 runtime failure, 2 invalid usage, 3 daemon unavailable. Web shortcuts are managed with `shortcuts [list]`, `shortcuts add <title> <url> [icon]`, `shortcuts edit <id> <title> <url> [icon]`, `shortcuts remove <id>` and `shortcuts open <id>` (the TV fallback without a keyboard, §5.1); `browser tabs`, `browser activate <provider> <tab>` and `browser close <provider> <tab>` work on browser providers. A failed call prints the Arinn error name (for example `Conflict`) on standard error; URLs appear only in the command's own output.

### 14.4. Optional remote diagnostics

Owner-requested development diagnostics use Sentry in the shell and daemon
([ADR-0082](../adr/0082-opt-in-sentry.md),
[configuration and captured data](../architecture/telemetry.md)). The separate
`telemetry.toml` configuration flag `telemetry.enabled` defaults to false; a DSN
alone MUST NOT enable collection or transmission. Both binaries embed the
owner-provided public ingestion DSN; `enabled = true` is sufficient when no endpoint
override is set. An environment DSN overrides a configuration DSN, which overrides
the embedded default. Explicit empty/invalid overrides MUST disable transmission
rather than fall back. The §13 exclusions apply to
all remote event fields, breadcrumbs, traces and metrics. Under the same flag,
fixed startup and daemon-operation traces and numeric error/operation counts and
durations MAY be collected, with only the fixed labels of
[ADR-0093](../adr/0093-structured-sentry-diagnostics.md): operation kind,
capability, manifest plugin id, outcome, error code, normalized reason and
templated Qt/QML messages without user text. They exclude provider instance,
request, browser and window identity. No memory dumps, screenshots or replay
are sent. Existing local logging and diagnostics remain available.

Before public release, remote diagnostics require informed, explicit user
consent with a refusal path and review/withdrawal controls. Without consent,
including refusal or withdrawal, Sentry MUST remain disabled and MUST NOT send
cached reports. The current development flag is not the public consent UI;
these pending requirements are tracked in the
[publication checklist #74](https://github.com/LimeBeck/arinn/issues/74).
The owner confirmed a **90-day retention period** for diagnostic data on
2026-10-27. The public privacy notice MUST state this period, and the receiving
service MUST be configured accordingly. This decision does not replace the
required consent, refusal or withdrawal controls.

---

## 15. Design contract

The visual direction is **Quiet Spatial OS** — "Calm OS → Cinematic Content": the shell is calm and lets content be the main visual object. It does not imitate Android TV, Apple TV, Steam Big Picture or a desktop launcher. The [design handoff](../design/handoff/README.md) refines this as direction **2a "Depth with Light"** and is the source of all visual parameters ([ADR-0019](../adr/0019-design-handoff-contract.md)). The **Hearth light** direction amends it: the [Hearth light brief](../design/briefs/hearth-light/README.md) and its [prototype](../design/prototypes/hearth-light/README.md) define every visual parameter they cover, and the handoff the rest. Owner decision on 2026-11-02 ([#721](https://github.com/LimeBeck/arinn/issues/721), [ADR-0136](../adr/0136-hearth-light-visual-direction.md)):

- logical canvas 1920×1080, uniform scale `min(vw/1920, vh/1080)`, safe area from the handoff;
- Onest for system text and Playfair Display 600 for content titles (hero, detail, player title, episode title cards, the title card and plate without artwork, Ambient clock), Latin and Cyrillic; Material Symbols Rounded; text ≥ 24, action-critical text ≥ 26; tabular numerals; room for Russian labels ~30% longer; no uppercase eyebrows. Owner decision on 2026-11-03 ([#751](https://github.com/LimeBeck/arinn/issues/751), [ADR-0137](../adr/0137-playfair-display-for-content-titles.md)), revising the Ysabeau face from the 2026-11-02 decision; Literata is not a content-title face;
- interface language: Settings › Appearance › Language selects *As in the system* (default), English, Russian or a locally installed locale. The choice is stored in daemon configuration and applies live to the existing shell and provider setting texts. Partial local translations require no application/provider rebuild or completeness threshold; missing strings fall back to bundled translations for the language and then English source strings. Reload in the language picker rereads local files without changing the preference or current activity. Owner implementation request on 2026-11-06 ([#845](https://github.com/LimeBeck/arinn/issues/845), [#846](https://github.com/LimeBeck/arinn/issues/846#issuecomment-6694979705), [ADR-0144](../adr/0144-live-interface-language-and-local-overlays.md)); this extends the system-locale decision of [#363](https://github.com/LimeBeck/arinn/issues/363). The handoff copy is the reference wording. Provider-supplied content and free-form service messages are shown as delivered. Setting texts follow §5.6 ([ADR-0129](../adr/0129-provider-setting-translations.md)). Providers may additionally mark fixed interface texts with message keys and typed arguments ([ADR-0135](../adr/0135-localized-provider-texts.md)); these follow the client's language and local translations, without restarting providers or changing content. Owner implementation request on 2026-11-06 ([#846](https://github.com/LimeBeck/arinn/issues/846#issuecomment-6694979705)); general fixed-provider-message adoption remains tracked in #846;
- Ember `#FF8A3D` marks status, progress, the startup ignition and *kindle* (Arinn coming back) and the brand only, never focus. Focus is light: a rim light from below with a dark mat around artwork, the lift from the bottom edge and the lit row;
- favourites on Home are a shelf of names with provider icons and no letter monograms; Applications tiles hold their application's identity light; the focused Continue card keeps its caption;
- the light field is a warm floor light with a pool under the focused item, keyed to artwork hue, crossfaded over 900 ms, can be disabled (Settings › Appearance › Light field, on by default; [ADR-0112](../adr/0112-shell-preferences-as-core-settings.md)), absent on system screens; it follows the time of day unless that is turned off (§5.6). Over an Activity background the floor takes the Activity's identity hue, and the near state darkens the Activity behind Home's header and lowest row. Owner decision on 2026-11-04 ([#756](https://github.com/LimeBeck/arinn/issues/756), [ADR-0140](../adr/0140-tv-review-visual-decisions.md));
- the music screens and music's presence on Home, the Quick menu and Ambient as in the [music Hearth light brief](../design/briefs/music-hearth-light/README.md). Owner decision on 2026-11-06 ([ADR-0142](../adr/0142-music-in-hearth-light.md));
- interface sounds as in the brief, under the rules of §5.6;
- all tokens, radii, elevation and motion timings as in the Hearth light brief, otherwise as in the handoff and Design System v2;
- loading, empty, error, disabled, pressed and focus states per the design system and the 22 screenshots.

The handoff's JavaScript state model demonstrates behaviour only; it never becomes a shell backend. Conflicts between the handoff and this document are resolved in the [integration review](../design/integration-review.md); where they differ, this document applies. Brand: [Brand Guide v0.2](../design/brand/brand-guide-v0.2.md) ([brand materials](../design/brand/README.md)).

---

## 16. Non-goals for version 1

- own browser engine or media engine;
- a full desktop environment;
- a plugin marketplace or remote plugin repository;
- loading arbitrary QML or other plugin UI;
- an automation engine or recommendation engine;
- multi-user accounts, profiles or cloud sync;
- Windows or macOS;
- own Steam library or Jellyfin implementation;
- SMB/NFS clients or mount management;
- adding torrents from Arinn, torrent statistics and tracker settings;
- a multi-monitor product experience beyond [§12.2](#122-overlay-and-output-selection).

---

## 17. Quality and testing

| Level | Scope |
| --- | --- |
| Unit | daemon, state aggregation, parsing, routing, plugin SDK |
| Plugin contract | one suite run against every provider for its declared capabilities: registration, valid IDs, revision growth, NotFound for unknown IDs, reconnect after restart |
| Integration | shell/core, core/plugin, plugin crash and restart, provider disappear/reappear, daemon restart |
| UI | D-pad navigation and the focus graph (Qt Quick Test) |
| Platform (operator) | Home/Return cycles, lock/suspend, background capture on a real KDE session |

`arinn-plugin-demo` is mandatory: UI development without external applications, contract tests, bug reproduction and Plugin API documentation. Demo fixtures cover empty/populated, delayed, invalid ID, crash, reconnect, revision race and unavailable backend.

Failure behaviour: if the Chrome plugin crashes, Home keeps working, Steam still launches, media control keeps working and the Browser section shows as unavailable. If `arinnd` is unavailable, the shell does not crash, shows a degraded state and reconnects. If a provider is slow, the UI thread is not blocked and the operation ends in a timeout or error state.

Performance budgets: [§6.5](#65-performance-principles). Contribution workflow and required local checks: [CONTRIBUTING.md](../../CONTRIBUTING.md).

An offline development check, `arinnd --check-plugins`, validates discovered manifests
and reports JSON diagnostics without launching plugins or requiring a session bus.
Its availability does not imply that production runtime discovery or Plugin API v1
is complete. The [Phase 1 implementation record](../architecture/phase-1-progress.md)
distinguishes implemented primitives from the remaining runtime work.

The fixture render in `tests/ui/visual` provides the Home/navigation development
preview with explicit populated, empty, loading, error and unavailable
presentation fixtures; the standalone UI gallery shows components only. The
preview emits observable action intentions only;
it does not launch applications, retry a provider or perform system actions.
This preview does not replace the production shell or implement web shortcuts.
Its scope and verification are recorded in the [component contract](../architecture/ui-components.md).

The production shell uses the same Home/navigation components with asynchronous
daemon data: an opaque Return target, and a Home favorites row that lists daemon
web shortcuts and then application entries until the user can pin favorites.
Steam and ES-DE stay on that row as application tiles ([§5.1](#51-home),
[§7.2](#72-applications-steam-and-es-de)). A shortcut shows its title and a
monogram or neutral placeholder, and selecting it calls `WebShortcuts1.Open`.
Selecting an application launches it through the generic application provider.
The Applications route lists those same application targets and does not define
New. A failed application catalog is a separate error from an empty shortcut
list. Unimplemented sections show an explicit unavailable presentation; launch
and shortcut feedback follow the daemon operation. The
[shell binding](../architecture/ui-web-shortcuts.md) records this Home row. The
[component contract](../architecture/ui-components.md#production-home-and-applications)
records the shared components.

### 17.1. Continuous integration and delivery

([ADR-0033](../adr/0033-ci-cd-and-releases.md))

- Except for the scoped pull requests below, every pull request and every push to `master` MUST pass the full pipeline: Rust lints and tests, the Qt build and private-bus integration suite on current Arch Linux, KWin adapter tests, licensing checks, and documentation and version checks. Pushes to `master`, nightly, release and manual runs also build an Arch package that is installed into a clean system, smoke-tested and uninstalled; pull requests never build the packages ([ADR-0102](../adr/0102-packages-built-for-master-only.md)). The Arch package's shell is built against the minimum supported Qt ([§18](#18-packaging-distribution-and-licensing)) rather than the current Arch Qt. The package build fails when a packaged binary imports a Qt version tag above that minimum, private Qt API or a symbol the minimum Qt does not export, and it runs the smoke test with the shell on the minimum Qt libraries ([ADR-0104](../adr/0104-qt-floor-and-prebuilt-ci-images.md)). The same runs also build a Debian `.deb` from `packaging/debian/**`, install it into a clean Ubuntu 25.04 container and run the same package smoke tests where paths match; Arch remains the nightly and release package blocker ([ADR-0091](../adr/0091-debian-package-ci-artifact.md)).
- A pull request uses the entire diff to select docs, website, visual-fixture or full checks. Markdown/changelog changes run common licensing/documentation checks; explicitly allowlisted public-site inputs add site validation without native builds; isolated capture fixtures/helpers build the Qt capture target and render the full manifest at 1080p/4K without the application/Rust suite. Native inputs, mixed/unknown paths and scope-discovery failure retain the full pipeline. Existing required check names continue to report (proposed [ADR-0145](../adr/0145-scoped-website-and-visual-pr-checks.md)). Pushes to `master`, nightly and release runs always run the full pipeline ([ADR-0044](../adr/0044-docs-only-ci-scope.md)). Package builds other than releases reuse a Cargo cache; pushes to `master` skip the release-mode `check()`, which the Rust job covers, while the nightly, manual runs and release builds run it; release builds are clean ([ADR-0047](../adr/0047-faster-package-builds.md), [ADR-0092](../adr/0092-less-repeated-ci-work.md)). The package builds only the targets it installs; the Rust lints and tests, the Qt build and the integration suite run in one Arch Linux job that caches Cargo dependencies and C++ objects. A manual run on a branch builds and smoke-tests the packages before a packaging change merges, and a newer push cancels the running pipeline of the same pull request; jobs run on a self-hosted runner when the repository variable `ARINN_RUNNER` names one ([ADR-0049](../adr/0049-ci-minutes.md)).
- The Arch Linux and Ubuntu jobs run in prebuilt CI images built from `ci/images/**` and published on ghcr.io. Each image is tagged by the Git tree of its sources, so every commit runs on the images built from its own Dockerfiles. CI builds missing images before the other jobs, and a weekly run rebuilds them from current packages. Package install tests start from images that hold only Python and D-Bus ([ADR-0104](../adr/0104-qt-floor-and-prebuilt-ci-images.md)); they install the desktop entry validator only after the package and fail without it ([ADR-0121](../adr/0121-red-master-and-nightly-alerts.md)).
- The same pipeline runs nightly against the latest Arch Linux, Qt and Rust; the nightly upgrades the Arch images before building. A red nightly blocks releases: the release workflow fails unless the latest finished nightly on `master` passed ([ADR-0121](../adr/0121-red-master-and-nightly-alerts.md)).
- A failed push or nightly CI run on `master` opens an issue labelled `ci-red`, one per kind; later failures comment on it and the next green run of the same kind closes it. While a `ci-red` issue is open, only pull requests that fix it or change only documentation and changelog fragments are merged ([ADR-0121](../adr/0121-red-master-and-nightly-alerts.md)).
- `master` is protected: changes land only through pull requests with green CI and a signed CLA.
- Every successful push to `master` publishes an automatic pre-release tagged `snapshot-<full SHA>` after the full pipeline and package installation tests pass. Each master commit has its own concurrency group and its run is not cancelled by a push of another commit; a second run of the same commit replaces the first ([ADR-0092](../adr/0092-less-repeated-ci-work.md)). Assets and checksums come from that exact commit; no workspace version bump is made. The snapshot package version is `<version>.r<commit count>.g<12 hex>`, so pacman upgrades each snapshot to the next and a release to a snapshot of the following version ([ADR-0099](../adr/0099-snapshot-package-version.md)). Published snapshot tags and retained assets are immutable and never replace the latest ordinary release ([ADR-0086](../adr/0086-automatic-master-prereleases.md), owner-gated process change). The master channel retains only the newest verified automatic snapshot release, ordered by commit ancestry rather than publication time; older snapshot release objects/assets may be deleted while Git tags and version releases remain. A late older build does not replace a newer published snapshot. Retention is defined by [ADR-0088](../adr/0088-single-master-snapshot-retention.md), requested by the owner on 2026-10-06 and subject to owner-only workflow merge.
- Native symbolication uses debug files collected from the exact staged `arinnd` and `arinn-shell` package binaries, verified against the finished Arch and Debian packages. Trusted master/version-tag builds upload them to Sentry after CI and package checks; PR, nightly and manual runs do not upload. Runtime telemetry consent and payload rules are unchanged ([ADR-0116](../adr/0116-package-matched-sentry-debug-symbols.md), proposed; owner review/merge required).
- Ordinary releases are cut from `master` by a `vX.Y.Z` tag that matches the workspace version and a `CHANGELOG.md` section. The release pipeline reruns the full CI on the tagged commit and publishes only if it passes, including for `0.x`.
- Pull requests must be up to date with `master` before merging, so CI runs on the merged result; parallel work follows [ADR-0036](../adr/0036-parallel-development.md).
- Every bug fix includes a regression test. Changes to the platform layer, input or session behaviour also need operator tests on a real KDE session before a version-tag release, because hosted CI cannot run a compositor. Automatic master snapshots do not claim this qualification or close operator gates.

---

## 18. Packaging, distribution and licensing

- The first official target is Arch Linux / EndeavourOS with KDE Plasma 6 on Wayland or an X11/EWMH desktop such as XFCE (P-09); the architecture does not depend on pacman.
- `arinnd` runs as a user service bound to the graphical session; the shell starts from the session autostart after Plasma login; no duplicate instances. After login Arinn starts automatically and shows Home (AC-01).
- The package installs two login session entries, `/usr/share/wayland-sessions/arinn.desktop` (KDE Plasma on Wayland) and `/usr/share/xsessions/arinn-xfce.desktop` (XFCE on X11). Each starts the desktop with the Arinn session units. The opt-in autostart inside an ordinary session keeps working. The package enables nothing by itself and does not change the display manager's configuration; choosing the Arinn session, or making it the autologin session, is the administrator's step ([#438](https://github.com/LimeBeck/arinn/issues/438)).
- The minimum supported Qt is 6.8 (LTS); the build requires it. The Arch package declares `qt6-base`, `qt6-declarative` and `qt6-svg` `>=6.8` and runs on every system whose Qt meets them, because CI builds its shell against Qt 6.8 ([ADR-0104](../adr/0104-qt-floor-and-prebuilt-ci-images.md)).
- Packaging installs binaries, plugin manifests, the KWin script, the Chrome extension and the Native Messaging manifest. The Arch package recipe is `packaging/arch/PKGBUILD`; every full CI run builds, installs and smoke-tests it ([§17.1](#171-continuous-integration-and-delivery)). CI also builds an apt-installable `.deb` (`packaging/debian/**`) on Ubuntu 25.04 as an additional artifact and install smoke target only; there is no public apt repository ([ADR-0091](../adr/0091-debian-package-ci-artifact.md)). Version tags publish the Arch package and the `.deb` on GitHub Releases; an AUR package follows in Phase 5.
- Licensing ([ADR-0029](../adr/0029-licensing.md)): core, shell, CLI, platform adapter and Arinn's plugins are `GPL-3.0-or-later`; `arinn-protocol`, the plugin SDK and interface XML are `MIT OR Apache-2.0` so third-party plugins may use any license; documentation is `CC-BY-SA-4.0`. Contributions require the [Contributor License Agreement](../../CLA.md). The repository contains no third-party logos; production builds must use service icons whose licenses allow it, or neutral placeholders.

Repository layout (may evolve; the separation shell / core / protocol / plugins / platform MUST stay):

```text
apps/arinn-shell/        Qt/QML shell
crates/arinnd/           daemon
crates/arinn-protocol/   shared protocol types (permissive license)
crates/arinn-plugin-sdk/ plugin SDK primitives (permissive license; transport pending)
plugins/<name>/          Arinn's own plugins
platform/kde/            KDE platform adapter (KWin script)
tools/arinnctl/          CLI
chrome-extension/        Chrome extension and native host (planned)
packaging/               distribution packaging (Arch PKGBUILD)
docs/                    specification, ADRs, architecture, plugin API, design
tests/                   contract, integration and UI tests
```

---

## 19. Acceptance criteria

The MVP is accepted when all of the following hold on the target HTPC. Verification status is tracked in the [roadmap](../../ROADMAP.md).

| ID | Criterion |
| --- | --- |
| AC-01 | **Startup.** After logging into the HTPC session Arinn starts automatically and shows Home. |
| AC-02 | **Remote navigation.** The main interface is fully controlled with arrows/D-pad, Select and Back. Every text field, in the shell and in a focused external application such as Chrome, can be filled with the on-screen keyboard and the remote alone ([§6.2](#62-keys)). |
| AC-03 | **Browser.** The user opens Chrome or an online service from Home. |
| AC-04 | **Browser tabs.** Arinn shows existing Chrome tabs and switches between them. |
| AC-05 | **Global Home.** From Chrome the user invokes Home and gets Arinn over the browser. |
| AC-06 | **Resume.** After closing Home the user returns to the same browser activity. |
| AC-07 | **Steam.** Steam launches from its own Home tile. |
| AC-08 | **ES-DE.** EmulationStation launches from its own Home tile. |
| AC-09 | **Media.** An active MPRIS media session is shown in Arinn and controlled through it. |
| AC-10 | **Plugin isolation.** A Chrome provider crash does not crash the shell or the daemon. |
| AC-11 | **Dynamic provider.** A provider can be installed and removed without provider-specific logic in `arinnd`. |
| AC-12 | **Capability abstraction.** The shell has no conditions such as `if provider == "chrome"` or `if application == "steam"` for capability business logic. |
| AC-13 | **Shared household.** The whole main UX works without profile selection or an Arinn login. |
| AC-14 | **3-metre UX.** Current focus and primary actions are unambiguous on a TV. |
| AC-15 | **Library.** A local folder and a mounted network folder are scanned; metadata or fallback is shown; entries survive an unavailable mount; a film and an episode can be started. |
| AC-16 | **Playback.** Play/pause/seek, audio and subtitle selection, resume after restart and a correct Continue in the mpv workflow. |
| AC-17 | **Downloads.** Transmission queue; pause/resume/start now/retry; error and unavailable states; completed media appears in Library exactly once and can be started. |
| AC-18 | **Home/Back input.** Home/Back follow [§6.3](#63-home-and-back) with standard keyboard and mouse events; Esc and Backspace work with the text-input exception. With the on-screen keyboard open over an external application, Back hides the panel and leaves the application focused, and Home opens Arinn Home and hides the panel. The G60S Pro uses the same input path; a physical remote check is an extra smoke test. |
| AC-19 | **Suspend and ambient.** Sleep really suspends the HTPC; wake and provider reconnect work; the shell is never shown over the lock screen. Ambient is checked separately and never triggers suspend. |

---

## 20. Architecture rules

These rules are mandatory. Architecture review checks every pull request that touches boundaries against them.

| ID | Rule |
| --- | --- |
| R-01 | The core knows capabilities, not products. |
| R-02 | Integrations are external processes. |
| R-03 | The shell never talks to third-party applications directly. |
| R-04 | Plugins never supply arbitrary UI. |
| R-05 | Platform-specific code is isolated. |
| R-06 | An external Activity is a normal state of Arinn, not an exit from it. |
| R-07 | Browser integration is MVP functionality. |
| R-08 | Steam and ES-DE are first-class entry points even before dedicated providers exist. |
| R-09 | A new integration does not change `arinnd` if existing capabilities suffice. |
| R-10 | If existing capabilities are insufficient, the Plugin API change is reviewed separately and must apply to more than one product. |

Extension criterion: a developer adds a new service by writing `arinn-plugin-foo`, declaring capabilities and installing a manifest; `arinnd` discovers the provider and Arinn starts using it — without changes to `arinnd` or `arinn-shell`. If every new integration needs core changes or product-specific QML, the architectural goal is not met.

---

## 21. Open questions

Each question needs a decision by the project owner. The recommendation is the proposed default; when a question is decided, it moves into the relevant section (with an ADR where required) and is removed from this list.

| ID | Question | Conflict | Recommendation |
| --- | --- | --- | --- |
| — | No open questions. | — | — |

---

## 22. Changes from v0.3

Version 0.7 is the specification revision for Arinn 0.2.0. It consolidates the
owner-approved requirements added since version 0.6: the shell input layer and
OSD for managed playback, exact browser/activity association and merged Continue
cards, KDE/Wayland and X11/EWMH targets (XFCE first), the global on-screen
keyboard, dedicated-session lifecycle, and recently added library content on
Home. The existing sections and accepted ADRs define these behaviours; this
release revision introduces no additional product decision. The Plugin API
remains pre-stable, and release preparation does not close roadmap phases or
replace outstanding real-desktop/TV qualification.

Owner decisions on 2026-10-09 (no version change): the on-screen keyboard is part of the MVP; its suggestion row replaces the shortcut suggestions of the address and search screen; library search is not part of the MVP (ADR-0103).

Owner decision on 2026-10-03 (no version change): the MVP is accepted on KDE Plasma 6/Wayland and on an X11/EWMH desktop, XFCE first (P-09, ADR-0080).

Owner decisions after the `v0.1.0` pre-release (2026-09-28, no version change): OQ-01 (the shell is the input layer during managed playback, ADR-0046), OQ-04 (Plasma handles media and volume keys outside the shell) and OQ-05 (New was excluded at that time) are resolved; web shortcut text entry uses a hardware keyboard in the MVP.

Version 0.6 accompanies the first `v0.1.0` pre-release. It includes the production
application API (ADR-0035), browser launch ownership (ADR-0038), platform window
integration (ADR-0039/0040), and independent session lifecycle guard (ADR-0041).
It also includes production Home and Applications binding to asynchronous daemon
models. Phase 1 completion is recorded separately in the roadmap after release verification;
this version does not declare Plugin API 1.0 stable.

Version 0.5 resolves OQ-06: provider data-directory identity is derived from the
provider ID, independently of the registry database (ADR-0034). It also includes
the Phase 1 status clarification and offline manifest check documented in the
0.4.1 working draft. No implementation gate is closed by this decision.

| Area | v0.3 | v0.4 | Source |
| --- | --- | --- | --- |
| Status and language | Russian draft, architecture review candidate | English, current and living; ADR-0001–0019 accepted | ADR-0028 |
| Capabilities | Five; DownloadProvider deferred | Six, with DownloadProvider; media and library extensions | ADR-0024, ADR-0025 |
| MVP plugins | demo, desktop, chrome, mpris | + library, mpv, transmission | ADR-0023–0025 |
| Downloads | Reserved route | Working section with Transmission | P-03, ADR-0025 |
| Media | MPRIS only | MPRIS plus local library and external mpv | P-02, ADR-0024 |
| IPC | D-Bus shell ↔ daemon; plugin transport open | Session D-Bus on both boundaries; limits, operations, generations | ADR-0020 |
| Supervision | systemd "desirable" | Transient user services; separate Chrome native host | ADR-0021 |
| Errors | Eight normalized errors | + `Cancelled` | ADR-0020 |
| Back on Home without an Activity | Undefined | Opens navigation | P-01, ADR-0023 |
| Sleep | Undefined | OS suspend; ambient separate | P-04, ADR-0023 |
| Remote and verification machine | — | Standard keyboard input; development machine for Phase 0 | P-06, P-07, ADR-0030 |
| Screens | — | One screen on the target; Home on the Activity's output | P-08, ADR-0026, ADR-0031 |
| Platform mechanism | Not chosen | KWin script adapter; last-frame Activity background | ADR-0027, ADR-0032 |
| Persistence | Formats not chosen | TOML config, SQLite state, cache budget | ADR-0022 |
| CLI | `provider restart` desirable | `provider restart` and `providers reload` required; exit codes | ADR-0020 |
| Acceptance | AC-01–AC-14 | AC-01–AC-19 | ADR-0023 |
| Licensing | — | GPL-3.0-or-later core, permissive protocol, CLA | ADR-0029 |
| CI/CD | — | Full pipeline on every change and nightly; package install tests; gated releases | ADR-0033 |
| Development phases | §57 | Moved to the [roadmap](../../ROADMAP.md) | ADR-0028 |
| Repository layout | `crates/arinn-platform` | `platform/kde` for the KWin adapter | Phase 0 |

Phase 1 adds the concrete application wire contract and live introspection checks (ADR-0035).

---

## Appendix A. Glossary

| Term | Meaning |
| --- | --- |
| Activity | What the user is doing right now (a tab, a game, playback); may differ from an application |
| Capability | A typed contract a provider implements (application, browser, media, library, action, download) |
| Plugin / provider | A plugin is an installed package with a manifest; a provider is a configured running instance of it |
| EntityRef | `(provider_id, capability, local_id)` address of an entity |
| Generation | UUID of one provider registration; invalidates everything from earlier registrations |
| Revision | Monotonic version of a provider's snapshot within a generation |
| Operation | Asynchronous command object with state, error and result |
| Home overlay | Arinn shown over a running external application |
| Return Activity | The Activity that Back or Return goes back to from Home |
| OSD | On-screen display of the player (timeline, tracks) |
| Ambient | Arinn's screensaver, separate from OS suspend |
| Ember | The brand accent colour `#FF8A3D` |

Owner request on 2026-10-29: Home includes recently added library films and series (§5.1, ADR-0120), superseding the earlier OQ-05 exclusion.
