use docflow_lib::naming::{filename_for, flat_target_for, folder_for, target_for};
use docflow_lib::ocr::NativeOcr;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use docflow_lib::ocr::{image_pdf_from_png, render_first_page_png};
use docflow_lib::operations::process_scans::{
    FAST_COVER_OPERATION_ID, OcrAdapter, OcrFailure, OcrRead, ProcessScansParams,
    preview_fast_covers,
};
use docflow_lib::rfi_code::{RfiMethod, canonical, canonical_and_find, find};
use docflow_lib::{
    fs_ops::FilesystemAuthority,
    paths::{CallerIdentity, GrantAccess, GrantScope},
    plan_store::{BackendOrigin, PlanBinding},
    review::{ReviewAction, ReviewDecision, preview as review_preview, scan as review_scan},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn rfi_matching_preserves_nfc_uppercase_and_the_strict_anchor() {
    let strict = find(concat!(
        "REQUEST FOR INSPECTION 18.02.2026 REI N0 ",
        "AZE-SUN-INT-QMS-ITP-MEC-0001 ... ",
        "AZE-SUN-INT-ENG-STR-DRG-0901 ... ",
        "aze-sun-int-qms-rfi-mec-0107"
    ));
    assert_eq!(strict.code, "AZE-SUN-INT-QMS-RFI-MEC-0107");
    assert_eq!(strict.method, RfiMethod::Strict);
    assert_eq!(strict.confidence, 1.0);

    for damaged in [
        "AZE-SUN-INT-QMS-RFI-MEC-O1O7",
        "AZE-SUN-INT-QMS-RFI-MEC-Ol07",
        "4ZE-SUN-1NT-QMS-RFI-MEC-0107",
    ] {
        let repaired = find(damaged);
        assert_eq!(repaired.code, "AZE-SUN-INT-QMS-RFI-MEC-0107");
        assert_eq!(repaired.method, RfiMethod::Repaired);
    }
    let recovered_discipline = find("AZE-SUN-INT-QMS-RFI-CV-0064");
    assert_eq!(
        recovered_discipline.method,
        RfiMethod::Miss,
        "two-letter CV must not be corrected"
    );
    assert!(!recovered_discipline.ok());
    let fuzzy = find("AZE-SUN-INT-QMX-RFI-MEC-0107");
    assert_eq!(fuzzy.method, RfiMethod::Fuzzy);
    assert_eq!(fuzzy.confidence, 0.9);
    assert!(!find("AZE-SUN-INT-QMS-ITP-MEC-0001").ok());
    assert!(!find("AZE-SUN-INT-ENG-STR-DRG-0901 S-205").ok());
    assert_eq!(canonical("I\u{0307}NT"), "İNT");
}

#[test]
fn canonical_parser_accepts_only_supported_disciplines_and_does_not_fuzzy_repair_discipline() {
    use docflow_lib::rfi_code::exact_codes;

    for discipline in ["CIV", "MEC", "ELE", "PRC"] {
        let code = format!("AZE-SUN-INT-QMS-RFI-{discipline}-1234");
        assert_eq!(find(&code).method, RfiMethod::Strict, "{code}");
        assert!(exact_codes(&code).contains(&code));
    }
    for discipline in ["ARC", "INS", "PIP", "STR", "TEL", "CV", "CLV"] {
        let code = format!("AZE-SUN-INT-QMS-RFI-{discipline}-1234");
        assert_eq!(find(&code).method, RfiMethod::Miss, "{code}");
        assert!(exact_codes(&code).is_empty(), "{code}");
    }
}

#[test]
fn rfi_matching_recovers_a_number_wrapped_after_the_final_anchor_hyphen() {
    let wrapped = find("RFI No: AZE-SUN-INT-QMS-RFI-CIV-\n0064");
    let blank_line = find("RFI No: AZE-SUN-INT-QMS-RFI-CIV-\r\n \r\n0064");

    assert_eq!(wrapped.code, "AZE-SUN-INT-QMS-RFI-CIV-0064");
    assert_eq!(wrapped.method, RfiMethod::Strict);
    assert_eq!(wrapped.confidence, 1.0);
    assert_eq!(blank_line.code, wrapped.code);
    assert!(
        !find("AZE-SUN-INT-QMS-RFI-CIV-\nRemarks 0064").ok(),
        "unrelated text must not be joined into a false RFI label"
    );
    assert!(
        !find("AZE-SUN-INT-QMS-RFI-CIV-\n\n\n0064").ok(),
        "wrapped recovery must not cross more than one blank line"
    );
    for malformed in [
        "AZE-SUN-INT-QMS-RFI-CIV-00645",
        "AZE-SUN-INT-QMS-RFI-CIV-٠٠٦٤",
        "AZE-SUN-INT-QMS-RFI-CIV-0064٥",
        "AZE-SUN-INT-QMS-RFI-CIV-\n00645",
        "AZE-SUN-INT-QMS-RFI-CIV-\n٠٠٦٤",
    ] {
        assert!(
            !find(malformed).ok(),
            "RFI numbers must be exactly four ASCII digits: {malformed}"
        );
    }
    assert_eq!(
        find("AZE-SUN-INT-QMS-RFI-CIV-0064REQUEST").code,
        "AZE-SUN-INT-QMS-RFI-CIV-0064",
        "OCR-concatenated trailing letters remain valid"
    );
    assert_eq!(
        find("AZE-SUN-INT-QMS-RFI-CIV-00645 AZE-SUN-INT-QMS-RFI-MEC-0107").code,
        "AZE-SUN-INT-QMS-RFI-MEC-0107",
        "a malformed candidate must not hide a later valid code"
    );
}

#[test]
fn rfi_matching_accepts_bounded_line_wraps_between_exact_code_segments() {
    for wrapped in [
        "AZE-SUN-INT-QMS-RFI-\nMEC-0765",
        "AZE-SUN-INT-QMS-RFI-MEC\n-0765",
        "AZE-SUN-INT-QMS-\r\nRFI-MEC-0765",
        "AZE - SUN-INT-QMS-RFI-MEC-0765",
    ] {
        let matched = find(wrapped);
        assert_eq!(matched.code, "AZE-SUN-INT-QMS-RFI-MEC-0765", "{wrapped}");
        assert_eq!(matched.method, RfiMethod::Strict, "{wrapped}");
    }
    assert!(
        !find("AZE-SUN-INT-QMS-\n\nRFI-\nMEC-0765").ok(),
        "exact recovery must not join more than two line breaks"
    );
}

#[test]
fn canonical_rfi_matching_exposes_the_single_normalized_value() {
    let (normalized, matched) = canonical_and_find("aze-sun-int-qms-rfi-civ-0064");

    assert_eq!(normalized, "AZE-SUN-INT-QMS-RFI-CIV-0064");
    assert_eq!(matched.code, normalized);
    assert_eq!(matched.method, RfiMethod::Strict);
}

#[test]
fn slice5_shared_rfi_and_naming_fixture_matches_the_frozen_compatibility_oracle() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/slice5_rfi_naming.json")).unwrap();
    for case in fixture["rfiCases"].as_array().unwrap() {
        let matched = find(case["input"].as_str().unwrap());
        assert_eq!(
            matched.code,
            case["code"].as_str().unwrap(),
            "{}",
            case["name"]
        );
        assert_eq!(
            matched.discipline,
            case["discipline"].as_str().unwrap(),
            "{}",
            case["name"]
        );
        assert_eq!(
            matched.number,
            case["number"].as_str().unwrap(),
            "{}",
            case["name"]
        );
        let method = match matched.method {
            RfiMethod::Strict => "strict",
            RfiMethod::Repaired => "repaired",
            RfiMethod::OcrAlias => "ocr_alias",
            RfiMethod::Fuzzy => "fuzzy",
            RfiMethod::Miss => "miss",
        };
        assert_eq!(method, case["method"].as_str().unwrap(), "{}", case["name"]);
        assert_eq!(
            matched.confidence,
            case["confidence"].as_f64().unwrap(),
            "{}",
            case["name"]
        );
    }

    let root = std::path::Path::new("fixture-root");
    for case in fixture["namingCases"].as_array().unwrap() {
        let code = case["code"].as_str().unwrap();
        assert_eq!(filename_for(code), case["filename"].as_str().unwrap());
        assert_eq!(
            folder_for(root, code),
            root.join(case["folder"].as_str().unwrap())
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn native_pdf_adapter_never_trusts_searchable_text_without_visible_page_ocr() {
    let fixture = tempfile::TempDir::new().unwrap();
    let pdf = fixture.path().join("searchable.pdf");
    write_text_pdf(
        &pdf,
        "REQUEST FOR INSPECTION AZE-SUN-INT-QMS-RFI-CIV-0064 searchable text layer",
    );
    let adapter = NativeOcr::with_tesseract("/path/that/must/not/be-needed");

    let error = adapter
        .read(&pdf)
        .expect_err("searchable text alone must not authorize an RFI label");

    assert_eq!(error, OcrFailure::EngineMissing);
    assert_eq!(
        adapter.read_cover_page(&pdf, 0),
        Err(OcrFailure::EngineMissing),
        "fast cover mode must require visible-page OCR too"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn searchable_text_decoys_never_become_false_rfi_labels() {
    let fixture = tempfile::TempDir::new().unwrap();
    let pdf = fixture.path().join("decoys.pdf");
    write_text_pdf(
        &pdf,
        "AZE-SUN-INT-QMS-ITP-MEC-0001 AZE-SUN-INT-ENG-STR-DRG-0901 decoy text only",
    );

    let error = NativeOcr::with_tesseract("/missing/tesseract")
        .read(&pdf)
        .expect_err("decoys must not pass the strict -RFI- anchor");

    assert_eq!(error, OcrFailure::EngineMissing);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn native_image_only_pdf_runs_through_platform_renderer_and_real_tesseract() {
    let configured = std::env::var_os("DOCFLOW_TESSERACT")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file());
    #[cfg(target_os = "macos")]
    let default_tesseract = std::path::PathBuf::from("/opt/homebrew/bin/tesseract");
    #[cfg(target_os = "windows")]
    let default_tesseract =
        std::path::PathBuf::from(r"C:\Program Files\Tesseract-OCR\tesseract.exe");
    let tesseract = configured.clone().unwrap_or(default_tesseract);
    if !tesseract.is_file() && std::env::var_os("DOCFLOW_REQUIRE_REAL_OCR").is_some() {
        panic!("required real OCR fixture has no Tesseract executable");
    }
    if !tesseract.is_file() {
        eprintln!("real OCR fixture skipped: local Tesseract is unavailable");
        return;
    }
    let fixture = tempfile::tempdir().unwrap();
    let image_only = std::env::var_os("DOCFLOW_NATIVE_OCR_SMOKE_PDF")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file())
        .unwrap_or_else(|| {
            let searchable = fixture.path().join("source.pdf");
            let raster = fixture.path().join("first-page.png");
            let image_only = fixture.path().join("image-only.pdf");
            write_text_pdf(
                &searchable,
                "AZE-SUN-INT-QMS-RFI-CIV-0064 REQUEST FOR INSPECTION NATIVE OCR FIXTURE",
            );
            render_first_page_png(&searchable, &raster, 300).unwrap();
            image_pdf_from_png(&raster, &image_only).unwrap();
            image_only
        });

    let adapter = NativeOcr::with_tesseract(tesseract);
    let read = adapter
        .read(&image_only)
        .expect("image-only PDF should use the real packaged-shape OCR adapter");

    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-CIV-0064");
    assert_eq!(read.matched.method, RfiMethod::Strict);
    assert!(read.source.starts_with("ocr:consensus:"), "{}", read.source);

    for (name, heading, expected) in [
        ("cover", "REQUEST FOR INSPECTION", "confirmed:verified:"),
        (
            "checklist",
            "PILE RAMMING INSTALLATION CHECKLIST",
            "attachment:pile-ramming",
        ),
    ] {
        let text = fixture.path().join(format!("{name}-text.pdf"));
        let raster = fixture.path().join(format!("{name}.png"));
        let scan = fixture.path().join(format!("{name}.pdf"));
        write_text_pdf(
            &text,
            &format!("SUNRISE PROJECT\n{heading}\nRFI No: AZE-SUN-INT-QMS-RFI-MEC-0102"),
        );
        render_first_page_png(&text, &raster, 300).unwrap();
        image_pdf_from_png(&raster, &scan).unwrap();
        let read = adapter.read_cover_page(&scan, 0).unwrap();
        assert!(
            read.source
                .starts_with(&format!("ocr:fast-cover:{expected}")),
            "{name}: {}",
            read.source
        );
        assert_eq!(read.matched.ok(), name == "cover");
    }
}

#[test]
#[ignore = "requires an operator-supplied Process Scans PDF"]
fn operator_process_scan_pdf_matches_the_expected_exact_rfi() {
    let path = std::env::var_os("DOCFLOW_OPERATOR_PROCESS_SCAN_PDF")
        .map(std::path::PathBuf::from)
        .expect("DOCFLOW_OPERATOR_PROCESS_SCAN_PDF is required");
    let expected = std::env::var("DOCFLOW_OPERATOR_PROCESS_SCAN_RFI")
        .expect("DOCFLOW_OPERATOR_PROCESS_SCAN_RFI is required");

    let ocr = std::env::var_os("DOCFLOW_OPERATOR_TESSERACT")
        .map_or_else(NativeOcr::discover, NativeOcr::with_tesseract);
    let read = ocr.read(&path).unwrap();

    assert_eq!(read.matched.code, expected, "source={}", read.source);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn write_text_pdf(path: &std::path::Path, text: &str) {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
        .replace('\n', ") Tj T* (");
    let stream = format!("BT /F1 18 Tf 25 TL 36 700 Td ({escaped}) Tj ET\n");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).unwrap();
}

struct MissingOcr;

impl OcrAdapter for MissingOcr {
    fn read(&self, _path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        Err(OcrFailure::EngineMissing)
    }

    fn diagnostics(&self) -> String {
        "tesseract: unavailable".to_string()
    }
}

struct FixtureOcr;

impl OcrAdapter for FixtureOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        if path.file_name().and_then(|name| name.to_str()) == Some("broken.pdf") {
            return Err(OcrFailure::Document(
                "cannot open broken document".to_string(),
            ));
        }
        Ok(OcrRead {
            matched: find("AZE-SUN-INT-QMS-RFI-CIV-0064"),
            source: "fixture-text-layer".to_string(),
        })
    }

    fn diagnostics(&self) -> String {
        "fixture OCR available".to_string()
    }
}

struct PageFixtureOcr(Vec<String>);

impl OcrAdapter for PageFixtureOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }

    fn supports_page_scan(&self) -> bool {
        true
    }

    fn read_page(&self, _path: &std::path::Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        let text = self
            .0
            .get(page_index)
            .ok_or_else(|| OcrFailure::Document("fixture page index out of range".to_string()))?;
        if text == "[unreadable]" {
            return Err(OcrFailure::Document(
                "fixture page is unreadable".to_string(),
            ));
        }
        Ok(OcrRead {
            matched: if text == "[ambiguous]" {
                find("")
            } else if text == "[low-confidence]" {
                docflow_lib::rfi_code::RfiMatch {
                    code: "AZE-SUN-INT-QMS-RFI-CIV-0065".to_string(),
                    discipline: "CIV".to_string(),
                    number: "0065".to_string(),
                    method: RfiMethod::Strict,
                    confidence: 0.79,
                }
            } else if text == "[repaired]" {
                docflow_lib::rfi_code::RfiMatch {
                    code: "AZE-SUN-INT-QMS-RFI-CIV-0066".to_string(),
                    discipline: "CIV".to_string(),
                    number: "0066".to_string(),
                    method: RfiMethod::Repaired,
                    confidence: 0.9,
                }
            } else {
                find(text)
            },
            source: if text == "[ambiguous]" {
                "ocr:ambiguous-or-unconfirmed:test".to_string()
            } else {
                "page-fixture".to_string()
            },
        })
    }

    fn diagnostics(&self) -> String {
        "page fixture OCR".to_string()
    }
}

