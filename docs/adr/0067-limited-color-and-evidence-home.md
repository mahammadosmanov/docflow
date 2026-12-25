# ADR 0067: Limited color and RFI evidence on Home

- Date: 2026-12-25
- Status: Accepted

## Context

The operator found the monochrome interface hard to scan and approved a new
design direction on 2026-12-25. It uses color for the four disciplines.

## Decision

- Replace the monochrome rule. Neutral surfaces stay the base. Color is allowed
  only for the CIV, MEC, ELE and PRC disciplines, live state, selection and
  focus, and the primary scan surface.
- Text or an accessible name always repeats what a color means. Errors and
  warnings do not depend on color.
- Home summarizes the RFI status snapshot: how many RFIs have a document marked
  signed, per discipline. It uses the existing read-only `rfi/dashboard` result
  and shows when that result is partial.
- The snapshot lives in memory and is shared by Home and RFI status. It is
  dropped when the user changes or the app closes. No folder grant is stored,
  so the folder is chosen once per session.
- Each operation has an illustration of its input, machine and output. It is
  hidden from assistive technology. Sheets reach the output only while an
  approved plan is applied, at the pace of its reported progress; reading never
  shows output, and a failed or incomplete run shows no finished picture. The
  sheets are not a count: the text beside them has the real numbers.
- File Review shows the first page of the selected file through the read-only
  `engine/reviewPagePreview` command, with the image bounds of ADR 0004. It takes
  only an opaque review item and never affects decisions or Apply.
- Decorative canvases and illustrations stop moving when the system asks for reduced motion.

## Consequences

"Marked signed" reflects file names and folders, not a verified signature. The
Home total is a view of one snapshot, not a project register.
