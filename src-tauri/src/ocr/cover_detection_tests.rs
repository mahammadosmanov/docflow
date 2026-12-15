use super::*;
use identity_check::identity_tail;
use std::{env, fs, path::PathBuf, time::Instant};

fn is_confirmed_cover(read: &OcrRead) -> bool {
    read.source.starts_with("ocr:fast-cover:confirmed:")
        || read.source.starts_with("ocr:fast-cover:fallback:")
}

#[test]
fn fast_cover_requires_heading_template_mark_and_one_strict_identity() {
    let exact =
        "SUNRISE PROJECT\nREQUEST FOR INSPECTION (RFI)\nRFI No: AZE-SUN-INT-QMS-RFI-CIV-1348";
    assert!(confirmed_cover_read(exact, "test").is_some());
    assert!(
        confirmed_cover_read(
            "INTEC ENERGY SOLUTIONS\nREQUEST FOR INSPECTION\nAZE-SUN-INT-QMS-RFI-CIV-1348",
            "test"
        )
        .is_some()
    );
    assert!(confirmed_cover_read(
        "REQUEST FOR INSPECTION\nSUNRISE PROJECT\nAZE-SUN-INT-QMS-RFI-CIV-1348 AZE-SUN-INT-QMS-RFI-CIV-1349",
        "test"
    )
    .is_none());
    assert!(
        confirmed_cover_read("AZE-SUN-INT-QMS-ITP-CIV-0006 inspection stage", "test").is_none()
    );
    assert!(confirmed_cover_read("REQUEST FOR INSPECTION only", "test").is_none());
    assert!(
        confirmed_cover_read(
            "SUNRISE SOLAR PROJECT INTEC ENERGY SOLUTIONS AZE-SUN-INT-QMS-RFI-CIV-0001",
            "test"
        )
        .is_none()
    );
}

#[test]
fn oriented_cover_band_matches_full_rotation_for_odd_sizes() {
    let image = GrayImage {
        width: 5,
        height: 7,
        pixels: (0..35).map(|pixel| pixel as u8).collect(),
    };

    for direction in [0, 90, 180, 270] {
        let expected = cover_top_band(&rotate_gray_clockwise(&image, direction).unwrap()).unwrap();
        let actual = oriented_cover_top_band(&image, direction).unwrap();
        assert_eq!(actual, expected, "direction={direction}");
    }
}

#[test]
fn fast_cover_recognizes_ocr_clv_as_civ_with_alias_evidence() {
    let text = concat!(
        "SUNRISE PROJECT\n",
        "REQUEST FOR INSPECTION (RFI)\n",
        "RFI No: AZE-SUN-INT-QMS-RFI-CLV-1348"
    );
    assert!(exact_codes(text).is_empty());
    assert!(!find(text).ok());

    let read = confirmed_cover_read(text, "test").expect("OCR CLV is an exact alias");
    assert_eq!(read.matched.method, RfiMethod::OcrAlias);
    assert!(
        rfi_matches(text)
            .iter()
            .any(|matched| matched.method == RfiMethod::OcrAlias)
    );
    assert!(
        !cover_signals(text, false).strict_identity,
        "searchable text must not use the OCR-only alias"
    );
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-CIV-1348");
    assert!(read.source.contains("CLV->CIV"), "{}", read.source);
    let alias_match = rfi_matches(text)
        .into_iter()
        .find(|matched| matched.method == RfiMethod::OcrAlias)
        .expect("OCR candidate carries alias provenance");
    let observations = [
        (150, alias_match.clone()),
        (200, alias_match.clone()),
        (250, alias_match),
    ];
    let (matched, votes, dpis) = select_rfi_consensus(&observations, None)
        .expect("three distinct OCR resolutions confirm the alias");
    let consensus = consensus_read(matched, votes, dpis, None, false);
    assert_eq!(consensus.matched.code, "AZE-SUN-INT-QMS-RFI-CIV-1348");
    assert_eq!(consensus.matched.method, RfiMethod::OcrAlias);
    assert!(consensus.source.contains("alias:CLV->CIV"));
    let mixed_identity = rfi_matches("AZE-SUN-INT-QMS-RFI-CLV-1348 AZE-SUN-INT-QMS-RFI-CIV-1348");
    assert_eq!(mixed_identity.len(), 1);
    assert_eq!(mixed_identity[0].method, RfiMethod::Strict);
    for unsupported in ["CLX", "CIL", "CVV", "ARC"] {
        let text = format!(
            "SUNRISE PROJECT\nREQUEST FOR INSPECTION\nAZE-SUN-INT-QMS-RFI-{unsupported}-1348"
        );
        assert!(
            confirmed_cover_read(&text, "test").is_none(),
            "unsupported OCR discipline {unsupported} must not be repaired"
        );
    }
    assert!(
        confirmed_cover_read(
            "SUNRISE PROJECT\nREQUEST FOR INSPECTION\nAZE-SUN-INT-QMS-RFI-CLV-13481",
            "test"
        )
        .is_none(),
        "alias must not match a five-digit suffix"
    );
}

