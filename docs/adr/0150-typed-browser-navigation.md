# ADR-0150: Navigate explicit input in the matching browser window

- **Status:** Accepted
- **Date:** 2026-12-13
- **Deciders:** Project owner, explicit choice recorded on [#951](https://github.com/LimeBeck/arinn/issues/951#issuecomment-7670690333)
- **Amends / Supersedes:** Amends [ADR-0050](0050-window-per-browser-activity.md), [ADR-0051](0051-address-and-search-entry.md) and [ADR-0066](0066-address-and-search-contract.md) for explicit input
- **Amended by / Superseded by:** —
- **Specification:** [§7.1](../specifications/arinn-specification.md#71-browser-chromechromium), §§11 and 13, AC-03, AC-04 and AC-06

## Context

Two searches often share an origin. Focusing the existing window alone left
the first result on screen. The same happened with two paths on one site
in the [extension fixture](https://github.com/LimeBeck/arinn/issues/951#issuecomment-7669365629).
Opening a saved shortcut has a different purpose. The user may be returning
to an activity already in progress.

## Decision

Match the active tab of a managed window by scheme, host and effective port.
On submitting an address or search through *Site or search*, navigate the
matching tab to the full resolved destination and focus that window. On
opening a saved shortcut, focus the match without changing the current page.
In either case, create a fullscreen managed window when there is no match.
Switching back to an existing activity only activates it.

## Consequences

The provider must distinguish explicit navigation from a shortcut even when
the URL is identical. The shell continues to submit text through `Browse1`.
The [selected-window rule](0119-explicit-browser-open-window.md) and
[recent entry filtering](0139-site-or-search-recents-privacy.md) still apply.
Temporary authorization windows remain separate. No phase or acceptance
criterion changes.

## Alternatives considered

A new window for every search would multiply activities. Focusing an
existing page for every request would keep the second result hidden.

## Verification

Submit two different searches using one engine, then two addresses differing
by path, query or fragment on the same origin. In each pair the second
destination should appear in the same window. Check a different origin, a
shortcut to an open service and returning to an activity. Verify that
navigation preserves the full URL while recents still omit address queries,
fragments and loopback addresses. Use synthetic inputs only.
