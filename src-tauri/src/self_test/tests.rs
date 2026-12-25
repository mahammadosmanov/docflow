use super::*;
use crate::ocr::NativeOcr;

fn environment() -> Environment {
    Environment {
        ocr: NativeOcr::with_tesseract("missing-tesseract"),
        onedrive: None,
        printers: Some(Ok(PrinterInventory {
            printers: vec!["Office HP 4th floor".to_string()],
            default_printer: Some("Office HP 4th floor".to_string()),
        })),
        cloud_online: Some(true),
    }
}

fn check<'a>(report: &'a SelfTestReport, id: &str) -> &'a SelfTestCheck {
    report.checks.iter().find(|check| check.id == id).unwrap()
}

#[test]
fn file_checks_pass_and_a_missing_engine_fails_only_its_own_checks() {
    let mut events = Vec::new();
    let run = run(&environment(), |event| events.push(event)).unwrap();
    let report = &run.report;
    assert_eq!(report.checks.len(), CHECKS.len());
    for id in [
        "settings",
        "group_files",
        "folder_index",
        "long_folder",
        "workbooks",
        "printers",
        "cloud",
    ] {
        assert_eq!(
            check(report, id).status,
            SelfTestStatus::Passed,
            "{id}: {}",
            check(report, id).detail
        );
    }
    for id in ["ocr_scan", "cover_pictures"] {
        assert_eq!(check(report, id).status, SelfTestStatus::Failed, "{id}");
    }
    assert_eq!(check(report, "onedrive").status, SelfTestStatus::Skipped);
    assert_eq!(events.len(), CHECKS.len() + 1);
    assert!(!report.summary().contains("HP"), "printer names stay local");
    assert!(report.summary().len() < 8_000);
}

#[test]
fn a_synchronized_folder_is_left_exactly_as_it_was() {
    let synchronized = tempfile::tempdir().unwrap();
    fs::write(synchronized.path().join("mine.txt"), b"keep").unwrap();
    let mut environment = environment();
    environment.onedrive = Some(synchronized.path().to_path_buf());
    let run = run(&environment, |_| {}).unwrap();
    assert_eq!(
        check(&run.report, "onedrive").status,
        SelfTestStatus::Passed,
        "{}",
        check(&run.report, "onedrive").detail
    );
    let left = fs::read_dir(synchronized.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(left, ["mine.txt"]);
}

#[test]
fn details_never_carry_a_path_or_an_address() {
    for private in [
        r"C:\Users\Operator\OneDrive - Company\RFI.xlsx is locked",
        "open /Users/operator/file.pdf failed",
        "sent by operator@example.com",
    ] {
        assert_eq!(safe_detail(private), "[path removed]");
    }
    assert_eq!(safe_detail("files=3 of=4"), "files=3 of=4");
    assert_eq!(safe_detail(&"x".repeat(500)).len(), MAX_DETAIL_CHARS);
}

#[test]
fn a_report_survives_saving_and_a_damaged_file_counts_as_no_report() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("self-test.json");
    assert!(load(&path).is_none());
    let report = SelfTestReport {
        schema: SCHEMA,
        run_id: "run".to_string(),
        version: "1.0.0".to_string(),
        os: "windows".to_string(),
        arch: "x86_64".to_string(),
        started_at: "2026-12-25T00:00:00Z".to_string(),
        checks: vec![screen_check(ScreenFacts {
            image_shown: false,
            width: 1080,
            height: 760,
            scale: f64::NAN,
        })],
        uploaded: false,
    };
    save(&path, &report).unwrap();
    save(&path, &report).unwrap();
    assert_eq!(load(&path), Some(report.clone()));
    assert_eq!(report.count(SelfTestStatus::Failed), 1);
    fs::write(&path, b"{").unwrap();
    assert!(load(&path).is_none());
}
