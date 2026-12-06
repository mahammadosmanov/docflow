use std::path::{Path, PathBuf};

use crate::operations::process_scans::*;

pub(super) fn attach_scan_editor(plan: &mut Plan, destination: &Path, organize: bool) {
    let mut rows = Vec::new();
    for (index, step) in plan.steps.iter_mut().enumerate() {
        if step.note_key.as_deref() != Some("note.renamed") {
            continue;
        }
        let Some(code) = step
            .meta
            .get("code")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            continue;
        };
        let Some(target) = step.dst.as_deref().map(str::to_owned) else {
            continue;
        };
        let row_id = format!("scan-output-{index}");
        step.meta
            .insert("scanEditRowId".to_string(), Value::String(row_id.clone()));
        let source_file = step
            .src
            .as_deref()
            .and_then(|source| Path::new(source).file_name())
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string();
        let evidence_source = step
            .meta
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let evidence_key = if evidence_source.contains("CLV->CIV") {
            "rfi.fastScan.evidence.clvToCiv"
        } else if evidence_source.contains(":alias:repair") {
            "rfi.fastScan.evidence.ocrRepaired"
        } else {
            "rfi.fastScan.evidence.confirmed"
        };
        rows.push(serde_json::json!({
            "_rowId": row_id,
            "sourceFile": source_file,
            "evidenceKey": evidence_key,
            "confidence": step.meta.get("confidence").cloned().unwrap_or(Value::Null),
            "detectedCode": code,
            "code": code,
            "target": target,
        }));
    }
    if rows.is_empty() {
        return;
    }
    plan.meta.insert(
        "scanEdit".to_string(),
        serde_json::json!({
            "destinationRoot": destination.to_string_lossy(),
            "organizeIntoRfiFolders": organize,
        }),
    );
    plan.meta.insert(
        "editor".to_string(),
        serde_json::json!({
            "kind": "rfiScan",
            "titleKey": "rfi.fastScan.editor.title",
            "rowCountKey": "rfi.fastScan.editor.rowCount",
            "groupField": "_rowId",
            "requiredFields": ["code"],
            "columns": [
                {"key": "sourceFile", "labelKey": "rfi.fastScan.column.sourceFile", "kind": "readonly", "width": 170, "bulk": false},
                {"key": "evidenceKey", "labelKey": "rfi.fastScan.column.evidence", "kind": "readonly", "display": "localizedKey", "width": 170, "bulk": false},
                {"key": "confidence", "labelKey": "ocr.confidence", "kind": "readonly", "display": "percent", "width": 150, "bulk": false},
                {"key": "detectedCode", "labelKey": "rfi.fastScan.column.detectedCode", "kind": "readonly", "width": 270, "bulk": false},
                {"key": "code", "labelKey": "rfi.fastScan.column.code", "kind": "text", "width": 310, "bulk": false},
                {"key": "target", "labelKey": "rfi.fastScan.column.target", "kind": "readonly", "width": 360, "bulk": false}
            ],
            "rows": rows,
        }),
    );
}

const LOG_WARNING_PREFIX: &str = "warn.rfi.fastScan.log";

/// Optional RFI Log check: Fast RFI Scan only handles `Ongoing` RFIs, so a code whose Log
/// status is anything else (or that is not in the Log) is flagged. Flags never block Apply.
pub fn apply_log_check(plan: &mut Plan, statuses: &BTreeMap<String, BTreeSet<String>>) {
    let Some(editor) = plan.meta.get_mut("editor") else {
        return;
    };
    let Some(columns) = editor.get_mut("columns").and_then(Value::as_array_mut) else {
        return;
    };
    columns.push(serde_json::json!({
        "key": "logStatusKey", "labelKey": "rfi.fastScan.column.logStatus",
        "kind": "readonly", "display": "localizedKey", "width": 170, "bulk": false
    }));
    if let Some(rows) = editor.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let code = row.get("code").and_then(Value::as_str).unwrap_or_default();
            row["logStatusKey"] = Value::String(log_status_key(statuses, code).to_string());
        }
    }
    let stored = statuses
        .iter()
        .map(|(code, values)| (code.clone(), serde_json::json!(values)))
        .collect::<serde_json::Map<_, _>>();
    if let Some(edit) = plan.meta.get_mut("scanEdit") {
        edit["logStatuses"] = Value::Object(stored);
    }
    refresh_log_warnings(plan, statuses);
}

fn log_status_key(statuses: &BTreeMap<String, BTreeSet<String>>, code: &str) -> &'static str {
    match statuses.get(code) {
        None => "rfi.fastScan.logStatus.notInLog",
        Some(values)
            if values
                .iter()
                .all(|value| value.eq_ignore_ascii_case("Ongoing")) =>
        {
            "rfi.fastScan.logStatus.ongoing"
        }
        Some(_) => "rfi.fastScan.logStatus.notOngoing",
    }
}

