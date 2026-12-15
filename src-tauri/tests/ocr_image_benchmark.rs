//! Opt-in real-engine OCR benchmark. Synthetic PDFs contain raster images only.

use docflow_lib::{
    ocr::NativeOcr,
    operations::process_scans::OcrAdapter,
    rfi_code::{RfiMatch, RfiMethod},
};
use std::{fs, path::PathBuf, time::Instant};
#[cfg(target_os = "macos")]
use std::{path::Path, process::Command, time::Duration};

#[cfg(target_os = "macos")]
const EXPECTED: &str = "AZE-SUN-INT-QMS-RFI-CIV-0064";

#[cfg(target_os = "macos")]
const MAKE_PDFS: &str = r#"
import AppKit
import PDFKit
import Foundation
import CoreGraphics

let root = URL(fileURLWithPath: CommandLine.arguments[1])
let cases: [(String, [String])] = [
    ("valid", ["SUNRISE PROJECT", "INTEC ENERGY SOLUTIONS", "REQUEST FOR INSPECTION (RFI)", "RFI No: AZE-SUN-INT-QMS-RFI-CIV-0064", "FOR THE ATTENTION OF: INSPECTOR", "DISCIPLINE: CIVIL"]),
    ("blank", []),
    ("ambiguous", ["SUNRISE PROJECT", "INTEC ENERGY SOLUTIONS", "REQUEST FOR INSPECTION (RFI)", "RFI No: AZE-SUN-INT-QMS-RFI-CIV-0064", "RFI No: AZE-SUN-INT-QMS-RFI-MEC-0107", "FOR THE ATTENTION OF: INSPECTOR", "DISCIPLINE: CIVIL"])
]
for (name, lines) in cases {
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    guard let context = CGContext(data: nil, width: 1275, height: 1650,
        bitsPerComponent: 8, bytesPerRow: 0, space: colorSpace,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else {
        fatalError("RGB bitmap context creation failed")
    }
    context.setFillColor(NSColor.white.cgColor)
    context.fill(CGRect(x: 0, y: 0, width: 1275, height: 1650))
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    let style = NSMutableParagraphStyle()
    style.lineBreakMode = .byClipping
    let attrs: [NSAttributedString.Key: Any] = [.font: NSFont(name: "Menlo-Bold", size: 40)!, .foregroundColor: NSColor.black, .paragraphStyle: style]
    for (index, line) in lines.enumerated() {
        (line as NSString).draw(at: NSPoint(x: 80, y: 1560 - index * 68), withAttributes: attrs)
    }
    NSGraphicsContext.restoreGraphicsState()
    guard let cgImage = context.makeImage() else {
        fatalError("RGB bitmap creation failed")
    }
    let pageImage = NSImage(cgImage: cgImage, size: NSSize(width: 306, height: 396))
    guard let page = PDFPage(image: pageImage) else {
        fatalError("PDF page creation failed")
    }
    let pdf = PDFDocument()
    pdf.insert(page, at: 0)
    guard pdf.write(to: root.appendingPathComponent("\(name).pdf")) else { fatalError("PDF creation failed") }
}
"#;

#[cfg(target_os = "macos")]
#[test]
#[ignore = "real macOS PDFKit rendering and Tesseract benchmark; run with --ignored --nocapture"]
fn native_ocr_generated_image_pdf_benchmark() {
    let tesseract = tesseract_path();
    assert!(tesseract.is_file(), "Tesseract executable is unavailable");
    let temporary = tempfile::tempdir().expect("temporary benchmark directory should open");
    let generator = temporary.path().join("make-pdfs.swift");
    fs::write(&generator, MAKE_PDFS).expect("write PDF generator");
    let status = Command::new("swift")
        .arg("-module-cache-path")
        .arg(temporary.path().join("swift-module-cache"))
        .arg(&generator)
        .arg(temporary.path())
        .status()
        .expect("Swift should be installed with macOS developer tools");
    assert!(status.success(), "native image-only PDF generation failed");

    let ocr = NativeOcr::with_tesseract(tesseract);
    let mut totals = Totals::default();
    for (name, expected) in [
        ("valid", Some(EXPECTED)),
        ("blank", None),
        ("ambiguous", None),
    ] {
        let path = temporary.path().join(format!("{name}.pdf"));
        assert_image_only(&path);
        let page_started = Instant::now();
        let full = ocr.read_page(&path, 0);
        totals.full_time += page_started.elapsed();
        record(&mut totals, expected, full, false);

        let page_started = Instant::now();
        let fast = ocr.read_cover_page(&path, 0);
        totals.fast_time += page_started.elapsed();
        record(&mut totals, expected, fast, true);
    }
    eprintln!(
        "generated_image_pdf cases=3 full_reads={} fast_cover_reads={} correct={} false_labels={} misses={} errors={} full_ms={} fast_ms={}",
        totals.full_reads,
        totals.fast_reads,
        totals.correct,
        totals.false_labels,
        totals.misses,
        totals.errors,
        totals.full_time.as_millis(),
        totals.fast_time.as_millis(),
    );
    assert_eq!(
        totals.correct, 2,
        "both valid-cover reads must return the exact ID"
    );
    assert_eq!(totals.misses, 4, "blank and ambiguous reads must abstain");
    assert_eq!(
        totals.false_labels, 0,
        "blank and ambiguous covers must not gain labels"
    );
    assert_eq!(totals.errors, 0, "all generated pages should complete OCR");
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct Totals {
    full_reads: usize,
    fast_reads: usize,
    correct: usize,
    false_labels: usize,
    misses: usize,
    errors: usize,
    full_time: Duration,
    fast_time: Duration,
}

#[cfg(target_os = "macos")]
fn record(
    totals: &mut Totals,
    expected: Option<&str>,
    result: Result<
        docflow_lib::operations::process_scans::OcrRead,
        docflow_lib::operations::process_scans::OcrFailure,
    >,
    fast: bool,
) {
    if fast {
        totals.fast_reads += 1;
    } else {
        totals.full_reads += 1;
    }
    match result {
        Ok(read) if read.matched.method == RfiMethod::Miss => totals.misses += 1,
        Ok(read) => {
            if Some(read.matched.code.as_str()) == expected
                && read.matched.method == RfiMethod::Strict
            {
                totals.correct += 1;
            } else {
                totals.false_labels += 1;
            }
        }
        Err(_) => totals.errors += 1,
    }
}

#[cfg(target_os = "macos")]
fn assert_image_only(path: &Path) {
    let bytes = fs::read(path).expect("generated PDF should be readable");
    for decoy in [
        "REQUEST FOR INSPECTION",
        EXPECTED,
        "AZE-SUN-INT-QMS-RFI-MEC-0107",
    ] {
        assert!(
            !bytes
                .windows(decoy.len())
                .any(|window| window == decoy.as_bytes()),
            "PDF must not contain searchable text"
        );
    }
}

fn tesseract_path() -> PathBuf {
    std::env::var_os("DOCFLOW_TESSERACT")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/bin/tesseract"))
}

#[test]
#[ignore = "explicitly consented local corpus; set DOCFLOW_OCR_BENCHMARK_MANIFEST and DOCFLOW_TESSERACT"]
fn native_ocr_labeled_pdf_corpus_benchmark() {
    let manifest = std::env::var_os("DOCFLOW_OCR_BENCHMARK_MANIFEST")
        .expect("set DOCFLOW_OCR_BENCHMARK_MANIFEST to a consented corpus");
    let manifest = PathBuf::from(manifest);
    let tesseract = tesseract_path();
    assert!(tesseract.is_file(), "Tesseract executable is unavailable");
    let entries = fs::read_to_string(&manifest)
        .expect("corpus manifest should be readable")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_corpus_entry)
        .collect::<Vec<_>>();
    assert!(
        !entries.is_empty(),
        "corpus manifest should contain labeled PDFs"
    );
    let ocr = NativeOcr::with_tesseract(tesseract);
    let mut correct = 0;
    let mut abstentions = 0;
    let mut misses = 0;
    let mut false_labels = 0;
    let mut errors = 0;
    let started = Instant::now();
    for (path, expected) in &entries {
        assert!(
            path.is_absolute(),
            "corpus paths must be explicit absolute paths"
        );
        assert!(path.is_file(), "corpus PDF is unavailable");
        match ocr.read_page(path, 0) {
            Ok(read) if read.matched.method == RfiMethod::Miss && expected.is_none() => {
                abstentions += 1
            }
            Ok(read) if read.matched.method == RfiMethod::Miss => misses += 1,
            Ok(read)
                if Some(read.matched.code.as_str()) == expected.as_deref()
                    && read.matched.method == RfiMethod::Strict =>
            {
                correct += 1
            }
            Ok(_) => false_labels += 1,
            Err(_) => errors += 1,
        }
    }
    eprintln!(
        "labeled_pdf_corpus files={} correct={} expected_abstentions={abstentions} misses={} false_labels={} errors={} elapsed_ms={}",
        entries.len(),
        correct,
        misses,
        false_labels,
        errors,
        started.elapsed().as_millis()
    );
    assert_eq!(
        false_labels, 0,
        "corpus labels must match exact strict OCR IDs"
    );
    assert_eq!(errors, 0, "corpus PDFs must complete OCR");
    let labeled = entries.iter().filter(|(_, label)| label.is_some()).count();
    assert!(
        labeled > 0 && correct * 100 >= labeled * 95,
        "exact coverage below 95% or no positive labels"
    );
}

fn parse_corpus_entry(line: &str) -> (PathBuf, Option<String>) {
    let (path, label) = line
        .split_once('\t')
        .expect("each manifest row must be absolute_path<TAB>RFI_ID_or_dash");
    let expected = if label == "-" {
        None
    } else {
        let parsed: RfiMatch = docflow_lib::rfi_code::find(label);
        assert_eq!(
            parsed.method,
            RfiMethod::Strict,
            "expected label must be exact uppercase ASCII RFI ID"
        );
        assert!(parsed.code == label, "expected label must be canonical");
        Some(label.to_string())
    };
    (PathBuf::from(path), expected)
}