struct FastCoverFixtureOcr(Vec<&'static str>);

impl OcrAdapter for FastCoverFixtureOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }

    fn supports_page_scan(&self) -> bool {
        true
    }

    fn read_page(&self, _path: &std::path::Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        let text = self
            .0
            .get(page_index)
            .ok_or_else(|| OcrFailure::Document("fixture page index out of range".to_string()))?;
        Ok(OcrRead {
            matched: find(text),
            source: "full-page-fixture".to_string(),
        })
    }

    fn read_cover_page(
        &self,
        _path: &std::path::Path,
        page_index: usize,
    ) -> Result<OcrRead, OcrFailure> {
        let text = self
            .0
            .get(page_index)
            .ok_or_else(|| OcrFailure::Document("fixture page index out of range".to_string()))?;
        let source = match *text {
            "[continuation]" => "ocr:fast-cover:no-cover-signal",
            "[pile-ramming]" => "ocr:fast-cover:attachment:pile-ramming",
            "[uncertain-cover]" => "ocr:fast-cover:uncertain:fixture",
            _ => "ocr:fast-cover:confirmed:fixture",
        };
        Ok(OcrRead {
            matched: find(text),
            source: source.to_string(),
        })
    }

    fn diagnostics(&self) -> String {
        "fast-cover fixture OCR".to_string()
    }
}

struct CountingPageOcr {
    page_reads: [AtomicUsize; 3],
    orientation_reads: [AtomicUsize; 3],
    ocr_alias: bool,
}

impl OcrAdapter for CountingPageOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }

    fn supports_page_scan(&self) -> bool {
        true
    }

    fn supports_orientation(&self) -> bool {
        true
    }

    fn detect_orientation(
        &self,
        _path: &std::path::Path,
        page_index: usize,
    ) -> Result<docflow_lib::operations::pdf_orientation::OrientationDetection, String> {
        let count = self
            .orientation_reads
            .get(page_index)
            .ok_or_else(|| "fixture orientation index out of range".to_string())?;
        count.fetch_add(1, Ordering::Relaxed);
        Ok(
            docflow_lib::operations::pdf_orientation::OrientationDetection {
                rotate_clockwise: 0,
                confidence: 1.0,
                method: "fixture".to_string(),
            },
        )
    }

    fn read_page(&self, _path: &std::path::Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        let count = self
            .page_reads
            .get(page_index)
            .ok_or_else(|| OcrFailure::Document("fixture page index out of range".to_string()))?;
        count.fetch_add(1, Ordering::Relaxed);
        let mut matched = if page_index == 0 {
            find("AZE-SUN-INT-QMS-RFI-CIV-0064")
        } else {
            find("")
        };
        if page_index == 0 && self.ocr_alias {
            matched.method = docflow_lib::rfi_code::RfiMethod::OcrAlias;
        }
        let source = if page_index == 0 && self.ocr_alias {
            format!("ocr:fixture-page-{}:alias:CLV->CIV", page_index + 1)
        } else {
            format!("ocr:fixture-page-{}", page_index + 1)
        };
        Ok(OcrRead { matched, source })
    }

    fn diagnostics(&self) -> String {
        "counting page OCR".to_string()
    }
}

fn write_multi_page_pdf(path: &std::path::Path, page_count: usize) {
    write_multi_page_pdf_with_catalog_features(path, page_count, false, None, false, None);
}

fn write_multi_page_pdf_with_metadata_and_empty_outlines(
    path: &std::path::Path,
    page_count: usize,
) {
    write_multi_page_pdf_with_catalog_features(path, page_count, true, Some(0), false, None);
}

fn write_multi_page_pdf_with_nonempty_outlines(path: &std::path::Path, page_count: usize) {
    write_multi_page_pdf_with_catalog_features(path, page_count, false, Some(1), false, None);
}

