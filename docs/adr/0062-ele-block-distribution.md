# ADR 0062: Distribute ELE 1.6 independently of location

- Date: 2026-12-22
- Status: Accepted
- Amends: ADR 0053

The operator confirmed that all ELE-0005 / ELE-5.1.6 records, not just Laydown,
use A4 or A12/1 as allocation buckets, not evidence of physical location.
Use the low bit of the first SHA-256 byte of the short RFI (even A4, odd A12/1)
for a reproducible pseudo-random choice. Never rewrite the source location.
Keep prepared-row, safety, preview and approval checks and other routes intact.
