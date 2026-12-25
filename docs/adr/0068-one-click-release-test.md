# ADR 0068: One-click release test with online results

- Date: 2026-12-25
- Status: Accepted

## Context

Native Windows checks were a long manual procedure, so no ledger gate had
passed. A redesign also moved the scanned RFI No. pictures out of view, and no
check noticed. The operator asked on 2026-12-25 for tests that are always ready
in the app, need one click per version, and report online.

## Options

- Do nothing: the manual kit stays unused.
- Ask the operator to run scripts and copy files: more work for the operator.
- Test inside the app and send the result: chosen.

## Decision

- An admin sees **Release test** on Home until the installed version has passed,
  and always in Settings. One click runs every check.
- The test works only on files it creates. It makes one private temporary folder
  and, when OneDrive is set up, one `DocFlow-test-*` folder there. It removes
  both. The webview supplies no path and no check choice.
- This is the only exception to per-plan approval: the click approves the
  synthetic plans of that one test. They use a separate journal in the temporary
  folder, are undone at once, and never touch the user's journal, documents,
  settings or scan index. No other operation may use this exception.
- Desktop Excel opens and exports the written workbooks through the existing
  isolated exporter with a receiver that does not print. Nothing is printed.
- A report has check IDs, status, duration and short facts such as counts and
  stable error codes. Text that looks like a path or an address is removed.
  Printer names are never sent.
- The report is stored as one row of the existing `history` table with operation
  ID `app.self_test`; its `summary` holds compact JSON. No table changes. The app
  leaves these rows out of History. They are never a journal and allow no Undo.
- An unsent report stays on the computer and is sent when Home or Settings opens.
- `docs/supabase_self_tests.sql` adds one read function for the release tool. It
  returns only these rows, without user, e-mail or device, to a caller that knows
  a random key. The repository stores only the SHA-256 of that key.
- The package smoke runs the same checks, so a Windows package that fails one
  cannot be published.

## Consequences

A passed test is native evidence with invented files. It does not pass a ledger
gate that needs real workbooks, a real 20 GB tree, Outlook, or paper. Versions
before 2.17.0 show a report in History as an unknown operation.

Rollback: remove the card and the three `selfTest/*` commands, and drop
`public.self_test_reports`. Stored rows are ordinary history rows.
