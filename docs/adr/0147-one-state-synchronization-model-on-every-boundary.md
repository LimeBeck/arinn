# ADR-0147: One state synchronization model on every boundary

- **Status:** Accepted
- **Date:** 2026-12-02 (proposed and accepted)
- **Deciders:** project owner (accepted in the agent session on 2026-12-02); proposed by an agent at the owner's request after a state synchronization audit
- **Amends / Supersedes:** amends [ADR-0020](0020-dbus-contract-baseline.md) (implementation baseline: snapshots, operations), [ADR-0122](0122-revision-aware-provider-polling.md) (signals for backend-only changes) and [ADR-0039](0039-platform-window-contract.md) (`Activate` success means observed activation)
- **Amended by / Superseded by:** —
- **Specification:** §9.3, §9.4, §9.5, §9.8, R-01–R-10

## Context

[ADR-0006](0006-snapshots-subscriptions.md) and [ADR-0020](0020-dbus-contract-baseline.md) define snapshot + revision + subscription for provider capabilities. The plugin SDK implements that model once (`Store`, `RowStore`), and six of eight providers use it. The other boundaries have no shared implementation:

- Daemon interfaces read by the shell use five different models: provider generation/revision with `Daemon1.StateChanged`; epoch + revision + `Changed(epoch, revision)`; revision-only `Changed(revision)`; a change signal without revision (`Daemon1.Changed`, `Browse1.RecentChanged`, `Settings1.SettingsChanged`); and pull-only interfaces (`Music1`, `MusicController1`, `SystemControl1`). `Status` carries a revision field that is always 0.
- The music path is poll-only end to end. Providers never emit `StateChanged` after registration, the daemon polls them every second and never emits `Daemon1.StateChanged` for `music`, and the shell polls the daemon every one to two seconds.
- Backend state, read errors and recovery update daemon memory without any shell signal unless the catalogue revision also changes.
- Operation results are entity references without the revision at which the effect is visible, so every client guesses which later read reflects its command.
- The shell has at least eleven hand-written clients, each with its own epoch counter, stale-reply ticket, pending map, retry timer and failure policy. They disagree on whether a failed read keeps the last complete snapshot, although the [implementation baseline](../architecture/implementation-baseline.md) requires it.
- The KWin adapter publishes window inventory on a one-second timer, and window activation reports success when the request is dispatched rather than when the window is focused.

The audit with code references, the failure scenarios and the migration plan are in [State synchronization](../architecture/state-synchronization.md). Recurring fixes for stale, racing or forgotten state are a direct cost of these gaps.

## Decision

Arinn uses one state synchronization model on every process boundary: provider → daemon, platform adapter → daemon, and daemon → shell/CLI.

1. **Published state.** Every piece of state that a client displays or reacts to over time is a published state: a complete snapshot identified by a scope, an epoch or generation, and a revision. Reads return that triple atomically with the content. A change signal carries the same epoch or generation and revision, and is emitted after the internal commit. Demand-only lookups (resolve, folder listing, one-off queries) are exempt.
2. **What counts as a change.** Any change to a field visible through the read bumps the revision, including backend state, feature flags, runtime state, last error and recovery. Equal snapshots do not bump. Continuous progress (playback position) is published as an anchor (position, timestamp, rate) so it does not bump the revision on every tick.
3. **Signals are the primary path; polling is recovery.** Every producer of published state emits change signals; music is not an exception. A consumer installs the signal match before the first read, coalesces signals, drops stale replies, and polls only as a fallback for lost signals at the existing one-second interval or slower. Failed reads retry with bounded backoff.
4. **Failures never erase state.** A failed, partial or timed-out read never replaces the last complete snapshot. The consumer keeps it, marks it stale and exposes the error. Only a new epoch or generation, provider loss, or an explicitly empty complete snapshot clears it. Producers apply the same rule to their own external sources: a failed scan or read keeps the last good data and reports degraded or unavailable backend state.
5. **Commands report visibility.** A successful operation that changes published state reports the scope, generation and revision at or after which its effect is visible, or explicitly reports that no visible effect is known. Clients reconcile by waiting for that revision, not by timed re-reads. After a timeout the outcome stays unknown until a snapshot reconciles it, as before.
6. **One implementation per side.** Providers use the SDK store. The daemon uses one published-state helper for its own interfaces and one provider watcher for all capabilities, music included. The shell uses one synchronization client and one command tracker. New interfaces and catalogues use these; hand-written equivalents need a recorded reason.
7. **Platform state follows the same rules.** Adapters publish window inventory on compositor events, coalesced, with the timer as recovery. Window activation succeeds when the target is observed active, and otherwise fails with `Timeout`.
8. **Wire changes are additive.** Changes needed by this model follow §9.8 and the contract-change process: new methods, signals or optional fields, never changed signatures of stable interfaces. Pre-stable interfaces such as the native music protocol may change in their own contract task. Each change is a separate `contract-change` pull request.

## Consequences

- Every boundary can be tested with the same fault scenarios: signal before reply, reordered signals, restart in the middle of a read, failed read, provider loss, epoch change.
- Shell catalogues lose most of their hand-written synchronization code and their individual retry and failure policies.
- Music stops being polled twice in a row; changes reach the UI on the signal path.
- The daemon emits more signals (backend state, errors and recovery), so consumers must coalesce. Paging-lease budgets from [ADR-0122](0122-revision-aware-provider-polling.md) still apply.
- Several contract tasks are needed (music signals, operation visibility, revisions for daemon-owned interfaces). They run one at a time and must be sequenced with other contract work, including the open music task [#707](https://github.com/LimeBeck/arinn/issues/707).
- Activation confirmation and event-driven inventory change platform behaviour and need operator tests on a real desktop, which require owner permission.
- The specification §9.3–§9.5 and the [implementation baseline](../architecture/implementation-baseline.md) state these rules; existing code reaches them through the migration plan in [State synchronization](../architecture/state-synchronization.md).

## Alternatives considered

- **Fix each defect where it is found.** Keeps the current cost: each new catalogue or capability repeats the same decisions, and the audit shows they drift.
- **Push values with D-Bus `PropertiesChanged`.** Gives notification without snapshot atomicity across fields, revisions or paging, and would be a second model next to the existing one.
- **Event or delta protocol.** Rejected by ADR-0006; replay and reconnect stay harder than full snapshots.
- **Move shell state handling into a Rust core first (for example CXX-Qt).** Possible later, and compatible with this model, but changing the language does not remove the missing signals, revisions and failure policy on the wire.

## Verification

- SDK and daemon private-bus tests for every published state: signal after commit, monotonic revision, backend-only change signalled, failed read keeps the snapshot, restart in the middle of a read.
- Music: a provider change reaches `Daemon1.StateChanged` without waiting for the poll interval; the shell has no music polling timer except recovery.
- Operation visibility: a command's reported revision is observed in the following snapshot.
- Shell: Qt tests for the synchronization client state machine with the same fault scenarios; each migrated catalogue keeps its existing regression tests.
- Platform: adapter tests for event-driven inventory; operator tests for activation confirmation, only with owner permission.
- Accepting this ADR does not mean any of these checks pass; progress is tracked in the state synchronization document.