fn write_multi_page_pdf_with_catalog_features(
    path: &std::path::Path,
    page_count: usize,
    metadata: bool,
    outline_count: Option<usize>,
    indirect_metadata_length: bool,
    inherited_rotation: Option<i64>,
) {
    let mut catalog = "<< /Type /Catalog /Pages 2 0 R".to_string();
    let metadata_id = page_count * 2 + 4;
    let outlines_id = metadata_id + usize::from(metadata);
    if metadata {
        catalog.push_str(&format!(" /Metadata {metadata_id} 0 R"));
    }
    if outline_count.is_some() {
        catalog.push_str(&format!(" /Outlines {outlines_id} 0 R"));
    }
    catalog.push_str(" >>");
    let mut objects = vec![
        catalog,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count}{} >>",
            (0..page_count)
                .map(|index| format!("{} 0 R", index + 3))
                .collect::<Vec<_>>()
                .join(" "),
            inherited_rotation
                .map(|rotation| format!(" /Rotate {rotation}"))
                .unwrap_or_default()
        ),
    ];
    for page in 0..page_count {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 {} 0 R >> >> /Contents {} 0 R >>",
            page_count + 3,
            page_count + 4 + page
        ));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    for page in 0..page_count {
        let stream = format!("BT /F1 18 Tf 36 700 Td (PAGE {page}) Tj ET\n");
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    if metadata {
        let metadata = "<x:xmpmeta><rdf:RDF/></x:xmpmeta>";
        let length = if indirect_metadata_length {
            format!("{} 0 R", objects.len() + 2)
        } else {
            metadata.len().to_string()
        };
        objects.push(format!(
            "<< /Type /Metadata /Subtype /XML /Length {length} >>\nstream\n{metadata}\nendstream"
        ));
        if indirect_metadata_length {
            objects.push(metadata.len().to_string());
        }
    }
    if let Some(outline_count) = outline_count {
        if outline_count == 0 {
            objects.push("<< /Type /Outlines /Count 0 >>".to_string());
        } else {
            let item_id = outlines_id + 1;
            objects.push(format!(
                "<< /Type /Outlines /Count {outline_count} /First {item_id} 0 R /Last {item_id} 0 R >>"
            ));
            objects.push(format!(
                "<< /Title (Bookmark) /Parent {outlines_id} 0 R /Dest [3 0 R /Fit] >>"
            ));
        }
    }
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn combined_scan_splits_ordered_rf_is_into_discipline_folders_and_undoes() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let trash = fixture.path().join("app-data/trash");
    let journal = fixture.path().join("journal");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let combined = source.join("batch.pdf");
    write_multi_page_pdf(&combined, 5);
    let codes = [
        "AZE-SUN-INT-QMS-RFI-CIV-0064",
        "",
        "AZE-SUN-INT-QMS-RFI-MEC-0072",
        "AZE-SUN-INT-QMS-RFI-ELE-0080",
        "AZE-SUN-INT-QMS-RFI-PRC-0091",
    ];
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: Some(trash.clone()),
        },
        &PageFixtureOcr(codes.iter().map(std::string::ToString::to_string).collect()),
        |_| {},
        || false,
    )
    .unwrap();
    assert!(combined.is_file(), "Preview must not move the input");
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
    let extracts = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    assert_eq!(extracts.len(), 4);
    assert_eq!(extracts[0].meta["pageIndexes"], json!([0, 1]));
    assert!(has_path_component(
        extracts[0].dst.as_deref().unwrap(),
        "CIV"
    ));
    assert!(has_path_component(
        extracts[1].dst.as_deref().unwrap(),
        "MEC"
    ));
    assert!(has_path_component(
        extracts[2].dst.as_deref().unwrap(),
        "ELE"
    ));
    assert!(has_path_component(
        extracts[3].dst.as_deref().unwrap(),
        "PRC"
    ));

    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let scope = GrantScope::new("owner-1", "session-1", "batch-1", FAST_COVER_OPERATION_ID);
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let trash_grant = authority
        .issue_grant(&scope, &trash, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![
                    source_grant.grant_id,
                    destination_grant.grant_id,
                    trash_grant.grant_id,
                ],
            ),
            plan,
        )
        .unwrap();
    let caller = CallerIdentity::new("owner-1", "session-1");
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();
    assert_eq!(applied.failed, 0, "{:?}", applied.errors);
    assert!(!combined.exists());
    assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 1);

    let trashed_source = std::fs::read_dir(&trash)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let source_facts = docflow_lib::pdf::inspect(&trashed_source).unwrap();
    let expected_pages = [
        ("CIV", "AZE-SUN-INT-QMS-RFI-CIV-0064", vec![0, 1]),
        ("MEC", "AZE-SUN-INT-QMS-RFI-MEC-0072", vec![2]),
        ("ELE", "AZE-SUN-INT-QMS-RFI-ELE-0080", vec![3]),
        ("PRC", "AZE-SUN-INT-QMS-RFI-PRC-0091", vec![4]),
    ];
    for (discipline, code, page_indexes) in expected_pages {
        let output = destination
            .join(discipline)
            .join(code)
            .join(filename_for(code));
        let output_facts = docflow_lib::pdf::inspect(&output).unwrap();
        assert_eq!(output_facts.page_count, page_indexes.len());
        for (actual, index) in output_facts.pages.iter().zip(page_indexes) {
            assert_eq!(actual.content_hash, source_facts.pages[index].content_hash);
        }
    }

    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(combined.is_file());
    assert!(std::fs::read_dir(&trash).unwrap().next().is_none());
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
}

#[test]
fn uncertain_pages_between_confirmed_covers_stay_with_the_current_rfi() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let combined = source.join("uncertain.pdf");
    write_multi_page_pdf(&combined, 4);
    let ocr = PageFixtureOcr(vec![
        "AZE-SUN-INT-QMS-RFI-CIV-0064".to_string(),
        "[ambiguous]".to_string(),
        String::new(),
        "AZE-SUN-INT-QMS-RFI-MEC-0010".to_string(),
    ]);
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &ocr,
        |_| {},
        || false,
    )
    .unwrap();
    let extracted = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    assert_eq!(extracted.len(), 2);
    assert_eq!(extracted[0].meta["pageIndexes"], json!([0, 1, 2]));
    assert_eq!(extracted[1].meta["pageIndexes"], json!([3]));
    assert!(plan.warnings.is_empty());
    assert!(
        extracted
            .iter()
            .all(|step| !step.dst.as_deref().unwrap().contains("_review"))
    );
}

#[test]
fn long_continuation_run_is_split_only_at_the_next_confirmed_cover() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let combined = source.join("batch.pdf");
    write_multi_page_pdf(&combined, 25);
    let mut pages = vec!["AZE-SUN-INT-QMS-RFI-CIV-0064".to_string()];
    pages.extend((0..22).map(|index| match index % 3 {
        0 => "[ambiguous]".to_string(),
        1 => "[low-confidence]".to_string(),
        _ => "[repaired]".to_string(),
    }));
    pages.push("AZE-SUN-INT-QMS-RFI-MEC-0010".to_string());
    pages.push("[unreadable]".to_string());

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &PageFixtureOcr(pages),
        |_| {},
        || false,
    )
    .unwrap();
    let extracted = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    assert_eq!(extracted.len(), 2);
    assert_eq!(
        extracted[0].meta["pageIndexes"],
        json!((0..23).collect::<Vec<_>>())
    );
    assert_eq!(extracted[1].meta["pageIndexes"], json!([23, 24]));
    assert!(plan.warnings.is_empty());
}

#[test]
fn pages_before_the_first_confirmed_cover_remain_in_review() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    write_multi_page_pdf(&source.join("batch.pdf"), 3);

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &PageFixtureOcr(vec![
            "[ambiguous]".to_string(),
            String::new(),
            "AZE-SUN-INT-QMS-RFI-MEC-0010".to_string(),
        ]),
        |_| {},
        || false,
    )
    .unwrap();
    let extracted = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    assert_eq!(extracted.len(), 2);
    let cover = extracted
        .iter()
        .find(|step| step.meta["pageIndexes"] == json!([2]))
        .unwrap();
    let leading_review = extracted
        .iter()
        .find(|step| step.meta["pageIndexes"] == json!([0, 1]))
        .unwrap();
    assert!(!cover.dst.as_deref().unwrap().contains("_review"));
    assert!(leading_review.dst.as_deref().unwrap().contains("_review"));
}

#[test]
fn fast_cover_reviews_out_of_order_pile_ramming_without_splitting_mec_attachments() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir(&source).unwrap();
    std::fs::create_dir(&destination).unwrap();
    write_multi_page_pdf(&source.join("stack.pdf"), 6);
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FastCoverFixtureOcr(vec![
            "AZE-SUN-INT-QMS-RFI-CIV-0101",
            "[continuation]",
            "[pile-ramming]",
            "[continuation]",
            "AZE-SUN-INT-QMS-RFI-MEC-0102",
            "[pile-ramming]",
        ]),
        |_| {},
        || false,
    )
    .unwrap();

    assert!(plan.warnings.iter().any(|warning| {
        warning.key == "warn.rfi.fastScan.unmatchedChecklist"
            && warning.subject.ends_with("pages 3-4")
    }));
    for (pages, output) in [
        (json!([0, 1]), "AZE-SUN-INT-QMS-RFI-CIV-0101"),
        (json!([2, 3]), "_review"),
        (json!([4, 5]), "AZE-SUN-INT-QMS-RFI-MEC-0102"),
    ] {
        assert!(plan.steps.iter().any(|step| {
            step.meta.get("pageIndexes") == Some(&pages)
                && step.dst.as_deref().is_some_and(|dst| dst.contains(output))
        }));
    }
}

#[test]
fn fast_cover_operation_keeps_continuations_and_reviews_uncertain_cover_boundaries() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let trash = fixture.path().join("app-data/trash");
    let journal = fixture.path().join("journal");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let combined = source.join("stack.pdf");
    write_multi_page_pdf(&combined, 5);

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: Some(trash.clone()),
        },
        &FastCoverFixtureOcr(vec![
            "AZE-SUN-INT-QMS-RFI-CIV-0064",
            "[continuation]",
            "[uncertain-cover]",
            "AZE-SUN-INT-QMS-RFI-MEC-0765",
            "[continuation]",
        ]),
        |_| {},
        || false,
    )
    .unwrap();

    assert_eq!(plan.op_id, FAST_COVER_OPERATION_ID);
    assert!(combined.is_file(), "Preview must not move the input");
    let extracted = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    let civil = extracted
        .iter()
        .find(|step| step.meta["pageIndexes"] == json!([0, 1]))
        .expect("continuation stays with first confirmed cover");
    let uncertain = extracted
        .iter()
        .find(|step| step.meta["pageIndexes"] == json!([2]))
        .expect("uncertain possible cover starts a Review group");
    let mechanical = extracted
        .iter()
        .find(|step| step.meta["pageIndexes"] == json!([3, 4]))
        .expect("next confirmed cover starts next RFI group");
    assert!(!civil.dst.as_deref().unwrap().contains("_review"));
    assert!(uncertain.dst.as_deref().unwrap().contains("_review"));
    assert!(!mechanical.dst.as_deref().unwrap().contains("_review"));
    let civil_output = std::path::PathBuf::from(civil.dst.as_deref().unwrap());
    let review_output = std::path::PathBuf::from(uncertain.dst.as_deref().unwrap());
    let mechanical_output = std::path::PathBuf::from(mechanical.dst.as_deref().unwrap());

    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let scope = GrantScope::new(
        "owner-1",
        "session-1",
        "fast-cover",
        FAST_COVER_OPERATION_ID,
    );
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let trash_grant = authority
        .issue_grant(&scope, &trash, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![
                    source_grant.grant_id,
                    destination_grant.grant_id,
                    trash_grant.grant_id,
                ],
            ),
            plan,
        )
        .unwrap();
    let caller = CallerIdentity::new("owner-1", "session-1");
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();
    assert_eq!(applied.failed, 0, "{:?}", applied.errors);
    assert!(!combined.exists());
    assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 1);
    assert!(civil_output.is_file());
    assert!(review_output.is_file());
    assert!(mechanical_output.is_file());

    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(combined.is_file());
    assert!(std::fs::read_dir(&trash).unwrap().next().is_none());
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
}

#[test]
fn fast_cover_creates_missing_rfi_folder_when_destination_has_other_rfi_folders() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let journal = fixture.path().join("journal");
    std::fs::create_dir_all(&source).unwrap();
    let existing_folder = destination.join("CIV/AZE-SUN-INT-QMS-RFI-CIV-1286");
    std::fs::create_dir_all(&existing_folder).unwrap();
    let combined = source.join("stack.pdf");
    write_multi_page_pdf(&combined, 2);

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FastCoverFixtureOcr(vec!["AZE-SUN-INT-QMS-RFI-CIV-0064", "[continuation]"]),
        |_| {},
        || false,
    )
    .unwrap();

    let expected_destination = std::fs::canonicalize(&destination).unwrap();
    let folder = expected_destination.join("CIV/AZE-SUN-INT-QMS-RFI-CIV-0064");
    let target = target_for(
        &expected_destination.join("CIV"),
        "AZE-SUN-INT-QMS-RFI-CIV-0064",
    );
    assert!(plan.steps.iter().any(|step| {
        step.kind == docflow_lib::contracts::StepKind::Mkdir
            && step.dst.as_deref() == Some(folder.to_string_lossy().as_ref())
    }));
    assert!(plan.steps.iter().any(|step| {
        step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract
            && step.dst.as_deref() == Some(target.to_string_lossy().as_ref())
    }));
    assert!(
        !plan
            .warnings
            .iter()
            .any(|warning| warning.key == "warn.unknown_rfi_folder")
    );

    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let scope = GrantScope::new(
        "owner-1",
        "session-1",
        "fast-cover-folder",
        FAST_COVER_OPERATION_ID,
    );
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let caller = CallerIdentity::new("owner-1", "session-1");
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();
    assert_eq!(applied.failed, 0, "{:?}", applied.errors);
    assert!(target.is_file());
    assert_eq!(docflow_lib::pdf::inspect(&target).unwrap().page_count, 2);
    assert!(existing_folder.is_dir());
    assert!(combined.is_file());

    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(
        existing_folder.is_dir(),
        "pre-existing RFI folder survives Undo"
    );
    assert!(
        !folder.exists(),
        "Undo removes only the new empty RFI folder"
    );
    assert!(!target.exists());
    assert!(combined.is_file());
}

