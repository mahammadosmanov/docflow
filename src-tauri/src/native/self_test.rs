use super::*;

use crate::self_test::{self, Environment, ScreenFacts, SelfTestReport};

/// One test at a time. A second start is refused instead of queued.
static RUN_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SubmitParams {
    run_id: String,
    screen: ScreenFacts,
}

impl NativeBackend {
    /// The last report of this computer. A report that could not be sent is sent now.
    pub(super) fn self_test_status(&self, params: Value) -> Result<Value, BackendError> {
        decode_empty(params)?;
        self.require_admin()?;
        let running = RUN_LOCK.try_lock().is_err();
        let report = self_test::load(&self.self_test_path()).map(|report| {
            if report.uploaded || running {
                report
            } else {
                self.upload_self_test(report)
            }
        });
        Ok(self_test_state(running, report.as_ref()))
    }

    pub(crate) fn run_self_test<F>(&self, params: Value, progress: F) -> Result<Value, BackendError>
    where
        F: FnMut(ProgressEvent),
    {
        decode_empty(params)?;
        self.require_admin()?;
        let _running = RUN_LOCK
            .try_lock()
            .map_err(|_| BackendError::validation("error.selfTest.running"))?;
        let run = self_test::run(
            &Environment {
                ocr: NativeOcr::discover(),
                onedrive: self_test::onedrive_folder(),
                printers: Some(self.print.inventory().map_err(|error| error.message)),
                cloud_online: Some(self.cloud.list(1, now())?.online),
            },
            progress,
        )?;
        self_test::save(&self.self_test_path(), &run.report)?;
        Ok(json!({ "report": run.report, "identityImage": run.identity_image }))
    }

    /// Adds what the webview saw to the last report and sends it.
    pub(super) fn submit_self_test(&self, params: Value) -> Result<Value, BackendError> {
        let request: SubmitParams = decode(params)?;
        self.require_admin()?;
        let mut report = self_test::load(&self.self_test_path())
            .filter(|report| report.run_id == request.run_id)
            .ok_or_else(BackendError::invalid_params)?;
        if !report.uploaded && report.checks.iter().all(|check| check.id != "screen") {
            report.checks.push(self_test::screen_check(request.screen));
            self_test::save(&self.self_test_path(), &report)?;
        }
        if !report.uploaded {
            report = self.upload_self_test(report);
        }
        Ok(self_test_state(false, Some(&report)))
    }

    fn upload_self_test(&self, mut report: SelfTestReport) -> SelfTestReport {
        if self.cloud.push_self_test(&report, now()) {
            report.uploaded = true;
            // A lost flag only sends the same run ID again; the reader keeps one row per run.
            let _ = self_test::save(&self.self_test_path(), &report);
        }
        report
    }

    fn self_test_path(&self) -> PathBuf {
        self.app_data_dir.join("self-test.json")
    }

    fn require_admin(&self) -> Result<(), BackendError> {
        self.caller_identity()?;
        if self.auth.state().is_admin {
            Ok(())
        } else {
            Err(BackendError::permission_denied())
        }
    }
}

fn self_test_state(running: bool, report: Option<&SelfTestReport>) -> Value {
    json!({ "version": env!("CARGO_PKG_VERSION"), "running": running, "report": report })
}
