use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use serde_json::{Value, json};

use super::{Context, Outcome, fixtures, value_u64};
use crate::{
    cap_fs::CapabilityRoot,
    contracts::Plan,
    errors::BackendError,
    fs_ops::{FilesystemAuthority, file_sha256},
    ooxml::read_workbook,
    operations::{
        pdf_orientation::{
            OrientationDetection, OrientationDetector, PdfOrientationParams, preview_indexed,
        },
        process_scans::{
            CoverEvidence, ProcessScansParams, attach_cover_checks, preview_fast_covers,
        },
        rfi_file_group::{self, GroupRfiFilesParams},
    },
    paths::{CallerIdentity, GrantAccess, GrantScope},
    plan_store::{BackendOrigin, PlanBinding},
    rfi_follow_up, rfi_log,
    scan_index::ScanIndex,
};

const OWNER: &str = "self-test";
const EXCEL_FOLDER: &str = "excel";

pub(super) fn settings(context: &mut Context) -> Result<Outcome, String> {
    let root = folder(context.root, "settings")?;
    let (bootstrap, _) = crate::smoke::bootstrap_settings(&root)?;
    Ok(Outcome::Passed(format!(
        "operations={}",
        bootstrap.operations.len()
    )))
}

pub(super) fn ocr_scan(context: &mut Context) -> Result<Outcome, String> {
    let root = folder(context.root, "ocr-scan")?;
    let facts = crate::smoke::run_ocr_fixture(&root, &context.environment.ocr)?;
    Ok(Outcome::Passed(format!(
        "ocrMs={} operationMs={}",
        facts.first_ocr_millis, facts.operation_millis
    )))
}

/// Four scanned covers must give four exact numbers and four pictures for the Preview.
pub(super) fn cover_pictures(context: &mut Context) -> Result<Outcome, String> {
    let root = folder(context.root, "covers")?;
    let (source, destination, work) = (
        folder(&root, "source")?,
        folder(&root, "destination")?,
        folder(&root, "work")?,
    );
    let mut expected = BTreeSet::new();
    for (index, discipline) in fixtures::DISCIPLINES.iter().enumerate() {
        let code = fixtures::code(discipline, 9101 + index as u32);
        fixtures::write_scanned_cover(&source, &format!("scan-{index}.pdf"), &work, &code)?;
        expected.insert(code);
    }
    let ocr = &context.environment.ocr;
    let mut plan = preview_fast_covers(
        &ProcessScansParams {
            source,
            destination,
            organize_into_rfi_folders: false,
            keep_original: true,
            scan_mode: Default::default(),
            correct_orientation: false,
            trash_root: None,
        },
        ocr,
        |_| {},
        || false,
    )
    .map_err(|error| failure("preview", &error))?;
    attach_cover_checks(&mut plan, |path, page| {
        ocr.check_cover_identity(path, page)
            .ok()
            .map(|check| CoverEvidence {
                crop_data_url: check.crop_data_url,
                reread_tail: check.reread_tail,
            })
    });
    let rows = editor_rows(&plan);
    let found = rows
        .iter()
        .filter_map(|row| row["code"].as_str().map(str::to_string))
        .collect::<BTreeSet<_>>();
    let pictures = rows
        .iter()
        .filter_map(|row| row["coverCrop"].as_str())
        .collect::<Vec<_>>();
    let agreeing = rows
        .iter()
        .filter(|row| row["rereadKey"] == "rfi.fastScan.reread.agrees")
        .count();
    context.identity_image = pictures.first().map(ToString::to_string);
    let detail = format!(
        "numbers={} pictures={} agreeing={agreeing} of={}",
        found.intersection(&expected).count(),
        pictures.len(),
        expected.len(),
    );
    // A second read may miss a digit on a good scan, so it is reported, not required.
    if found == expected && pictures.len() == expected.len() {
        Ok(Outcome::Passed(detail))
    } else {
        Err(detail)
    }
}

pub(super) fn group_files(context: &mut Context) -> Result<Outcome, String> {
    let root = folder(context.root, "group")?;
    group_in(&root, &folder(context.root, "group-journal")?, context)
}

