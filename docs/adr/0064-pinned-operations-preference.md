# ADR 0064: Pinned operations and quick search

- Date: 2026-12-22
- Status: Accepted

## Context

Home listed every operation as a tall card in a fixed order, so most operations
were below the first screen. Users could not change the order.

## Decision

- Add an optional `pinnedOperations` list of operation IDs to local preferences.
  Rust trims it to 20 unique, well-formed IDs. It is omitted from the response
  when empty, so existing settings and protocol snapshots are unchanged.
- Pinned operations come first on Home. Unknown IDs are ignored when displayed.
- Ctrl/Cmd+K opens quick search over operations, pages, cached templates and
  settings groups. It only navigates: it never previews or applies, and it is
  unavailable while a preview or apply is running.
- Compact layout changes control, row and header heights. Coarse pointers keep
  44px targets.

## Consequences

Older versions ignore the new preference. "Reset to defaults" also clears pins.
Pins are local to the computer and carry no paths or document data.