#[test]
fn fast_cover_recovers_a_head_hyphen_swallowed_by_a_table_rule() {
    let cover = "SUNRISE PROJECT\nREQUEST FOR INSPECTION (RFI)\nDate: 04.11.2026 RFI No: AZE-SUN4NT-QMS-RFI-PRC-0096 Rev: 0";
    let read = confirmed_cover_read(cover, "test").expect("damaged head cover is confirmed");
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-PRC-0096");
    assert_eq!(read.matched.method, RfiMethod::OcrAlias);
    assert!(read.source.ends_with(":alias:repair"), "{}", read.source);
    // No label, no recovery.
    assert!(
        confirmed_cover_read(
            "SUNRISE PROJECT\nREQUEST FOR INSPECTION\nAZE-SUN4NT-QMS-RFI-PRC-0096",
            "test"
        )
        .is_none()
    );
    // Head too far from the fixed head, unknown discipline, longer serial, two codes.
    for text in [
        "RFI No: XYZ-ABC-DEF-GHI-RFI-PRC-0096",
        "RFI No: AZE-SUN4NT-QMS-RFI-XYZ-0096",
        "RFI No: AZE-SUN4NT-QMS-RFI-PRC-00961",
        "RFI No: AZE-SUN4NT-QMS-RFI-PRC-0096 RFI No: AZE-SUN4NT-QMS-RFI-PRC-0097",
    ] {
        assert!(damaged_identity(text).is_none(), "{text}");
    }
}

