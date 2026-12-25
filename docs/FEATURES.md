# Feature catalog

## Operation tabs and batch review

Return to Home to open another operation. Switch tabs to resume a draft or
preview during this session. Close a tab to discard its work. Switching tabs
does not approve a plan or refresh its expiry. If the plan expires, preview
again. Apply runs only for the active tab and blocks switching until it finishes.

Jump opens the page containing the issue without resetting filters. Next
unresolved row wraps within the current filter. Neither changes selection.
Fast RFI Scan reports elapsed scan time, available OCR cache counts and failures.
Parallel previews compare preparation, OCR and planning time; this does not
measure Apply, network synchronization or total application startup.

## Follow Up Sync manual review

For a single recognized RFI in Manual Review, choose **Add to shared exceptions**
under its code and confirm the code. This protects that RFI for all approved
users, not just this run. You can add other codes individually in the same
review. The workbook does not change. Return to the form and preview again
with the shared list available before applying. If a save cannot be confirmed,
check the shared list first. Remove an exception in Follow Up Sync or Settings.
For one run only, use the exceptions field on the form instead (ADR 0059).

## Registered operations

| Operation | Operator outcome |
|---|---|
| `rfi.process_scans_fast_covers` | Fast RFI Scan: Multi-RFI separates confirmed cover groups; Single-RFI OCRs only page one and keeps the complete PDF. Preview supports canonical name correction and Rust-derived targets. The approved OCR alias is CLV→CIV; manual correction does not use aliases. Full-code candidate suffixes of one to four ASCII digits are padded to four. Each output row also gets a second read of the cropped RFI No. cell (discipline and number compared; a difference only warns) and its crop is shown above the Preview table, or the row is named when no crop could be made. An optional RFI Log file adds a read-only status check: a scanned RFI whose Inspection Status is not `Ongoing` (blank included) or that is not in the Log is flagged in Preview, never blocking Apply. Keep originals (copy instead of move) is on by default; turning it off moves sources to recoverable trash after all outputs succeed. Optional page rotation is off by default and visible only in Multi-RFI. If direction-zero generic OCR words do not confirm a cover, the detector continues the remaining cardinal searches; uncertain/no-code pages use the unchanged-copy review route. That rotation path pins source SHA-256 before parallel analysis, rechecks afterward, and rejects changes before Plan creation. |
| `rfi.group_files` | Detect exact CIV/MEC/ELE/PRC RFIs in top-level filenames and content; after EML/MSG evidence eligibility, Preview and copy approved files to `<destination>/<discipline>/<full-code>/<source filename>` |
| `rfi.log_add` | Extract/edit requests and apply guarded multi-sheet RFI Log rows |
| `rfi.follow_up_sync` | Route CIV multi-tag, MEC `(Block, Section)`, and approved ELE records to matching prepared rows, including every distinct eligible FINAL Worley destination; fill safe blank RFI/status slots only inside an existing prepared row with an exact route/context match. MEC matching ignores `Inspection Location`. ELE supports only `ELE-0005` / `ELE-5.1.6` (1.6), `ELE-0005` / `ELE-5.2.6`, and `ELE-0006` / `ELE-6.2.5.3`, and matches one exact `PCS-` Tag No to target Block (1.6: any exact Block tag such as `A4`); other item pairs stay outside scope. No-match supported records stay outside template scope; partial contexts remain reviewable, independently confirmed rows may sync, and unmatched CIV tags are named in an unselectable diagnostic. Conflicts, ambiguous contexts, and unrelated placements cannot authorize shared-cell status changes. An already-present RFI with a cached formula status is a no-op only when the cached value matches the projected status; other unsafe targets remain manual. Apart from the Road part-row exception, no rows or sections are created; remove Cancelled/Rejected entries; never change worksheet Remarks. |
| `files.batch_print` | Print ordered mixed-file jobs with recovery and existing printer settings; its optional read-only RFI finder selects exact First Page `.docx` and Sketch `.pdf` documents by canonical code, `CIV-1319`-style input, or one-to-four-digit number, showing missing types/versions and requiring explicit choice for cross-discipline bare numbers |
| `rfi.stage_signed_first_pages` | Identify nested single/combined Worley scans using high-confidence consensus-confirmed Strict or approved OcrAlias identities, search the full RFI System by exact RFI PDF basename with one-to-four-digit suffix normalization, and create no-clobber review copies with exact page-one replacement Like Fast RFI Scan, every Preview row also gets a second read of the cropped RFI No. cell of its signed page (discipline and number compared; a difference only warns), and the crop is shown above the Preview table, or the row is named when no crop could be made so the operator can confirm the same RFI was found. A failed second read leaves that row unverified and never blocks Apply. |
| `rfi.normalize_pdf_orientation` | Searchable standalone normalization uses rendered-content OSD and directional OCR, plus unique exact canonical header-ID evidence only when the same ID and direction agree at both 250/350 DPI. Source hashes bind analysis/cache and Apply; unresolved files remain unchanged for review-copy handling. |
| `rfi.generate_concrete_documents` | Batch-generate CON-CIV-010/011/013/014 from RFI Log data; require Concrete Specimen Test Follow-Up only when Civil Forms includes CON-CIV-010, with configurable template values and no-overwrite safeguards |
| `templates.generate_document` | Create DOCX/XLSX files from an approved shared template and an optional RFI Log or Concrete Specimen Test Follow-Up workbook |

