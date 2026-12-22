use super::*;

pub(super) fn destination_contains_exact_rfi_folder(destination: &Path) -> bool {
    exact_rfi_folder_in(destination)
        || DISCIPLINE_FOLDERS
            .iter()
            .any(|discipline| exact_rfi_folder_in(&destination.join(discipline)))
}

pub(super) fn exact_rfi_folder_in(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            let Ok(file_type) = entry.file_type() else {
                return false;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                return false;
            };
            let matched = crate::rfi_code::find(&name);
            file_type.is_dir() && matched.method == RfiMethod::Strict && matched.code == name
        })
    })
}

pub(super) fn flush_page_group(active: &mut Option<PageGroup>, groups: &mut Vec<PageGroup>) {
    if let Some(group) = active.take() {
        groups.push(group);
    }
}

pub(super) fn is_confirmed_cover(read: &OcrRead) -> bool {
    let canonical = crate::rfi_code::find(&read.matched.code);
    matches!(read.matched.method, RfiMethod::Strict | RfiMethod::OcrAlias)
        && read.matched.confidence >= MIN_CONFIDENCE
        && canonical.code == read.matched.code
        && canonical.method == RfiMethod::Strict
}

pub(super) fn process_scan_targets(
    destination: &Path,
    code: &str,
    organize: bool,
) -> (Option<PathBuf>, PathBuf) {
    let discipline = crate::rfi_code::find(code).discipline;
    let discipline_root = DISCIPLINE_FOLDERS
        .contains(&discipline.as_str())
        .then(|| destination.join(&discipline));
    let root = discipline_root.as_deref().unwrap_or(destination);
    if organize {
        let folder = folder_for(root, code);
        (Some(folder), target_for(root, code))
    } else {
        let target = flat_target_for(root, code);
        (discipline_root, target)
    }
}

pub(super) fn review_target(destination: &Path, source: &Path, pages: &[usize]) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("scan");
    let first = pages.first().copied().unwrap_or(0) + 1;
    let last = pages.last().copied().unwrap_or(first - 1) + 1;
    destination
        .join(REVIEW_DIR)
        .join(format!("{stem} - pages {first:04}-{last:04}.pdf"))
}

pub(super) fn page_range(pages: &[usize]) -> String {
    match (pages.first(), pages.last()) {
        (Some(first), Some(last)) => format!("pages {}-{}", first + 1, last + 1),
        _ => "pages unavailable".to_string(),
    }
}

/// Warning subject: the file, then its pages and recognized RFI when they are known.
pub(super) fn issue_subject(pdf: &Path, pages: Option<&[usize]>, code: Option<&str>) -> String {
    let mut subject = display_name(pdf);
    if let Some(pages) = pages {
        subject.push_str(&format!(" — {}", page_range(pages)));
    }
    if let Some(code) = code {
        subject.push_str(&format!(" — {code}"));
    }
    subject
}

pub(super) fn push_candidate_output(
    plan: &mut Plan,
    candidate: &Candidate,
    destination: &Path,
    note_key: &str,
    mut meta: JsonObject,
    keep_original: bool,
) {
    if let Some(pages) = candidate.pages.as_deref() {
        meta.insert(
            "pageIndexes".to_string(),
            Value::Array(pages.iter().map(|page| Value::from(*page as u64)).collect()),
        );
        meta.insert(
            "sourceSha256".to_string(),
            Value::String(
                candidate
                    .source_hash
                    .as_deref()
                    .expect("split page candidate has a Preview source hash")
                    .to_string(),
            ),
        );
        if !candidate.rotations.is_empty() {
            let rotations = pages
                .iter()
                .enumerate()
                .filter_map(|(output_page, source_page)| {
                    candidate
                        .rotations
                        .iter()
                        .find(|(page, _, _)| page == source_page)
                        .map(|(_, target, confidence)| {
                            serde_json::json!({
                                "pageIndex": output_page,
                                "targetRotation": target,
                                "confidence": confidence,
                            })
                        })
                })
                .collect::<Vec<_>>();
            meta.insert("rotations".to_string(), Value::Array(rotations));
        }
        plan.steps.push(step(
            StepKind::PdfPagesExtract,
            Some(&candidate.path),
            Some(destination),
            note_key,
            meta,
        ));
    } else {
        plan.steps.push(step(
            if keep_original {
                StepKind::Copy
            } else {
                StepKind::Move
            },
            Some(&candidate.path),
            Some(destination),
            note_key,
            meta,
        ));
    }
}

pub(super) fn hash_pdf(path: &Path) -> Result<String, String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if !metadata.file_type().is_file() || metadata.len() > crate::pdf::MAX_PDF_BYTES {
        return Err("source PDF is not a bounded regular file".to_string());
    }
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    crate::cap_fs::sha256_stream(file).map_err(|error| error.to_string())
}

