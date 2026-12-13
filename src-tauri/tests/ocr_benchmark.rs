use docflow_lib::{
    contracts::{Plan, StepKind},
    operations::process_scans::{
        OcrAdapter, OcrFailure, OcrRead, ProcessScansParams, ScanMode, preview_fast_covers,
    },
    rfi_code::find,
};
use std::{fs, path::Path, time::Instant};

#[allow(dead_code)]
mod fixture {
    include!("support/pdf_fixture.rs");

    pub fn stack(path: &Path, count: usize) {
        let mut pdf = ClassicPdf {
            root: 1,
            ..Default::default()
        };
        pdf.object(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        let mut kids = String::new();
        for index in 0..count {
            let id = 3 + 2 * u32::try_from(index).unwrap();
            kids.push_str(&format!("{id} 0 R "));
            pdf.object(id, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents {} 0 R >>",id+1));
            pdf.object(id + 1, raw_stream("", b"q Q"));
        }
        pdf.object(
            2,
            format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"),
        );
        fs::write(path, pdf.finish()).unwrap();
    }
}

// Synthetic OCR transcripts only. No expected label or boundary enters the adapter.
const TEXT: &[&str] = &[
    "AZE-SUN-INT-QMS-ITP-MEC-0001",
    "AZE-SUN-INT-QMS-RFI-CV-0064",
    "aze-sun-int-qms-rfi-civ-0064",
    "drawing",
    "AZE-SUN-INT-QMS-RFI-CIV-0064",
    "AZE-SUN-INT-QMS-RFI-MEC-0107",
    "AZE-SUN-INT-QMS-RFI-MEC-O1O7",
    "AZE-SUN-INT-QMS-RFI-CIV-0064",
    "annex",
    "AZE-SUN-INT-QMS-RFI-ELE-0234",
];
struct Transcripts;
impl OcrAdapter for Transcripts {
    fn supports_page_scan(&self) -> bool {
        true
    }
    fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }
    fn read_page(&self, _: &Path, index: usize) -> Result<OcrRead, OcrFailure> {
        Ok(OcrRead {
            matched: find(TEXT[index]),
            source: self.diagnostics(),
        })
    }
    fn diagnostics(&self) -> String {
        "synthetic transcript".into()
    }
}

fn assignments(plan: &Plan) -> Vec<Page<'_>> {
    let mut pages = vec![None; TEXT.len()];
    for step in plan
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::PdfPagesExtract)
    {
        let dst = Path::new(step.dst.as_deref().unwrap());
        let code = if dst.parent().unwrap().ends_with("_review") {
            None
        } else {
            let code = step.meta["code"].as_str().unwrap();
            assert!(dst.ends_with(docflow_lib::naming::filename_for(code)));
            Some(code)
        };
        let indexes = step.meta["pageIndexes"].as_array().unwrap();
        assert!(!indexes.is_empty());
        let first = indexes[0].as_u64().unwrap();
        for (offset, index) in indexes.iter().enumerate() {
            let index = usize::try_from(index.as_u64().unwrap()).unwrap();
            assert_eq!(
                index,
                usize::try_from(first).unwrap() + offset,
                "out-of-order group"
            );
            assert!(
                pages[index].replace((code, offset == 0)).is_none(),
                "duplicate page {index}"
            );
        }
    }
    pages
        .into_iter()
        .map(|p| p.expect("missing page"))
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Quality {
    correct: usize,
    incorrect: usize,
    review: usize,
    false_splits: usize,
    missed_splits: usize,
}

// Label (None means manual review) and whether a new group starts here.
type Page<'a> = (Option<&'a str>, bool);

fn score(truth: &[Page], actual: &[Page]) -> Quality {
    assert_eq!(truth.len(), actual.len());
    let mut q = Quality::default();
    for ((expected, split), (assigned, start)) in truth.iter().zip(actual) {
        if assigned.is_none() {
            q.review += 1;
        } else if assigned == expected {
            q.correct += 1;
        } else {
            q.incorrect += 1;
        }
        q.false_splits += usize::from(*start && !split);
        q.missed_splits += usize::from(*split && !start);
    }
    q
}

#[test]
fn counts_wrong_assignments_separately_from_abstentions_and_split_errors() {
    let truth = [
        (Some("A"), true),
        (Some("A"), false),
        (None, true),
        (Some("B"), true),
    ];
    let actual = [
        (Some("A"), true),
        (Some("B"), true),
        (Some("B"), false),
        (None, true),
    ];
    assert_eq!(
        score(&truth, &actual),
        Quality {
            correct: 1,
            incorrect: 2,
            review: 1,
            false_splits: 1,
            missed_splits: 1,
        }
    );
}

const CIV: &str = "AZE-SUN-INT-QMS-RFI-CIV-0064";
const MEC: &str = "AZE-SUN-INT-QMS-RFI-MEC-0107";
const ELE: &str = "AZE-SUN-INT-QMS-RFI-ELE-0234";
const TRUTH: &[Page] = &[
    (None, true),
    (None, false),
    (Some(CIV), true),
    (Some(CIV), false),
    (Some(CIV), false),
    (Some(MEC), true),
    (Some(MEC), false),
    (None, true),
    (None, false),
    (Some(ELE), true),
];

#[test]
fn synthetic_fast_scan_quality() {
    let dir = tempfile::tempdir().unwrap();
    let params = ProcessScansParams {
        source: dir.path().join("source"),
        destination: dir.path().join("output"),
        scan_mode: ScanMode::MultiRfi,
        organize_into_rfi_folders: true,
        keep_original: true,
        correct_orientation: false,
        trash_root: None,
    };
    fs::create_dir(&params.source).unwrap();
    fs::create_dir(&params.destination).unwrap();
    fixture::stack(&params.source.join("stack.pdf"), TEXT.len());
    for run in ["cold", "warm"] {
        let start = Instant::now();
        let plan = preview_fast_covers(&params, &Transcripts, |_| {}, || false).unwrap();
        let elapsed = start.elapsed();
        let actual = assignments(&plan);
        let q = score(TRUTH, &actual);
        println!(
            "synthetic {run} preview={elapsed:?} coverage={}/{} {q:?}",
            q.correct,
            TRUTH.len()
        );
        assert_eq!(
            q,
            Quality {
                correct: 6,
                review: 4,
                ..Quality::default()
            }
        );
    }
}
