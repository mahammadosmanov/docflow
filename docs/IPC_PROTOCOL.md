# Application command protocol

The current UI uses one closed typed Tauri command, `frontend_call`, whose method
roster is mirrored in Rust and TypeScript and rejected on drift. React sends a
typed method plus bounded DTO; Rust authenticates and authorizes it, resolves
opaque path-selection capabilities, and returns typed data or a stable localized
error. Long operations use a Tauri channel for bounded progress and a typed
cancellation command. Apply accepts only an opaque cached Plan identity, never
client-authored steps. Tokens, raw credential values, native handles, and
arbitrary file/network/process authority never cross into the webview.

Signed-page Preview reports stable progress phases: `signed_discovery`,
`signed_inspection`, `signed_ocr`, `signed_classification`, `archive_scan`,
`comparison_preparation`, and `preview_ready`. These events are presentation-only;
the final returned Plan remains the sole Apply authority. The read-only
`engine/signedPageComparison` method accepts a cached Plan ID, approved row ID,
and the approved archive choice. Rust rechecks owner, session, grants, and both
source hashes before rendering a bounded pair. The caller supplies no paths.

The read-only `engine/reviewPagePreview` method accepts `{itemId}` for a file
listed by `engine/reviewScan` and returns the first page as one bounded PNG data
URL with the limits of ADR 0004. Rust checks the user, session and item scope
before and after rendering, does not follow links, and renders a private copy.
A failed preview never changes a decision or Apply eligibility.

Other stable Preview phases cover scan discovery, OCR, workbook reading, Follow
Up analysis, PDF orientation, print checks, and document generation. Operations
end at `preview_ready`. Apply remains ordered and reports approved-step progress.

Windows startup remains a bounded boolean preference. Approved users can read
and explicitly edit Follow Up exceptions through `settings/followUpExceptions`
and `settings/changeFollowUpException`. Preview never changes the shared list.

`rfi/dashboard` accepts `{selectionId}` for a selected folder and returns a
read-only evidence inventory. It scans at most 10,000 entries, 12 directory
levels, and 1,000 supported documents. SHA-256 comparison skips empty files,
files over 32 MiB, and files beyond a 256 MiB total hash budget. Labels reflect
folder and file names; they do not verify signatures or delivery. Partial
results mark skipped or unverified evidence.

`pdf/inspect` accepts `{selectionId,range}` for a selected `pdf.inspect` file.
It reads PDFs up to 512 MiB and returns page count, encrypted status, range
validity, and rotations for at most the first 100 pages. The range is optional;
an empty range returns no range status. Encrypted PDFs have no range status.
Both commands are read-only and do not create or modify files.

`selfTest/status`, `selfTest/run` and `selfTest/submit` serve the release test
(ADR 0068) and require an admin. `run` accepts no input, reports `self_test`
progress with a check ID as subject, and returns the report with one bounded PNG
data URL. `submit` accepts `{runId,screen}` with four display facts, adds the
screen check once and sends the report. `status` returns the last local report
and retries an unsent one. A second run is refused while one is active.

Outlook Reply All, the three status-sync workflows, Action Queue, and unattended
replica publication have no active command routes. Existing journal recovery
and the independent Batch Print queue remain supported.

Canonical owners are `src-tauri/src/backend.rs`, `src-tauri/src/native.rs`,
`frontend/src/lib/bridge.ts`, and their roster/golden tests.

`rfi.normalize_pdf_orientation` accepts only opaque selections for the RFI
system and a separate review root. Preview returns ordinary `mkdir` and
`pdf_page_rotate` Plan steps containing approved page indexes, target rotations,
confidence evidence, and source hashes. Apply accepts only the cached plan ID;
React cannot supply or change a rotation step directly.

## Retired private sidecar protocol (historical)

This protocol is retained only to document compatibility history. No shipping or
test path starts a sidecar or uses child-process IPC.

DocFlow used one long-lived, line-delimited JSON channel over the child
process's stdin/stdout. There is no listening socket or network server.

Request:

```json
{"id":"12","method":"engine/preview","params":{"opId":"rfi.process_scans","values":{}}}
```

Progress and response:

```json
{"type":"progress","requestId":"12","event":{"phase":"scan","done":3,"total":8}}
{"type":"response","id":"12","result":{"planId":"...","steps":[],"warnings":[]}}
```

Errors were returned as `{kind,message}`. Backend tracebacks went only to stderr.
Every accepted request produces exactly one final response.

Method families:

- `app/*`: bootstrap data
- `settings/*`: preferences and remembered operation parameters
- `auth/*`: sign-in/up/out, approval profile, admin controls
- `engine/*`: operations, preview, apply, review, undo
- `history/*`: cloud history with local fallback
- `system/*`: ping and diagnostics

Authentication responses expose only user/profile state; Supabase access and
refresh tokens never cross into the webview.