pub(super) fn hash_pdf_checked(path: &Path) -> Result<String, BackendError> {
    hash_pdf(path).map_err(BackendError::path_invalid)
}

pub(super) fn canonical_directory(path: &Path, label: &str) -> Result<PathBuf, BackendError> {
    let path = fs::canonicalize(path)
        .map_err(|_| BackendError::path_invalid(format!("{label} does not exist")))?;
    if path.is_dir() {
        Ok(path)
    } else {
        Err(BackendError::path_invalid(format!(
            "{label} is not a directory"
        )))
    }
}

pub(super) fn empty_plan(operation_id: &str) -> Plan {
    Plan {
        plan_id: String::new(),
        op_id: operation_id.to_string(),
        steps: Vec::new(),
        warnings: Vec::new(),
        meta: JsonObject::new(),
    }
}

pub(super) fn step(
    kind: StepKind,
    source: Option<&Path>,
    destination: Option<&Path>,
    note_key: &str,
    meta: JsonObject,
) -> Step {
    Step {
        kind,
        src: source.map(|path| path.to_string_lossy().into_owned()),
        dst: destination.map(|path| path.to_string_lossy().into_owned()),
        note_key: Some(note_key.to_string()),
        meta,
    }
}

pub(super) fn method_name(method: RfiMethod) -> &'static str {
    match method {
        RfiMethod::Strict => "strict",
        RfiMethod::Repaired => "repaired",
        RfiMethod::OcrAlias => "ocr_alias",
        RfiMethod::Fuzzy => "fuzzy",
        RfiMethod::Miss => "miss",
    }
}

pub(super) fn same_file(left: &Path, right: &Path) -> bool {
    if !right.exists() {
        return false;
    }
    fs::canonicalize(left)
        .and_then(|left| fs::canonicalize(right).map(|right| left == right))
        .unwrap_or(false)
}

pub(super) fn push_split_source_trash(
    plan: &mut Plan,
    params: &ProcessScansParams,
    split_sources: BTreeMap<PathBuf, String>,
) -> Result<(), BackendError> {
    let trash_root = params.trash_root.as_deref().ok_or_else(|| {
        BackendError::path_invalid("recoverable trash is unavailable for batch scans")
    })?;
    let trash_root = canonical_directory(trash_root, "recoverable trash")?;
    for (pdf, source_hash) in split_sources {
        let trash_name = format!(
            "process-scans-{}_{}",
            uuid::Uuid::new_v4(),
            display_name(&pdf)
        );
        let mut meta = JsonObject::new();
        meta.insert(
            "expectedSourceSha256".to_string(),
            Value::String(source_hash),
        );
        plan.steps.push(step(
            StepKind::Move,
            Some(&pdf),
            Some(&trash_root.join(trash_name)),
            "note.deleted",
            meta,
        ));
    }
    Ok(())
}

pub(super) fn push_review_outputs(
    plan: &mut Plan,
    review_pages: Vec<ReviewPages>,
    split_sources: &BTreeMap<PathBuf, String>,
    destination: &Path,
    keep_original: bool,
) {
    for review in review_pages {
        let target = review_target(destination, &review.path, &review.pages);
        let candidate = Candidate {
            path: review.path.clone(),
            pages: Some(review.pages),
            source_hash: split_sources.get(&review.path).cloned(),
            modified: UNIX_EPOCH,
            confidence: 0.0,
            source: String::new(),
            rotations: review.rotations,
        };
        let mut meta = JsonObject::new();
        if let Some(code) = review.code {
            meta.insert("code".to_string(), Value::String(code));
        }
        meta.insert("reason".to_string(), Value::String(review.reason));
        push_candidate_output(
            plan,
            &candidate,
            &target,
            "note.needs_review",
            meta,
            keep_original,
        );
    }
}

pub(super) fn push_unreadable_outputs(
    plan: &mut Plan,
    failures: Vec<(PathBuf, String)>,
    destination: &Path,
    transfer_kind: StepKind,
) {
    for (pdf, error) in failures {
        let truncated = error.chars().take(200).collect::<String>();
        plan.warnings.push(Warning {
            key: "warn.unreadable".to_string(),
            subject: format!("{} — {truncated}", display_name(&pdf)),
        });
        let mut meta = JsonObject::new();
        meta.insert("error".to_string(), Value::String(error));
        plan.steps.push(step(
            transfer_kind,
            Some(&pdf),
            Some(&destination.join(REVIEW_DIR).join(display_name(&pdf))),
            "note.unreadable",
            meta,
        ));
    }
}

