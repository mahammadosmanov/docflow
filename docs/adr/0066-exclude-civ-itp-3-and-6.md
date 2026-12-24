# ADR 0066: Keep all of CIV ITP-3 and ITP-6 outside Follow Up

- Date: 2026-12-22
- Status: Accepted
- Amends: ADR 0035

ADR 0035 excluded only `CIV-0003_A` and seven listed `CIV-0006` items. RFIs
recorded under plain `CIV-0003` therefore appeared in Follow Up Sync as entries
that could not be synced, although Follow Up has no place for them.

The operator decided that CIV ITP-3, like ITP-6, is not added to Follow Up for
now. Every item of both ITPs is excluded, with or without a revision suffix such
as `_A`. Other ITPs, longer numbers and cells naming several ITPs keep their
existing handling. As with the other ADR 0035 exclusions, an RFI of these ITPs
found in a Follow Up cell is proposed for removal and needs approval in Preview.

To include either ITP later, prepare its Follow Up destination and record the
new decision in an ADR before changing routes.