## Application features

- **Templates** (ADR 0055) lists the document templates shared with every
  DocFlow user. Rust syncs published templates from Supabase at startup, every
  30 minutes, and on demand. Each file is checked against its SHA-256 and
  cached under the app data folder, so templates work offline; a failed
  download keeps the previous version. Admins and chosen template editors
  (Admin screen toggle) create templates from Word or Excel files with
  `{{placeholders}}`, set each field's label, starting value (RFI Log tokens
  such as `{rfiNo}`), choices, and presets (for example ITP stage groups),
  then publish to every user. In the editor's Document panel, editors select
  any text and make it a field (typed, from an RFI Log column, or the same as
  another field) or change it, without editing the file in Word. In the Cells
  section editors select a Word table cell or an Excel cell and make it
  editable; formula, merge-continuation, and protected cells show locked, and
  an RFI cell is suggested first, and "Suggest from other copies" lists the cells
  that differ between filled copies of the form (read locally, never uploaded).
  Replacing the file checks every marked cell against it (found, moved with
  its label, or missing) and keeps unresolved checks when the draft reopens. Publish requires resolving
  those checks. Apply the current template SQL to enforce the same guard for
  older clients. Version history restores an earlier version as the draft. In an Excel template with
  several sheets, editors can mark sheets optional; each document then has a
  checkbox per optional sheet in Preview. A Word table row or an Excel row can repeat.
  Each tab-separated line becomes a row. Word rows with bookmarks and insertions
  that would alter an Excel structured table are refused.
  Editors pick the discipline (ELE, MEC, CIV,
  PRC), which prefixes the code and name, can rename the code, and can delete
  a template for everyone. **Create documents from a template**
  (`templates.generate_document`) fills a cached template for one or more RFI
  numbers from the RFI Log (just `49` is enough: the template's discipline is
  added); Preview lets the user pick a preset and edit any
  value per document, and Apply writes new files only, with Undo. An admin
  must run
  `docs/supabase_templates.sql` once before the shared store works. A template
  can have a Category (folder path, up to three levels); the library groups by
  it and the search box matches it. A field can be typed Text, Number, Date
  (with a format), or Checkbox, and "Create documents" can run without an RFI
  Log (Source: Without RFI, 1 to 100 documents filled in Preview). A field can
  also be Computed from other fields (sum, difference, add a fixed number, round,
  copy, join text); Preview shows it read-only. In RFI Log mode an optional
  Follow-Up workbook gives fields batch values such as `{fuBatchTicket}`.
- Windows x64 checks the latest stable GitHub Release on startup and lets the
  user inspect release notes and install a cryptographically signed update.
  The first update-capable release must be installed manually once. macOS
  updater delivery is not active until its release package is verified.

- **Release test** (ADR 0068): an admin starts all checks with one click after an
  update. They cover settings, OCR with Apply and Undo, scanned RFI No. pictures,
  file grouping, OneDrive, repeated folder scans, large folders, RFI Log and
  Follow Up writing, opening those files in Excel, printers, the cloud and
  pictures on screen. The test uses only its own temporary files and prints
  nothing. The result is sent automatically, without document names or paths.
- Generic schema-driven forms, remembered safe values, typed presets, compact
  multi-row editing, all/selection actions, search/filter, and keyboard shortcuts.
- Fast RFI Scan requires a visible cover form and matching RFI identities at
  two render resolutions. Conflicting reads and pile ramming checklists found
  under a non-MEC cover send the affected pages to Review. Optional rotation
  continues cardinal searches and pins and rechecks source hashes around
  parallel analysis. Preview shows OCR evidence and allows canonical code
  correction without allowing path or page edits.
- Batch Print always starts without old files or silently restored settings. One
  explicit action can restore the last previewed printer/paper/layout/queue
  settings, while named presets remain available for reusable procedures.
