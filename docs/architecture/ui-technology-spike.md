# Shell UI technology spike: plan

Status: planning only. Prepared at the owner's request on 2026-12-01 against
`master` `4489a83`. No candidate has been built, run or measured for this
document. Replacing Qt/QML in `arinn-shell` would amend
[ADR-0002](../adr/0002-component-boundaries.md) and
[ADR-0019](../adr/0019-design-handoff-contract.md); that is an owner decision
([ADR-0037](../adr/0037-agent-autonomy-and-owner-gated-decisions.md)). This plan
selects no technology, reserves no ADR number and changes no requirement. The
[specification](../specifications/arinn-specification.md) stays the source of
behaviour; the criteria below qualify an experiment, not the product.

## Why a spike

The question is whether another UI technology would deliver shell features
faster and more reliably than Qt 6/QML with a C++ QtDBus layer. A rewrite is
large, so the answer should come from a bounded, measured comparison rather
than from opinion.

### Current shell, for scale

Counted at `4489a83`:

| Part | Lines |
| --- | ---: |
| Production QML (`apps/arinn-shell/**/*.qml`) | 27,424 |
| Production C++ (`*.cpp`, `*.h` without `*_test.cpp`) | 20,155 |
| C++ shell tests (`*_test.cpp`) | 21,255 |
| QML tests (`tests/ui/tst_*.qml`) | 17,077 |

The C++ layer declares 432 `Q_PROPERTY`/`Q_INVOKABLE` members and mentions
QDBus about 1,300 times. Its types mirror `crates/arinn-protocol`, and each
catalog repeats connection and operation lifecycle code
([throughput proposals](development-throughput-proposals.md)).

### Pain points that are specific to Qt