#[test]
fn single_rfi_mode_ocr_reads_only_page_zero_and_preserves_complete_pdf_bytes() {
    const CODE: &str = "AZE-SUN-INT-QMS-RFI-CIV-0064";
    for organize_into_rfi_folders in [false, true] {
        for keep_original in [false, true] {
            let fixture = tempfile::tempdir().unwrap();
            let source = fixture.path().join("source");
            let destination = fixture.path().join("destination");
            let trash = fixture.path().join("trash");
            let journal = fixture.path().join("journal");
            std::fs::create_dir_all(&source).unwrap();
            std::fs::create_dir_all(&destination).unwrap();
            std::fs::create_dir_all(&trash).unwrap();
            let input = source.join("one-rfi.pdf");
            write_multi_page_pdf(&input, 3);
            let input_hash = format!("{:x}", Sha256::digest(std::fs::read(&input).unwrap()));
            let ocr = CountingPageOcr {
                page_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
                orientation_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
                ocr_alias: true,
            };

            let plan = preview_fast_covers(
                &ProcessScansParams {
                    source: source.clone(),
                    destination: destination.clone(),
                    organize_into_rfi_folders,
                    keep_original,
                    scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
                    correct_orientation: true,
                    trash_root: Some(trash),
                },
                &ocr,
                |_| {},
                || false,
            )
            .unwrap();
            assert_eq!(
                plan.meta["editor"]["rows"][0]["evidenceKey"],
                "rfi.fastScan.evidence.clvToCiv"
            );

            assert_eq!(
                ocr.page_reads
                    .iter()
                    .map(|count| count.load(Ordering::Relaxed))
                    .collect::<Vec<_>>(),
                vec![1, 0, 0],
                "single-RFI mode OCRs only the first page"
            );
            assert_eq!(
                ocr.orientation_reads
                    .iter()
                    .map(|count| count.load(Ordering::Relaxed))
                    .collect::<Vec<_>>(),
                vec![0, 0, 0],
                "single-RFI mode does not request page rotation"
            );
            assert!(
                plan.steps
                    .iter()
                    .all(|step| step.kind != docflow_lib::contracts::StepKind::PdfPagesExtract),
                "single-RFI mode never extracts or splits pages"
            );
            let transfer_kind = if keep_original {
                docflow_lib::contracts::StepKind::Copy
            } else {
                docflow_lib::contracts::StepKind::Move
            };
            let output = plan
                .steps
                .iter()
                .find(|step| step.kind == transfer_kind)
                .expect("one complete-PDF transfer is planned");
            let target = std::path::PathBuf::from(output.dst.as_deref().unwrap());
            let expected_target = if organize_into_rfi_folders {
                target_for(&destination.join("CIV"), CODE)
            } else {
                flat_target_for(&destination.join("CIV"), CODE)
            };
            assert_eq!(
                target
                    .strip_prefix(destination.canonicalize().unwrap())
                    .unwrap(),
                expected_target.strip_prefix(&destination).unwrap()
            );

            let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
            let caller = CallerIdentity::new("single-rfi-test", "isolated-session");
            let scope = GrantScope::new(
                &caller.owner_id,
                &caller.session_id,
                "single-rfi-preview",
                FAST_COVER_OPERATION_ID,
            );
            let source_grant = authority
                .issue_grant(&scope, &source, GrantAccess::ReadWrite)
                .unwrap();
            let destination_grant = authority
                .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
                .unwrap();
            let cached = authority
                .cache_plan(
                    BackendOrigin::Rust,
                    PlanBinding::new(
                        &caller.owner_id,
                        &caller.session_id,
                        FAST_COVER_OPERATION_ID,
                        vec![source_grant.grant_id, destination_grant.grant_id],
                    ),
                    plan,
                )
                .unwrap();
            let applied = authority.apply(&cached.plan_id, &caller).unwrap();
            assert_eq!(applied.failed, 0, "{:?}", applied.errors);
            assert!(target.is_file());
            assert_eq!(
                format!("{:x}", Sha256::digest(std::fs::read(&target).unwrap())),
                input_hash
            );
            assert_eq!(input.is_file(), keep_original);

            let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
            assert_eq!(undone.failed, 0, "{:?}", undone.errors);
            assert!(input.is_file());
            assert_eq!(
                format!("{:x}", Sha256::digest(std::fs::read(&input).unwrap())),
                input_hash
            );
            assert!(!target.exists());
        }
    }
}

#[test]
fn fast_scan_preview_revision_rederives_target_from_valid_code() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let trash = fixture.path().join("trash");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let input = source.join("scan.pdf");
    write_multi_page_pdf(&input, 2);
    let ocr = CountingPageOcr {
        page_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        orientation_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        ocr_alias: true,
    };
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
            correct_orientation: false,
            trash_root: Some(trash),
        },
        &ocr,
        |_| {},
        || false,
    )
    .unwrap();
    let original = plan
        .steps
        .iter()
        .find(|step| step.note_key.as_deref() == Some("note.renamed"))
        .expect("confirmed scan output is planned");
    let original_source = original.src.clone();
    let mut rows = plan.meta["editor"]["rows"].as_array().unwrap().clone();
    rows[0]["code"] = json!("AZE-SUN-INT-QMS-RFI-MEC-0192");

    let revised = docflow_lib::operations::process_scans::revise(&plan, &json!({"rows": rows}))
        .expect("a canonical code edit is valid");

    let output = revised
        .steps
        .iter()
        .find(|step| step.note_key.as_deref() == Some("note.renamed"))
        .expect("revised scan output remains planned");
    let expected_target = target_for(
        &destination.canonicalize().unwrap().join("MEC"),
        "AZE-SUN-INT-QMS-RFI-MEC-0192",
    );
    assert_eq!(
        std::path::Path::new(output.dst.as_deref().unwrap())
            .strip_prefix(destination.canonicalize().unwrap())
            .unwrap(),
        expected_target
            .strip_prefix(destination.canonicalize().unwrap())
            .unwrap()
    );
    assert_eq!(output.src, original_source);
    assert_eq!(output.meta["code"], "AZE-SUN-INT-QMS-RFI-MEC-0192");
    assert_eq!(
        revised.meta["editor"]["rows"][0]["target"]
            .as_str()
            .unwrap(),
        output.dst.as_deref().unwrap()
    );
}
#[test]
fn fast_scan_log_check_flags_non_ongoing_codes_and_follows_code_edits() {
    use std::collections::{BTreeMap, BTreeSet};
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    write_multi_page_pdf(&source.join("scan.pdf"), 2);
    let ocr = CountingPageOcr {
        page_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        orientation_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        ocr_alias: true,
    };
    let mut plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
            correct_orientation: false,
            trash_root: None,
        },
        &ocr,
        |_| {},
        || false,
    )
    .unwrap();
    let scanned = plan.meta["editor"]["rows"][0]["code"]
        .as_str()
        .unwrap()
        .to_string();
    let edited = "AZE-SUN-INT-QMS-RFI-MEC-0192";
    let statuses = BTreeMap::from([
        (scanned.clone(), BTreeSet::from(["Completed".to_string()])),
        (edited.to_string(), BTreeSet::from(["Ongoing".to_string()])),
    ]);
    docflow_lib::operations::process_scans::apply_log_check(&mut plan, &statuses);
    assert_eq!(
        plan.meta["editor"]["rows"][0]["logStatusKey"],
        "rfi.fastScan.logStatus.notOngoing"
    );
    assert!(plan.warnings.iter().any(|warning| {
        warning.key == "warn.rfi.fastScan.logNotOngoing"
            && warning.subject == format!("{scanned} — Completed")
    }));

    let mut rows = plan.meta["editor"]["rows"].as_array().unwrap().clone();
    rows[0]["code"] = json!(edited);
    let revised = docflow_lib::operations::process_scans::revise(&plan, &json!({"rows": rows}))
        .expect("a code edit stays valid with the log check");
    assert_eq!(
        revised.meta["editor"]["rows"][0]["logStatusKey"],
        "rfi.fastScan.logStatus.ongoing"
    );
    assert!(
        revised
            .warnings
            .iter()
            .all(|warning| !warning.key.starts_with("warn.rfi.fastScan.log"))
    );

    docflow_lib::operations::process_scans::apply_log_check(&mut plan, &BTreeMap::new());
    assert_eq!(
        plan.meta["editor"]["rows"][0]["logStatusKey"],
        "rfi.fastScan.logStatus.notInLog"
    );
}
#[test]
fn fast_scan_second_read_verdict_flags_a_different_number_and_follows_code_edits() {
    use docflow_lib::operations::process_scans::{CoverEvidence, attach_cover_checks};
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    write_multi_page_pdf(&source.join("scan.pdf"), 2);
    let ocr = CountingPageOcr {
        page_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        orientation_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        ocr_alias: true,
    };
    let mut plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
            correct_orientation: false,
            trash_root: None,
        },
        &ocr,
        |_| {},
        || false,
    )
    .unwrap();
    attach_cover_checks(&mut plan, |_, page| {
        assert_eq!(page, 0);
        Some(CoverEvidence {
            crop_data_url: Some("data:image/png;base64,AAAA".to_string()),
            reread_tail: Some("MEC-0192".to_string()),
        })
    });
    let row = &plan.meta["editor"]["rows"][0];
    assert_eq!(row["coverCrop"], "data:image/png;base64,AAAA");
    assert_eq!(row["rereadKey"], "rfi.fastScan.reread.differs");
    assert!(
        plan.warnings
            .iter()
            .any(|warning| warning.key == "warn.rfi.fastScan.rereadDiffers")
    );

    let mut rows = plan.meta["editor"]["rows"].as_array().unwrap().clone();
    rows[0]["code"] = json!("AZE-SUN-INT-QMS-RFI-MEC-0192");
    let revised = docflow_lib::operations::process_scans::revise(&plan, &json!({"rows": rows}))
        .expect("a code edit stays valid with the second read");
    assert_eq!(
        revised.meta["editor"]["rows"][0]["rereadKey"],
        "rfi.fastScan.reread.agrees"
    );
    assert!(
        revised
            .warnings
            .iter()
            .all(|warning| warning.key != "warn.rfi.fastScan.rereadDiffers")
    );

    attach_cover_checks(&mut plan, |_, _| None);
    assert_eq!(
        plan.meta["editor"]["rows"][0]["rereadKey"],
        "rfi.fastScan.reread.unavailable"
    );
    assert!(plan.meta["editor"]["rows"][0]["coverCrop"].is_null());
}
#[test]
fn fast_scan_revision_rejects_invalid_codes_paths_and_target_collisions() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let trash = fixture.path().join("trash");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let input = source.join("scan.pdf");
    write_multi_page_pdf(&input, 2);
    let ocr = CountingPageOcr {
        page_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        orientation_reads: std::array::from_fn(|_| AtomicUsize::new(0)),
        ocr_alias: true,
    };
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
            correct_orientation: false,
            trash_root: Some(trash),
        },
        &ocr,
        |_| {},
        || false,
    )
    .unwrap();
    let original_rows = plan.meta["editor"]["rows"].as_array().unwrap().clone();

    let mut invalid_rows = original_rows.clone();
    invalid_rows[0]["code"] = json!("AZE-SUN-INT-QMS-RFI-CLV-0192");
    let invalid =
        docflow_lib::operations::process_scans::revise(&plan, &json!({"rows": invalid_rows}))
            .unwrap_err();
    assert_eq!(invalid.message, "error.rfi.fastScan.codeInvalid");

    let mut path_tampering_rows = original_rows.clone();
    path_tampering_rows[0]["target"] = json!("/outside/attacker.pdf");
    let path_tampering = docflow_lib::operations::process_scans::revise(
        &plan,
        &json!({"rows": path_tampering_rows}),
    )
    .unwrap_err();
    assert_eq!(path_tampering.message, "error.rfi.fastScan.revisionInvalid");

    let code = "AZE-SUN-INT-QMS-RFI-MEC-0192";
    let occupied_target = target_for(&destination.canonicalize().unwrap().join("MEC"), code);
    std::fs::create_dir_all(occupied_target.parent().unwrap()).unwrap();
    std::fs::write(&occupied_target, b"pre-existing user file").unwrap();
    let mut colliding_rows = original_rows;
    colliding_rows[0]["code"] = json!(code);
    let collision =
        docflow_lib::operations::process_scans::revise(&plan, &json!({"rows": colliding_rows}))
            .unwrap_err();
    assert_eq!(collision.message, "error.rfi.fastScan.targetExists");
    assert_eq!(
        std::fs::read(&occupied_target).unwrap(),
        b"pre-existing user file"
    );
    assert!(input.is_file());
}