/// The same file work inside the synchronized folder, where locks and placeholders differ.
pub(super) fn onedrive(context: &mut Context) -> Result<Outcome, String> {
    let Some(onedrive) = context.environment.onedrive.clone() else {
        return Ok(Outcome::Skipped("no_onedrive"));
    };
    let root = tempfile::Builder::new()
        .prefix("DocFlow-test-")
        .tempdir_in(onedrive)
        .map_err(|error| format!("folder create: {:?}", error.kind()))?;
    let journal = folder(context.root, "onedrive-journal")?;
    let outcome = group_in(root.path(), &journal, context);
    let removed = root.close();
    let outcome = outcome?;
    removed.map_err(|error| format!("folder remove: {:?}", error.kind()))?;
    Ok(outcome)
}

fn group_in(root: &Path, journal: &Path, context: &Context) -> Result<Outcome, String> {
    let (source, destination) = (folder(root, "incoming")?, folder(root, "grouped")?);
    let [first, second, third, orphan] = [
        fixtures::code("CIV", 9101),
        fixtures::code("MEC", 9102),
        fixtures::code("MEC", 9103),
        fixtures::code("ELE", 9104),
    ];
    crate::smoke::write_lines_pdf(&source.join(format!("{first} sketch.pdf")), &["Sketch"])?;
    crate::smoke::write_lines_pdf(&source.join(format!("{orphan}.pdf")), &["No mail"])?;
    fixtures::write_docx(&source.join("checklist.docx"), &second)?;
    write(
        &source.join("one.eml"),
        &format!("Subject: {first}\r\n\r\nTest"),
    )?;
    write(
        &source.join("two.eml"),
        &format!("Subject: Test\r\n\r\n{second} and {third}"),
    )?;
    write(&source.join("notes.txt"), "No number here")?;
    let before = folder_hashes(&source)?;
    let plan = rfi_file_group::preview(
        &GroupRfiFilesParams {
            source: source.clone(),
            destination: destination.clone(),
        },
        &context.environment.ocr,
        |_| {},
        || false,
    )
    .map_err(|error| failure("preview", &error))?;
    let expected = [
        destination
            .join("CIV")
            .join(&first)
            .join(format!("{first} sketch.pdf")),
        destination.join("CIV").join(&first).join("one.eml"),
        destination.join("MEC").join(&second).join("checklist.docx"),
        destination.join("MEC").join(&second).join("two.eml"),
        destination.join("MEC").join(&third).join("two.eml"),
    ];
    let applied = apply_and_undo(
        journal,
        rfi_file_group::OPERATION_ID,
        &[
            (&source, GrantAccess::Read),
            (&destination, GrantAccess::ReadWrite),
        ],
        plan,
        || {
            let missing = expected.iter().filter(|path| !path.is_file()).count();
            if missing > 0 {
                return Err(format!("missing copies={missing}"));
            }
            if destination.join("ELE").exists() {
                return Err("an RFI without mail was placed".to_string());
            }
            Ok(())
        },
    )?;
    if folder_hashes(&source)? != before {
        return Err("incoming files changed".to_string());
    }
    if fs::read_dir(&destination).map_err(io)?.next().is_some() {
        return Err("undo left files behind".to_string());
    }
    Ok(Outcome::Passed(format!("applied={applied}")))
}

struct UprightDetector;

impl OrientationDetector for UprightDetector {
    fn detect_page(&self, _path: &Path, _page: usize) -> Result<OrientationDetection, String> {
        Ok(OrientationDetection {
            rotate_clockwise: 0,
            confidence: 20.0,
            method: "self-test".to_string(),
        })
    }

    fn diagnostics(&self) -> String {
        "self test".to_string()
    }
}

