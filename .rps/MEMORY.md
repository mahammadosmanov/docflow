# DocFlow project memory

- Follow Up exception lists use the separate Rust-backed settings command. The
  sync screen reads them on open. Do not prefill the transient Preview field
  with saved codes or persist list changes as a side effect of Preview.

- For process scans, preserve the independent two-resolution cover confirmation
  and exact RFI evidence while tuning speed. OCR page caches are scoped to
  analysis inputs and OCR resources, plus the existing owner and file identity.
- DocFlow 2.0 retires background Action Queue and unattended replica publishing.
  Historical journals remain eligible for their existing validated recovery.

- A project mark and an `RFI No` label appear on both covers and attachments.
  Fast RFI Scan requires cover-specific form evidence and identity agreement
  across two separately rendered resolutions. A Mechanical pile ramming
  checklist after a non-MEC cover starts a Review group. Avoid inferring the
  correct grouping of noncontiguous pages from a checklist reference alone.

- Signed updates use the Rust-owned Tauri updater bridge and immutable-tag
  `latest.json` assets; never enable generic updater plugin IPC. See ADR 0052.
  The release signer private key belongs only in GitHub Actions secrets, and
  pre-updater installs need one manual bootstrap package.
- Tauri's bundler requires `plugins.updater` config even when Rust constructs
  its updater at runtime. Generate that config overlay with the public key and
  endpoint before bundling; remove only the trailing environment newline when
  passing the key to the Rust verifier.
- Tauri's Windows updater payload is the signed NSIS setup `.exe` plus its
  detached `.exe.sig`; it does not produce a separate `.nsis.zip` archive.
- Laya 0.3.20's cached English checkpoint failed a bounded RFI page-triage
  screen: 5/12 synthetic labels and 8/24 local corpus labels matched. It
  suggested `cover` for 3 continuations and all 5 OCR-uncertain corpus pages;
  uncertain recall was 0/4 synthetic and 0/5 corpus. It also warns that
  checkpoint temperatures are invalid. Do not use these outputs or confidence
  values in scan operations. This was not a human-reviewed representative
  acceptance study; other Laya checkpoints were not tested.
- Jev `jev-1.13.0` matched 12/12 generic synthetic RFI page-triage examples and
  all 6 unique OCR-signal profiles representing 24 locally sampled pages. Only
  redacted synthetic strings and derived flags were sent. This verifies
  structured rule following, not reading scan OCR or images; app use needs a
  separately accepted Rust network boundary and must stay advisory.
- A failed Follow Up Apply that displaced the original workbook is recoverable
  only through an explicit journal-authorized Undo: verify original identity,
  bytes, and security metadata; require an absent canonical path; then perform
  a same-parent no-clobber rename. Recovery may finalize an exact completed
  restore but must never retry the rename or delete the backup/private output.
- Follow Up Sync groups duplicate source rows only when ITP, item, status, and
  Worley evidence agree. MEC multi-row fan-out requires each existing target
  row to match a distinct exact `(tag, area, inspection location)` source
  context; CIV multi-area fan-out requires distinct exact tags. Never infer a
  cartesian route. S5 retained-file cap is 256 while the 8 GiB bound remains;
  on quota errors, inspect the exact file and byte counts before cleanup.
- The authoritative repository is `/Users/rohtolos/Documents/GitHub/docflow`.
- Print submission is serial. Never automatically resubmit an uncertain job;
  it may already have produced paper.
- Windows printer status bits can be transient or stale. Generic error,
  offline, paper-out, blocked, and user-intervention states require bounded
  observation; deleting/deleted states are immediately uncertain.
- Native Office handlers may replace the source filename in the spool title.
  Correlate exactly one new job, but fail closed when concurrent jobs make the
  result ambiguous.
- Native Windows and physical-printer acceptance are separate from source tests
  and Windows cross-build/package verification.