fn refresh_log_warnings(plan: &mut Plan, statuses: &BTreeMap<String, BTreeSet<String>>) {
    plan.warnings
        .retain(|warning| !warning.key.starts_with(LOG_WARNING_PREFIX));
    for code in editor_codes(plan) {
        match log_status_key(statuses, &code) {
            "rfi.fastScan.logStatus.notInLog" => plan.warnings.push(Warning {
                key: "warn.rfi.fastScan.logNotInLog".to_string(),
                subject: code,
            }),
            "rfi.fastScan.logStatus.notOngoing" => {
                let shown = statuses[&code]
                    .iter()
                    .map(|value| if value.is_empty() { "(blank)" } else { value })
                    .collect::<Vec<_>>()
                    .join(" / ");
                plan.warnings.push(Warning {
                    key: "warn.rfi.fastScan.logNotOngoing".to_string(),
                    subject: format!("{code} — {shown}"),
                });
            }
            _ => {}
        }
    }
}

fn editor_codes(plan: &Plan) -> Vec<String> {
    plan.meta
        .get("editor")
        .and_then(|editor| editor.get("rows"))
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("code").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// What a second read of the printed identity cell found for one cover.
pub struct CoverEvidence {
    pub crop_data_url: Option<String>,
    pub reread_tail: Option<String>,
}

pub(crate) const REREAD_WARNING: &str = "warn.rfi.fastScan.rereadDiffers";

/// `DISCIPLINE-NNNN` of a canonical code.
fn code_tail(code: &str) -> String {
    let parts = code.rsplitn(3, '-').collect::<Vec<_>>();
    format!(
        "{}-{}",
        parts.get(1).unwrap_or(&""),
        parts.first().unwrap_or(&"")
    )
}

pub(crate) fn reread_key(tail: Option<&str>, code: &str) -> &'static str {
    match tail {
        None => "rfi.fastScan.reread.unavailable",
        Some(tail) if tail == code_tail(code) => "rfi.fastScan.reread.agrees",
        Some(_) => "rfi.fastScan.reread.differs",
    }
}