/// Interrupted, repeated, changed and forced scans of one folder.
pub(super) fn folder_index(context: &mut Context) -> Result<Outcome, String> {
    const FILES: u64 = 24;
    let root = folder(context.root, "index")?;
    let (system, review) = (folder(&root, "system")?, folder(&root, "review")?);
    let pdf = |number: u64| {
        let discipline = fixtures::DISCIPLINES[(number % 4) as usize];
        system
            .join(discipline)
            .join(format!("RFI-{number:04}"))
            .join("document.pdf")
    };
    let write_pdf = |number: u64, line: &str| {
        let path = pdf(number);
        fs::create_dir_all(path.parent().unwrap_or(&system)).map_err(io)?;
        crate::smoke::write_lines_pdf(&path, &[line])
    };
    for number in 0..FILES {
        write_pdf(number, "First version")?;
    }
    let index = ScanIndex::new(root.join("scan-index.sqlite3"))?;
    let params = PdfOrientationParams {
        rfi_system_root: system.clone(),
        review_root: review,
    };
    let analyzed = AtomicUsize::new(0);
    let scan = |stop_after: usize, force: bool| {
        preview_indexed(
            &params,
            &UprightDetector,
            |event| {
                if event.phase == "orientation_analysis" {
                    analyzed.fetch_add(1, Ordering::Relaxed);
                }
            },
            || analyzed.load(Ordering::Relaxed) >= stop_after,
            Some(&index),
            OWNER,
            force,
        )
    };
    let interrupted = scan(4, false).is_err();
    let counts = |force: bool| {
        let plan = scan(usize::MAX, force).map_err(|error| failure("preview", &error))?;
        let meta = Value::Object(plan.meta);
        Ok::<_, String>((
            value_u64(&meta, "/scanIndex/reused"),
            value_u64(&meta, "/scanIndex/analyzed"),
        ))
    };
    let resumed = counts(false)?;
    let repeated = counts(false)?;
    write_pdf(0, "Second version with other content")?;
    write_pdf(FILES, "New file")?;
    let changed = counts(false)?;
    let forced = counts(true)?;
    let detail = format!(
        "interrupted={interrupted} resumed={}+{} repeated={}+{} changed={}+{} forced={}+{}",
        resumed.0, resumed.1, repeated.0, repeated.1, changed.0, changed.1, forced.0, forced.1
    );
    if resumed.0 + resumed.1 == FILES
        && repeated == (FILES, 0)
        && changed == (FILES - 1, 2)
        && forced == (0, FILES + 1)
    {
        Ok(Outcome::Passed(detail))
    } else {
        Err(detail)
    }
}

/// Enough long names that Windows must return the folder in several parts.
pub(super) fn long_folder(context: &mut Context) -> Result<Outcome, String> {
    const FILES: usize = 1_500;
    let root = folder(context.root, "long")?;
    for number in 0..FILES {
        write(
            &root.join(format!("{number:04}-{}.txt", "ə".repeat(100))),
            "",
        )?;
    }
    let canonical = fs::canonicalize(&root).map_err(io)?;
    let found = CapabilityRoot::open(&canonical)
        .and_then(|root| root.authorize_directory(&canonical))
        .and_then(|folder| folder.bounded_entries(FILES + 1))
        .map_err(io)?
        .into_iter()
        .map(|(name, _)| name)
        .collect::<BTreeSet<_>>()
        .len();
    if found == FILES {
        Ok(Outcome::Passed(format!("files={found}")))
    } else {
        Err(format!("files={found} of={FILES}"))
    }
}

/// Both workbook writers: apply, read back, undo to the exact original bytes.
pub(super) fn workbooks(context: &mut Context) -> Result<Outcome, String> {
    let kept = folder(context.root, EXCEL_FOLDER)?;
    let root = canonical_folder(context.root, "rfi-log")?;
    let log = root.join("RFI Log.xlsx");
    fixtures::write_rfi_log(&log)?;
    let values = json!({
        "workbook": log,
        "email_text": "Create 1 CIV RFI number\nITP No: 5\nItem: CIV-5.2.1\nTag No: N12, S14\nInspection Location: Foundation A",
        "email_provider": "offline",
        "gemini_api_key": "",
        "sheet_counts": {"CIV": 1, "MEC": 0, "ELE": 0, "PRC": 0},
        "overflow_next_day": true
    });
    let plan = rfi_log::preview(
        values.as_object().ok_or("log values")?,
        jiff::civil::date(2026, 8, 25),
        None,
        |_| {},
        || false,
    )
    .map_err(|error| failure("log preview", &error))?;
    let original = file_sha256(&log).map_err(io)?;
    apply_and_undo(
        &canonical_folder(context.root, "rfi-log-journal")?,
        "rfi.log_add",
        &[(&root, GrantAccess::ReadWrite)],
        plan,
        || {
            expect_cell(&log, 11, 1, &fixtures::code("CIV", 8))?;
            fs::copy(&log, kept.join("log.xlsx"))
                .map(|_| ())
                .map_err(io)
        },
    )?;
    if file_sha256(&log).map_err(io)? != original {
        return Err("undo did not restore the RFI Log".to_string());
    }

    let root = canonical_folder(context.root, "follow-up")?;
    let (source, target) = (root.join("RFI Log.xlsx"), root.join("Follow Up.xlsx"));
    fixtures::write_follow_up_source(&source)?;
    fixtures::write_follow_up_target(&target)?;
    let original = file_sha256(&target).map_err(io)?;
    let plan = {
        let mut source_file = File::open(&source).map_err(io)?;
        let mut target_file = File::options()
            .read(true)
            .write(true)
            .open(&target)
            .map_err(io)?;
        rfi_follow_up::preview_from_open_files(&source, &target, &mut source_file, &mut target_file)
            .map_err(|error| failure("follow up preview", &error))?
    };
    apply_and_undo(
        &canonical_folder(context.root, "follow-up-journal")?,
        rfi_follow_up::OPERATION_ID,
        &[(&root, GrantAccess::Read), (&root, GrantAccess::ReadWrite)],
        plan,
        || {
            for row in [2, 3] {
                expect_cell(&target, row, 3, "CIV-0041")?;
                expect_cell(&target, row, 4, "Completed")?;
            }
            fs::copy(&target, kept.join("follow-up.xlsx"))
                .map(|_| ())
                .map_err(io)
        },
    )?;
    if file_sha256(&target).map_err(io)? != original {
        return Err("undo did not restore the Follow Up".to_string());
    }
    Ok(Outcome::Passed("log=1 followUp=2".to_string()))
}

