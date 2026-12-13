# Synthetic OCR classification benchmark

Run from the repository root:

```sh
cargo test --manifest-path src-tauri/Cargo.toml --test ocr_benchmark -- --nocapture
```

`src-tauri/tests/ocr_benchmark.rs` builds a temporary blank PDF and supplies
synthetic page transcripts to the real `rfi_code::find` matcher. It calls
`preview_fast_covers` and scores the extraction steps, not the matcher alone.
No Apply runs. This checks classification and grouping **after** transcription,
not rendering, visual cover detection, Tesseract accuracy or production quality.

## Expected groups (one-based pages)

| Pages | Destination | Evidence |
| --- | --- | --- |
| 1–2 | Review | ITP decoy and unsupported two-letter discipline |
| 3–5 | CIV-0064 | Lowercase code, drawing, repeated identity |
| 6–7 | MEC-0107 | Exact code followed by a damaged number |
| 8–9 | Review | Nonconsecutive duplicate of CIV-0064 and its annex |
| 10 | ELE-0234 | New exact identity after Review |

Coverage is correctly assigned pages divided by all pages (6/10). A wrong
code or automatic assignment of a Review page counts as an incorrect label.
Review counts all pages sent to `_review` (4/10), not human labor time.
A false split starts a group inside an expected group; a missed split joins
expected groups. Both include Review transitions. Each run requires zero
incorrect labels and zero split errors. Every page must appear exactly once
and each group must be contiguous and ordered.

`cold` times the first Preview in this test. `warm` repeats it on the same
file in the same process. Both include inspection, hashing, classification and
planning, but exclude fixture creation and scoring. Neither flushes OS caches
or measures durable OCR cache hits. Times are diagnostic, not pass criteria.
