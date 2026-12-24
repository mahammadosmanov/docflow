# ADR 0063: OCR worker scaling and prompt preview cancellation

- Date: 2026-12-22
- Status: Accepted
- Amends: ADR 0012 (worker limit for page OCR only)

## Context

ADR 0012 capped every read-only analysis at four workers. Page OCR is CPU-bound,
so capable machines were left partly idle. On a 10-core Mac with 16 GB, 72 runs
of the bundled Tesseract on one synthetic page took 10.4-11.3 s with four
workers and 7.3-7.4 s with eight. This is not Windows or production evidence.

Cancelling a parallel preview was only checked after every queued page had been
read, so a large scan kept using the CPU long after the operator cancelled it.

## Decision

- Page OCR and page orientation detection use up to eight workers: one per 2 GiB
  of physical memory, never fewer than the previous limit of four, and always
  leaving one CPU available.
- Discovery, hashing, PDF inspection and file grouping keep the four-worker limit
  because they can read OneDrive or network folders.
- Unknown memory keeps four workers.
- An error or cancellation reported after a page completes stops the stream.
  Pages in progress finish; no further page starts. Completed scan-index
  checkpoints are kept.

## Consequences

Result order, Plan content, journals, Apply and Undo are unchanged. Peak OCR
memory can be up to twice the earlier value on machines with 16 GB or more.
Native Windows throughput remains an acceptance gate.

Rollback sets `MAX_OCR_WORKERS` to 4.