#[test]
fn fast_cover_reads_the_windows_o_for_zero_and_missed_heading_cases() {
    // Logged on Windows: the serial's zero read as the letter O.
    let o_for_zero = "SUNRISE PROJECT\nREQUEST FOR INSPECTION\nDate: 14.11.2026 RFI No: AZE-SUN-INT-QMS-RFI-ELE-O069 Rev: 0";
    let read = confirmed_cover_read(o_for_zero, "test").expect("O for 0 is repaired");
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-ELE-0069");
    assert_eq!(read.matched.method, RfiMethod::OcrAlias);
    assert_eq!(read.matched.confidence, 0.9);
    // Logged on Windows: heading missed, exact labeled identity and template mark present.
    let no_heading = "INTEC SUNRISE PROJECT\nDate: 14.11.2026 RFI No: AZE-SUN-INT-QMS-RFI-ELE-0067 Rev: 0\nFor the attention of: Inspector\nDiscipline: Electrical";
    let read = confirmed_cover_read(no_heading, "test").expect("labeled identity confirms");
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-ELE-0067");
    assert_eq!(read.matched.method, RfiMethod::Strict);
    // A checklist page that only mentions the code after another report number is no cover.
    assert!(
        confirmed_cover_read(
            "INTEC SUNRISE PROJECT MATERIAL RECEIVING INSPECTION\nREPORT/RFINO. AZE-SUN-MRC-0096 / AZE-SUN-INT-QMS-RFI-PRC-0096",
            "test"
        )
        .is_none()
    );
    // Serial with no real digit, or an unrelated letter, is never repaired.
    for text in [
        "RFI No: AZE-SUN-INT-QMS-RFI-ELE-OOOO",
        "RFI No: AZE-SUN-INT-QMS-RFI-ELE-0O6X",
        "RFI No: AZE-SUN-INT-QMS-RFI-ELE-O0690",
        // RFI serials always have four digits, so a short serial is never repaired.
        "RFI No: AZE-SUN-INT-QMS-RFI-ELE-O69",
        "RFI No: AZE-SUN4NT-QMS-RFI-PRC-96",
    ] {
        assert!(damaged_identity(text).is_none(), "{text}");
    }
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_PDF and DOCFLOW_COVER_LAB_TESSERACT to check a supplied cover page"]
fn production_fast_cover_detects_the_supplied_first_page() {
    let source = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_PDF").expect("DOCFLOW_COVER_LAB_PDF is required"),
    );
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    let ocr = NativeOcr::with_tesseract(tesseract);
    let started = Instant::now();
    let read = read_fast_cover_page(&ocr, &source, 0)
        .expect("fast detector should process the supplied cover");
    eprintln!(
        "supplied_cover elapsed_ms={} confirmed={} source={}",
        started.elapsed().as_millis(),
        is_confirmed_cover(&read),
        read.source
    );
    assert!(
        is_confirmed_cover(&read),
        "first page must be confirmed cover"
    );
}