- Completion Status Sync accepts only exact canonical `RFI No. ...pdf` names,
  recursively scans without following symlinks, and changes only literal blank
  or `Ongoing` RFI Log status cells after preview. Terminal, unknown, formula,
  merged, missing, and absent-row cases remain manual review.
- Completion evidence and Worley signing are separate authorities. Completion
  Status Sync never changes Follow Up or Worley fields and never opens or
  mutates the source PDFs.
- Replica publication is one-way: one explicit source, two targets, and a
  separate retained-backup root. It never deletes target-only files.
- Unattended publication is standing authorization only for the exact profile
  successfully applied once. Any unsafe error pauses it; changing the profile
  requires another explicit Preview and Apply.
- Windows startup uses the current-user Run key and grants no extra filesystem
  authority. Native Windows/OneDrive/GlobalProtect acceptance remains external.
- Worley signing authority is intentionally narrow: only the exact
  case-insensitive `RFI No. <canonical RFI>.pdf` and only actual ink in the
  bottom-right page-one OTHERS name/signature cell. Never fall back to another
  PDF or infer signing from contractor signatures, dates, notes, or other marks.
  Every detector change must use a new scan-index profile.
- RFI Log to Follow Up authority covers existing CIV, MEC, PCU, Road, and
  Signed By Worley CIV/MEC input cells. Lifecycle status and exact FINAL
  Signed/Not Signed values may change; report sheets and formulas recalculate
  naturally but are never rewritten.
- Follow Up Sync never writes worksheet Remarks cells. RFI Log REMARKS are
  read-only Worley evidence; legacy generated `RFI Status Sync:` lines remain
  untouched rather than being cleaned automatically.
- Missing FINAL identifiers may use only one uniquely matched, already-prepared
  literal RFI/status pair. Never append a row, synthesize an absent section,
  replace a formula, or guess an ambiguous location.
- For the supplied 2026-09-26 workbook pair, 166 supported source routes had no
  matching current Follow Up row, including absent FINAL sections. These are
  skipped without warning; 7 true multi-row matches remain manual review. Keep
  this distinction in Preview and never generate rows to eliminate warnings.
- GitHub Ubuntu quality runners twice crashed `ld` with signal 7 while linking
  different Rust integration binaries. Retry with `CARGO_BUILD_JOBS=1` to bound
  concurrent linkers; local macOS Rust gates passed.
- The current PCU template has a separate FINAL `Signed by Worley` cell in
  column R keyed by the existing FINAL RFI in column P. Sync it from the exact
  RFI Log REMARKS line, but keep POT test, calculated remarks, and manual
  overrides outside mutation authority. Insert a missing PCU FINAL lifecycle
  value first and offer its Worley status on the next preview.
- PCU R3 may encode `Signed by Worley` with line breaks between words. Header
  normalization must collapse internal whitespace before matching; outer trim
  alone skips the column-R Worley layout while still discovering P/Q lifecycle.
- RFI Log to Outlook continuation requires the exact committed `rfi.log_add`
  journal, owner/session, and Plan digest. Reuse the approved table values in a
  separate Outlook preview; never recalculate identifiers, invent recipients or
  message prose, or add send authority.
- PDF orientation uses 250/350-DPI OSD consensus, then a conservative
  four-direction English OCR score only for unresolved pages. If the 250-DPI
  score remains uncertain, a 350-DPI pass may decide with the same strict gates
  or with matching OSD and OCR evidence at both resolutions plus separate
  minimum word, average-confidence, winner-ratio, and margin gates. Sparse
  drawings or conflicting results remain manual review. Every detector change
  requires a new scan-index profile.
- Long orientation scans may exceed the 30-minute path-grant TTL. Authorize the
  exact selected roots before scanning, then bind the cached Plan to fresh
  exact-root grants after scanning; do not extend authority to another path.