#[test]
fn page_extraction_preserves_xmp_and_drops_only_empty_outlines() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("metadata-scan.pdf");
    let output = fixture.path().join("single-page.pdf");
    write_multi_page_pdf_with_metadata_and_empty_outlines(&source, 2);

    let before = docflow_lib::pdf::inspect(&source).unwrap();
    assert!(before.catalog_entry_hashes.contains_key("Metadata"));
    assert!(before.catalog_entry_hashes.contains_key("Outlines"));
    docflow_lib::pdf::extract_pages(&source, &[0], &output).unwrap();
    let after = docflow_lib::pdf::inspect(&output).unwrap();

    assert_eq!(after.page_count, 1);
    assert_eq!(
        after.catalog_entry_hashes.get("Metadata"),
        before.catalog_entry_hashes.get("Metadata")
    );
    assert!(!after.catalog_entry_hashes.contains_key("Outlines"));
}
#[test]
fn page_extraction_preserves_metadata_with_indirect_stream_length() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("indirect-metadata-scan.pdf");
    let output = fixture.path().join("single-page.pdf");
    write_multi_page_pdf_with_catalog_features(&source, 2, true, None, true, None);

    let before = docflow_lib::pdf::inspect(&source).unwrap();
    assert!(!before.metadata_xml_self_contained);
    docflow_lib::pdf::extract_pages(&source, &[0], &output).unwrap();
    let after = docflow_lib::pdf::inspect(&output).unwrap();

    assert_eq!(after.page_count, 1);
    assert_eq!(
        after.catalog_entry_hashes.get("Metadata"),
        before.catalog_entry_hashes.get("Metadata")
    );
}

#[test]
fn page_extraction_keeps_nonempty_outline_pdfs_in_review_scope() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("bookmarked-scan.pdf");
    let output = fixture.path().join("single-page.pdf");
    write_multi_page_pdf_with_nonempty_outlines(&source, 2);

    let error = docflow_lib::pdf::extract_pages(&source, &[0], &output).unwrap_err();

    assert_eq!(
        error.to_string(),
        "PDF contains features that cannot be safely separated"
    );
    assert!(!output.exists());
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_PDF and DOCFLOW_COVER_LAB_TESSERACT to run real-scan Preview/Apply/Undo acceptance"]
fn fast_cover_preview_groups_the_supplied_real_scan() {
    let source_pdf = std::path::PathBuf::from(
        std::env::var_os("DOCFLOW_COVER_LAB_PDF").expect("DOCFLOW_COVER_LAB_PDF is required"),
    );
    let tesseract = std::path::PathBuf::from(
        std::env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let input = source.join(
        source_pdf
            .file_name()
            .expect("supplied PDF should have a filename"),
    );
    std::fs::copy(&source_pdf, &input).expect("copy sample into disposable test workspace");
    let input_hash = format!("{:x}", Sha256::digest(std::fs::read(&input).unwrap()));

    let started = std::time::Instant::now();
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &NativeOcr::with_tesseract(tesseract.clone()),
        |_| {},
        || false,
    )
    .expect("real sample Preview should build");
    let elapsed = started.elapsed();
    let page_count = docflow_lib::pdf::inspect(&input)
        .expect("sample should remain intact")
        .page_count;
    let extracted = plan
        .steps
        .iter()
        .filter(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .collect::<Vec<_>>();
    let multi_outputs = extracted
        .iter()
        .map(|step| {
            (
                std::path::PathBuf::from(step.dst.as_deref().unwrap()),
                step.meta["pageIndexes"].as_array().unwrap().len(),
            )
        })
        .collect::<Vec<_>>();
    let named_groups = extracted
        .iter()
        .filter(|step| {
            step.meta
                .get("code")
                .is_some_and(serde_json::Value::is_string)
        })
        .count();
    let review_groups = extracted
        .iter()
        .filter(|step| step.dst.as_deref().unwrap_or_default().contains("_review"))
        .count();
    let covered_pages = extracted
        .iter()
        .filter_map(|step| {
            step.meta
                .get("pageIndexes")
                .and_then(serde_json::Value::as_array)
        })
        .flatten()
        .filter_map(serde_json::Value::as_u64)
        .collect::<Vec<_>>();
    eprintln!(
        "real_scan_preview elapsed_ms={} pages={} named_groups={} review_groups={} workers={} unreadable_warnings={}",
        elapsed.as_millis(),
        page_count,
        named_groups,
        review_groups,
        plan.meta
            .get("workerCount")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        plan.warnings
            .iter()
            .filter(|warning| warning.key == "warn.unreadable")
            .count()
    );
    assert_eq!(plan.op_id, FAST_COVER_OPERATION_ID);
    assert!(
        named_groups > 0,
        "sample must contain a confirmed RFI cover"
    );
    let mut covered_pages = covered_pages;
    covered_pages.sort_unstable();
    assert_eq!(
        covered_pages,
        (0..page_count as u64).collect::<Vec<_>>(),
        "each source page must be included in exactly one output group"
    );
    drop(extracted);
    assert!(
        !plan
            .warnings
            .iter()
            .any(|warning| warning.key == "warn.unreadable"),
        "supported sample must not be moved to Review as unreadable"
    );
    assert!(
        input.is_file(),
        "Preview must leave the source PDF untouched"
    );
    let multi_authority = FilesystemAuthority::new(
        fixture.path().join("multi-journal"),
        std::time::Duration::from_secs(300),
    );
    let multi_caller = CallerIdentity::new("ventoy-multi", "isolated");
    let multi_scope = GrantScope::new(
        &multi_caller.owner_id,
        &multi_caller.session_id,
        "multi-preview",
        FAST_COVER_OPERATION_ID,
    );
    let source_grant = multi_authority
        .issue_grant(&multi_scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = multi_authority
        .issue_grant(&multi_scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = multi_authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                &multi_caller.owner_id,
                &multi_caller.session_id,
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let applied = multi_authority
        .apply(&cached.plan_id, &multi_caller)
        .unwrap();
    assert_eq!(applied.failed, 0, "{:?}", applied.errors);
    assert_eq!(
        format!("{:x}", Sha256::digest(std::fs::read(&input).unwrap())),
        input_hash
    );
    assert!(!multi_outputs.is_empty());
    for (output, expected_pages) in &multi_outputs {
        assert!(output.is_file(), "missing extracted output {output:?}");
        assert_eq!(
            docflow_lib::pdf::inspect(output).unwrap().page_count,
            *expected_pages
        );
    }
    let undone = multi_authority
        .undo(&applied.journal_id, &multi_caller, None)
        .unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(
        multi_outputs.iter().all(|(output, _)| !output.exists()),
        "Undo removes only extracted outputs"
    );
    let single_source = fixture.path().join("single-source");
    let single_destination = fixture.path().join("single-destination");
    std::fs::create_dir_all(&single_source).unwrap();
    std::fs::create_dir_all(&single_destination).unwrap();
    let single_input = single_source.join(
        source_pdf
            .file_name()
            .expect("supplied PDF should have a filename"),
    );
    std::fs::copy(&source_pdf, &single_input)
        .expect("copy sample into isolated single-RFI test workspace");
    let single_plan = preview_fast_covers(
        &ProcessScansParams {
            source: single_source.clone(),
            destination: single_destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: docflow_lib::operations::process_scans::ScanMode::SingleRfi,
            correct_orientation: true,
            trash_root: None,
        },
        &NativeOcr::with_tesseract(tesseract),
        |_| {},
        || false,
    )
    .expect("single-RFI Preview should accept the complete sample PDF");
    let single_rows = single_plan.meta["editor"]["rows"]
        .as_array()
        .expect("single-RFI preview rows");
    assert_eq!(single_rows.len(), 1);
    let expected_single_code = std::env::var("DOCFLOW_COVER_LAB_EXPECTED_SINGLE_CODE")
        .unwrap_or_else(|_| "AZE-SUN-INT-QMS-RFI-PRC-0086".to_string());
    assert_eq!(
        single_rows[0]["code"].as_str(),
        Some(expected_single_code.as_str()),
        "single-RFI mode must use the visually confirmed first-page RFI"
    );
    assert!(
        single_plan.steps.iter().all(|step| !matches!(
            step.kind,
            docflow_lib::contracts::StepKind::PdfPagesExtract
                | docflow_lib::contracts::StepKind::PdfPageRotate
        )),
        "single-RFI mode must not split or rotate the complete PDF"
    );
    assert_eq!(
        single_plan
            .steps
            .iter()
            .filter(|step| step.kind == docflow_lib::contracts::StepKind::Copy)
            .count(),
        1,
        "single-RFI mode must plan one whole-file copy"
    );
    assert_eq!(
        docflow_lib::pdf::inspect(&single_input)
            .expect("single-RFI source remains a valid PDF")
            .page_count,
        page_count,
        "single-RFI mode must preserve all attachment pages"
    );
    assert!(
        single_input.is_file(),
        "Preview must leave the source intact"
    );
    let single_target = std::path::PathBuf::from(
        single_plan
            .steps
            .iter()
            .find(|step| step.kind == docflow_lib::contracts::StepKind::Copy)
            .and_then(|step| step.dst.as_deref())
            .unwrap(),
    );
    let single_authority = FilesystemAuthority::new(
        fixture.path().join("single-journal"),
        std::time::Duration::from_secs(300),
    );
    let single_caller = CallerIdentity::new("ventoy-single", "isolated");
    let single_scope = GrantScope::new(
        &single_caller.owner_id,
        &single_caller.session_id,
        "single-preview",
        FAST_COVER_OPERATION_ID,
    );
    let single_source_grant = single_authority
        .issue_grant(&single_scope, &single_source, GrantAccess::ReadWrite)
        .unwrap();
    let single_destination_grant = single_authority
        .issue_grant(&single_scope, &single_destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached_single = single_authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                &single_caller.owner_id,
                &single_caller.session_id,
                FAST_COVER_OPERATION_ID,
                vec![
                    single_source_grant.grant_id,
                    single_destination_grant.grant_id,
                ],
            ),
            single_plan,
        )
        .unwrap();
    let applied_single = single_authority
        .apply(&cached_single.plan_id, &single_caller)
        .unwrap();
    assert_eq!(applied_single.failed, 0, "{:?}", applied_single.errors);
    assert!(single_target.is_file());
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(std::fs::read(&single_target).unwrap())
        ),
        input_hash,
        "single-RFI mode copies the complete PDF byte-for-byte"
    );
    assert_eq!(
        docflow_lib::pdf::inspect(&single_target)
            .unwrap()
            .page_count,
        page_count
    );
    let undone_single = single_authority
        .undo(&applied_single.journal_id, &single_caller, None)
        .unwrap();
    assert_eq!(undone_single.failed, 0, "{:?}", undone_single.errors);
    assert!(!single_target.exists());
    assert!(single_input.is_file());
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(std::fs::read(&single_input).unwrap())
        ),
        input_hash
    );
}