#[test]
#[ignore = "set DOCFLOW_BAKED_180_COVER_PDF and DOCFLOW_COVER_LAB_TESSERACT to check the pixel-rotated CIV-1158 cover"]
fn production_fast_cover_scans_past_wordy_direction_zero_noise() {
    let source = PathBuf::from(
        env::var_os("DOCFLOW_BAKED_180_COVER_PDF")
            .expect("DOCFLOW_BAKED_180_COVER_PDF is required"),
    );
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    let ocr = NativeOcr::with_tesseract(tesseract);
    let read = read_fast_cover_page(&ocr, &source, 0).expect("fast OCR should process the cover");
    assert!(is_confirmed_cover(&read), "{}", read.source);
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-CIV-1158");
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_PDF and DOCFLOW_COVER_LAB_TESSERACT to benchmark a supplied scan"]
fn benchmark_fast_cover_scan_against_current_page_ocr() {
    let source = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_PDF").expect("DOCFLOW_COVER_LAB_PDF is required"),
    );
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    assert!(tesseract.is_file(), "Tesseract executable is unavailable");
    let ocr = NativeOcr::with_tesseract(tesseract);
    let page_count = crate::pdf::inspect(&source)
        .expect("sample PDF should be inspectable")
        .page_count;
    let current_started = Instant::now();
    let mut current_covers = 0;
    for page_index in 0..page_count {
        let started = Instant::now();
        let read = ocr
            .read_page(&source, page_index)
            .expect("current OCR should process the sample page");
        current_covers +=
            usize::from(read.matched.method == RfiMethod::Strict && read.matched.confidence >= 0.8);
        eprintln!(
            "current page={} elapsed_ms={} exact_identity={}",
            page_index + 1,
            started.elapsed().as_millis(),
            read.matched.method == RfiMethod::Strict && read.matched.confidence >= 0.8
        );
    }
    let current_elapsed = current_started.elapsed();

    let fast_started = Instant::now();
    let mut fast_covers = 0;
    for page_index in 0..page_count {
        let started = Instant::now();
        let read = read_fast_cover_page(&ocr, &source, page_index)
            .expect("fast OCR should process the sample page");
        let confirmed = is_confirmed_cover(&read);
        fast_covers += usize::from(confirmed);
        eprintln!(
            "fast page={} elapsed_ms={} confirmed={confirmed} source={}",
            page_index + 1,
            started.elapsed().as_millis(),
            read.source
        );
    }
    let fast_elapsed = fast_started.elapsed();
    eprintln!(
        "pages={page_count} current_ms={} current_exact_pages={current_covers} fast_ms={} fast_cover_candidates={fast_covers}",
        current_elapsed.as_millis(),
        fast_elapsed.as_millis()
    );
    assert!(
        page_count > 0,
        "sample PDF should contain at least one page"
    );
    assert_eq!(fast_covers, 1, "sample must have one cover");
    assert_eq!(current_covers, 1, "current OCR must recognize its cover");
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_MANIFEST and DOCFLOW_COVER_LAB_TESSERACT to test a local PDF corpus"]
fn benchmark_production_fast_cover_scan_corpus_and_rotations() {
    let manifest = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_MANIFEST").expect("DOCFLOW_COVER_LAB_MANIFEST is required"),
    );
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    assert!(tesseract.is_file(), "Tesseract executable is unavailable");
    let sources = fs::read_to_string(&manifest)
        .expect("cover corpus manifest should be readable")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    assert!(!sources.is_empty(), "cover corpus should not be empty");

    let ocr = NativeOcr::with_tesseract(tesseract);
    let temporary = tempfile::tempdir().expect("temporary cover corpus should open");
    let mut source_hits = 0;
    let mut continuation_false_covers = 0;
    let mut continuation_uncertain = 0;
    let mut rotation_hits = 0;
    let mut rotation_misses = 0;
    let mut rotation_variants = 0;

    for (sample_index, source) in sources.iter().enumerate() {
        assert!(source.is_file(), "cover corpus PDF is unavailable");
        let facts = crate::pdf::inspect(source).expect("cover corpus PDF should be valid");
        assert!(facts.page_count > 0, "cover corpus PDF should not be empty");
        let source_label = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("sample.pdf");
        let source_result = scan_corpus_pages(&ocr, source, 0..facts.page_count);
        source_hits += usize::from(source_result.0);
        continuation_false_covers += source_result.1;
        continuation_uncertain += source_result.2;
        eprintln!(
            "corpus file={source_label} pages={} cover={} continuation_false_covers={} continuation_uncertain={}",
            facts.page_count, source_result.0, source_result.1, source_result.2
        );

        for angle in [90_i64, 180, 270] {
            let rotated = temporary
                .path()
                .join(format!("sample-{sample_index}-{angle}.pdf"));
            let rotations = facts
                .pages
                .iter()
                .enumerate()
                .map(|(page_index, page)| (page_index, (page.rotation + angle).rem_euclid(360)))
                .collect::<Vec<_>>();
            if let Err(error) = crate::pdf::rotate_pages_incremental(source, &rotated, &rotations) {
                eprintln!("corpus_rotation=SKIP file={source_label} angle={angle} reason={error}");
                continue;
            }
            rotation_variants += 1;
            let rotated_facts =
                crate::pdf::inspect(&rotated).expect("rotated test copy should remain inspectable");
            let cover_pages = [0]
                .into_iter()
                .chain((facts.page_count >= 20).then_some(facts.page_count - 1))
                .collect::<Vec<_>>();
            let result = scan_corpus_pages(&ocr, &rotated, cover_pages.iter().copied());
            rotation_hits += usize::from(result.0);
            rotation_misses += usize::from(!result.0);
            continuation_false_covers += result.1;
            continuation_uncertain += result.2;
            assert_eq!(rotated_facts.page_count, facts.page_count);
        }
    }

    eprintln!(
        "corpus_summary sources={} original_cover_hits={source_hits} continuation_false_covers={continuation_false_covers} continuation_uncertain={continuation_uncertain} rotated_variants={rotation_variants} rotated_cover_hits={rotation_hits} rotated_cover_misses={rotation_misses}",
        sources.len()
    );
    assert_eq!(
        source_hits,
        sources.len(),
        "every source cover must be detected"
    );
    assert_eq!(
        continuation_false_covers, 0,
        "continuations must not split groups"
    );
    assert_eq!(
        continuation_uncertain, 0,
        "continuations must not enter Review"
    );
    assert_eq!(
        rotation_hits, rotation_variants,
        "rotated covers must be detected"
    );
    assert_eq!(rotation_misses, 0, "rotated covers must not be missed");
}

