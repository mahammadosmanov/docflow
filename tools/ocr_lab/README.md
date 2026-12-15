# macOS OCR lab

Developer-only benchmark. It does not run from DocFlow and does not read operator documents.

## Run

Run on macOS with Homebrew `tesseract` and English `tessdata` available:

```bash
build=$(mktemp -d "${TMPDIR:?}/docflow-ocr-lab.XXXXXX")
clang++ -std=c++17 -O2 -Wno-deprecated-declarations -fobjc-arc tools/ocr_lab/ocr_lab.mm \
  $(pkg-config --cflags tesseract lept) $(pkg-config --libs tesseract lept) \
  -framework Foundation -framework CoreGraphics -framework CoreText \
  -framework ImageIO -framework Vision \
  -o "$build/ocr_lab"
"$build/ocr_lab" 5
```

The argument sets the repeat count per generated image. The default is `3`. The program creates eight synthetic RFI header PNGs in temporary storage, runs all four methods on the same files, prints exact full-code results and mean/p50/p95 milliseconds, then removes the PNGs.

Methods:

- `tesseract-c-api-persistent-reset`: one native `TessBaseAPI` instance; calls `TessBaseAPIClearAdaptiveClassifier` before each image.
- `tesseract-cli-per-call`: starts `tesseract` once per image.
- `vision-cpu-only`: Apple Vision `VNRecognizeTextRequest` with `usesCPUOnly = YES`.
- `vision-default`: same Vision request with `usesCPUOnly = NO`.

Comparison removes ASCII whitespace and uppercases ASCII letters only. It then requires exact equality with the complete expected code. It does not extract substrings, repair hyphens, replace OCR characters, or use fuzzy matching. Empty output counts as `miss`; non-empty non-equal output counts as `wrong`.

## Limitations

- Synthetic, clean, black-on-white Core Graphics text is not a production scan corpus. Results do not establish accuracy on skew, blur, handwriting, paper texture, multilingual text, or real devices.
- Vision CPU/default behavior depends on macOS and hardware. `usesCPUOnly` is a Vision request setting, not a system-wide CPU guarantee.
- Vision returned no text in one worker environment but recognized the same generated codes in a direct run. Check the counts before comparing latency. Do not use these measurements to select an automatic labeling engine.
- Tesseract CLI timing includes process startup and CLI setup. Native C API timing excludes initialization because the experiment measures repeated use of a persistent instance.
- The benchmark uses one serial process and does not measure memory, thermal throttling, power, or parallel throughput.
- Homebrew Tesseract and `tessdata` are prerequisites. The lab adds no package or production resource.