fn refresh_reread_warnings(plan: &mut Plan, tails: &BTreeMap<String, Option<String>>) {
    plan.warnings
        .retain(|warning| warning.key != REREAD_WARNING);
    let rows = plan
        .meta
        .get("editor")
        .and_then(|editor| editor.get("rows"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for row in rows {
        let (Some(id), Some(code)) = (
            row.get("_rowId").and_then(Value::as_str),
            row.get("code").and_then(Value::as_str),
        ) else {
            continue;
        };
        let tail = tails.get(id).and_then(|tail| tail.as_deref());
        if reread_key(tail, code) == "rfi.fastScan.reread.differs" {
            plan.warnings.push(Warning {
                key: REREAD_WARNING.to_string(),
                subject: format!("{code} — {}", tail.unwrap_or_default()),
            });
        }
    }
}

fn stored_reread_tails(plan: &Plan) -> Option<BTreeMap<String, Option<String>>> {
    let stored = plan.meta.get("scanEdit")?.get("rereadTails")?.as_object()?;
    Some(
        stored
            .iter()
            .map(|(id, tail)| (id.clone(), tail.as_str().map(str::to_string)))
            .collect(),
    )
}

/// Adds the cropped identity cell and the second-read verdict to every Preview row.
/// `check` receives the source PDF and the cover page index of one row.
pub fn attach_cover_checks<F>(plan: &mut Plan, check: F)
where
    F: Fn(&Path, usize) -> Option<CoverEvidence> + Send + Sync,
{
    let mut jobs = Vec::<(String, PathBuf, usize)>::new();
    for step in &plan.steps {
        let (Some(id), Some(src)) = (
            step.meta.get("scanEditRowId").and_then(Value::as_str),
            step.src.as_deref(),
        ) else {
            continue;
        };
        let page = step
            .meta
            .get("pageIndexes")
            .and_then(Value::as_array)
            .and_then(|pages| pages.first())
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        jobs.push((id.to_string(), PathBuf::from(src), page));
    }
    let results = crate::parallel::bounded_map(&jobs, |(_, path, page)| check(path, *page))
        .map(|(_, results)| results)
        .unwrap_or_default();
    let mut evidence = BTreeMap::<String, CoverEvidence>::new();
    for ((id, _, _), found) in jobs.into_iter().zip(results) {
        if let Some(found) = found {
            evidence.insert(id, found);
        }
    }
    let Some(editor) = plan.meta.get_mut("editor") else {
        return;
    };
    if let Some(columns) = editor.get_mut("columns").and_then(Value::as_array_mut) {
        columns.push(serde_json::json!({
            "key": "rereadKey", "labelKey": "rfi.fastScan.column.reread",
            "kind": "readonly", "display": "localizedKey", "width": 190, "bulk": false
        }));
    }
    let mut tails = serde_json::Map::new();
    if let Some(rows) = editor.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let id = row
                .get("_rowId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let code = row.get("code").and_then(Value::as_str).unwrap_or_default();
            let found = evidence.get(&id);
            let tail = found.and_then(|found| found.reread_tail.as_deref());
            row["rereadKey"] = Value::String(reread_key(tail, code).to_string());
            row["coverCrop"] = found
                .and_then(|found| found.crop_data_url.clone())
                .map_or(Value::Null, Value::String);
            tails.insert(
                id,
                tail.map_or(Value::Null, |tail| Value::String(tail.to_string())),
            );
        }
    }
    if let Some(edit) = plan.meta.get_mut("scanEdit") {
        edit["rereadTails"] = Value::Object(tails);
    }
    if let Some(tails) = stored_reread_tails(plan) {
        refresh_reread_warnings(plan, &tails);
    }
}

fn stored_log_statuses(plan: &Plan) -> Option<BTreeMap<String, BTreeSet<String>>> {
    let stored = plan.meta.get("scanEdit")?.get("logStatuses")?.as_object()?;
    Some(
        stored
            .iter()
            .map(|(code, values)| {
                let values = values
                    .as_array()
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(|value| value.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                (code.clone(), values)
            })
            .collect(),
    )
}

pub fn revise(plan: &Plan, payload: &Value) -> Result<Plan, BackendError> {
    if plan.op_id != FAST_COVER_OPERATION_ID {
        return Err(BackendError::validation(
            "error.rfi.fastScan.revisionInvalid",
        ));
    }
    let original_rows = plan
        .meta
        .get("editor")
        .and_then(|editor| editor.get("rows"))
        .and_then(Value::as_array)
        .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    let submitted_rows = payload
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    if original_rows.is_empty() || original_rows.len() != submitted_rows.len() {
        return Err(BackendError::validation(
            "error.rfi.fastScan.revisionInvalid",
        ));
    }
    let edit = plan
        .meta
        .get("scanEdit")
        .and_then(Value::as_object)
        .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    let destination = edit
        .get("destinationRoot")
        .and_then(Value::as_str)
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    let organize = edit
        .get("organizeIntoRfiFolders")
        .and_then(Value::as_bool)
        .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;

    let stored_statuses = stored_log_statuses(plan);
    let stored_tails = stored_reread_tails(plan);
    let mut originals = BTreeMap::new();
    for row in original_rows {
        let row_id = row
            .get("_rowId")
            .and_then(Value::as_str)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        if originals.insert(row_id.to_string(), row).is_some() {
            return Err(BackendError::validation(
                "error.rfi.fastScan.revisionInvalid",
            ));
        }
    }

    let mut seen = BTreeSet::new();
    let mut edits = BTreeMap::new();
    let mut targets = BTreeSet::new();
    for submitted in submitted_rows {
        let row_id = submitted
            .get("_rowId")
            .and_then(Value::as_str)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        if !seen.insert(row_id.to_string()) {
            return Err(BackendError::validation(
                "error.rfi.fastScan.revisionInvalid",
            ));
        }
        let original = originals
            .get(row_id)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        let code = submitted
            .get("code")
            .and_then(Value::as_str)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.codeInvalid"))?;
        let code = crate::rfi_code::normalize_full_code(code)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.codeInvalid"))?;
        let mut expected = (*original).clone();
        expected["code"] = Value::String(code.clone());
        if let Some(statuses) = &stored_statuses {
            expected["logStatusKey"] = Value::String(log_status_key(statuses, &code).to_string());
        }
        if let Some(tails) = &stored_tails {
            let tail = tails.get(row_id).and_then(|tail| tail.as_deref());
            expected["rereadKey"] = Value::String(reread_key(tail, &code).to_string());
        }
        let unchanged_except_code =
            submitted
                .as_object()
                .zip(expected.as_object())
                .is_some_and(|(submitted, expected)| {
                    submitted.len() == expected.len()
                        && expected.iter().all(|(key, value)| {
                            key == "code"
                                || key == "logStatusKey"
                                || key == "rereadKey"
                                || submitted.get(key) == Some(value)
                        })
                });
        if !unchanged_except_code {
            return Err(BackendError::validation(
                "error.rfi.fastScan.revisionInvalid",
            ));
        }
        let (folder, target) = process_scan_targets(destination, &code, organize);
        if !target.starts_with(destination) || !targets.insert(target.clone()) {
            return Err(BackendError::validation("error.rfi.fastScan.targetExists"));
        }
        let folder =
            folder.ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        scan_edit_folder_exists(destination, &folder)?;
        match fs::symlink_metadata(&target) {
            Ok(_) => {
                return Err(BackendError::validation("error.rfi.fastScan.targetExists"));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(BackendError::path_invalid(
                    "scan output target changed during Preview revision",
                ));
            }
        }
        expected["target"] = Value::String(target.to_string_lossy().into_owned());
        edits.insert(
            row_id.to_string(),
            (code.to_string(), folder, target, expected),
        );
    }
    if seen.len() != originals.len() {
        return Err(BackendError::validation(
            "error.rfi.fastScan.revisionInvalid",
        ));
    }

    let mut steps = Vec::with_capacity(plan.steps.len() + edits.len());
    let mut created_folders = BTreeSet::new();
    let mut revised_ids = BTreeSet::new();
    for original_step in &plan.steps {
        if original_step.kind == StepKind::Mkdir
            && original_step.note_key.as_deref() == Some("note.folder_created")
        {
            continue;
        }
        let Some(row_id) = original_step
            .meta
            .get("scanEditRowId")
            .and_then(Value::as_str)
        else {
            steps.push(original_step.clone());
            continue;
        };
        let (code, folder, target, _) = edits
            .get(row_id)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        if !revised_ids.insert(row_id.to_string()) {
            return Err(BackendError::validation(
                "error.rfi.fastScan.revisionInvalid",
            ));
        }
        let folder_created = !directory_exists(folder)?;
        if folder_created && created_folders.insert(folder.clone()) {
            let mut meta = JsonObject::new();
            meta.insert("code".to_string(), Value::String(code.clone()));
            steps.push(step(
                StepKind::Mkdir,
                None,
                Some(folder),
                "note.folder_created",
                meta,
            ));
        }
        let mut revised = original_step.clone();
        revised.dst = Some(target.to_string_lossy().into_owned());
        revised
            .meta
            .insert("code".to_string(), Value::String(code.clone()));
        revised
            .meta
            .insert("folderCreated".to_string(), Value::Bool(folder_created));
        steps.push(revised);
    }
    if revised_ids.len() != edits.len() {
        return Err(BackendError::validation(
            "error.rfi.fastScan.revisionInvalid",
        ));
    }

    let mut rows = original_rows.clone();
    for (index, original) in original_rows.iter().enumerate() {
        let row_id = original
            .get("_rowId")
            .and_then(Value::as_str)
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
        rows[index] = edits
            .get(row_id)
            .map(|(_, _, _, row)| row.clone())
            .ok_or_else(|| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    }
    let mut meta = plan.meta.clone();
    meta["editor"]["rows"] = Value::Array(rows);
    let mut revised = Plan {
        plan_id: String::new(),
        op_id: FAST_COVER_OPERATION_ID.to_string(),
        steps,
        warnings: plan.warnings.clone(),
        meta,
    };
    if let Some(statuses) = &stored_statuses {
        refresh_log_warnings(&mut revised, statuses);
    }
    if let Some(tails) = &stored_tails {
        refresh_reread_warnings(&mut revised, tails);
    }
    Ok(revised)
}

fn scan_edit_folder_exists(destination: &Path, folder: &Path) -> Result<bool, BackendError> {
    if !folder.starts_with(destination) || folder == destination {
        return Err(BackendError::validation(
            "error.rfi.fastScan.revisionInvalid",
        ));
    }
    let root = fs::symlink_metadata(destination).map_err(|_| {
        BackendError::path_invalid("scan destination changed during Preview revision")
    })?;
    if root.file_type().is_symlink() || !root.is_dir() {
        return Err(BackendError::path_invalid(
            "scan destination changed during Preview revision",
        ));
    }
    let relative = folder
        .strip_prefix(destination)
        .map_err(|_| BackendError::validation("error.rfi.fastScan.revisionInvalid"))?;
    let mut current = destination.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(BackendError::validation("error.rfi.fastScan.targetExists"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(_) => {
                return Err(BackendError::path_invalid(
                    "scan output folder changed during Preview revision",
                ));
            }
        }
    }
    Ok(true)
}

fn directory_exists(folder: &Path) -> Result<bool, BackendError> {
    match fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            Err(BackendError::validation("error.rfi.fastScan.targetExists"))
        }
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(BackendError::path_invalid(
            "scan output folder changed during Preview revision",
        )),
    }
}