- **TV focus.** Qt Quick has no spatial navigation; focus moves imperatively.
  [ADR-0076](../adr/0076-shell-focus-ownership.md) records 108
  `forceActiveFocus()` calls and focus falling to the window root;
  [ADR-0095](../adr/0095-shell-input-mode-ownership.md) adds a shared input
  mode. Related open defects: [#717](https://github.com/LimeBeck/arinn/issues/717),
  [#876](https://github.com/LimeBeck/arinn/issues/876),
  [#888](https://github.com/LimeBeck/arinn/issues/888).
- **Offscreen test reliability.** A QtTest QFATAL aborts the rest of a suite
  ([#733](https://github.com/LimeBeck/arinn/issues/733)); other intermittent
  failures: [#856](https://github.com/LimeBeck/arinn/issues/856),
  [#317](https://github.com/LimeBeck/arinn/issues/317). Results differ between
  Qt 6.8 and 6.10 ([#888](https://github.com/LimeBeck/arinn/issues/888)).
- **Binary compatibility.** A shell built against a newer Qt does not start on
  an older one, which required a Qt SDK in the CI image and symbol checks
  ([ADR-0104](../adr/0104-qt-floor-and-prebuilt-ci-images.md)).
- **Two languages for one client.** Every daemon type crosses Rust, D-Bus, C++
  and QML.

### Pain points that are not specific to Qt

- Large screen files (`SettingsView.qml` 2,752 lines, `MusicView.qml` 2,316,
  `Main.qml` 2,013 and the most frequently changed shell file) and screens that
  stay loaded while hidden are shell architecture choices.
- Any TV interface needs a focus model; a new stack moves that work, it does
  not remove it.
- The halt of `master` at `4489a83` coincides with
  [#911](https://github.com/LimeBeck/arinn/issues/911): the nightly fails
  `cargo-deny` on a Rust advisory, which under
  [ADR-0121](../adr/0121-red-master-and-nightly-alerts.md) blocks code merges.
  It is unrelated to Qt and should be fixed independently of this spike.

## Fixed boundary

The spike replaces only the presentation process. These stay unchanged and are
not edited by spike work:

- `arinnd`, `crates/arinn-protocol`, providers, `arinnctl`;
- platform adapters, including the KWin script, the X11/EWMH adapter and the
  KDE input method (`platform/kde/input-method`);
- all D-Bus contracts in [`docs/plugin-api/`](../plugin-api/README.md). A
  candidate is a client of the existing interfaces; a need for a contract change
  is recorded as a finding, never implemented in the spike;
- architecture rules R-01–R-10: no product names in routing or presentation
  logic, no direct calls to third-party applications, no plugin-supplied UI.

### Obligations of any shell

A candidate must be able to meet every obligation the current shell meets.
Stage A checks feasibility on paper; stage B demonstrates the starred ones.

| Obligation | Source |
| --- | --- |
| * Own `org.arinn.Shell1` on the session bus, export `/org/arinn/Shell1` with the `connected` readiness property, and exit with status 2 when the name is already owned | [plugin runtime](plugin-runtime.md), [ADR-0111](../adr/0111-power-key.md) |
| * Talk to `org.arinn.Daemon1` and its capability interfaces asynchronously, never blocking a frame | spec §8, G-0.1 |
| * Present a window whose Wayland app id / X11 class is `org.arinn.Shell`, so the KWin script and the X11 adapter recognize it | `platform/kde/phase0.js`, [X11/EWMH](x11-ewmh.md) |
| * Read an Activity background through `Background1.ReadFrame` (a sealed memfd descriptor) and display it without copying on the UI thread | [Activity background](activity-background.md) |
| * Logical 1920×1080 canvas with uniform scale, Onest and Playfair Display, Material Symbols Rounded, Hearth light focus and light field | spec §15, [ADR-0136](../adr/0136-hearth-light-visual-direction.md) |
| * D-pad and pointer modes, focus scopes `dialog > power > sheet > nav > screen`, per-screen focus memory, hidden screens never take focus, cursor hidden after keys | spec §6.1, ADR-0076, ADR-0095 |
| * Shell-drawn on-screen keyboard for its own text fields | [ADR-0103](../adr/0103-on-screen-keyboard.md) |
| * Live interface language switch with local translation overlays | [ADR-0144](../adr/0144-live-interface-language-and-local-overlays.md) |
| Run on KDE Plasma 6/Wayland and on X11/EWMH (XFCE) | [ADR-0080](../adr/0080-mvp-platforms.md) |
| Session guard object `/org/arinn/Session1` and shell lifecycle | [session lifecycle](session-lifecycle.md) |
| Opt-in Sentry diagnostics without user content | [ADR-0082](../adr/0082-opt-in-sentry.md), spec §13 |
| Interface sounds | spec §5.6 |
| Arch and Debian packaging with a declared dependency floor | spec §18 |

## Candidates

| Id | Candidate | What it replaces | Main expected benefit | Main risk to check |
| --- | --- | --- | --- | --- |
| Q | **Baseline:** current Qt shell | nothing | known behaviour | measured with the same scenario for comparison |
| QR | **Qt/QML with CXX-Qt:** QML kept, C++ models rewritten in Rust using `arinn-protocol` and `zbus` | the C++ layer only | one language with the daemon; shared types; migration one catalog at a time | CXX-Qt is pre-1.0; Qt focus and test issues remain |
| W | **Web UI:** TypeScript in a native host. Host variants: Tauri (WebKitGTK, Rust side) and Electron or CEF (Chromium) | QML and C++ | largest ecosystem; existing spatial navigation libraries; Playwright tests; the design prototypes are already HTML | WebKitGTK GPU performance at 4K; Chromium memory; native glue for memfd frames and cursor; [ADR-0019](../adr/0019-design-handoff-contract.md) rejected shipping the HTML prototype |
| F | **Flutter** (Dart) with a Rust bridge for D-Bus | QML and C++ | built-in focus traversal designed for TV; deterministic widget and golden tests; overlaps the [Android TV plan](android-tv-plan.md) | third language; the Linux embedder is GTK-based; Wayland/X11 behaviour on the HTPC |
| S | **Slint** (Rust) | QML and C++ | one language with the daemon; declarative like QML; no Qt ABI floor | no spatial navigation out of the box; limited effects for the light field; smaller ecosystem |

GTK4, iced, egui and Godot are not planned candidates: GTK4 targets desktop
patterns that conflict with the custom TV design, iced and egui lack mature
animation and text input, and Godot fits poorly with input methods and system
integration. The owner may add a candidate before stage A.

The Web candidate has a head start because the Hearth light, music and library
prototypes in `docs/design/prototypes/` are HTML. Reusing their CSS or layout is
allowed and is recorded as a separate line in the results, so the comparison
shows both the head start and the cost without it. Prototype JavaScript state
never becomes a shell backend (spec §15).

## Vertical slice

Every candidate implements the same slice, from the same written brief, with
neutral synthetic fixtures. Screens outside the slice are not built.

1. **Home** with Continue, Applications and New rows from production data:
   `org.arinn.Daemon1` with the demo provider on a private bus. Loading, empty,
   error and daemon-unavailable states.
2. **Navigation menu and one nested screen:** Library grid → detail → Back,
   with focus memory and restoration of the opener card.
3. **A confirmation dialog** over the navigation menu, for focus trapping and
   return.
4. **Input mode:** D-pad and pointer, the 2 s key cooldown and the hidden
   cursor (ADR-0095).
5. **Hearth light visuals:** rim-light focus, the light field keyed to artwork
   hue with a 900 ms crossfade, both fonts, uniform scale at 1080p and 4K.
6. **Activity background:** a frame read through `Background1.ReadFrame` from a
   fixture producer on the private bus.
7. **A text field with the shell-drawn on-screen keyboard** (the KB-1 scope of
   [ui-keyboard](ui-keyboard.md)).
8. **Live language switch** between English and Russian.
9. **Shell identity:** owning `org.arinn.Shell1` and the `org.arinn.Shell`
   window identity.

Out of scope: music, settings, player, downloads, quick menu, power menu,
production packaging, Android builds.

### Robustness script

The same scripted scenario runs against every candidate:

- 500 D-pad steps across Home, the menu, Library and the dialog;
- a data refresh in the hidden Library while Home is shown (the #254 case);
- removal of the focused card by a provider update;
- daemon restart during navigation and an outstanding 3 s D-Bus read;
- a pointer resting under scrolling content after a key press.

Pass condition: focus never reaches the window root or a hidden item, every
step lands on the expected item, and no step takes longer than the budget below.

## Measurements and proposed thresholds

The thresholds are proposals for the owner to confirm or change before stage B.

| Criterion | Measurement | Proposed threshold |
| --- | --- | --- |
| Input to focus | the [performance harness](performance-harness.md) method, ported per candidate; warm Home | p95 ≤ 50 ms (spec §6.5) |
| Frame time | frame presentation intervals during focus movement with the light field animating | p95 ≤ 16.7 ms at 60 Hz (spec §6.5) |
| Cold start | process start to `Shell1.connected` answering | recorded; no budget in the specification |
| Memory and CPU | RSS and CPU idle and after 10 minutes of the robustness script | recorded; the owner sets an acceptable ceiling |
| Focus correctness | the robustness script | zero focus losses |
| Test determinism | the slice's automated tests, 50 consecutive headless runs in the CI image | zero failures; median run time recorded |
| Visual fidelity | slice states at 1080p and 4K against the Hearth light screenshots; owner review | owner acceptance |
| Integration | every starred obligation, on KDE Plasma 6/Wayland and XFCE/X11 | all demonstrated |
| Delivery speed | the same agent and model implement one extra screen (Downloads list from fixtures) from a fixed brief, after the slice exists; record wall time, iterations, review findings and lines | clearly faster than the baseline; proposed: at most half the baseline time |
| Migration cost | components to rewrite and whether shell and candidate can coexist during migration | reported, not scored |
| Packaging | install footprint, runtime dependencies, version-floor behaviour on Arch and Debian | reported |
| Licensing | the licence of every runtime dependency against `GPL-3.0-or-later` | owner decision |
| Android TV fit | informational for [#198](https://github.com/LimeBeck/arinn/issues/198) | weighted only if the owner says so |

Target-device measurements run on the owner's HTPC only with explicit owner
permission. Offscreen numbers validate a port of the harness; they never
qualify performance.

## Stages

| Stage | Work | Exit |
| --- | --- | --- |
| A: desk check | For each candidate, check every obligation for a known blocker: Wayland and X11 support, window app id, memfd image import, cursor hiding, input methods, GPU path on the HTPC's driver, licences, CI image impact. No code. | A table of blockers and unknowns per candidate. The owner selects at most two alternatives for stage B; QR may be one of them |
| B: slice | Build the slice for each selected candidate and port the measurement and robustness scripts. Run them offscreen in the CI image. Measure the baseline Q with the same scripts. | Reproducible build steps, test results, the delivery-speed task, offscreen numbers |
| C: target | With owner permission, measure Q and each candidate on the HTPC at 4K60 on KDE Plasma 6/Wayland and on XFCE/X11; owner visual review | Target report with raw samples and environment |
| D: decision | Consolidate results and a migration outline | Either a Proposed ADR that amends ADR-0002 and ADR-0019 with a migration plan, or a Proposed ADR that records keeping Qt (optionally adopting QR); the owner decides |

### Proposed decision rule

Switch the shell technology only if one candidate:

1. meets both spec §6.5 budgets on the HTPC;
2. passes the robustness script and 50 test runs without a failure;
3. demonstrates every starred obligation on both MVP platforms;
4. clearly beats the baseline in the delivery-speed task; and
5. has a migration cost the owner accepts.

Otherwise keep Qt/QML. If QR passed its slice, propose migrating the C++
catalogs to Rust one at a time.

## Rules for spike work

- One issue and one branch per candidate, created from the Agent task template
  after an overlap check; zone `spikes/ui-<candidate>/` and its own evidence
  file. Spike code is not part of the CMake or Cargo workspace build, is not
  packaged and is not added to required CI.
- No edits to production code, contracts, `docs/plugin-api/`, packaging or CI
  workflows. A spike that cannot proceed without such a change stops and
  records the finding.
- Private buses, synthetic data and neutral fixtures only. No real URLs, titles,
  tokens or personal paths in code, logs or evidence (spec §13).
- No operator test on a real desktop, TV or HTPC without explicit owner
  permission.
- Every result records the commit, toolchain and library versions, renderer and
  GPU, platform and session type. A case that was not run is marked *not run*
  with the reason.
- After stage D, spike code is removed from `master` or kept on an archived
  branch; the decision record links the evidence.

## Decisions for the owner

- Confirm or change the candidate list, then select the stage B candidates.
- Confirm or change the proposed thresholds, including memory and CPU ceilings.
- Decide whether Android TV fit carries weight.
- Decide licence acceptability of each candidate's runtime dependencies.
- Grant or refuse permission for the stage C measurements on the HTPC.