- Orientation preflight may inspect two independent PDFs at once, but its
  results must merge in path order and each chunk must bound parsed-PDF memory.
  Page OCR uses the separate bounded worker pool; Apply remains serial.
- The owner granted standing authorization to back up every completed DocFlow
  slice to the canonical private GitHub repository. After applicable checks,
  commit and push the source, create the immutable version tag and GitHub
  Release, and upload only commit-bound verified assets. This authority never
  includes secrets, operator documents, deployment, spending, or production
  data mutation.
- Windows refuses workbook replacement while any ordinary preview or
  fingerprint `File` handle remains open, even though Unix permits the same
  sequence. Explicitly drop those handles before guarded backup/replacement;
  keep Windows fixture handles scoped the same way as production.
- Preserve native Windows `io::Error` codes across capability-layer boundaries
  used by retry policy. Converting `os error 32` to a string disables the
  existing outer sharing-violation retry even when the message still displays
  the original code.
- Windows may permanently reject replace-by-rename for an existing replica
  target even with delete-sharing handles and bounded retries. For this
  operation, use the existing same-handle verified overwrite: validate the old
  hash, retain backup and pending journal first, write/flush/verify, then remove
  the staged copy.
- Quick-XML represents `<t></t>` with no text child. The guarded Follow Up
  verifier must accept that shape only when the approved replacement is exactly
  empty; otherwise Cancelled/Rejected removal can write a safe private output
  and then reject it before publication.
- A strict RFI regex match proves only that OCR produced a plausible shape; it
  does not prove the digits are correct. Process Scans image OCR requires one
  conflict-free code across at least three DPIs and two exact reads. Normal
  Process Scans keeps its established-archive guard: a detected code without
  an existing exact RFI folder remains in Review. Fast Cover Scans is the
  explicit exception; it creates the missing exact discipline/RFI folder in
  its approved Plan, with normal no-clobber Apply and Undo.
- Page extraction may retain a self-contained XML `/Metadata` stream and omit
  `/Outlines` only when `/Count` is zero and `/First`/`/Last` are absent. Active
  outlines, indirect metadata dictionary references, and other unsupported
  catalog features remain fail-closed.
- Searchable PDF text is not visible-page truth. It may corroborate or veto the
  visible OCR consensus, but never authorize RFI naming alone; conflicting or
  multiple exact codes remain Review.
- Describe evidence only inside its proven boundary: heuristic scores are not
  accuracy probabilities, spool handoff is not physical paper output, and an
  unknown external result must never be relabelled as success.
- Corpus folder and filename agreement is reference evidence, not OCR ground
  truth. Every OCR/reference mismatch must stop the audit for visual review;
  a mismatch can reveal a misfiled production PDF rather than an OCR error.
- RFI identity OCR may use the bounded raw-grayscale PSM 11 fallback only after
  the adaptive cascade fails. It still needs one conflict-free code across at
  least three DPIs and two exact reads; a single competing code keeps Review.
- Process Scans can reuse `pdf_orientation::OrientationDetector` for incoming
  PDFs. Keep source PDFs read-only, pin hashes and output-page rotations in the
  immutable Plan, and route any file with an uncertain page unchanged to
  `_review`. Apply extracts first and rotates only its private output copy.
- In ordered Process Scans batches, only a strict canonical RFI identity with
  confidence `>= 0.8` starts a group. After a confirmed cover, uncertain,
  low-confidence, non-matching, and unreadable page OCR stays with that RFI
  until the next confirmed cover. Pages before the first cover and duplicate
  starts remain in Review. Preserve the independent whole-PDF orientation
  uncertainty policy.
- Follow Up Sync must not compare `Signed By Worley` formula summaries with RFI
  lifecycle states. The summary cells derive Worley state from the separate
  exact-remark control table; compare lifecycle only on non-Signed layouts and
  exclude Signed By copies from lifecycle wrong-section checks. Keep the final
  Worley-state comparison and formula safety checks intact.
