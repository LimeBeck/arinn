# ADR-0149: Separate a resume position from evidence of playback

- **Status:** Accepted
- **Date:** 2026-12-13
- **Deciders:** Delegated technical choice under [ADR-0037](0037-agent-autonomy-and-owner-gated-decisions.md), task #955
- **Amends / Supersedes:** Extends [ADR-0054](0054-media-and-library-wire-contract.md) and [ADR-0061](0061-playback-progress-forwarding.md)
- **Amended by / Superseded by:** —
- **Specification:** [§7.4](../specifications/arinn-specification.md#74-local-library-and-mpv), §9.7–9.8, [§11](../specifications/arinn-specification.md#11-state-ownership-and-persistence), AC-16

## Context

On a 300 s film, both playback and a paused seek can move the position from
205 s to 215 s. The two `SetProgress` calls carry the same arguments in either
case. The daemon sees the session state and timing. The library owns completion
and the saved position. A seek into the final 90 s must preserve both the
target and the previous completion flag.

## Decision

A provider implementing `LibraryResume1` may also export
[`org.arinn.LibraryResumePosition1`](../plugin-api/library-resume-position1.xml)
on the provider object and advertise `LibraryResumePosition1` in `Features`.
The daemon can forward a seek or a sample with no evidence of playback via
`SetPosition(generation, content_id, position_us, duration_us)`. This method
uses the caller, generation, availability, item and time checks of
`SetProgress`. It updates the resume position without changing completion.
The existing resume revision, pages and signal cover the update.

Playback and player-confirmed EOF continue to use `SetProgress`. A daemon
without this extension or a provider advertising only `LibraryResume1`
continues using the original interface. A failed `SetPosition` must never
be retried as playback.

## Consequences

The SDK registers both interfaces against one handler. The provider keeps a
single resume store. Shell methods, snapshot signatures and existing handlers
stay compatible. Distinguishing the samples requires support on both sides.

## Alternatives considered

Changing the signature of `SetProgress` breaks existing implementations.
Reducing the step threshold still confuses shorter seeks with playback.
Dropping paused samples loses the user's chosen position on relaunch.

## Verification

The SDK library service tests check advertised features, live XML, dispatch,
caller identity, stale generations, unknown items and invalid positions.
Task #943 covers forwarding, persistence and the paused seek across the
completion threshold with a provider that opts in.