fn scan_corpus_pages<I>(ocr: &NativeOcr, source: &Path, pages: I) -> (bool, usize, usize)
where
    I: IntoIterator<Item = usize>,
{
    let mut first_page_cover = false;
    let mut continuation_false_covers = 0;
    let mut continuation_uncertain = 0;
    for page_index in pages {
        let read = read_fast_cover_page(ocr, source, page_index)
            .expect("corpus page should render and scan");
        let confirmed = is_confirmed_cover(&read);
        if page_index == 0 {
            first_page_cover = confirmed;
        } else {
            continuation_false_covers += usize::from(confirmed);
            continuation_uncertain +=
                usize::from(!confirmed && read.source.starts_with("ocr:fast-cover:uncertain:"));
        }
    }
    (
        first_page_cover,
        continuation_false_covers,
        continuation_uncertain,
    )
}

fn confirmed_read() -> OcrRead {
    confirmed_cover_read(
        "SUNRISE PROJECT\nREQUEST FOR INSPECTION (RFI)\nRFI No: AZE-SUN-INT-QMS-RFI-CIV-1348",
        "test",
    )
    .expect("fixture is a confirmed cover")
}

#[test]
fn cover_first_identity_trusts_only_a_confirmed_strict_cover() {
    let read = cover_first_identity(Ok(confirmed_read()), || {
        panic!("full OCR must not run after a confirmed cover")
    })
    .unwrap();
    assert_eq!(read.matched.code, "AZE-SUN-INT-QMS-RFI-CIV-1348");
    assert!(read.source.starts_with("ocr:fast-cover:confirmed:"));
}

#[test]
fn cover_first_identity_falls_back_to_full_ocr_for_everything_else() {
    let full = || {
        Ok(OcrRead {
            matched: find("AZE-SUN-INT-QMS-RFI-MEC-0007"),
            source: "ocr:full".to_string(),
        })
    };
    for fast in [
        Ok(uncertain_cover_read("x".to_string())),
        Ok(no_cover_signal_read()),
        Err(OcrFailure::Document("render failed".to_string())),
    ] {
        let read = cover_first_identity(fast, full).unwrap();
        assert_eq!(read.source, "ocr:full");
    }
}

#[test]
fn cover_first_identity_never_masks_a_missing_engine() {
    let error = cover_first_identity(Err(OcrFailure::EngineMissing), || {
        panic!("full OCR must not run without an engine")
    })
    .unwrap_err();
    assert!(matches!(error, OcrFailure::EngineMissing));
}