pub(super) fn push_group_outputs(
    plan: &mut Plan,
    destination: &Path,
    params: &ProcessScansParams,
    requires_existing_rfi_folder: bool,
    code: String,
    mut files: Vec<Candidate>,
) {
    files.sort_by_key(|candidate| std::cmp::Reverse(candidate.modified));
    let winner = files.remove(0);
    let (folder, target) =
        process_scan_targets(destination, &code, params.organize_into_rfi_folders);
    if same_file(&winner.path, &target) {
        return;
    }
    if target.exists() {
        plan.warnings.push(Warning {
            key: "warn.exists".to_string(),
            subject: issue_subject(&winner.path, winner.pages.as_deref(), Some(&code)),
        });
        let mut meta = JsonObject::new();
        meta.insert("code".to_string(), Value::String(code.clone()));
        meta.insert("confidence".to_string(), Value::from(winner.confidence));
        meta.insert("source".to_string(), Value::String(winner.source.clone()));
        meta.insert(
            "reason".to_string(),
            Value::String("target_exists".to_string()),
        );
        meta.insert(
            "target".to_string(),
            Value::String(target.to_string_lossy().into_owned()),
        );
        let review_target = winner.pages.as_ref().map_or_else(
            || {
                destination
                    .join(REVIEW_DIR)
                    .join(display_name(&winner.path))
            },
            |pages| review_target(destination, &winner.path, pages),
        );
        push_candidate_output(
            plan,
            &winner,
            &review_target,
            "note.needs_review",
            meta,
            params.keep_original,
        );
    } else if requires_existing_rfi_folder && folder.as_ref().is_some_and(|folder| !folder.is_dir())
    {
        plan.warnings.push(Warning {
            key: "warn.unknown_rfi_folder".to_string(),
            subject: format!("{} — {code}", display_name(&winner.path)),
        });
        let mut meta = JsonObject::new();
        meta.insert("code".to_string(), Value::String(code.clone()));
        meta.insert("confidence".to_string(), Value::from(winner.confidence));
        meta.insert("source".to_string(), Value::String(winner.source.clone()));
        meta.insert(
            "reason".to_string(),
            Value::String("unknown_rfi_folder".to_string()),
        );
        let review_target = winner.pages.as_ref().map_or_else(
            || {
                destination
                    .join(REVIEW_DIR)
                    .join(display_name(&winner.path))
            },
            |pages| review_target(destination, &winner.path, pages),
        );
        push_candidate_output(
            plan,
            &winner,
            &review_target,
            "note.needs_review",
            meta,
            params.keep_original,
        );
    } else {
        let folder_created = folder.as_ref().is_some_and(|folder| !folder.is_dir());
        if let Some(folder) = folder.as_ref().filter(|folder| !folder.is_dir()) {
            let mut meta = JsonObject::new();
            meta.insert("code".to_string(), Value::String(code.clone()));
            plan.steps.push(step(
                StepKind::Mkdir,
                None,
                Some(folder),
                "note.folder_created",
                meta,
            ));
        }
        let mut meta = JsonObject::new();
        meta.insert("code".to_string(), Value::String(code.clone()));
        meta.insert("confidence".to_string(), Value::from(winner.confidence));
        meta.insert("source".to_string(), Value::String(winner.source.clone()));
        meta.insert(
            "intoFolder".to_string(),
            Value::Bool(params.organize_into_rfi_folders),
        );
        meta.insert("folderCreated".to_string(), Value::Bool(folder_created));
        push_candidate_output(
            plan,
            &winner,
            &target,
            "note.renamed",
            meta,
            params.keep_original,
        );
    }

    for older in files {
        plan.warnings.push(Warning {
            key: "warn.duplicate".to_string(),
            subject: issue_subject(&older.path, older.pages.as_deref(), Some(&code)),
        });
        let mut meta = JsonObject::new();
        meta.insert("code".to_string(), Value::String(code.clone()));
        meta.insert("confidence".to_string(), Value::from(older.confidence));
        meta.insert("source".to_string(), Value::String(older.source.clone()));
        meta.insert(
            "reason".to_string(),
            Value::String("older_revision".to_string()),
        );
        meta.insert(
            "kept".to_string(),
            Value::String(display_name(&winner.path)),
        );
        let review_target = older.pages.as_ref().map_or_else(
            || destination.join(REVIEW_DIR).join(display_name(&older.path)),
            |pages| review_target(destination, &older.path, pages),
        );
        push_candidate_output(
            plan,
            &older,
            &review_target,
            "note.needs_review",
            meta,
            params.keep_original,
        );
    }
}

pub(super) type OcrTasks = Vec<(PathBuf, usize)>;
pub(super) type PdfInspections = BTreeMap<PathBuf, Result<crate::pdf::PdfInspection, String>>;
