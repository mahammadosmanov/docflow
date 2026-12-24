# ADR 0065: Operation profiles with folders

- Date: 2026-12-22
- Status: Accepted
- Extends: named presets (ADR 0009). Batch Print presets are unchanged.

## Context

Only Batch Print had named presets, and they hold print settings. Operators who
work on several sites had to choose the same folders again after each switch.

## Decision

- Every operation with a remembered folder or workbook offers named presets in
  the existing `operationPresets` settings section.
- They keep remembered folder, file, choice, switch and number fields. Secrets,
  long text, file lists, sheet counts and task-local fields are never stored.
- Saving accepts only live path selections issued by Rust for the same user,
  operation and field. The webview cannot name a path.
- Listing issues fresh selections. A path or choice that no longer exists is
  left out and named in the optional `unavailable` list, but stays stored so a
  reconnected drive works again.
- Applying fills the form only. A folder missing from the preset is cleared, so
  a folder of the previous site cannot stay in the form. Preview and explicit
  approval are still required for every run.
- `supportsPresets` keeps its wire meaning: the operation starts from defaults
  and its presets hold settings only.

## Consequences

Presets are local to the computer and shared by its DocFlow users, like the
remembered folders. The limit stays at 20 per operation. Older versions reject
preset commands for these operations and ignore the stored entries.