fn has_path_component(path: &str, expected: &str) -> bool {
    path.replace('\\', "/")
        .split('/')
        .any(|component| component == expected)
}

struct ParallelFixtureOcr;

impl OcrAdapter for ParallelFixtureOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        let number = if path.file_name().and_then(|name| name.to_str()) == Some("second.pdf") {
            "0065"
        } else {
            "0064"
        };
        Ok(OcrRead {
            matched: find(&format!("AZE-SUN-INT-QMS-RFI-CIV-{number}")),
            source: "parallel-fixture".to_string(),
        })
    }

    fn supports_parallel_analysis(&self) -> bool {
        true
    }

    fn diagnostics(&self) -> String {
        "parallel fixture OCR".to_string()
    }
}

struct OrientationFixtureOcr {
    uncertain: bool,
    rotations: Vec<i64>,
    cover_page: usize,
}

impl OcrAdapter for OrientationFixtureOcr {
    fn read(&self, _path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        Ok(OcrRead {
            matched: find("AZE-SUN-INT-QMS-RFI-CIV-0064"),
            source: "orientation-fixture".to_string(),
        })
    }

    fn supports_page_scan(&self) -> bool {
        true
    }
    fn read_page(&self, path: &std::path::Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        if page_index == self.cover_page {
            self.read(path)
        } else {
            Ok(OcrRead {
                matched: find(""),
                source: "orientation-fixture-continuation".to_string(),
            })
        }
    }

    fn inspect_pdf(
        &self,
        path: &std::path::Path,
    ) -> Option<Result<docflow_lib::pdf::PdfInspection, String>> {
        Some(docflow_lib::pdf::inspect(path).map_err(|error| error.to_string()))
    }

    fn supports_parallel_analysis(&self) -> bool {
        true
    }

    fn supports_orientation(&self) -> bool {
        true
    }

    fn detect_orientation(
        &self,
        _path: &std::path::Path,
        page_index: usize,
    ) -> Result<docflow_lib::operations::pdf_orientation::OrientationDetection, String> {
        if self.uncertain {
            return Err("fixture orientation is uncertain".to_string());
        }
        Ok(
            docflow_lib::operations::pdf_orientation::OrientationDetection {
                rotate_clockwise: self.rotations.get(page_index).copied().unwrap_or(90),
                confidence: 15.0,
                method: "fixture".to_string(),
            },
        )
    }

    fn diagnostics(&self) -> String {
        "orientation fixture OCR".to_string()
    }
}

struct ReplacingOrientationOcr {
    replacement_pdf: std::path::PathBuf,
    replaced: AtomicUsize,
}

impl OcrAdapter for ReplacingOrientationOcr {
    fn read(&self, _path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        Ok(OcrRead {
            matched: find("AZE-SUN-INT-QMS-RFI-CIV-0064"),
            source: "replacement-fixture".to_string(),
        })
    }

    fn supports_page_scan(&self) -> bool {
        true
    }

    fn read_page(&self, path: &std::path::Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        if page_index == 0 {
            let read = self.read(path)?;
            if self.replaced.fetch_add(1, Ordering::SeqCst) == 0 {
                std::fs::copy(&self.replacement_pdf, path).unwrap();
            }
            Ok(read)
        } else {
            Ok(OcrRead {
                matched: find(""),
                source: "replacement-fixture-continuation".to_string(),
            })
        }
    }

    fn inspect_pdf(
        &self,
        path: &std::path::Path,
    ) -> Option<Result<docflow_lib::pdf::PdfInspection, String>> {
        Some(docflow_lib::pdf::inspect(path).map_err(|error| error.to_string()))
    }

    fn supports_parallel_analysis(&self) -> bool {
        true
    }

    fn supports_orientation(&self) -> bool {
        true
    }

    fn detect_orientation(
        &self,
        _path: &std::path::Path,
        _page_index: usize,
    ) -> Result<docflow_lib::operations::pdf_orientation::OrientationDetection, String> {
        Ok(
            docflow_lib::operations::pdf_orientation::OrientationDetection {
                rotate_clockwise: 180,
                confidence: 15.0,
                method: "fixture".to_string(),
            },
        )
    }

    fn diagnostics(&self) -> String {
        "source replacement fixture OCR".to_string()
    }
}

#[test]
fn process_scans_rejects_source_replaced_during_parallel_ocr_analysis() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf(&pdf, 2);
    let original_hash = format!("{:x}", Sha256::digest(std::fs::read(&pdf).unwrap()));
    let replacement_pdf = fixture.path().join("replacement.pdf");
    write_multi_page_pdf_with_catalog_features(&replacement_pdf, 2, true, None, false, None);

    let result = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &ReplacingOrientationOcr {
            replacement_pdf,
            replaced: AtomicUsize::new(0),
        },
        |_| {},
        || false,
    );

    let error = result.expect_err("changed bytes cannot produce an actionable preview plan");
    assert_eq!(error.code, "path_invalid");
    assert_ne!(
        format!("{:x}", Sha256::digest(std::fs::read(&pdf).unwrap())),
        original_hash,
        "the deterministic OCR fixture must have replaced source bytes"
    );
    assert_eq!(docflow_lib::pdf::inspect(&pdf).unwrap().page_count, 2);
}

#[test]
fn process_scans_adds_confident_orientation_to_cached_plan() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    write_multi_page_pdf(&source.join("batch.pdf"), 1);

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: false,
            rotations: vec![90],
            cover_page: 0,
        },
        |_| {},
        || false,
    )
    .unwrap();
    let extraction = plan
        .steps
        .iter()
        .find(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .expect("confident orientation must use cached PDF extraction");
    assert_eq!(extraction.meta["rotations"][0]["pageIndex"], json!(0));
    assert_eq!(extraction.meta["rotations"][0]["targetRotation"], json!(90));
    assert_eq!(extraction.meta["rotations"][0]["confidence"], json!(15.0));
    assert!(extraction.meta["sourceSha256"].as_str().is_some());
}

#[test]
fn process_scans_routes_uncertain_orientation_to_review_unchanged() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf(&pdf, 1);
    let before = std::fs::read(&pdf).unwrap();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: true,
            rotations: vec![90],
            cover_page: 0,
        },
        |_| {},
        || false,
    )
    .unwrap();
    assert_eq!(std::fs::read(&pdf).unwrap(), before);
    assert!(plan.steps.iter().any(|step| {
        step.dst
            .as_deref()
            .is_some_and(|path| path.replace('\\', "/").ends_with("_review/batch.pdf"))
            && step.kind == docflow_lib::contracts::StepKind::Copy
    }));
    assert!(
        plan.steps
            .iter()
            .all(|step| { step.kind != docflow_lib::contracts::StepKind::PdfPagesExtract })
    );
}

#[test]
fn process_scans_normalizes_inherited_negative_rotation_and_keeps_page_indices() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf_with_catalog_features(&pdf, 2, false, None, false, Some(-90));

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: false,
            rotations: vec![90, 270],
            cover_page: 0,
        },
        |_| {},
        || false,
    )
    .unwrap();
    let extraction = plan
        .steps
        .iter()
        .find(|step| step.kind == docflow_lib::contracts::StepKind::PdfPagesExtract)
        .expect("confident inherited rotations must use cached PDF extraction");
    let rotations = extraction.meta["rotations"].as_array().unwrap();
    assert_eq!(rotations.len(), 2);
    assert_eq!(rotations[0]["pageIndex"], json!(0));
    assert_eq!(rotations[0]["targetRotation"], json!(0));
    assert_eq!(rotations[1]["pageIndex"], json!(1));
    assert_eq!(rotations[1]["targetRotation"], json!(180));
}

#[test]
fn process_scans_treats_overflow_rotation_as_canonical_and_idempotent() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf_with_catalog_features(&pdf, 1, false, None, false, Some(450));
    let original_bytes = std::fs::read(&pdf).unwrap();
    let pdf_path = pdf.canonicalize().unwrap().to_string_lossy().into_owned();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: false,
            rotations: vec![0],
            cover_page: 0,
        },
        |_| {},
        || false,
    )
    .unwrap();
    assert_eq!(std::fs::read(&pdf).unwrap(), original_bytes);
    assert!(
        plan.steps.iter().any(|step| {
            matches!(
                step.kind,
                docflow_lib::contracts::StepKind::Copy | docflow_lib::contracts::StepKind::Move
            ) && step.src.as_deref() == Some(pdf_path.as_str())
        }),
        "expected unchanged-source transfer; steps={:#?}; warnings={:#?}",
        plan.steps,
        plan.warnings
    );
    assert!(
        plan.steps
            .iter()
            .all(|step| step.kind != docflow_lib::contracts::StepKind::PdfPagesExtract)
    );
    assert!(plan.steps.iter().all(|step| {
        !step.meta.get("rotations").is_some_and(|value| {
            value
                .as_array()
                .is_some_and(|rotations| !rotations.is_empty())
        })
    }));
}