/// Desktop Excel must open and export both written workbooks. Nothing is printed.
pub(super) fn excel(context: &mut Context) -> Result<Outcome, String> {
    let folder = context.root.join(EXCEL_FOLDER);
    let files = ["log.xlsx", "follow-up.xlsx"].map(|name| folder.join(name));
    if files.iter().any(|path| !path.is_file()) {
        return Err("the written workbooks are missing".to_string());
    }
    open_in_excel(&files)
}

#[cfg(not(target_os = "windows"))]
fn open_in_excel(_files: &[PathBuf]) -> Result<Outcome, String> {
    Ok(Outcome::Skipped("windows_only"))
}

#[cfg(target_os = "windows")]
fn open_in_excel(files: &[PathBuf]) -> Result<Outcome, String> {
    use crate::{
        ooxml::ordered_workbook_discovery,
        platform::{
            excel::{ControlledPdfSubmitter, ExportedWorksheetPdf},
            windows::excel::excel_pipeline_with,
        },
        print_queue::{PrintFailure, PrintJob, file_signature_from_open_file},
        progress::{CancellationRegistry, CancellationToken},
    };
    use std::{sync::Arc, time::Instant};

    /// Receives the exported page instead of a printer.
    #[derive(Default)]
    struct PageCounter(AtomicUsize);

    impl ControlledPdfSubmitter for PageCounter {
        fn submit_pdf(
            &self,
            _job: &PrintJob,
            pdf: &ExportedWorksheetPdf,
            _cancellation: CancellationToken,
            _deadline: Instant,
        ) -> Result<(), PrintFailure> {
            self.0
                .fetch_add(pdf.validated_bytes()?.len(), Ordering::Relaxed);
            Ok(())
        }
    }

    let counter = Arc::new(PageCounter::default());
    let pipeline = excel_pipeline_with(Arc::clone(&counter) as Arc<dyn ControlledPdfSubmitter>);
    let cancellation = CancellationRegistry::default().register(OWNER);
    for path in files {
        let path = fs::canonicalize(path).map_err(io)?;
        let parent = path.parent().ok_or("workbook folder")?;
        let source = CapabilityRoot::open(parent)
            .and_then(|root| root.authorize(&path)?.anchor())
            .map_err(io)?;
        let mut file = source.open_read().map_err(io)?;
        let discovery =
            ordered_workbook_discovery(&mut file).map_err(|_| "workbook discovery".to_string())?;
        let signature = file_signature_from_open_file(&mut file, true)
            .map_err(|error| failure("signature", &error))?;
        let job = PrintJob {
            path: path.to_string_lossy().into_owned(),
            timeout_minutes: 2,
            signature,
            worksheet: discovery.worksheets.first().cloned(),
            workbook_safety: Some(discovery.safety),
            ..PrintJob::default()
        };
        match pipeline.export_and_submit(&job, &source, &mut file, cancellation.clone()) {
            Ok(_) => {}
            Err(error) if error.message == "error.print.excelUnavailable" => {
                return Ok(Outcome::Skipped("no_excel"));
            }
            Err(error) => {
                return Err(format!(
                    "{} {}",
                    error.message,
                    error.diagnostic_detail().unwrap_or_default()
                ));
            }
        }
    }
    Ok(Outcome::Passed(format!(
        "workbooks={} exportedBytes={}",
        files.len(),
        counter.0.load(Ordering::Relaxed)
    )))
}