- Every operation with a remembered folder or workbook can save its folders and
  settings as a named preset (ADR 0065). Applying one only fills the form.
  Folders that no longer exist are reported and must be chosen again.
- Batch Print's RFI finder accepts canonical codes, `CIV-1319` discipline-number
  inputs, and one-to-four-digit numbers, which are padded to four digits. It
  searches the selected RFI System read-only, identifies only exact full-code
  First Page `.docx` and Sketch `.pdf` names, shows missing types and multiple
  versions, and requires an explicit choice where a bare number spans
  disciplines. Only enabled selections flow into the existing Batch Print
  preview and queue.
- The isolated Excel exporter avoids pre-open calculation-mode writes that fail
  on some desktop Excel versions. It applies a bounded PDF envelope check, then
  uses Windows' native PDF decoder and page count as the print-readiness
  authority before printer submission. Pathless diagnostics retain the failing
  COM or native PDF stage.
- Settings support diagnostics includes a pathless snapshot of the latest owned
  print queue: printer inventory availability, selected printer, file formats,
  native/controlled routes, requested options, attempts, outcomes, counts, and
  bounded error details. It also shows the current user's latest Preview stage
  timings and OCR cache counts. Preview, copy, and download remain local and redacted.
- Batch Print's queue mode is `Wait for each job` (default) or `Fast`. Wait
  sends the next file only after the printer queue releases the current job.
  Fast sends the next file once the Windows spooler or CUPS accepted the
  current job, in the same order; DocFlow then does not confirm that the
  printer finished it (ADR 0057).
- An accepted job whose final Windows spool receipt is unavailable is shown as
  sent-unconfirmed and the queue continues. It is never retried automatically;
  destructive deletion or uncertain cancellation still pauses for review.
- Preview impact counts, exact effect paths, approved workbook cell comparisons,
  and warning focus/filtering. Signed-page Preview adds an ordered live stage
  trail, in-flow section navigator, approved rows first, higher-resolution
  before/after page comparison with source filenames and zoom, on-demand comparison for later rows, and a structured
  per-PDF warning/Review-copy summary.
- OCR-backed preview effects, signed-page rows, orientation decisions, and
  manual-review items display their recognition score out of 100. The score is
  review evidence, not a probability or automatic approval.
- Persistent navigation keeps Home, Review, History, Recovery, Preferences,
  and conditional Admin destinations available across authenticated screens.
  Fast RFI Scan is the primary home task; the remaining registered operations
  stay searchable and category-filtered. Home also offers up to three of the
  signed-in operator's most recently journaled operations as shortcuts; the
  shortcut only opens the operation and never reuses an old Plan. Operations can
  be pinned to the top of Home, and Ctrl/Cmd+K opens quick search over
  operations, pages, cached templates and settings groups (ADR 0064). Compact
  layout reduces row, control and header heights. The sidebar becomes a compact icon
  rail or bottom bar at narrower widths.
- The shared responsive workspace allocates vertical space from the live header
  and keeps one stage-content scroll owner, with primary actions reachable on
  short or narrow windows. Forms and long paths wrap for reading; wide tables
  retain readable minimum widths and independent horizontal scrolling.
- Data-region heights and table-column widths can be adjusted with pointer or
  keyboard controls and restored with Fit/Reset. This is transient presentation
  state; it does not change app preferences, workflow data, or native authority.
- Persistent local history, explicit recovery center, guarded undo, and
  recoverable review trash.
- A failed Follow Up Apply can restore its displaced original through an
  explicit Undo action when the journal proves exact file identity, content,
  and security metadata; a collision or mismatch leaves both files untouched.
- Optional Supabase sign-in/approval/admin and metadata-only shared history.
- Copy-only redacted diagnostics.
- Turkish, English, Russian, and Azerbaijani UI with light/dark themes.
- Optional per-user Windows startup.
- Bounded multi-core Rust analysis for Fast RFI Scan, combined signed-page OCR,
  RFI file-name/content grouping,
  recursive signed-input and archive discovery, and PDF orientation discovery
  and page analysis. State-changing effects remain ordered and journaled.
- Every registered operation reports localized preparation, discovery, analysis,
  planning, waiting, or ready stages with bounded item counters and the current
  file where available.
- Durable local incremental scanning for PDF orientation.
  Completed files survive interruption, unchanged files are reused, transient
  failures retry, scan counts are visible in Preview, and full rescan is an
  explicit task-local option.
- The standalone PDF orientation operation is searchable with explicit
  localized page-rotation wording. Fast RFI Scan uses the same canonical
  rotation decision; its named correction switch defaults off and appears only
  in Multi-RFI mode. Single-RFI keeps the full PDF without rotation.
