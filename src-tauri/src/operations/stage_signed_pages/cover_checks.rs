use super::*;
use crate::operations::process_scans::{CoverEvidence, REREAD_WARNING, reread_key};

const REREAD_DIFFERS: &str = "rfi.fastScan.reread.differs";

/// One signed page whose printed RFI No. cell is read a second time.
struct CheckJob {
    row_id: String,
    path: PathBuf,
    page_index: usize,
}

fn job_from_step(meta: &JsonObject) -> Option<CheckJob> {
    Some(CheckJob {
        row_id: meta.get("rowId")?.as_str()?.to_string(),
        path: PathBuf::from(meta.get("signedPdf")?.as_str()?),
        page_index: usize::try_from(meta.get("signedPageIndex")?.as_u64()?).ok()?,
    })
}

/// Every signed page of the Preview, including pages of rows that still wait for an archive
/// choice. The Plan already holds the exact source and page, so no path is guessed here.
fn check_jobs(plan: &Plan) -> Vec<CheckJob> {
    let mut jobs = BTreeMap::<String, CheckJob>::new();
    let chosen = plan
        .steps
        .iter()
        .filter(|step| step.kind == StepKind::PdfFirstPageReplace)
        .map(|step| &step.meta);
    let offered = plan
        .meta
        .get("archiveCandidateSteps")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|rows| rows.values())
        .filter_map(Value::as_object)
        .flat_map(|candidates| candidates.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|step| step.get("meta")?.as_object());
    for job in chosen.chain(offered).filter_map(job_from_step) {
        jobs.entry(job.row_id.clone()).or_insert(job);
    }
    jobs.into_values().collect()
}

/// Adds the cropped RFI No. cell and a second-read verdict to every signed-page row, as Fast
/// RFI Scan does. A failed read leaves the row unverified; it never blocks the Plan.
/// `check` receives the signed PDF and the page index of one row. The call is read-only and
/// safe to repeat: the second call replaces the first result.
pub fn attach_cover_checks<F>(plan: &mut Plan, check: F)
where
    F: Fn(&Path, usize) -> Option<CoverEvidence> + Send + Sync,
{
    let jobs = check_jobs(plan);
    let results = bounded_map(&jobs, |job| check(&job.path, job.page_index))
        .map(|(_, results)| results)
        .unwrap_or_default();
    let mut evidence = BTreeMap::<String, CoverEvidence>::new();
    for (job, found) in jobs.into_iter().zip(results) {
        if let Some(found) = found {
            evidence.insert(job.row_id, found);
        }
    }
    let Some(editor) = plan.meta.get_mut("editor") else {
        return;
    };
    if let Some(columns) = editor.get_mut("columns").and_then(Value::as_array_mut)
        && !columns
            .iter()
            .any(|column| column.get("key").and_then(Value::as_str) == Some("rereadKey"))
    {
        columns.push(json!({
            "key": "rereadKey", "labelKey": "rfi.fastScan.column.reread",
            "kind": "readonly", "display": "localizedKey", "width": 190, "bulk": false
        }));
    }
    let mut differing = Vec::<String>::new();
    if let Some(rows) = editor.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows {
            let id = row
                .get("_rowId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let code = row
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let found = evidence.get(&id);
            let tail = found.and_then(|found| found.reread_tail.as_deref());
            let key = reread_key(tail, &code);
            row["rereadKey"] = Value::String(key.to_string());
            row["coverCrop"] = found
                .and_then(|found| found.crop_data_url.clone())
                .map_or(Value::Null, Value::String);
            if key == REREAD_DIFFERS {
                differing.push(format!("{code} — {}", tail.unwrap_or_default()));
            }
        }
    }
    plan.warnings
        .retain(|warning| warning.key != REREAD_WARNING);
    plan.warnings
        .extend(differing.into_iter().map(|subject| Warning {
            key: REREAD_WARNING.to_string(),
            subject,
        }));
}