#[test]
fn process_scans_routes_noncardinal_metadata_to_review() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf_with_catalog_features(&pdf, 1, false, None, false, Some(45));

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: false,
            rotations: vec![0],
            cover_page: 0,
        },
        |_| {},
        || false,
    )
    .unwrap();
    assert!(plan.steps.iter().any(|step| {
        step.kind == docflow_lib::contracts::StepKind::Copy
            && step
                .dst
                .as_deref()
                .is_some_and(|path| path.replace('\\', "/").ends_with("_review/batch.pdf"))
    }));
    assert!(
        plan.steps
            .iter()
            .all(|step| step.kind != docflow_lib::contracts::StepKind::PdfPagesExtract)
    );
}

#[test]
fn process_scans_remaps_source_rotation_to_extracted_page_index() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    let pdf = source.join("batch.pdf");
    write_multi_page_pdf(&pdf, 5);
    let original_hash = format!("{:x}", Sha256::digest(std::fs::read(&pdf).unwrap()));

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: true,
            trash_root: None,
        },
        &OrientationFixtureOcr {
            uncertain: false,
            rotations: vec![0, 0, 0, 90, 0],
            cover_page: 3,
        },
        |_| {},
        || false,
    )
    .unwrap();
    let extraction = plan
        .steps
        .iter()
        .find(|step| step.meta.get("pageIndexes") == Some(&json!([3, 4])))
        .unwrap_or_else(|| {
            panic!(
                "expected grouped extraction for source pages 3 and 4; steps={:#?}; warnings={:#?}",
                plan.steps, plan.warnings
            )
        });
    assert_eq!(extraction.meta["rotations"][0]["pageIndex"], json!(0));
    assert_eq!(extraction.meta["rotations"][0]["targetRotation"], json!(90));
    let output = std::path::PathBuf::from(extraction.dst.as_deref().unwrap());
    let journal = fixture.path().join("journal");
    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let caller = CallerIdentity::new("rotation-owner", "rotation-session");
    let scope = GrantScope::new(
        &caller.owner_id,
        &caller.session_id,
        "rotation-preview",
        FAST_COVER_OPERATION_ID,
    );
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                &caller.owner_id,
                &caller.session_id,
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();
    assert_eq!(applied.failed, 0, "{:?}", applied.errors);
    assert_eq!(
        format!("{:x}", Sha256::digest(std::fs::read(&pdf).unwrap())),
        original_hash
    );
    let output_facts = docflow_lib::pdf::inspect(&output).unwrap();
    assert_eq!(output_facts.page_count, 2);
    assert_eq!(output_facts.pages[0].rotation, 90);
    assert_eq!(output_facts.pages[1].rotation, 0);
    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(!output.exists());
    assert!(pdf.is_file());
}

#[test]
fn process_scan_preview_uses_bounded_parallel_analysis_when_supported() {
    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("first.pdf"), b"fixture").unwrap();
    std::fs::write(source.join("second.pdf"), b"fixture").unwrap();

    let mut progress = Vec::new();
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &ParallelFixtureOcr,
        |event| progress.push(event),
        || false,
    )
    .unwrap();

    assert_eq!(plan.meta["parallelAnalysis"], true);
    assert!(plan.meta["batchReport"]["elapsedMs"].as_u64().is_some());
    assert!(matches!(
        plan.meta["batchReport"]["slowestPhase"].as_str(),
        Some("scan_discovery" | "scan_ocr" | "scan_planning")
    ));
    for phase in ["scanDiscoveryMs", "scanOcrMs", "scanPlanningMs"] {
        assert!(plan.meta["batchReport"][phase].as_u64().is_some());
    }
    assert!(plan.meta["batchReport"].get("freshWork").is_none());
    assert!(
        plan.meta["workerCount"]
            .as_u64()
            .is_some_and(|value| value >= 1)
    );
    assert_eq!(
        plan.steps
            .iter()
            .filter(|step| step.kind == docflow_lib::contracts::StepKind::Copy)
            .count(),
        2
    );
    assert!(progress.iter().any(|event| event.phase == "scan_discovery"));
    assert!(progress.iter().any(|event| event.phase == "scan_ocr"));
    assert!(progress.iter().any(|event| event.phase == "scan_planning"));
    assert_eq!(
        progress.last().map(|event| event.phase.as_str()),
        Some("preview_ready")
    );
}

struct BrokenOcr;

impl OcrAdapter for BrokenOcr {
    fn read(&self, _path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        Err(OcrFailure::Document(
            "Error opening data file eng.traineddata".to_string(),
        ))
    }

    fn diagnostics(&self) -> String {
        "tesseract: fixture-broken".to_string()
    }
}

struct LowConfidenceOcr;

impl OcrAdapter for LowConfidenceOcr {
    fn read(&self, _path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        Ok(OcrRead {
            matched: docflow_lib::rfi_code::RfiMatch {
                code: "AZE-SUN-INT-QMS-RFI-CIV-0064".to_string(),
                discipline: "CIV".to_string(),
                number: "0064".to_string(),
                method: RfiMethod::Fuzzy,
                confidence: 0.79,
            },
            source: "fixture-low-confidence".to_string(),
        })
    }

    fn diagnostics(&self) -> String {
        "fixture OCR available".to_string()
    }
}

#[test]
fn keep_original_copies_low_confidence_files_into_review() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("low-confidence.pdf"), b"PDF").unwrap();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &LowConfidenceOcr,
        |_| {},
        || false,
    )
    .unwrap();

    assert_eq!(plan.warnings[0].key, "warn.low_confidence");
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].kind, docflow_lib::contracts::StepKind::Copy);
    assert_eq!(plan.steps[0].meta["confidence"], json!(0.79));
    assert_eq!(plan.steps[0].meta["source"], "fixture-low-confidence");
}

#[test]
fn keep_original_copies_ocr_document_errors_into_review() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("broken.pdf"), b"PDF").unwrap();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FixtureOcr,
        |_| {},
        || false,
    )
    .unwrap();

    assert_eq!(plan.warnings[0].key, "warn.unreadable");
    assert_eq!(plan.meta["batchReport"]["failed"], 1);
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].kind, docflow_lib::contracts::StepKind::Copy);
}

#[test]
fn process_scans_preview_apply_journal_and_undo_preserve_duplicates_and_failures() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let journal = fixture.path().join("journal");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("older.pdf"), b"OLDER").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(source.join("newest.pdf"), b"NEWEST").unwrap();
    std::fs::write(source.join("broken.pdf"), b"BROKEN").unwrap();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FixtureOcr,
        |_| {},
        || false,
    )
    .unwrap();

    assert_eq!(
        plan.warnings
            .iter()
            .map(|warning| warning.key.as_str())
            .collect::<Vec<_>>(),
        vec!["warn.unreadable", "warn.duplicate"]
    );
    assert!(source.join("newest.pdf").exists(), "preview is inert");
    assert!(!destination.join("_review").exists(), "preview is inert");

    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let scope = GrantScope::new("owner-1", "session-1", "preview-1", FAST_COVER_OPERATION_ID);
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan.clone(),
        )
        .unwrap();
    let caller = CallerIdentity::new("owner-1", "session-1");
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();

    assert_eq!(
        (applied.applied, applied.failed),
        (plan.steps.len() as u64, 0)
    );
    assert_eq!(
        std::fs::read(
            destination
                .join("CIV")
                .join("AZE-SUN-INT-QMS-RFI-CIV-0064")
                .join("RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf")
        )
        .unwrap(),
        b"NEWEST"
    );
    assert_eq!(
        std::fs::read(destination.join("_review/older.pdf")).unwrap(),
        b"OLDER"
    );
    assert_eq!(
        std::fs::read(destination.join("_review/broken.pdf")).unwrap(),
        b"BROKEN"
    );

    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert_eq!(std::fs::read(source.join("older.pdf")).unwrap(), b"OLDER");
    assert_eq!(std::fs::read(source.join("newest.pdf")).unwrap(), b"NEWEST");
    assert_eq!(std::fs::read(source.join("broken.pdf")).unwrap(), b"BROKEN");
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
}

#[test]
fn review_scan_and_put_delete_decisions_are_inert_canonical_rust_plans() {
    let fixture = tempfile::TempDir::new().unwrap();
    let destination = fixture.path().join("destination");
    let review = destination.join("_review");
    let trash = fixture.path().join("app-data/trash");
    std::fs::create_dir_all(&review).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let put_source = review.join("put.pdf");
    let delete_source = review.join("delete.pdf");
    std::fs::write(&put_source, b"PUT").unwrap();
    std::fs::write(&delete_source, b"DELETE").unwrap();

    let rows = review_scan(&destination, &FixtureOcr).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.code == "AZE-SUN-INT-QMS-RFI-CIV-0064")
    );
    let plan = review_preview(
        &destination,
        &trash,
        &[
            ReviewDecision {
                path: put_source.clone(),
                action: ReviewAction::Put,
                code: "aze-sun-int-qms-rfi-civ-0064".to_string(),
            },
            ReviewDecision {
                path: delete_source.clone(),
                action: ReviewAction::Delete,
                code: String::new(),
            },
        ],
        "20260825T020304000005",
    )
    .unwrap();

    assert_eq!(plan.op_id, "rfi.review");
    assert_eq!(plan.steps[0].kind, docflow_lib::contracts::StepKind::Mkdir);
    assert!(plan.steps.iter().any(|step| {
        step.dst
            .as_deref()
            .is_some_and(|path| path.ends_with("RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf"))
    }));
    assert!(plan.steps.iter().any(|step| {
        step.meta.get("action").and_then(serde_json::Value::as_str) == Some("delete")
    }));
    assert!(
        put_source.exists() && delete_source.exists(),
        "preview is inert"
    );

    let authority = FilesystemAuthority::new(
        fixture.path().join("journal"),
        std::time::Duration::from_secs(300),
    );
    let scope = GrantScope::new("owner-1", "session-1", "review-1", "rfi.review");
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let app_data_grant = authority
        .issue_grant(
            &scope,
            &fixture.path().join("app-data"),
            GrantAccess::ReadWrite,
        )
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                "rfi.review",
                vec![destination_grant.grant_id, app_data_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let caller = CallerIdentity::new("owner-1", "session-1");
    let applied = authority.apply(&cached.plan_id, &caller).unwrap();

    assert_eq!((applied.applied, applied.failed), (3, 0));
    assert!(!put_source.exists() && !delete_source.exists());
    assert!(
        destination
            .join("AZE-SUN-INT-QMS-RFI-CIV-0064/RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf")
            .is_file()
    );
    assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 1);

    let undone = authority.undo(&applied.journal_id, &caller, None).unwrap();
    assert_eq!(undone.failed, 0, "{:?}", undone.errors);
    assert!(put_source.is_file() && delete_source.is_file());
    assert!(std::fs::read_dir(&trash).unwrap().next().is_none());
    assert!(!destination.join("AZE-SUN-INT-QMS-RFI-CIV-0064").exists());
}

#[test]
fn missing_ocr_engine_returns_one_diagnostic_and_a_zero_step_plan() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("a.pdf"), b"%PDF stub").unwrap();
    std::fs::write(source.join("b.PDF"), b"%PDF stub").unwrap();

    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &MissingOcr,
        |_| {},
        || false,
    )
    .unwrap();

    assert!(plan.steps.is_empty());
    assert_eq!(plan.warnings.len(), 1);
    assert_eq!(plan.warnings[0].key, "warn.no_ocr");
    assert!(plan.warnings[0].subject.contains("tesseract: unavailable"));
    assert!(source.join("a.pdf").exists());
    assert!(source.join("b.PDF").exists());
    assert!(std::fs::read_dir(destination).unwrap().next().is_none());
}