#[test]
fn cover_first_identity_rejects_a_non_strict_match_labelled_as_a_cover() {
    let mut forged = confirmed_read();
    forged.matched.method = RfiMethod::Fuzzy;
    let read = cover_first_identity(Ok(forged), || {
        Ok(OcrRead {
            matched: find(""),
            source: "ocr:full".to_string(),
        })
    })
    .unwrap();
    assert_eq!(read.source, "ocr:full");
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_SOURCE_DIR and DOCFLOW_COVER_LAB_TESSERACT to preview a supplied scan folder"]
fn production_multi_rfi_preview_of_supplied_folder() {
    let source = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_SOURCE_DIR")
            .expect("DOCFLOW_COVER_LAB_SOURCE_DIR is required"),
    );
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    let destination = tempfile::tempdir().expect("temporary destination should open");
    let ocr = NativeOcr::with_tesseract(tesseract);
    let plan = crate::operations::process_scans::preview_fast_covers(
        &crate::operations::process_scans::ProcessScansParams {
            source,
            destination: destination.path().to_path_buf(),
            organize_into_rfi_folders: false,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        &ocr,
        |_| {},
        || false,
    )
    .expect("preview should complete");
    for warning in &plan.warnings {
        eprintln!("LAB warning {} {}", warning.key, warning.subject);
    }
    for step in &plan.steps {
        eprintln!(
            "LAB step {:?} dst={:?} meta={:?}",
            step.kind, step.dst, step.meta
        );
    }
}

#[test]
#[ignore = "set DOCFLOW_COVER_LAB_PDF, DOCFLOW_COVER_LAB_PAGE and DOCFLOW_COVER_LAB_TESSERACT to check one cover identity cell"]
fn production_identity_check_of_supplied_cover() {
    let source = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_PDF").expect("DOCFLOW_COVER_LAB_PDF is required"),
    );
    let page = env::var("DOCFLOW_COVER_LAB_PAGE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let tesseract = PathBuf::from(
        env::var_os("DOCFLOW_COVER_LAB_TESSERACT")
            .expect("DOCFLOW_COVER_LAB_TESSERACT is required"),
    );
    let check = NativeOcr::with_tesseract(tesseract)
        .check_cover_identity(&source, page)
        .expect("identity check should run");
    eprintln!(
        "LAB reread_tail={:?} crop_bytes={}",
        check.reread_tail,
        check.crop_data_url.as_ref().map_or(0, String::len)
    );
    if let (Some(url), Ok(out)) = (check.crop_data_url, env::var("DOCFLOW_COVER_LAB_CROP_OUT")) {
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            url.trim_start_matches("data:image/png;base64,"),
        )
        .unwrap();
        fs::write(out, bytes).unwrap();
    }
}

#[test]
fn identity_tail_reads_only_an_exact_unique_discipline_and_number() {
    assert_eq!(
        identity_tail("RFI No: AZE-SUN4NT-QMS-RFI-PRC-0096").as_deref(),
        Some("PRC-0096")
    );
    assert_eq!(identity_tail("QMS-RFI-ELE-69").as_deref(), Some("ELE-0069"));
    assert_eq!(identity_tail("RFI-XYZ-0096"), None);
    assert_eq!(identity_tail("RFI-PRC-00961"), None);
    assert_eq!(identity_tail("RFI-PRC-0096 RFI-ELE-0069"), None);
}

#[test]
fn rfi_reference_on_an_attachment_does_not_confirm_a_cover() {
    for attachment in [
        "SUNRISE PROJECT\nPILE RAMMING INSTALLATION CHECKLIST\nRFI No. AZE-SUN-INT-QMS-RFI-MEC-0421",
        "INTEC\nPV MODULE INSTALLATION INSPECTION REPORT\nReport/RFI No. AZE-SUN-INT-QMS-RFI-MEC-0421",
    ] {
        assert!(confirmed_cover_read(attachment, "test").is_none());
    }
}

#[test]
fn cover_verification_requires_agreement_on_the_serial() {
    let first = confirmed_read();
    let mut other = first.clone();
    other.matched = find("AZE-SUN-INT-QMS-RFI-CIV-1349");
    let conflict = verify_cover_reads(first.clone(), other, &BTreeSet::new());
    assert!(!conflict.matched.ok());
    assert!(conflict.source.contains("conflicting-identities"));

    let text_conflict = BTreeSet::from(["AZE-SUN-INT-QMS-RFI-CIV-1349".to_string()]);
    assert!(
        !verify_cover_reads(first.clone(), first.clone(), &text_conflict)
            .matched
            .ok()
    );
    assert!(is_confirmed_cover(&verify_cover_reads(
        first.clone(),
        first,
        &BTreeSet::new()
    )));
}
