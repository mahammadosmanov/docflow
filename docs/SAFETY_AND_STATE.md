# Safety and state

## Mutation lifecycle

```text
select scoped paths -> preview immutable Plan -> explicit Apply
-> write-ahead journal -> exact effects -> result -> optional guarded Undo
```

Approval covers one cached Plan. ADR 0060 retired replica publication and the
Action Queue watcher. Neither saved profiles nor Windows startup can authorize
work. Old journals remain available for validated recovery and guarded Undo.
The separate Batch Print queue can resume only approved print work.

Preview is pure. Apply accepts an opaque plan ID, revalidates pinned identities
and hashes, then executes only approved steps. Destination collisions, drift,
locks, symlinks/reparse points, malformed input, exhausted bounds, or ambiguous
evidence fail closed. Cancellation is checked before effects; partial and unknown
outcomes stay recoverable rather than being presented as success.

RFI Follow Up sync keeps its local journal, exact backup, and private output.
If Apply fails after displacing the Follow Up workbook, Result and Recovery
Center offer an explicit **Restore original Follow Up file** action. Undo checks
the displaced file's journaled identity, byte hash, and complete security/stream
hash and requires the canonical name to be empty before a no-clobber restore.
Recovery can finalize that journaled restore only after observing the exact
original at the canonical name; it never retries the rename. Any collision or
mismatch remains untouched for manual review.

Signed-page archive discovery is always recursive and read-only. It processes
independent directory batches through the bounded Rust analysis pool, merges
results in deterministic path order, and records worker/directory/entry counts
in the Plan. The 250,000-entry bound, exact filename requirement, symlink refusal,
complete-scan requirement, source hashes, no-clobber review output, serial Apply,
journal order, and Undo rules are unchanged.

Warnings that belong to signed input PDFs are actionable Plan effects, not hidden
side effects. Preview records one hash-pinned copy per affected source beneath
the review root's `_review` subtree and preserves the relative input path. Apply
does not rediscover these files, refuses drift and collisions, journals successful
copies, and leaves all signed/archive sources unchanged. Informational completed
temporary-file cleanup does not create a warning copy.

Undo runs successful journaled steps in reverse. It refuses to overwrite later
user edits, verifies identities/hashes, and removes only empty directories that
the operation created. Review delete is a recoverable move to app trash.

## Persistent local state

Incoming RFI grouping never uses the incoming folder as output. Preview scans
only its top-level regular files and pins exact copy targets beneath a separate
destination. Eligible CIV/MEC/ELE/PRC targets are
`<destination>/<discipline>/<full-code>/<source filename>`; Rust derives both
path components from the validated RFI identity. `_review` remains at the
destination root. Apply reuses the cached Plan, copies serially without
overwrite, and journals every created file and directory for guarded Undo.
Sources remain unchanged, and Undo removes only unchanged creations.

| State | Default location | Contract |
|---|---|---|
| Settings | `~/.docflow/settings.json` | Atomic, schema-filtered, secrets removed |
| Journals | `~/.docflow/journal/` | Local undo authority and recovery evidence |
| Trash | `~/.docflow/trash/` | Recoverable review removals |
| Print queue | `<app data dir>/print-queues/<queue-id>.json` (or `DOCFLOW_PRINT_QUEUE_DIR` when set) | Resume state, not an undo journal; finished queues (no pending, failed, cancelled, or uncertain jobs) last modified more than 30 days ago are deleted when the print screen loads its latest queue; the newest queue file is always kept, and a queue with resumable jobs is never deleted |
| Retired work events | `~/.docflow/work-items/events/` | Preserved legacy data; no active UI or operation mutates it |
| Scan index | `~/.docflow/scan-index.sqlite3` | Owner/root/operation-scoped checkpoints and scan-run audit; never Apply authority |
| Credentials | Windows Credential Manager/macOS Keychain | Tokens never enter settings or React |

Cloud history contains metadata only and cannot authorize local effects or undo.
Readiness only counts bounded pending records; it does not reconcile or mutate
them. Uncertain print submission is never retried automatically. Retained backup
and recovery artifacts are never automatically deleted.