pub(super) fn printers(context: &mut Context) -> Result<Outcome, String> {
    match &context.environment.printers {
        None => Ok(Outcome::Skipped("not_available")),
        Some(Err(error)) => Err(error.clone()),
        Some(Ok(inventory)) if inventory.printers.is_empty() => Ok(Outcome::Skipped("no_printer")),
        // Printer names can identify an office, so only facts about them are reported.
        Some(Ok(inventory)) => Ok(Outcome::Passed(format!(
            "printers={} default={} pdfPrinter={}",
            inventory.printers.len(),
            inventory.default_printer.is_some(),
            inventory
                .printers
                .iter()
                .any(|printer| printer == "Microsoft Print to PDF"),
        ))),
    }
}

pub(super) fn cloud(context: &mut Context) -> Result<Outcome, String> {
    match context.environment.cloud_online {
        None => Ok(Outcome::Skipped("not_available")),
        Some(true) => Ok(Outcome::Passed("history=online".to_string())),
        Some(false) => Err("history=offline".to_string()),
    }
}

/// Runs the plan with its own journal, checks the result and undoes it.
fn apply_and_undo(
    journal: &Path,
    operation: &str,
    folders: &[(&Path, GrantAccess)],
    plan: Plan,
    verify: impl FnOnce() -> Result<(), String>,
) -> Result<u64, String> {
    let authority = FilesystemAuthority::new(journal, Duration::from_secs(300));
    let caller = CallerIdentity::new(OWNER, "isolated-session");
    let scope = GrantScope::new(
        &caller.owner_id,
        &caller.session_id,
        "self-test-request",
        operation,
    );
    let grants = folders
        .iter()
        .map(|(path, access)| {
            authority
                .issue_grant(&scope, path, *access)
                .map(|grant| grant.grant_id)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| failure("grant", &error))?;
    let cached = authority
        .cache_plan(
            BackendOrigin::Rust,
            PlanBinding::new(&caller.owner_id, &caller.session_id, operation, grants),
            plan,
        )
        .map_err(|error| failure("plan", &error))?;
    let applied = authority
        .apply(&cached.plan_id, &caller)
        .map_err(|error| failure("apply", &error))?;
    let verified = if applied.failed == 0 && applied.applied > 0 {
        verify()
    } else {
        Err(format!(
            "applied={} failed={}",
            applied.applied, applied.failed
        ))
    };
    let undone = authority
        .undo(&applied.journal_id, &caller, None)
        .map_err(|error| failure("undo", &error))?;
    verified?;
    if undone.failed > 0 {
        return Err(format!("undo failed={}", undone.failed));
    }
    Ok(applied.applied)
}

fn expect_cell(workbook: &Path, row: u32, column: u32, expected: &str) -> Result<(), String> {
    let data = read_workbook(workbook).map_err(|_| "workbook read".to_string())?;
    let sheet = data.sheet("CIV").ok_or("workbook sheet")?;
    if sheet.value(row, column) == expected {
        Ok(())
    } else {
        Err(format!("cell row={row} column={column} differs"))
    }
}

fn editor_rows(plan: &Plan) -> Vec<Value> {
    plan.meta
        .get("editor")
        .and_then(|editor| editor.get("rows"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn folder(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    fs::create_dir_all(&path).map_err(io)?;
    Ok(path)
}

fn canonical_folder(root: &Path, name: &str) -> Result<PathBuf, String> {
    fs::canonicalize(folder(root, name)?).map_err(io)
}

fn folder_hashes(root: &Path) -> Result<BTreeSet<String>, String> {
    fs::read_dir(root)
        .map_err(io)?
        .map(|entry| {
            let path = entry.map_err(io)?.path();
            let hash = file_sha256(&path).map_err(io)?;
            Ok(format!("{:?}{hash}", path.file_name()))
        })
        .collect()
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(io)
}

fn io(error: std::io::Error) -> String {
    format!("file system: {:?}", error.kind())
}

fn failure(stage: &str, error: &BackendError) -> String {
    format!(
        "{stage}: {} {}",
        error.code,
        super::safe_detail(&error.message)
    )
}
