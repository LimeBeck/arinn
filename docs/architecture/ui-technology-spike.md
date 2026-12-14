# Shell UI technology spike: plan

Status: planning, with the stage A desk check done on 2026-12-01. Prepared at
the owner's request on 2026-12-01 against `master` `4489a83`. No candidate has
been built, run or measured. Replacing Qt/QML in `arinn-shell` would amend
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
| F | **Flutter** (Dart) with a Rust bridge for D-Bus | QML and C++ | built-in focus traversal designed for TV; deterministic widget and golden tests; overlaps the [Android TV plan](android-tv-plan.md) | third language; the Linux embedder is GTK-based; Wayland/X11 behaviour on the HTPC |
| K | **Compose Multiplatform** (Kotlin) on desktop, with Compose for TV on Android; a Rust bridge for D-Bus | QML and C++ | Google's TV toolkit on Android; one UI language for Linux and Android TV | Compose Desktop runs on AWT and the JVM: Wayland support, memory, start time |
| S | **Slint** (Rust) | QML and C++ | one language with the daemon; declarative like QML; no Qt ABI floor | no spatial navigation out of the box; limited effects for the light field; smaller ecosystem |

A web UI (TypeScript in Tauri, Electron or CEF) was listed in the first draft
and rejected by the owner on 2026-12-01; it is not evaluated. Compose
Multiplatform was added by the owner on the same day. Uno Platform, Avalonia
and Godot were added on 2026-12-02 after a wider search; see
[additional candidates](#additional-candidates-2026-12-02). On the same day the
owner added [Nucleus](#kn-compose-multiplatform-on-nucleus) as a variant of K.

GTK4, iced and egui are not planned candidates: GTK4 targets desktop patterns
that conflict with the custom TV design, and iced and egui lack mature
animation and text input. Godot was first excluded for input methods and
system integration and was reconsidered in the wider search.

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

The owner accepted these thresholds on 2026-12-01 and set the memory ceiling.

| Criterion | Measurement | Proposed threshold |
| --- | --- | --- |
| Input to focus | the [performance harness](performance-harness.md) method, ported per candidate; warm Home | p95 ≤ 50 ms (spec §6.5) |
| Frame time | frame presentation intervals during focus movement with the light field animating | p95 ≤ 16.7 ms at 60 Hz (spec §6.5) |
| Cold start | process start to `Shell1.connected` answering | recorded; no budget in the specification |
| Memory and CPU | RSS and CPU idle and after 10 minutes of the robustness script | RSS ≤ 500 MB after 10 minutes; CPU recorded |
| Focus correctness | the robustness script | zero focus losses |
| Test determinism | the slice's automated tests, 50 consecutive headless runs in the CI image | zero failures; median run time recorded |
| Visual fidelity | slice states at 1080p and 4K against the Hearth light screenshots; owner review | owner acceptance |
| Integration | every starred obligation, on KDE Plasma 6/Wayland and XFCE/X11 | all demonstrated |
| Delivery speed | the same agent and model implement one extra screen (Downloads list from fixtures) from a fixed brief, after the slice exists; record wall time, iterations, review findings and lines | at most half the baseline time |
| Migration cost | components to rewrite and whether shell and candidate can coexist during migration | reported, not scored |
| Packaging | install footprint, runtime dependencies, version-floor behaviour on Arch and Debian | reported |
| Licensing | the licence of every runtime dependency against `GPL-3.0-or-later` | owner decision per candidate after stage A |
| Android TV fit | how much of the slice runs unchanged in an Android TV build, and what the Android host needs ([#198](https://github.com/LimeBeck/arinn/issues/198)) | weighted: the owner decided on 2026-12-01 that Android TV fit counts in the decision |

The owner runs the target-device measurements on the HTPC himself, from
written instructions prepared at stage C (decided 2026-12-01). Agents do not
run them. Offscreen numbers validate a port of the harness; they never qualify
performance.

## Stages

| Stage | Work | Exit |
| --- | --- | --- |
| A: desk check | For each candidate, check every obligation for a known blocker: Wayland and X11 support, window app id, memfd image import, cursor hiding, input methods, GPU path on the HTPC's driver, licences, CI image impact. No code. | A table of blockers and unknowns per candidate. The owner selects at most two alternatives for stage B; QR may be one of them |
| B: slice | Build the slice for each selected candidate and port the measurement and robustness scripts. Run them offscreen in the CI image. Measure the baseline Q with the same scripts. | Reproducible build steps, test results, the delivery-speed task, offscreen numbers |
| C: target | Agents prepare step-by-step measurement instructions and packaged builds; the owner measures Q and each candidate on the HTPC at 4K60 on KDE Plasma 6/Wayland and on XFCE/X11 and reviews the visuals | Target report with raw samples and environment |
| D: decision | Consolidate results and a migration outline | Either a Proposed ADR that amends ADR-0002 and ADR-0019 with a migration plan, or a Proposed ADR that records keeping Qt (optionally adopting QR); the owner decides |

## Stage A results (2026-12-01)

Desk check only: public documentation, release notes and issue trackers read
on 2026-12-01. Nothing was built or run. "To confirm" marks a claim stage B
must demonstrate before relying on it.

| Obligation or factor | QR: Qt/QML + CXX-Qt | F: Flutter | K: Compose Multiplatform | S: Slint |
| --- | --- | --- | --- | --- |
| KDE Plasma 6/Wayland | Native, as today | Native through the GTK embedder. Frame cadence comes from a fixed 60 Hz timer, not `wl_surface.frame`; no presentation feedback; open resize and lock-up bugs ([flutter#191245](https://github.com/flutter/flutter/issues/191245)) | Stock runtime runs through XWayland: the JetBrains Runtime Wayland toolkit cannot host Skiko's surface ([SKIKO-1147](https://youtrack.jetbrains.com/issue/SKIKO-1147)); the known workaround renders in software | Native through winit |
| XFCE/X11 | Native | GTK X11 path, with its own VSync handling | Native AWT X11 | Native through winit |
| Window identity `org.arinn.Shell` | As today | GTK application id and program class; to confirm | Under X11 and XWayland, KWin sees `WM_CLASS`; AWT sets it from the main class unless overridden, so an override is needed; to confirm | `slint::set_xdg_app_id` sets the Wayland app id and X11 class ([docs](https://docs.slint.dev/latest/docs/rust/slint/fn.set_xdg_app_id)) |
| D-Bus and `arinn-protocol` | Rust objects with `zbus` and `arinn-protocol` exposed to QML | Rust through a Dart–Rust bridge | Rust through generated Kotlin bindings (for example UniFFI), or a JVM D-Bus library | Rust directly |
| memfd Activity frame | Rust reads the descriptor; QML image provider (bound since CXX-Qt 0.9) | Rust reads; pixel-buffer texture or in-memory image | Rust reads; Skia image | Rust reads; `SharedPixelBuffer` image |
| D-pad directional focus | Hand-written, as today (ADR-0076) | Arrow keys bound to `DirectionalFocusIntent` by default; custom `FocusTraversalPolicy` per group ([docs](https://api.flutter.dev/flutter/widgets/DirectionalFocusIntent-class.html)) | Two-dimensional traversal through `focusProperties` and `moveFocus` ([docs](https://developer.android.com/develop/ui/compose/touch-input/focus/focus-traversal)); Compose Multiplatform desktop documents Tab only, so arrow keys need binding; to confirm | Tab traversal only; directional navigation must be written |
| Light field and effects | As today | Fragment shaders and image filters | Skia runtime shaders and blur | Blur since 1.19 (November 2026); custom shaders to check |
| Cursor hiding in D-pad mode | As today | Pointer cursor `none` | Blank AWT cursor or pointer icon | `mouse-cursor: none` |
| RSS ≤ 500 MB | Baseline to measure | Dart AOT; small idle footprint reported by third-party benchmarks; to measure | Main risk: JVM Compose apps are reported at 220–250 MB for an empty window and above 600 MB for large apps; GraalVM native image does not support the JetBrains Runtime | Small native footprint; to measure |
| Android TV fit (weighted) | Medium: Qt for Android exists; CXX-Qt does not test Android, but CMake builds are reported ([cxx-qt#1251](https://github.com/KDAB/cxx-qt/issues/1251)) | High: Android is a primary Flutter target; the same Dart UI runs | High: Compose for TV (`androidx.tv:tv-material` 1.1.0, stable since May 2026) is Google's TV toolkit; its TV components are Android-only, so shared code stops at Compose foundation | Medium: Android through `NativeActivity`, API 26+; directional focus still custom |
| Licences of main runtime parts (owner decision) | Qt: LGPL-3.0 or GPL; CXX-Qt: MIT OR Apache-2.0 | Flutter, Dart: BSD-3-Clause; GTK: LGPL | Kotlin, Compose: Apache-2.0; Skia: BSD-3-Clause; JetBrains Runtime: GPL-2.0 with Classpath Exception | Slint: GPL-3.0-only, royalty-free or commercial; the GPL option makes the shell binary GPL-3.0-only |
| Maturity | CXX-Qt 0.10 (August 2026); its README still calls the API changing; build API stable since 0.8 | Linux embedder maintained by Canonical, lead desktop maintainer since 2026 | Desktop is stable from JetBrains; Linux Wayland is the gap | 1.19.1 (November 2026), stable 1.x |
| CI image and toolchain | Shell build gains Cargo; Rust already in the image | Flutter SDK in the image | JDK or JetBrains Runtime and Gradle | Rust only |
| Languages after migration | QML, Rust, minimal C++ glue | Dart, Rust | Kotlin, Rust | Slint, Rust |
| Work kept | All QML and QML tests | None of the UI | None of the UI | None of the UI |

**Blockers found:** none rules a candidate out on paper.

### Additional candidates (2026-12-02)

At the owner's request, more options were searched on 2026-12-02 with the same
rules: no web UI, native on KDE Plasma 6/Wayland and XFCE/X11, a path to
Android TV, and D-pad navigation.

| Obligation or factor | U: Uno Platform (C#, WinUI XAML) | A: Avalonia (C#, XAML) | G: Godot 4 (GDScript or Rust through gdext) |
| --- | --- | --- | --- |
| KDE Plasma 6/Wayland | A native Wayland host (`UseWayland()`, EGL, `text-input-v3`) is documented only on the staging docs of [uno#25503](https://unodocsprstaging.z13.web.core.windows.net/pr-25503/docs/articles/features/using-wayland.html); the [released docs](https://platform.uno/docs/articles/features/using-skia-desktop.html) still list X11, so release status is unconfirmed; otherwise XWayland | Native Wayland backend since 12.1 (July 2026), experimental and opt-in; X11 by default ([docs](https://docs.avaloniaui.net/docs/platform-specific-guides/linux)) | Native Wayland display server; sub-windows since 4.5 |
| XFCE/X11 | Native X11 host | Native, default | Native |
| Window identity `org.arinn.Shell` | Package name as Wayland app id and `WM_CLASS` | To confirm | To confirm |
| D-Bus and `arinn-protocol` | .NET D-Bus library, or Rust through generated C# bindings | Same as U | Rust directly through gdext |
| D-pad directional focus | WinUI XY focus (`XYFocusKeyboardNavigation`), the Xbox TV model | `XYFocus` with Remote, Gamepad and Keyboard modes, strategies and explicit targets; "focus engagement" not implemented ([docs](https://docs.avaloniaui.net/docs/input-interaction/focus)) | Built-in: focus neighbours per control, otherwise the closest control in that direction ([docs](https://docs.godotengine.org/en/4.5/tutorials/ui/gui_navigation.html)) |
| Light field and effects | Skia, Vulkan by default on Linux since 7.0 (November 2026) | Skia; effects to check | Shaders are native to the engine |
| RSS ≤ 500 MB | .NET runtime; to measure | .NET runtime; to measure | Small engine runtime; to measure; continuous redraw must use low-processor mode |
| Android TV fit (weighted) | High: `AndroidTV` feature since 6.7 (September 2026) adds the leanback manifest, banner and focus overrides ([docs](https://platform.uno/docs/articles/features/android-tv.html)) | Medium: Android head with D-pad keys mapped since 11.1; the leanback manifest is written by hand | Medium: Android export; Godot's IME API is not available there, but the shell draws its own keyboard |
| Licence (owner decision) | Uno: Apache-2.0; .NET: MIT | MIT | MIT |
| Main risk | Wayland release status; C# is a new language for the project | Wayland backend is experimental | A game engine as an application shell: UI test tooling, accessibility, idle power |

Considered and not added, from general knowledge rather than a full desk
check: Plasma Bigscreen is KDE's own TV shell (now in the Plasma release
cycle), but it is Qt/QML and Kirigami, so it is a reference for TV patterns on
KWin, not an alternative technology; iced and GPUI have no Android target;
Makepad has a very small ecosystem; JavaFX and LVGL do not fit the Hearth light
design at 4K.

### KN: Compose Multiplatform on Nucleus

[Nucleus](https://github.com/NucleusFramework/Nucleus) (MIT, Kotlin, release
line 2.5) is not a separate UI technology: it runs the same Compose
Multiplatform UI as K, but replaces the AWT window layer of Compose Desktop
with a fork of the Rust `tao` crate (GTK 3 on Linux) and adds packaging,
including a GraalVM native image. It was added by the owner on 2026-12-02 and
checked from its repository on the same day. It targets the two main risks of
K:

| Obligation or factor | KN compared with K |
| --- | --- |
| KDE Plasma 6/Wayland | Native Wayland with EGL instead of XWayland. Presentation waits for the compositor's `wl_surface.frame` callback with a 200 ms timeout instead of `eglSwapInterval(1)` ([internals](https://github.com/NucleusFramework/Nucleus/blob/nucleus-3.0/docs/internals/tao-linux-frame-timing.md)) |
| XFCE/X11 | Native through GTK 3 |
| Window identity `org.arinn.Shell` | On Wayland the `xdg_toplevel` app id is the `.desktop` entry id on the JVM and the binary name in a native image ([source](https://github.com/NucleusFramework/Nucleus/blob/nucleus-3.0/window-runtime/src/main/kotlin/dev/nucleusframework/window/tao/TaoWaylandAppId.kt)); `WM_CLASS` on X11 to confirm |
| D-Bus and `arinn-protocol` | As K |
| D-pad directional focus | As K: Compose two-dimensional focus; arrow-key delivery through the Tao key map to confirm |
| RSS ≤ 500 MB | Native image without AWT or the JetBrains Runtime; the project reports about 30 MB for a "Hello World" window on Windows 11; Linux and the slice to measure |
| Android TV fit (weighted) | As K: Nucleus is desktop-only, and the Android side is plain Compose with Compose for TV |
| Licences (owner decision) | Nucleus: MIT; `tao`: Apache-2.0 OR MIT; GTK 3: LGPL-2.1-or-later; GraalVM Community Edition: GPL-2.0 with Classpath Exception; plus the K licences without the JetBrains Runtime |
| Main risk | Young project (repository created February 2026) with one copyright holder; fast-moving API (2.6 removes the AWT backends, the default branch is 3.0); pinned to one Compose version (1.12.0 for 2.5) |

If K is selected for stage B, its slice should be built on Nucleus, with stock
Compose Desktop on the JVM kept only as the comparison for memory and Wayland.

**Main risks to test first in stage B:**

- QR: none new; Qt's focus and offscreen-test issues remain by design.
- F: frame pacing on Linux against the 16.7 ms p95 budget; measure the light
  field animation first.
- K: XWayland on KDE Plasma 6 (scaling, activation and the GPU path through
  AWT) and the 500 MB ceiling on the JVM; measure both first. With Nucleus
  (KN), measure native Wayland frame pacing and the native image's memory
  instead, and check the project's API churn.
- S: writing directional focus and the light field without custom shaders.

### Proposed decision rule

Switch the shell technology only if one candidate:

1. meets both spec §6.5 budgets on the HTPC;
2. passes the robustness script and 50 test runs without a failure;
3. demonstrates every starred obligation on both MVP platforms;
4. takes at most half the baseline time in the delivery-speed task;
5. stays within 500 MB RSS; and
6. has a migration cost the owner accepts, weighed together with its Android TV
   fit.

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
- No operator test on a real desktop, TV or HTPC by an agent; stage C
  measurements are run by the owner.
- Every result records the commit, toolchain and library versions, renderer and
  GPU, platform and session type. A case that was not run is marked *not run*
  with the reason.
- After stage D, spike code is removed from `master` or kept on an archived
  branch; the decision record links the evidence.

## Owner decisions

Recorded on 2026-12-01:

- Candidates are selected for stage B only after stage A.
- The web UI candidate is rejected; Compose Multiplatform is added.
- The measurement thresholds are accepted; the memory ceiling is 500 MB RSS
  after 10 minutes of navigation.
- Android TV fit carries weight in the decision.
- Licences are decided per candidate after stage A.
- The owner runs the stage C measurements on the HTPC himself from prepared
  instructions.

## Open decisions for the owner

- Select at most two candidates for stage B from QR, F, K (on Nucleus or on
  stock Compose Desktop), S, U, A and G.
- Accept or refuse the licences of the selected candidates.
