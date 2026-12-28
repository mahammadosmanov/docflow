# ADR 0069: ELE Follow Up columns by cable type and earthing group

- Date: 2026-12-28
- Status: Accepted
- Amends: ADR 0051, ADR 0053, ADR 0062

## Context

The current Inspection Status Follow Up splits `ELE` into seven RFI/STATUS pairs
and adds `Signed By Worley ELE` with the same pairs. One clause now covers
several columns, so a clause alone no longer selects a destination.

## Decision

The operator confirmed both new routes and that `ELE-5.2.7` stays out of scope.

| Source ITP / item | Cable | Column group |
|---|---|---|
| `ELE-0005` / `ELE-5.1.6` | DC, LV or MV | `1.6` DC, LV or MV CABLE |
| `ELE-0005` / `ELE-5.2.6` | LV unless the row names another | `2.5, 2.6` LV or MV CABLE |
| `ELE-0005` / `ELE-5.2.8` (new) | MV unless the row names another | `2.5, 2.6` LV or MV CABLE |
| `ELE-0006` / `ELE-6.2.5.3` | - | `2.1, 2.4, 2.5.1, 2.5.3` FIELD |
| `ELE-0006` / `ELE-6.2.5.5` (new) | - | `2.2, 2.3, 2.4, 2.5.5, 2.5.6` TRANSFORMER |

- The cable type is the only one of `DC`, `LV`, `MV` written as a whole word in
  the RFI Log Tag No, Area or Inspection Location.
- A `1.6` record without a cable type keeps the cable column where it already
  is. If it has no placement it is Manual Review; the type is never guessed.
- A `1.6` record whose Log row names another cable type moves to that column
  under ADR 0056. A4/A12/1 allocation stays as in ADR 0062.
- An MV cable RFI fills the row of every `PCS` block its Tag No names. A block
  without a row stays visible as Manual Review.
- `Signed By Worley ELE` uses the same route and row, with `Signed` or
  `Not Signed` from the exact REMARKS marker.
- A workbook without cable columns keeps its earlier behavior.
- Other ELE items, including `ELE-5.2.7`, stay out of scope and unchanged.

## Consequences

No row, column, formula or section is created. Preview, approval, journal and
Undo are unchanged.

## Rollback

Workbook changes use Undo. Code rollback uses the previous immutable version.