#[test]
fn a_broken_ocr_install_fails_closed_and_preview_cancellation_is_inert() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    for name in ["a.pdf", "b.pdf", "c.pdf"] {
        std::fs::write(source.join(name), b"PDF").unwrap();
    }
    let params = ProcessScansParams {
        source: source.clone(),
        destination: destination.clone(),
        organize_into_rfi_folders: true,
        keep_original: false,
        scan_mode: Default::default(),
        correct_orientation: false,
        trash_root: None,
    };

    let broken = preview_fast_covers(&params, &BrokenOcr, |_| {}, || false).unwrap();
    assert!(broken.steps.is_empty());
    assert_eq!(broken.warnings[0].key, "warn.ocr_broken");
    assert_eq!(broken.meta["batchReport"]["failed"], 3);
    assert!(broken.warnings[0].subject.contains("eng.traineddata"));
    assert!(broken.warnings[0].subject.contains("fixture-broken"));

    let cancelled = preview_fast_covers(&params, &FixtureOcr, |_| {}, || true).unwrap_err();
    assert_eq!(cancelled.code, "operation_cancelled");
    assert_eq!(std::fs::read_dir(&source).unwrap().count(), 3);
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
}

struct SlowParallelOcr(AtomicUsize);

impl OcrAdapter for SlowParallelOcr {
    fn read(&self, path: &std::path::Path) -> Result<OcrRead, OcrFailure> {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(5));
        ParallelFixtureOcr.read(path)
    }

    fn supports_parallel_analysis(&self) -> bool {
        true
    }

    fn diagnostics(&self) -> String {
        "slow-parallel-fixture".to_string()
    }
}

#[test]
fn cancelling_a_parallel_scan_does_not_ocr_the_remaining_files() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    for index in 0..100 {
        std::fs::write(source.join(format!("scan-{index:03}.pdf")), b"PDF").unwrap();
    }
    let ocr = SlowParallelOcr(AtomicUsize::new(0));
    let cancelled = std::cell::Cell::new(false);
    let error = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &ocr,
        |event| cancelled.set(cancelled.get() || event.phase == "scan_ocr"),
        || cancelled.get(),
    )
    .unwrap_err();

    assert_eq!(error.code, "operation_cancelled");
    let read = ocr.0.load(Ordering::SeqCst);
    assert!(read < 50, "{read} of 100 files were read after cancelling");
    assert!(std::fs::read_dir(&destination).unwrap().next().is_none());
}

#[test]
fn flat_copy_mode_preserves_the_source_and_uses_the_exact_legacy_filename() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    let journal = fixture.path().join("journal");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("scan.pdf"), b"PDF").unwrap();
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: false,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FixtureOcr,
        |_| {},
        || false,
    )
    .unwrap();
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.steps[0].kind, docflow_lib::contracts::StepKind::Mkdir);
    assert_eq!(plan.steps[1].kind, docflow_lib::contracts::StepKind::Copy);
    assert_eq!(
        std::path::Path::new(plan.steps[1].dst.as_deref().unwrap()).file_name(),
        Some(std::ffi::OsStr::new(
            "RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf"
        ))
    );

    let authority = FilesystemAuthority::new(&journal, std::time::Duration::from_secs(300));
    let scope = GrantScope::new(
        "owner-1",
        "session-1",
        "preview-flat",
        FAST_COVER_OPERATION_ID,
    );
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let applied = authority
        .apply(
            &cached.plan_id,
            &CallerIdentity::new("owner-1", "session-1"),
        )
        .unwrap();
    assert_eq!((applied.applied, applied.failed), (2, 0));
    assert!(source.join("scan.pdf").is_file());
    assert!(
        destination
            .join("CIV")
            .join("RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf")
            .is_file()
    );
}

#[test]
fn process_scans_apply_cancellation_is_observed_before_the_first_mutation() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("scan.pdf"), b"SOURCE").unwrap();
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FixtureOcr,
        |_| {},
        || false,
    )
    .unwrap();
    let authority = FilesystemAuthority::new(
        fixture.path().join("journal"),
        std::time::Duration::from_secs(300),
    );
    let scope = GrantScope::new("owner-1", "session-1", "cancel-1", FAST_COVER_OPERATION_ID);
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let plan_id = cached.plan_id.clone();
    let result = authority
        .apply_with_progress(
            &plan_id,
            &CallerIdentity::new("owner-1", "session-1"),
            |event| {
                if event.phase == "apply" && event.done == 0 {
                    assert!(authority.cancel(&plan_id));
                }
            },
        )
        .unwrap();

    assert_eq!((result.applied, result.failed), (0, 0));
    assert_eq!(result.meta["effectState"], "cancelled_clean");
    assert!(source.join("scan.pdf").is_file());
    assert!(std::fs::read_dir(destination).unwrap().next().is_none());
}

#[test]
fn process_scans_apply_never_clobbers_a_destination_created_after_preview() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(source.join("scan.pdf"), b"SOURCE").unwrap();
    let plan = preview_fast_covers(
        &ProcessScansParams {
            source: source.clone(),
            destination: destination.clone(),
            organize_into_rfi_folders: false,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &FixtureOcr,
        |_| {},
        || false,
    )
    .unwrap();
    let target = destination
        .join("CIV")
        .join("RFI No. AZE-SUN-INT-QMS-RFI-CIV-0064.pdf");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, b"USER DATA").unwrap();

    let authority = FilesystemAuthority::new(
        fixture.path().join("journal"),
        std::time::Duration::from_secs(300),
    );
    let scope = GrantScope::new("owner-1", "session-1", "race-1", FAST_COVER_OPERATION_ID);
    let source_grant = authority
        .issue_grant(&scope, &source, GrantAccess::ReadWrite)
        .unwrap();
    let destination_grant = authority
        .issue_grant(&scope, &destination, GrantAccess::ReadWrite)
        .unwrap();
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(
                "owner-1",
                "session-1",
                FAST_COVER_OPERATION_ID,
                vec![source_grant.grant_id, destination_grant.grant_id],
            ),
            plan,
        )
        .unwrap();
    let result = authority
        .apply(
            &cached.plan_id,
            &CallerIdentity::new("owner-1", "session-1"),
        )
        .unwrap();

    assert_eq!((result.applied, result.failed), (1, 1));
    assert_eq!(std::fs::read(&target).unwrap(), b"USER DATA");
    assert_eq!(std::fs::read(source.join("scan.pdf")).unwrap(), b"SOURCE");
}

#[test]
fn naming_keeps_the_canonical_code_untouched_and_preview_only() {
    let fixture = tempfile::TempDir::new().unwrap();
    let code = "AZE-SUN-INT-QMS-RFI-CIV-0064";

    assert_eq!(filename_for(code), format!("RFI No. {code}.pdf"));
    assert_eq!(folder_for(fixture.path(), code), fixture.path().join(code));
    assert_eq!(
        target_for(fixture.path(), code),
        fixture
            .path()
            .join(code)
            .join(format!("RFI No. {code}.pdf"))
    );
    assert_eq!(
        flat_target_for(fixture.path(), code),
        fixture.path().join(format!("RFI No. {code}.pdf"))
    );
    assert!(!fixture.path().join(code).exists());
}

#[test]
fn process_scans_rejects_an_unbounded_source_before_ocr() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    for index in 0..=10_000 {
        std::fs::write(source.join(format!("{index:05}.pdf")), b"").unwrap();
    }

    let error = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: true,
            keep_original: false,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &MissingOcr,
        |_| {},
        || false,
    )
    .expect_err("an oversized source must fail before OCR or plan construction");

    assert_eq!(error.code, "validation");
}

#[test]
fn review_rejects_an_unbounded_decision_payload_before_planning() {
    let fixture = tempfile::TempDir::new().unwrap();
    let destination = fixture.path().join("destination");
    let review = destination.join("_review");
    let trash = fixture.path().join("trash");
    std::fs::create_dir_all(&review).unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let source = review.join("scan.pdf");
    std::fs::write(&source, b"PDF").unwrap();
    let decisions = (0..=10_000)
        .map(|_| ReviewDecision {
            path: source.clone(),
            action: ReviewAction::Delete,
            code: String::new(),
        })
        .collect::<Vec<_>>();

    let error = review_preview(&destination, &trash, &decisions, "20260825T020304000005")
        .expect_err("an oversized decision payload must fail before plan construction");

    assert_eq!(error.code, "validation");
}

#[test]
fn a_repeated_rfi_in_one_scan_is_reported_as_a_duplicate_with_its_number() {
    let fixture = tempfile::TempDir::new().unwrap();
    let source = fixture.path().join("source");
    let destination = fixture.path().join("destination");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&destination).unwrap();
    write_multi_page_pdf(&source.join("batch.pdf"), 5);
    let ocr = FastCoverFixtureOcr(vec![
        "[continuation]",
        "AZE-SUN-INT-QMS-RFI-CIV-0064",
        "AZE-SUN-INT-QMS-RFI-CIV-0065",
        "AZE-SUN-INT-QMS-RFI-CIV-0064",
        "[continuation]",
    ]);
    let params = ProcessScansParams {
        source,
        destination: destination.clone(),
        organize_into_rfi_folders: false,
        keep_original: true,
        scan_mode: Default::default(),
        correct_orientation: false,
        trash_root: None,
    };
    let warnings = |plan: &docflow_lib::contracts::Plan| {
        plan.warnings
            .iter()
            .map(|warning| (warning.key.clone(), warning.subject.clone()))
            .collect::<Vec<_>>()
    };

    let plan = preview_fast_covers(&params, &ocr, |_| {}, || false).unwrap();
    assert_eq!(
        warnings(&plan),
        [
            ("warn.no_code".into(), "batch.pdf — pages 1-1".into()),
            (
                "warn.duplicate".into(),
                "batch.pdf — pages 4-5 — AZE-SUN-INT-QMS-RFI-CIV-0064".into()
            ),
        ]
    );
    let repeated = plan
        .steps
        .iter()
        .find(|step| {
            step.dst
                .as_deref()
                .is_some_and(|dst| dst.ends_with("batch - pages 0004-0005.pdf"))
        })
        .expect("the repeated packet still goes to review");
    assert_eq!(repeated.note_key.as_deref(), Some("note.needs_review"));
    assert_eq!(repeated.meta["code"], json!("AZE-SUN-INT-QMS-RFI-CIV-0064"));

    let taken = destination.join("CIV/RFI No. AZE-SUN-INT-QMS-RFI-CIV-0065.pdf");
    std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
    std::fs::write(&taken, b"existing").unwrap();
    let plan = preview_fast_covers(&params, &ocr, |_| {}, || false).unwrap();
    assert!(warnings(&plan).contains(&(
        "warn.exists".into(),
        "batch.pdf — pages 3-3 — AZE-SUN-INT-QMS-RFI-CIV-0065".into()
    )));
}
