use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{
    clipboard,
    contracts::{AuthState, ProgressEvent},
    diagnostics::{
        DiagnosticsInput, PreviewTiming, RecentErrorCodes, build_bundle, validate_bundle_content,
    },
    errors::BackendError,
    native::{NativeBackend, PathSelectionMode},
    ocr::NativeOcr,
    registry::first_missing_required,
};

pub(crate) struct BackendRouter {
    app: AppHandle,
    native: Arc<NativeBackend>,
    recent_error_codes: RecentErrorCodes,
    last_preview: Arc<Mutex<Option<(String, PreviewTiming)>>>,
    activity_log: std::sync::Arc<crate::activity_log::ActivityLog>,
    pending_update: Mutex<Option<Update>>,
    drop_inbox: paths::DropInbox,
}

fn path_dialog_filter(
    operation_id: &str,
    parameter_name: &str,
) -> Option<(&'static str, &'static [&'static str])> {
    match (operation_id, parameter_name) {
        ("rfi.log_add", "workbook")
        | ("rfi.follow_up_sync", "rfi_log_workbook" | "follow_up_workbook")
        | ("rfi.generate_concrete_documents", "rfi_log_workbook" | "follow_up_workbook") => {
            Some(("Excel (.xlsm, .xlsx)", &["xlsm", "xlsx"]))
        }
        ("rfi.generate_concrete_documents", "template_010" | "template_013") => {
            Some(("Excel (.xlsx)", &["xlsx"]))
        }
        ("rfi.generate_concrete_documents", "template_011" | "template_014") => {
            Some(("Word (.docx)", &["docx"]))
        }
        (crate::template_documents::OPERATION_ID, "rfi_log_workbook" | "follow_up_workbook") => {
            Some(("Excel (.xlsm, .xlsx)", &["xlsm", "xlsx"]))
        }
        _ => None,
    }
}

impl BackendRouter {
    /// Pulls shared templates shortly after start and every 30 minutes (ADR 0055).
    pub(crate) fn start_template_sync(&self) {
        let native = Arc::clone(&self.native);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(10));
            loop {
                native.sync_templates();
                std::thread::sleep(std::time::Duration::from_secs(30 * 60));
            }
        });
    }

    pub(crate) fn new(app: AppHandle) -> Result<Self, BackendError> {
        let native = Arc::new(NativeBackend::production()?);
        let activity_log = Arc::new(crate::activity_log::ActivityLog::new(
            crate::activity_log::ActivityLog::default_dir(),
        ));
        crate::activity_log::install_panic_hook(activity_log.clone());
        Ok(Self {
            app,
            native,
            recent_error_codes: RecentErrorCodes::default(),
            last_preview: Arc::default(),
            activity_log,
            pending_update: Mutex::new(None),
            drop_inbox: paths::DropInbox::default(),
        })
    }

    /// Records paths from an OS file drop on the main window. Only Rust sees the
    /// native drop event, so the webview never supplies a path it was not given.
    pub(crate) fn record_drop(&self, paths: Vec<PathBuf>) {
        self.drop_inbox.record(paths, std::time::Instant::now());
    }

    pub(crate) async fn call(
        &self,
        method: BackendMethod,
        params: Value,
        progress: Channel<ProgressEvent>,
    ) -> Result<Value, BackendError> {
        method.authorize(&self.native.auth_state())?;
        match method {
            BackendMethod::UpdateCheck => self.check_update(params).await,
            BackendMethod::UpdateInstall => self.install_update(params, progress).await,
            BackendMethod::SupportDiagnostics => self.support_diagnostics(params).await,
            BackendMethod::SupportCopyDiagnostics => self.copy_diagnostics(params).await,
            BackendMethod::SupportActivityLog => {
                validate_empty_params(&params)?;
                Ok(serde_json::json!({
                    "fileName": "docflow-activity-log.jsonl",
                    "mediaType": "application/x-ndjson",
                    "content": self.activity_log.export(),
                }))
            }
            BackendMethod::EnginePreview => self.preview(params, progress).await,
            BackendMethod::EngineApply => self.apply(params, progress).await,
            BackendMethod::EngineCancel => self.cancel(params).await,
            BackendMethod::EngineRevise | BackendMethod::EngineCopyTable => {
                self.run_native("native plan task failed", move |native| match method {
                    BackendMethod::EngineRevise => native.revise_native_plan(params),
                    BackendMethod::EngineCopyTable => native.copy_native_table(params),
                    _ => unreachable!("native plan method checked by caller"),
                })
                .await
            }
            BackendMethod::EngineUndo => self.undo(params).await,
            BackendMethod::PathsSelect => self.select_paths(params).await,
            BackendMethod::PathsReveal => self.reveal_path(params).await,
            BackendMethod::TemplatesCreate | BackendMethod::TemplatesReplaceFile => {
                self.template_file(method, params).await
            }
            BackendMethod::TemplatesSuggestFromCopies => self.template_copies(params).await,
            BackendMethod::SelfTestRun => {
                self.run_native("self test task failed", move |native| {
                    native.run_self_test(params, |event| {
                        let _ = progress.send(event);
                    })
                })
                .await
            }
            BackendMethod::RfiPrintFind => {
                self.run_native("RFI document discovery failed", move |native| {
                    native.find_rfi_print_files(params)
                })
                .await
            }
            _ => {
                self.run_native("native backend task failed", move |native| {
                    native.dispatch(method, params)
                })
                .await
            }
        }
    }

    async fn check_update(&self, params: Value) -> Result<Value, BackendError> {
        validate_empty_params(&params)?;
        if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return Ok(serde_json::json!({"configured": false, "available": false}));
        }
        let Some(public_key) = option_env!("DOCFLOW_UPDATER_PUBLIC_KEY") else {
            *self
                .pending_update
                .lock()
                .map_err(|_| BackendError::request_failed("update state is unavailable"))? = None;
            return Ok(serde_json::json!({"configured": false, "available": false}));
        };
        let endpoint = url::Url::parse(
            "https://github.com/mahammadosmanov/docflow/releases/latest/download/latest.json",
        )
        .map_err(|_| BackendError::request_failed("update endpoint is invalid"))?;
        let update = self
            .app
            .updater_builder()
            .pubkey(public_key.trim())
            .endpoints(vec![endpoint])
            .map_err(|_| BackendError::request_failed("update endpoint is invalid"))?
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|_| BackendError::request_failed("updater could not be configured"))?
            .check()
            .await
            .map_err(|_| BackendError::request_failed("update check failed"))?;
        let response = update
            .as_ref()
            .map(|update| {
                serde_json::json!({
                    "configured": true,
                    "available": true,
                    "version": update.version,
                    "currentVersion": update.current_version,
                    "notes": update.body,
                })
            })
            .unwrap_or_else(|| {
                serde_json::json!({
                    "configured": true,
                    "available": false,
                    "currentVersion": env!("CARGO_PKG_VERSION"),
                })
            });
        *self
            .pending_update
            .lock()
            .map_err(|_| BackendError::request_failed("update state is unavailable"))? = update;
        Ok(response)
    }

    async fn install_update(
        &self,
        params: Value,
        progress: Channel<ProgressEvent>,
    ) -> Result<Value, BackendError> {
        validate_empty_params(&params)?;
        let update = self
            .pending_update
            .lock()
            .map_err(|_| BackendError::request_failed("update state is unavailable"))?
            .take()
            .ok_or_else(|| BackendError::request_failed("check for an update before installing"))?;
        let mut downloaded = 0_u64;
        update
            .download_and_install(
                |chunk_length, content_length| {
                    downloaded = downloaded.saturating_add(chunk_length as u64);
                    let _ = progress.send(ProgressEvent {
                        phase: "update.download".to_string(),
                        done: downloaded,
                        total: content_length.unwrap_or(0),
                        subject: String::new(),
                    });
                },
                || {},
            )
            .await
            .map_err(|_| BackendError::request_failed("signed update could not be installed"))?;
        self.app.restart();
    }

    /// Runs one native backend task on the blocking pool; `label` names a task that failed to join.
    async fn run_native<T, F>(&self, label: &'static str, task: F) -> Result<T, BackendError>
    where
        F: FnOnce(Arc<NativeBackend>) -> Result<T, BackendError> + Send + 'static,
        T: Send + 'static,
    {
        let native = Arc::clone(&self.native);
        tauri::async_runtime::spawn_blocking(move || task(native))
            .await
            .map_err(|_| BackendError::request_failed(label))?
    }

    async fn support_diagnostics(&self, params: Value) -> Result<Value, BackendError> {
        validate_empty_params(&params)?;
        let recent_error_codes = self.recent_error_codes.snapshot();
        let auth = self.native.auth_state();
        let last_preview = self
            .last_preview
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .filter(|(owner, _)| {
                auth.allowed && auth.user.as_ref().is_some_and(|user| &user.id == owner)
            })
            .map(|(_, timing)| timing.clone());
        let printer = self.native.printer_diagnostics();
        let native = Arc::clone(&self.native);
        tauri::async_runtime::spawn_blocking(move || {
            let ocr = NativeOcr::discover();
            let (ocr_available, ocr_language_data_available) = ocr.support_status();
            serde_json::to_value(build_bundle(DiagnosticsInput {
                version: env!("CARGO_PKG_VERSION").to_string(),
                platform_os: std::env::consts::OS.to_string(),
                platform_arch: std::env::consts::ARCH.to_string(),
                ocr_available,
                ocr_language_data_available,
                ocr_entries: auth
                    .user
                    .filter(|_| auth.allowed)
                    .and_then(|user| native.ocr_cache_entries(&user.id)),
                recent_error_codes,
                printer,
                last_preview,
            })?)
            .map_err(|_| BackendError::protocol("diagnostics preview encoding failed"))
        })
        .await
        .map_err(|_| BackendError::request_failed("diagnostics collection task failed"))?
    }

    async fn copy_diagnostics(&self, params: Value) -> Result<Value, BackendError> {
        let request: CopyDiagnosticsParams =
            serde_json::from_value(params).map_err(|_| BackendError::invalid_params())?;
        validate_bundle_content(&request.content)?;
        tauri::async_runtime::spawn_blocking(move || clipboard::write_plain(&request.content))
            .await
            .map_err(|_| BackendError::request_failed("diagnostics clipboard task failed"))??;
        Ok(serde_json::json!({"ok": true}))
    }

    async fn apply(
        &self,
        params: Value,
        progress: Channel<ProgressEvent>,
    ) -> Result<Value, BackendError> {
        let (plan_id, op_id) = validate_apply_envelope(&params)?;
        let native = Arc::clone(&self.native);
        let plan_id = plan_id.to_string();
        let op_id = op_id.map(str::to_string);
        let progress_channel = progress.clone();
        let (mut result, approved_op_id) = tauri::async_runtime::spawn_blocking(move || {
            native.apply_native_plan(&plan_id, op_id.as_deref(), |event| {
                let _ = progress_channel.send(event);
            })
        })
        .await
        .map_err(|_| BackendError::request_failed("native apply task failed"))??;
        let native = Arc::clone(&self.native);
        tauri::async_runtime::spawn_blocking(move || {
            native.sync_result(&approved_op_id, &mut result);
            result
        })
        .await
        .map_err(|_| BackendError::request_failed("cloud sync task failed"))
    }

    async fn cancel(&self, params: Value) -> Result<Value, BackendError> {
        let object = params
            .as_object()
            .ok_or_else(BackendError::invalid_params)?;
        if let Some(plan_id) = object
            .get("planId")
            .and_then(Value::as_str)
            .filter(|plan_id| !plan_id.is_empty())
        {
            return Ok(serde_json::json!({
                "accepted": self.native.cancel_native_plan(plan_id)
            }));
        }
        if let Some(op_id) = object
            .get("opId")
            .and_then(Value::as_str)
            .filter(|op_id| !op_id.is_empty())
        {
            return Ok(serde_json::json!({
                "accepted": self.native.cancel_native_operation(op_id)
            }));
        }
        Err(BackendError::invalid_params())
    }

    async fn undo(&self, params: Value) -> Result<Value, BackendError> {
        let native = Arc::clone(&self.native);
        let native_params = params;
        if let Some(result) =
            tauri::async_runtime::spawn_blocking(move || native.try_native_undo(&native_params))
                .await
                .map_err(|_| BackendError::request_failed("native undo task failed"))??
        {
            return Ok(result);
        }
        Err(BackendError::validation(
            "journal contains an unsupported legacy recovery action",
        ))
    }

    async fn preview(
        &self,
        params: Value,
        progress: Channel<ProgressEvent>,
    ) -> Result<Value, BackendError> {
        let Some(object) = params.as_object() else {
            return Err(BackendError::invalid_params());
        };
        let operation_id = object
            .get("opId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        // Required flags come from the registry schema, so every preview enforces
        // them before any operation-specific work starts.
        let values = object
            .get("values")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(missing) = first_missing_required(&operation_id, &values) {
            return Err(BackendError::validation(missing));
        }
        let native = Arc::clone(&self.native);
        let last_preview = Arc::clone(&self.last_preview);
        let owner = native.auth_state().user.map(|user| user.id);
        tauri::async_runtime::spawn_blocking(move || {
            let started = Instant::now();
            let mut stage_started = started;
            let mut phase = String::from("preparing");
            let mut stages = std::collections::BTreeMap::new();
            let plan = route_preview(&native, &operation_id, params, |event| {
                if event.phase != phase {
                    *stages.entry(phase.clone()).or_insert(0) +=
                        stage_started.elapsed().as_millis() as u64;
                    phase.clone_from(&event.phase);
                    stage_started = Instant::now();
                }
                let _ = progress.send(event);
            })?;
            *stages.entry(phase).or_insert(0) += stage_started.elapsed().as_millis() as u64;
            let timing = PreviewTiming {
                operation: operation_id,
                milliseconds: started.elapsed().as_millis() as u64,
                stages,
                ocr_reused: plan
                    .pointer("/meta/ocrCache/reused")
                    .and_then(Value::as_u64),
                ocr_analyzed: plan
                    .pointer("/meta/ocrCache/analyzed")
                    .and_then(Value::as_u64),
            };
            if let Some(owner) = owner {
                *last_preview
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((owner, timing));
            }
            Ok(plan)
        })
        .await
        .map_err(|_| BackendError::request_failed("native preview task failed"))?
    }
}

/// Routes a preview request to the native operation that owns its operation ID.
fn route_preview<F>(
    native: &NativeBackend,
    operation_id: &str,
    params: Value,
    send: F,
) -> Result<Value, BackendError>
where
    F: FnMut(ProgressEvent),
{
    match operation_id {
        "rfi.process_scans_fast_covers" => native.preview_process_scans(params, send),
        "rfi.group_files" => native.preview_rfi_file_group(params, send),
        "rfi.log_add" => native.preview_rfi_log(params, send),
        "rfi.follow_up_sync" => native.preview_rfi_follow_up(params, send),
        "rfi.generate_concrete_documents" => native.preview_concrete_documents(params, send),
        crate::template_documents::OPERATION_ID => native.preview_template_document(params, send),
        "rfi.stage_signed_first_pages" => native.preview_stage_signed_pages(params, send),
        "rfi.normalize_pdf_orientation" => native.preview_pdf_orientation(params, send),
        "files.batch_print" => native.preview_batch_print(params, send),
        _ => Err(BackendError::validation("unknown operation ID")),
    }
}

fn validate_apply_envelope(params: &Value) -> Result<(&str, Option<&str>), BackendError> {
    let object = params
        .as_object()
        .ok_or_else(BackendError::invalid_params)?;
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "planId" | "opId"))
    {
        return Err(BackendError::invalid_params());
    }
    let plan_id = object
        .get("planId")
        .and_then(Value::as_str)
        .filter(|plan_id| !plan_id.is_empty())
        .ok_or_else(BackendError::invalid_params)?;
    let op_id = match object.get("opId") {
        Some(Value::String(op_id)) if !op_id.is_empty() => Some(op_id.as_str()),
        Some(_) => return Err(BackendError::invalid_params()),
        None => None,
    };
    Ok((plan_id, op_id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FrontendRequest {
    method: BackendMethod,
    params: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SelectPathsParams {
    op_id: String,
    param_name: String,
    #[serde(default)]
    from_drop: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RevealPathParams {
    selection_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyDiagnosticsParams {
    content: String,
}

fn unix_seconds_stamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("unix:{seconds}")
}

fn validate_empty_params(params: &Value) -> Result<(), BackendError> {
    if params.as_object().is_some_and(serde_json::Map::is_empty) {
        Ok(())
    } else {
        Err(BackendError::invalid_params())
    }
}

#[tauri::command(rename_all = "camelCase")]
pub(crate) async fn frontend_call(
    router: tauri::State<'_, BackendRouter>,
    request: FrontendRequest,
    on_progress: Channel<ProgressEvent>,
) -> Result<Value, BackendError> {
    debug_assert_eq!(request.method.owner(), MethodOwner::Rust);
    debug_assert!(BackendMethod::ALL.contains(&request.method));
    let method_name = request.method.as_str();
    let op_id = request
        .params
        .get("opId")
        .and_then(Value::as_str)
        .map(str::to_string);
    let started = std::time::Instant::now();
    let method = request.method;
    let result = router.call(method, request.params, on_progress).await;
    if let Err(error) = &result {
        router.recent_error_codes.record(error.code);
    }
    if method != BackendMethod::SupportActivityLog {
        let mut entry = serde_json::json!({
            "at": unix_seconds_stamp(),
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "method": method_name,
            "opId": op_id,
            "ms": started.elapsed().as_millis() as u64,
        });
        match &result {
            Ok(value) => {
                entry["ok"] = Value::Bool(true);
                if matches!(
                    method,
                    BackendMethod::EnginePreview | BackendMethod::EngineRevise
                ) {
                    entry["plan"] = crate::activity_log::summarize_plan(value);
                }
            }
            Err(error) => {
                entry["ok"] = Value::Bool(false);
                entry["errorCode"] = Value::String(error.code.to_string());
                entry["error"] = Value::String(error.message.clone());
            }
        }
        let trace = crate::ocr::take_cover_trace();
        if !trace.is_empty() {
            entry["ocrCoverTrace"] = serde_json::json!(trace);
        }
        if let Some(failure) = crate::leaf_transaction::take_last_failure() {
            entry["publicationFailure"] = Value::String(failure);
        }
        router.activity_log.record(entry);
    }
    result
}

mod method;
pub(crate) use method::*;
mod paths;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod empty_params_tests {
    use super::*;

    #[test]
    fn accepts_only_an_empty_object() {
        assert!(validate_empty_params(&serde_json::json!({})).is_ok());
    }

    #[test]
    fn rejects_extra_fields_null_and_non_object_params() {
        assert!(validate_empty_params(&serde_json::json!({ "extra": 1 })).is_err());
        assert!(validate_empty_params(&Value::Null).is_err());
        assert!(validate_empty_params(&serde_json::json!([])).is_err());
    }
}

#[cfg(test)]
mod timestamp_tests {
    use super::*;

    #[test]
    fn timestamp_is_unix_seconds_with_a_fixed_prefix() {
        let stamp = unix_seconds_stamp();
        let seconds = stamp
            .strip_prefix("unix:")
            .expect("timestamp keeps the unix: prefix")
            .parse::<u64>()
            .expect("timestamp suffix is whole seconds");
        assert!(seconds > 1_700_000_000);
    }
}