After Windows accepts the complete document through `EndDoc`, a missing job
record means the driver released the spool entry and is treated as a completed
handoff. When `ShellExecute` accepts a native Office/PDF/image print request but
the driver never exposes an identifiable job record, DocFlow records the item as
`completed_unconfirmed`, journals the accepted submission, does not retry it,
and continues the queue. Deleting/deleted states and uncertain cancellation
remain uncertain and pause. Generic error, offline, paper-out, blocked, and
user-intervention states remain observable and wait
until cancellation, recovery, completion, or the approved timeout; they do not
fail the queue on the first poll. A simultaneous completion bit wins over a
stale generic error bit. A transient status-read failure is retried for
a fixed three-second observation grace, never as a second print submission.
Release between the `GetJob` size probe and buffered read is also completion,
not an observation failure; a changing buffer is reread without resubmission.
No software-only state certifies that paper physically exited the printer; the
completed-unconfirmed warning is retained for the final operator check.
Native handlers are matched first by document title and then, only when unique,
by the single new job ID created after submission. Multiple unmatched new jobs
remain ambiguous rather than being attached to the wrong file.

Batch Print file selections are task-local and are never stored as remembered
parameters. Safe scalar settings are captured at Preview but a new visit starts
from defaults. The operator may explicitly restore the previous settings or a
named preset; neither action restores old files or resumes a queue.

Support diagnostics may read the latest queue owned by the signed-in operator.
The bundle contains no document name or path and never opens document content.
It records only bounded printer inventory state, selected printer, format,
submission route, requested scalar options, attempt count, queue/job outcome,
counts, and recursively redacted error detail. Copy accepts only the exact
canonical bundle generated by Rust. This log helps separate unsupported format,
native-handler handoff, controlled submission, queue pause, and unconfirmed
receipt cases; it is not physical-output proof and cannot authorize a retry.

Excel automation does not modify application-wide calculation mode before a
workbook is open. Its read-only Open call still disables links, events, alerts,
and macros. A private export must have a bounded PDF envelope; Windows' native
decoder then loads it and confirms a non-zero page count before any printer job
starts. The mutation-oriented parser is not used as a print-compatibility gate.
Pathless failure evidence records only an allowlisted COM or native PDF stage
and HRESULT when available.

## Incremental scan index

PDF orientation analysis creates a local SQLite run record before scanning.
Each successful result and its item audit event are committed together after
that PDF completes. An abandoned active run is
marked interrupted, while already committed items remain reusable. Transient
render, parse, or detector failures are logged but deliberately not cached, so
the next run retries them.

Reuse requires the same authenticated owner, canonical root, operation,
algorithm profile, relative path, file identity, size, and modification time.
New or changed files miss the index. The task-local Force full rescan switch is
never remembered. Paths and analysis outcomes stay local; Supabase is not a
cache authority and receives no scan paths, PDF content, or cached decisions.
PDF orientation uses cache profile v5 and pins a source SHA-256 before inspect
or detection; it hashes again after analysis and rejects a mismatch before
checkpointing. Cache hits must match both fingerprint and source hash, and
Apply still rechecks the exact hash recorded in the approved Plan.

## Workbook replacement

Workbook preview pins original content and approved literal-cell changes. Apply
creates a non-overwriting backup, writes a private candidate, verifies permitted
OOXML deltas, then uses capability-relative guarded replacement. A crash or
post-rename durability uncertainty remains in the journal for explicit recovery.

## PDF orientation copies

Orientation preview records the exact source hash, page indexes, current and
target rotations, confidence, method, relative destination, and directory steps.
Apply revalidates that approved hash, performs no new OCR, writes and validates a
private incremental PDF, then publishes it no-clobber beneath the separate review
root. The journal records the final copy hash so Undo removes it only while it is
still the exact file DocFlow created.

Fast RFI Scan Multi-RFI pins source hashes and selected page indexes. When
optional rotation is enabled, it pins each SHA-256 before parallel
orientation/OCR analysis and verifies the hash afterward; a source changed
during analysis is rejected before Plan creation. Generic direction-zero words
alone cannot end cardinal cover search when no cover is confirmed. Apply
extracts only approved pages, verifies the PDF, and publishes through the
existing no-clobber journal path. Unsupported PDF structures and uncertain
boundaries send the complete affected source to `_review`. Single-RFI reads
page one and publishes the complete source PDF without separation or rotation.
Preview revision accepts only the canonical RFI code field; Rust rederives the
target from trusted settings and rejects duplicates, occupied targets, and any
attempt to alter source paths or page selections.
