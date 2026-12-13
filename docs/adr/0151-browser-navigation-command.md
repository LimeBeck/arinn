# ADR-0151: Distinguish navigation from shortcut activation on the provider wire

- **Status:** Accepted
- **Date:** 2026-12-13
- **Deciders:** Delegated technical choice under [ADR-0037](0037-agent-autonomy-and-owner-gated-decisions.md), task [#966](https://github.com/LimeBeck/arinn/issues/966)
- **Amends / Supersedes:** —
- **Amended by / Superseded by:** —
- **Specification:** [§7.1](../specifications/arinn-specification.md#71-browser-chromechromium), §§9 and 13

## Context

The owner distinguished explicit input from shortcuts in
[#951](https://github.com/LimeBeck/arinn/issues/951). Either action can supply
exactly the same URL. A provider receiving only `OpenUrl(generation, url)`
cannot infer the user's intent from the destination.

## Decision

Add `NavigateUrl(generation, url)` to
[`BrowserProvider1`](../plugin-api/browser-provider1.xml). The SDK validates
the URL, daemon caller, generation and backend as for `OpenUrl`, then invokes
`BrowserHandler::navigate`. The provider navigates the selected managed tab
to the full destination and focuses its window, or creates a managed window
when no active origin matches. The exact-window rule of
[ADR-0119](0119-explicit-browser-open-window.md) applies to both commands.
The caller waits for command acknowledgement without waiting for page load.

## Consequences

All existing signatures and shell APIs stay unchanged. An older handler
compiled against the new SDK returns `Unsupported` by default. An older
provider can lack the method. A caller must surface a failure in either
case. Falling back to a shortcut could report success on the wrong page.
Neither method accepts a temporary authorization request. URLs and query
text stay out of logs. Adopting the method in the daemon and provider is
separate from exporting it.

## Alternatives considered

Adding a flag to `OpenUrl` changes its existing wire signature. Encoding
intent in a URL changes the destination. Looking up a matching tab in
the daemon can race the live browser state.

## Verification

The SDK's private-bus browser test compares the live method list with XML,
checks separate deliveries including query and fragment, and rejects invalid
URLs, stale generations, other callers and an unavailable backend. A unit
test checks the default handler. Browser-level navigation requires separate
implementation tests.