- Signed-page warnings identify the source PDF and affected page/RFI where known.
  Apply copies each affected input PDF once to `_review` with the relative input
  folder layout preserved; it never overwrites, mutates the signed input, or
  repeats a combined source PDF for each warned page.
- Concrete document generation batches CON-CIV-010/011/013/014 from the Civil
  RFI Log and supplied templates. For 010, enter each RFI's measured ambient
  temperatures in the order of its Concrete Specimen Test Follow-Up batches.
  For 011, enter one measured ambient temperature per RFI. Preview shows the
  exact values and skips reports with missing evidence. 013/014 write the report
  number and location. Existing outputs are never overwritten.
- RFI File Grouping Preview shows each approved destination and the evidence
  source. RFI Log Add labels proposed values from the request, workbook, or app
  default when email extraction supplies fields. Gemini Free is used only when
  the operator selects it. It then sends the pasted email text (up to 30,000
  characters) to Google's Gemini API. If Gemini is unavailable, DocFlow falls
  back to private offline extraction. Do not use Gemini Free for confidential
  company email.
- Follow Up shows saved shared and legacy local exceptions when it opens.
  Manage them from Follow Up or Settings. The one-run field adds exceptions
  for the current Preview only.
- On Windows, an enabled startup preference repairs missing or stale startup
  registration the next time DocFlow opens.

## RFI print integration smoke

Use only the private fixture copy, never the original Ventoy volume:

```sh
cd /tmp/docflow-rfi-workflows
npm run tauri dev
```

In Batch Print, select `/tmp/docflow-ventoy-scenarios.NsjJVp/group-files/source`
as the RFI System folder, enter `CIV-1316`, select First Page and Sketch, and
search. Confirm the exact-code `.docx` and case/separator-variant Sketch `.pdf`
appear. Deselect Sketch and preview; confirm the existing Batch Print editor
contains only the `.docx`. To exercise bare-number ambiguity, add an exact-code
MEC-1316 `.docx` filename to a nested folder in the private fixture copy, search
`1316`, and confirm candidates from both disciplines start unchecked. For missing
types, request a code with only one of the selected document types. Use the
existing Apply/queue/cancel flow only with an approved test printer; otherwise
cancel at Preview. To exercise duplicate versions, copy an eligible fixture
file to another subfolder in a private fixture copy and verify both versions
appear unselected until deliberately enabled. The Windows native Office and
printer handoff requires a real Windows host with the supported Office/printer
setup; macOS discovery and UI smoke do not certify `.docx` printing.

## Faster scanning

Stage signed first pages now reads each page's RFI number with the same fast
cover read used by Fast RFI Scan and falls back to the full-page read whenever
the cover is not confirmed, so uncertain pages are handled exactly as before.
Fast RFI Scan, Group Files, and Stage signed first pages remember successful
page reads for unchanged files (including after restart). A repeated Preview
can reuse these reads for both combined scans and separate single-page PDFs.

## Intentional limits

- Outlook Reply All, Worley signature sync, completion-status sync, publish-status preparation, Action Queue, and unattended replica publication are retired. Existing history, recovery, and authorized Undo remain readable. The separate Batch Print queue remains available.
- Fast RFI Scan inspects top-level PDFs. Multi-RFI confirms group boundaries
  only when two rendered reads agree on a supported RFI identity and show
  cover-form evidence with a known project or client mark. Unverified covers
  and out-of-order pile ramming checklists go to `_review`. Files whose PDF
  structure prevents safe extraction stay whole. Single-RFI reads page one only
  and keeps the complete source PDF intact. Only the
  exact OCR alias `CLV` becomes `CIV`; filenames, searchable PDF text, and
  manually entered identifiers do not use that alias. Preview name edits accept
  canonical CIV/MEC/ELE/PRC codes and rederive target paths from trusted settings.
  Page rotation correction defaults off to avoid another OCR pass. Other cover
  templates remain unsupported by this detector.
  Signed-page input recursion defaults on but can be disabled deliberately; RFI
  System archive lookup is always recursive.
- Native Office and printer behavior is accepted only on a real Windows host.
- PDF orientation classification requires bundled Tesseract OSD and English
  data. It uses multi-resolution OSD and conservative four-direction OCR. A
  unique exact canonical RFI ID in the top page header is an additional narrow
  fallback only when the same ID and direction appear at both 250 and 350 DPI;
  competing, noncanonical, conflicting, or still-unreadable evidence remains
  unchanged for manual review. Source hashes are pinned before analysis,
  rechecked afterward and on cache reuse, and cache profile v5 invalidates
  older orientation decisions.
