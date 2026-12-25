//! One-click release test. It works only on files it creates itself and reports results
//! without paths, names or document content (ADR 0068).

use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    time::Instant,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    contracts::ProgressEvent, diagnostics::contains_private_path, errors::BackendError,
    ocr::NativeOcr, print_queue::PrinterInventory,
};

mod checks;
mod fixtures;
#[cfg(test)]
mod tests;

/// History rows with this operation ID hold a report, not an operation.
pub const OPERATION_ID: &str = "app.self_test";
const SCHEMA: u8 = 1;
const MAX_DETAIL_CHARS: usize = 160;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SelfTestStatus {
    Passed,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestCheck {
    pub id: String,
    pub status: SelfTestStatus,
    pub millis: u64,
    pub detail: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestReport {
    pub schema: u8,
    pub run_id: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub started_at: String,
    pub checks: Vec<SelfTestCheck>,
    #[serde(default)]
    pub uploaded: bool,
}

impl SelfTestReport {
    pub fn count(&self, status: SelfTestStatus) -> u64 {
        self.checks
            .iter()
            .filter(|check| check.status == status)
            .count() as u64
    }

    /// The compact form stored in the shared history row.
    pub fn summary(&self) -> String {
        json!({
            "schema": self.schema,
            "version": self.version,
            "os": self.os,
            "arch": self.arch,
            "startedAt": self.started_at,
            "checks": self.checks.iter().map(|check| {
                json!([check.id, check.status, check.millis, check.detail])
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }
}

/// What the webview saw. The backend cannot check drawing itself.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenFacts {
    pub image_shown: bool,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

pub fn screen_check(facts: ScreenFacts) -> SelfTestCheck {
    let scale = if facts.scale.is_finite() {
        facts.scale.clamp(0.0, 16.0)
    } else {
        0.0
    };
    SelfTestCheck {
        id: "screen".to_string(),
        status: if facts.image_shown {
            SelfTestStatus::Passed
        } else {
            SelfTestStatus::Failed
        },
        millis: 0,
        detail: format!(
            "image={} size={}x{} scale={scale:.2}",
            facts.image_shown,
            facts.width.min(100_000),
            facts.height.min(100_000),
        ),
    }
}

/// Facts the caller already has access to. The checks never open the user's own data.
pub(crate) struct Environment {
    pub(crate) ocr: NativeOcr,
    /// Local OneDrive folder; the check adds and removes its own folder there.
    pub(crate) onedrive: Option<PathBuf>,
    /// `None` in the package smoke, which has no print service.
    pub(crate) printers: Option<Result<PrinterInventory, String>>,
    /// `None` in the package smoke, which has no signed-in user.
    pub(crate) cloud_online: Option<bool>,
}

pub(crate) enum Outcome {
    Passed(String),
    Skipped(&'static str),
}

pub(crate) struct Context<'a> {
    pub(crate) environment: &'a Environment,
    pub(crate) root: &'a Path,
    pub(crate) identity_image: Option<String>,
}

type Check = fn(&mut Context) -> Result<Outcome, String>;

const CHECKS: [(&str, Check); 11] = [
    ("settings", checks::settings),
    ("ocr_scan", checks::ocr_scan),
    ("cover_pictures", checks::cover_pictures),
    ("group_files", checks::group_files),
    ("onedrive", checks::onedrive),
    ("folder_index", checks::folder_index),
    ("long_folder", checks::long_folder),
    ("workbooks", checks::workbooks),
    ("excel", checks::excel),
    ("printers", checks::printers),
    ("cloud", checks::cloud),
];

pub(crate) struct Run {
    pub(crate) report: SelfTestReport,
    /// One scanned RFI No. picture, so the webview can prove that it displays.
    pub(crate) identity_image: Option<String>,
}

pub(crate) fn run(
    environment: &Environment,
    mut progress: impl FnMut(ProgressEvent),
) -> Result<Run, BackendError> {
    let root = tempfile::Builder::new()
        .prefix("DocFlow-test-")
        .tempdir()
        .map_err(|_| BackendError::request_failed("self test folder is unavailable"))?;
    let mut context = Context {
        environment,
        root: root.path(),
        identity_image: None,
    };
    let started_at = jiff::Timestamp::now().to_string();
    let total = CHECKS.len() as u64;
    let mut results = Vec::with_capacity(CHECKS.len() + 1);
    for (index, (id, check)) in CHECKS.iter().enumerate() {
        progress(ProgressEvent {
            phase: "self_test".to_string(),
            done: index as u64,
            total,
            subject: (*id).to_string(),
        });
        let started = Instant::now();
        // A defect in one check must not hide the results of the others.
        let outcome = catch_unwind(AssertUnwindSafe(|| check(&mut context)))
            .unwrap_or_else(|_| Err("the check stopped unexpectedly".to_string()));
        let (status, detail) = match outcome {
            Ok(Outcome::Passed(detail)) => (SelfTestStatus::Passed, detail),
            Ok(Outcome::Skipped(reason)) => (SelfTestStatus::Skipped, reason.to_string()),
            Err(detail) => (SelfTestStatus::Failed, detail),
        };
        results.push(SelfTestCheck {
            id: (*id).to_string(),
            status,
            millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            detail: safe_detail(&detail),
        });
    }
    progress(ProgressEvent {
        phase: "self_test".to_string(),
        done: total,
        total,
        subject: String::new(),
    });
    Ok(Run {
        report: SelfTestReport {
            schema: SCHEMA,
            run_id: uuid::Uuid::new_v4().to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            started_at,
            checks: results,
            uploaded: false,
        },
        identity_image: context.identity_image,
    })
}

/// Error text can name a folder. Such text never leaves the computer.
fn safe_detail(detail: &str) -> String {
    if contains_private_path(detail) || detail.contains(['\\', '/', '@']) {
        return "[path removed]".to_string();
    }
    detail
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_DETAIL_CHARS)
        .collect()
}

pub(crate) fn load(path: &Path) -> Option<SelfTestReport> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

pub(crate) fn save(path: &Path, report: &SelfTestReport) -> Result<(), BackendError> {
    let failed = || BackendError::request_failed("self test report could not be saved");
    let parent = path.parent().ok_or_else(failed)?;
    let bytes = serde_json::to_vec_pretty(report).map_err(|_| failed())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| failed())?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|_| failed())?;
    file.persist(path).map_err(|_| failed())?;
    Ok(())
}

/// The OneDrive folder of this Windows user, when OneDrive is set up.
pub(crate) fn onedrive_folder() -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    ["OneDriveCommercial", "OneDrive"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .find(|path| path.is_dir())
}

pub(crate) fn value_u64(value: &Value, pointer: &str) -> u64 {
    value
        .pointer(pointer)
        .and_then(Value::as_u64)
        .unwrap_or_default()
}
