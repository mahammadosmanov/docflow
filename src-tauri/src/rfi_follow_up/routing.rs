use super::*;

mod coverage;
pub(super) use coverage::*;

pub(super) fn signed_route_clause(
    record: &SourceRecord,
) -> Option<(&'static str, &'static str, &'static str)> {
    match route_clause(record)? {
        ("CIV", "3.1") => Some(("Signed By Worley CIV", "3.1", "CIV")),
        ("PCU", "3.6") => Some(("PCU", "3.6", "PCU")),
        ("MEC", "3.5") => Some(("Signed By Worley MEC", "3.5", "MEC")),
        ("MEC", "3.1") => Some(("Signed By Worley MEC", "3.1", "MEC")),
        ("MEC", "3.2") => Some(("Signed By Worley MEC", "3.2", "MEC")),
        ("ELE", clause) => Some(("Signed By Worley ELE", clause, "ELE")),
        _ => None,
    }
}

pub(super) fn default_route_col(sheet: &str, clause: &str) -> u32 {
    match (sheet, clause) {
        ("CIV", "1.5") => 3,
        ("CIV", "1.8") => 5,
        ("CIV", "2.1") => 7,
        ("CIV", "2.4") => 9,
        ("CIV", "2.5") => 11,
        ("CIV", "3.1") => 13,
        ("PCU", "1.8") => 4,
        ("PCU", "2.4") => 6,
        ("PCU", "2.5") => 8,
        ("PCU", "2.1") => 10,
        ("PCU", "2.2") => 12,
        ("PCU", "2.3") => 14,
        ("PCU", "3.6") => 16,
        ("Road", "1.7") => 3,
        ("Road", "2.1") => 5,
        ("Road", "2.2") => 7,
        ("Road", "2.3") => 9,
        ("Road", "2.4") => 11,
        ("Road", "2.5") => 13,
        ("Road", "2.6") => 15,
        ("Road", "2.7") => 17,
        ("Road", "2.9") => 19,
        ("Road", "3.2") => 23,
        ("MEC", "1.6") => 8,
        ("MEC", "2.3") => 10,
        ("MEC", "3.4") => 12,
        ("MEC", "3.5") => 14,
        ("MEC", "3.1") => 16,
        ("MEC", "3.2") => 18,
        ("ELE", "1.6" | "1.6 DC") => 2,
        ("ELE", "1.6 LV") => 4,
        ("ELE", "1.6 MV") => 6,
        ("ELE", "2.6" | "2.6 LV") => 8,
        ("ELE", "2.6 MV") => 10,
        ("ELE", "2.5.3") => 12,
        ("ELE", "2.5.6") => 14,
        _ => 3,
    }
}

pub(super) fn default_signed_col(sheet: &str, clause: &str) -> (u32, u32) {
    match (sheet, clause) {
        ("Signed By Worley CIV", "3.1") => (3, 4),
        ("PCU", "3.6") => (16, 18),
        ("Signed By Worley MEC", "3.5") => (8, 9),
        ("Signed By Worley MEC", "3.1") => (10, 11),
        ("Signed By Worley MEC", "3.2") => (12, 13),
        ("Signed By Worley ELE", clause) => {
            let column = default_route_col("ELE", clause);
            (column, column + 1)
        }
        _ => (3, 4),
    }
}

pub(super) fn route_key(record: &SourceRecord) -> Option<(&'static str, u32)> {
    let (sheet, clause) = route_clause(record)?;
    Some((sheet, default_route_col(sheet, clause)))
}

pub(super) fn is_signed_layout(layout: &FollowUpLayout) -> bool {
    layout
        .worksheet
        .name
        .trim()
        .to_uppercase()
        .contains("SIGNED BY WORLEY")
        || (layout.worksheet.name.trim().to_uppercase().contains("PCU")
            && layout.status_column == 18)
}

pub(super) fn normalized_location(value: &str) -> String {
    normalize_header(value)
        .replace(" SITE", "")
        .replace("PCU-", "PCS-")
        .replace("ROAD 0", "ROAD ")
}

pub(super) fn normalized_parts(value: &str) -> Vec<String> {
    split_values(value)
        .into_iter()
        .map(|part| normalized_location(&part))
        .filter(|part| !part.is_empty())
        .collect()
}

/// CIV area tags of a source context, as the full names of CIV rows where they
/// exist. A comma-separated token that names a row, or one name in a combined
/// row such as `A1, A1/1, A1/2`, is that row; any other token splits on `/` as
/// shorthand. After the first part, a bare number takes its prefix (`N1/2` is
/// N1 and N2) when that row family has no `/` sub-rows, and a note without its
/// own row (`A2/Zone 2`, `A19/New`) is dropped. A tag without a row of its own
/// but with sub-rows covers its `Part n` sub-row when Area names one (`A12`,
/// `Part 1` is `A12/1`), otherwise every sub-row (`A17` is `A17/1`, `A17/2`).
pub(super) fn civ_area_tags(sheet: &WorksheetData, context: &SourceRouteContext) -> Vec<String> {
    let mut names = BTreeMap::<String, String>::new();
    for row in 1..=sheet.max_row {
        let Some(full) = sheet
            .cell(row, 2)
            .map(|cell| normalized_location(&cell.value))
        else {
            continue;
        };
        if full.is_empty() {
            continue;
        }
        for part in full
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            names
                .entry(part.to_string())
                .or_insert_with(|| full.clone());
        }
        names.insert(full.clone(), full);
    }
    let area = normalized_location(&context.area);
    let area_part = area
        .strip_prefix("PART ")
        .filter(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    let sub_rows = |part: &str| {
        let prefix = format!("{part}/");
        names
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix))
            .map(|(_, full)| full.clone())
            .collect::<BTreeSet<_>>()
    };
    let resolve = |part: &str| -> Vec<String> {
        if let Some(full) = names.get(part) {
            return vec![full.clone()];
        }
        if let Some(full) = area_part.and_then(|number| names.get(&format!("{part}/{number}"))) {
            return vec![full.clone()];
        }
        let subs = sub_rows(part);
        if subs.is_empty() {
            vec![part.to_string()]
        } else {
            subs.into_iter().collect()
        }
    };
    let digits = |part: &String| part.chars().all(|c| c.is_ascii_digit());
    let mut tags = Vec::<String>::new();
    for raw in context.tag.split([',', ';', '\n']) {
        let token = normalized_location(raw);
        if let Some(full) = names.get(&token) {
            tags.push(full.clone());
            continue;
        }
        let parts = normalized_parts(raw);
        let Some((first, rest)) = parts.split_first() else {
            continue;
        };
        // `A17/3` names a missing sub-row, not A17 and A3: keep it visible.
        if rest.iter().any(digits) && !sub_rows(first).is_empty() {
            tags.push(token);
            continue;
        }
        let stem = first.trim_end_matches(|c: char| c.is_ascii_digit());
        let family_has_sub_rows = names
            .keys()
            .any(|name| name.starts_with(stem) && name.contains('/'));
        tags.extend(resolve(first));
        for part in rest {
            let expanded = format!("{stem}{part}");
            if let Some(full) = names.get(part) {
                tags.push(full.clone());
            } else if digits(part) && !family_has_sub_rows && names.contains_key(&expanded) {
                tags.push(names[&expanded].clone());
            } else if !part.starts_with("ZONE") && part.chars().any(|c| c.is_ascii_digit()) {
                tags.extend(resolve(part));
            }
        }
    }
    let mut seen = BTreeSet::new();
    tags.retain(|tag| seen.insert(tag.clone()));
    tags
}

pub(super) fn pcu_row_matches(
    sheet: &WorksheetData,
    row: u32,
    context: &SourceRouteContext,
) -> bool {
    let tags = normalized_parts(&context.tag);
    let blocks = tags
        .iter()
        .filter(|tag| tag.starts_with("PCS-"))
        .collect::<Vec<_>>();
    let block = if blocks.len() == 1 {
        blocks[0].clone()
    } else if blocks.is_empty() && normalize_header(&context.tag).starts_with("PCU-") {
        normalized_location(&context.tag)
    } else {
        return false;
    };
    if sheet
        .cell(row, 3)
        .map(|cell| normalized_location(&cell.value))
        .as_deref()
        != Some(block.as_str())
    {
        return false;
    }
    let areas = tags
        .iter()
        .filter(|tag| !tag.starts_with("PCS-"))
        .collect::<Vec<_>>();
    areas.is_empty()
        || sheet.cell(row, 2).is_some_and(|cell| {
            normalized_parts(&cell.value)
                .iter()
                .any(|part| areas.iter().any(|area| **area == *part))
        })
}

pub(super) fn unique_zone_for_pcs(target_workbook: &WorkbookData, pcs: &str) -> Option<String> {
    let sheet = target_workbook.sheet("MEC")?;
    let zones = (1..=sheet.max_row)
        .filter_map(|row| {
            let block = sheet.cell(row, 3)?;
            (normalized_location(&block.value) == pcs)
                .then(|| {
                    sheet
                        .cell(row, 1)
                        .map(|cell| normalized_location(&cell.value))
                })
                .flatten()
        })
        .filter(|zone| !zone.is_empty())
        .collect::<BTreeSet<_>>();
    (zones.len() == 1)
        .then(|| zones.into_iter().next())
        .flatten()
}

pub(super) fn row_matches(
    sheet_name: &str,
    sheet: &WorksheetData,
    row: u32,
    record: &SourceRecord,
    target_workbook: &WorkbookData,
) -> bool {
    if sheet_name == "ELE" {
        let clause = route_clause(record).map_or("", |(_, clause)| clause);
        if clause.starts_with("1.6") {
            // ADR 0062: stable pseudo-random allocation across repeated previews.
            use sha2::{Digest, Sha256};
            let bit = Sha256::digest(record.short_rfi.as_bytes())[0] & 1;
            let block = if bit == 0 { "A4" } else { "A12/1" };
            return sheet
                .cell(row, 1)
                .is_some_and(|cell| cell.value.trim().eq_ignore_ascii_case(block));
        }
        // One MV cable RFI lists every block it covers (`PCS/04 - PCS/05 - PCS/06`).
        if clause == "2.6 MV" {
            return sheet.cell(row, 1).is_some_and(|cell| {
                ele_named_blocks(record).contains(&normalized_location(&cell.value))
            });
        }
        let tags = record
            .contexts
            .iter()
            .flat_map(|context| normalized_parts(&context.tag))
            .collect::<BTreeSet<_>>();
        if tags.len() != 1
            || !tags
                .iter()
                .next()
                .is_some_and(|tag| tag.starts_with("PCS-"))
        {
            return false;
        }
    }
    record
        .contexts
        .iter()
        .any(|context| row_matches_context(sheet_name, sheet, row, context, target_workbook))
}

pub(super) fn row_matches_context(
    sheet_name: &str,
    sheet: &WorksheetData,
    row: u32,
    context: &SourceRouteContext,
    target_workbook: &WorkbookData,
) -> bool {
    let cell = |column| {
        sheet
            .cell(row, column)
            .map(|cell| normalized_location(&cell.value))
            .unwrap_or_default()
    };
    match sheet_name {
        "CIV" => {
            let tags = civ_area_tags(sheet, context);
            let pcs = tags
                .iter()
                .filter(|tag| tag.starts_with("PCS-"))
                .collect::<Vec<_>>();
            if pcs.len() == 1 && tags.len() > 1 {
                let areas = tags
                    .iter()
                    .filter(|tag| !tag.starts_with("PCS-"))
                    .cloned()
                    .chain(normalized_parts(&context.area))
                    .collect::<BTreeSet<_>>();
                unique_zone_for_pcs(target_workbook, pcs[0]).as_deref() == Some(cell(1).as_str())
                    && areas.contains(&cell(2))
            } else if pcs.is_empty() {
                tags.iter().any(|value| value == &cell(2))
            } else {
                false
            }
        }
        "PCU" => pcu_row_matches(sheet, row, context),
        "Road" => sheet
            .cell(row, 2)
            .is_some_and(|target| road_tag_matches_row(&context.tag, &target.value)),
        "ELE" => {
            let tags = normalized_parts(&context.tag);
            let whole = normalized_location(&context.tag);
            (tags.len() == 1 && tags[0].starts_with("PCS-") && cell(1) == tags[0])
                || (!whole.is_empty() && cell(1) == whole)
                || pcs_blocks(&context.tag).contains(&cell(1))
        }
        "MEC" => {
            let target_sections = normalized_parts(&cell(4));
            let target_tags = normalized_parts(&cell(3));
            let sections = normalized_parts(&context.area);
            let tags = normalized_parts(&context.tag);
            !sections.is_empty()
                && !tags.is_empty()
                && tags.iter().any(|tag| target_tags.contains(tag))
                && sections
                    .iter()
                    .any(|value| target_sections.contains(&normalized_location(value)))
        }
        _ => false,
    }
}

pub(super) fn record_matches_lifecycle_slot(
    slot: &SlotWork,
    record: &SourceRecord,
    target_workbook: &WorkbookData,
) -> bool {
    let Some((route_sheet, route_clause)) = intended_lifecycle_route(record) else {
        return true;
    };
    if !slot
        .layout
        .worksheet
        .name
        .trim()
        .eq_ignore_ascii_case(route_sheet)
        || slot
            .layout
            .clause
            .as_deref()
            .is_some_and(|clause| clause != route_clause)
        || slot.layout.clause.is_none()
            && slot.layout.rfi_column != default_route_col(route_sheet, route_clause)
    {
        return false;
    }
    let Some(sheet) = target_workbook
        .sheet(&slot.layout.worksheet.name)
        .or_else(|| find_sheet_flexible(target_workbook, &slot.layout.worksheet.name))
    else {
        return false;
    };
    row_matches(route_sheet, sheet, slot.row, record, target_workbook)
}

#[derive(Clone)]
pub(super) struct SlotWork {
    pub(super) layout: FollowUpLayout,
    pub(super) row: u32,
    pub(super) rfi_cell: CellSnapshot,
    pub(super) status_cell: CellSnapshot,
    pub(super) codes: Vec<String>,
    pub(super) current_status: String,
    pub(super) changed_rfis: BTreeSet<String>,
    pub(super) unsafe_reason: Option<&'static str>,
    /// Codes the cell held when read, in cell order; used to restore held codes in place.
    pub(super) original_codes: Vec<String>,
    /// Exception RFIs in this cell: never changed, removed or reordered by a sync.
    pub(super) held: Vec<String>,
}

impl SlotWork {
    /// The cell's codes after the sync: held exception codes keep their place.
    pub(super) fn codes_with_held(&self) -> Vec<String> {
        let mut merged = self
            .original_codes
            .iter()
            .filter(|code| self.held.contains(code) || self.codes.contains(code))
            .cloned()
            .collect::<Vec<_>>();
        merged.extend(
            self.codes
                .iter()
                .filter(|code| !self.original_codes.contains(code))
                .cloned(),
        );
        merged
    }
}

pub(super) fn safe_slot(
    layout: &FollowUpLayout,
    sheet: &WorksheetData,
    row: u32,
    merge_budget: &mut MergeQueryBudget,
) -> Result<Option<SlotWork>, BackendError> {
    let Some(rfi_cell) = sheet.cell(row, layout.rfi_column) else {
        return Ok(None);
    };
    let Some(status_cell) = sheet.cell(row, layout.status_column) else {
        return Ok(None);
    };
    let unsafe_reason = if rfi_cell.formula.is_some() {
        Some("targetRfiFormula")
    } else if status_cell.formula.is_some() {
        Some("targetFormula")
    } else if merge_budget.contains(sheet, row, layout.rfi_column)? {
        Some("targetRfiMerged")
    } else if merge_budget.contains(sheet, row, layout.status_column)? {
        Some("targetMerged")
    } else {
        None
    };
    let raw = normalize_status(&rfi_cell.value);
    let codes = if raw.is_empty() {
        Vec::new()
    } else if let Some(codes) = parse_rfi_group(&raw) {
        codes
    } else {
        // Classification repairs it only when every repaired code is in the Log.
        let reason = if unsafe_reason.is_none() && repair_rfi_group(&raw).is_some() {
            "repairableRfi"
        } else {
            "invalidRfi"
        };
        return Ok(Some(SlotWork {
            layout: layout.clone(),
            row,
            rfi_cell: rfi_cell.into(),
            status_cell: status_cell.into(),
            codes: Vec::new(),
            current_status: normalize_status(&status_cell.value),
            changed_rfis: BTreeSet::new(),
            unsafe_reason: Some(reason),
            original_codes: Vec::new(),
            held: Vec::new(),
        }));
    };
    Ok(Some(SlotWork {
        layout: layout.clone(),
        row,
        rfi_cell: rfi_cell.into(),
        status_cell: status_cell.into(),
        original_codes: codes.clone(),
        codes,
        current_status: normalize_status(&status_cell.value),
        changed_rfis: BTreeSet::new(),
        unsafe_reason,
        held: Vec::new(),
    }))
}

pub(super) fn main_status_for_codes(
    codes: &[String],
    records: &BTreeMap<String, SourceRecord>,
) -> Option<String> {
    let real_codes = codes
        .iter()
        .filter(|code| !is_placeholder_rfi(code))
        .collect::<Vec<_>>();
    if real_codes.is_empty() {
        return None;
    }
    let states = real_codes
        .iter()
        .map(|code| records.get(*code)?.state)
        .collect::<Option<Vec<_>>>()?;
    aggregate_status(states)
}

pub(super) fn row_from_slot(
    slot: SlotWork,
    records: &BTreeMap<String, SourceRecord>,
    signed: bool,
) -> Option<FollowUpRow> {
    if slot.changed_rfis.is_empty() || slot.unsafe_reason.is_some() {
        return None;
    }
    let proposed_rfi = format_rfi_group(&slot.codes_with_held()).unwrap_or_default();
    let proposed_status = if signed {
        if slot.codes.is_empty() {
            // Only held exception RFIs remain: their status is not ours to change.
            if slot.held.is_empty() {
                String::new()
            } else {
                slot.current_status.clone()
            }
        } else {
            let real_codes = slot
                .codes
                .iter()
                .filter(|code| !is_placeholder_rfi(code))
                .collect::<Vec<_>>();
            if real_codes.is_empty() {
                slot.current_status.clone()
            } else {
                let states = real_codes
                    .iter()
                    .map(|code| records.get(*code))
                    .collect::<Option<Vec<_>>>()?;
                if states.is_empty() {
                    return None;
                }
                if states.iter().all(|record| record.worley_signed) {
                    "Signed".to_string()
                } else {
                    "Not Signed".to_string()
                }
            }
        }
    } else if slot.codes.is_empty() {
        if slot.held.is_empty() {
            String::new()
        } else {
            slot.current_status.clone()
        }
    } else {
        main_status_for_codes(&slot.codes, records).unwrap_or_else(|| slot.current_status.clone())
    };
    if proposed_rfi == slot.rfi_cell.value && proposed_status == slot.current_status {
        return None;
    }
    // A changed RFI without a record was deleted from the Log; it still needs a row so
    // the operator sees and approves its removal.
    let canonical_rfi = slot
        .changed_rfis
        .iter()
        .find(|code| records.contains_key(*code))
        .or_else(|| slot.changed_rfis.iter().next())?
        .clone();
    let record = records.get(&canonical_rfi);
    let short_rfi = record.map_or_else(
        || {
            canonical_rfi
                .strip_prefix(FULL_RFI_PREFIX)
                .unwrap_or(&canonical_rfi)
                .to_string()
        },
        |record| record.short_rfi.clone(),
    );
    Some(FollowUpRow {
        row_id: if slot.layout.status_column == slot.layout.rfi_column + 1 {
            format!(
                "rfi-follow-up:{}:{}:{}",
                slot.layout.worksheet.sheet_id, slot.row, slot.layout.rfi_column
            )
        } else {
            format!(
                "rfi-follow-up:{}:{}:{}:{}",
                slot.layout.worksheet.sheet_id,
                slot.row,
                slot.layout.rfi_column,
                slot.layout.status_column
            )
        },
        sheet: slot.layout.worksheet.name.clone(),
        row: slot.row,
        rfi_no: short_rfi,
        source_statuses: record.map_or_else(Vec::new, |record| {
            vec![if signed {
                signed_status_text(record).to_string()
            } else {
                record.inspection_status_for_ui()
            }]
        }),
        current_status: slot.current_status,
        proposed_status: Some(proposed_status),
        proposed_rfi_no: Some(proposed_rfi),
        disposition: FollowUpDisposition::Ready,
        reason_key: if record.is_none() {
            "warn.rfi.followUp.reason.readyDeleted".to_string()
        } else if record
            .is_some_and(|record| record.excluded_civ_pcs || record.state == Some(LogState::Remove))
        {
            "warn.rfi.followUp.reason.readyRemove".to_string()
        } else if signed {
            "warn.rfi.followUp.reason.readyWorleySync".to_string()
        } else {
            "warn.rfi.followUp.reason.readyLogSync".to_string()
        },
        selectable: true,
        enabled: true,
        remark: None,
        formula_fixes: Vec::new(),
        target: FollowUpReviewTarget {
            worksheet: slot.layout.worksheet,
            row: slot.row,
            rfi_column: slot.layout.rfi_column,
            status_column: slot.layout.status_column,
            rfi_cell: Some(slot.rfi_cell),
            status_cell: Some(slot.status_cell),
        },
        source_evidence: record.map_or_else(Vec::new, |record| record.evidence.clone()),
        mapping_details: None,
    })
}

pub(super) fn unsafe_slot_review(
    slot: &SlotWork,
    records: &BTreeMap<String, SourceRecord>,
) -> Option<FollowUpRow> {
    let reason = slot.unsafe_reason?;
    let record = slot
        .changed_rfis
        .iter()
        .find_map(|code| records.get(code))?;
    Some(FollowUpRow {
        row_id: format!(
            "rfi-follow-up-removal-unsafe:{}:{}:{}",
            slot.layout.worksheet.sheet_id, slot.row, slot.layout.rfi_column
        ),
        sheet: slot.layout.worksheet.name.clone(),
        row: slot.row,
        rfi_no: record.short_rfi.clone(),
        source_statuses: vec![record.inspection_status_for_ui()],
        current_status: slot.current_status.clone(),
        proposed_status: None,
        proposed_rfi_no: None,
        disposition: FollowUpDisposition::ManualReview,
        reason_key: format!("warn.rfi.followUp.reason.{reason}"),
        selectable: false,
        enabled: false,
        remark: None,
        formula_fixes: Vec::new(),
        target: FollowUpReviewTarget {
            worksheet: slot.layout.worksheet.clone(),
            row: slot.row,
            rfi_column: slot.layout.rfi_column,
            status_column: slot.layout.status_column,
            rfi_cell: Some(slot.rfi_cell.clone()),
            status_cell: Some(slot.status_cell.clone()),
        },
        source_evidence: record.evidence.clone(),
        mapping_details: None,
    })
}
pub(super) fn missing_final_review(
    record: &SourceRecord,
    layout: &FollowUpLayout,
    sheet: &str,
    target_clause: &str,
    columns: (u32, u32),
    candidates: &[(String, u32, u32, u32)],
    target_workbook: &WorkbookData,
) -> FollowUpRow {
    let (rfi_column, status_column) = columns;
    FollowUpRow {
        row_id: format!("rfi-follow-up-unmapped:{}", record.canonical_rfi),
        sheet: sheet.to_string(),
        row: 0,
        rfi_no: record.short_rfi.clone(),
        source_statuses: vec![if record.worley_signed {
            "Signed".to_string()
        } else {
            "Not Signed".to_string()
        }],
        current_status: String::new(),
        proposed_status: None,
        proposed_rfi_no: None,
        disposition: FollowUpDisposition::ManualReview,
        reason_key: "warn.rfi.followUp.reason.mappingMissing".to_string(),
        selectable: false,
        enabled: false,
        remark: None,
        formula_fixes: Vec::new(),
        target: FollowUpReviewTarget {
            worksheet: layout.worksheet.clone(),
            row: 0,
            rfi_column,
            status_column,
            rfi_cell: None,
            status_cell: None,
        },
        source_evidence: record.evidence.clone(),
        mapping_details: Some(mapping_details(
            record,
            Some((sheet, target_clause)),
            target_workbook,
            candidates,
        )),
    }
}

impl SourceRecord {
    pub(super) fn inspection_status_for_ui(&self) -> String {
        match self.state {
            Some(LogState::Pending) => "Pending",
            Some(LogState::InProgress) => "In Progress",
            Some(LogState::Completed) => "Completed",
            Some(LogState::Remove) => "Cancelled / Rejected",
            None => "Manual review",
        }
        .to_string()
    }
}

pub(super) fn road_context_coverage(
    target_workbook: &WorkbookData,
    candidates: &[(String, u32, u32, u32)],
    record: &SourceRecord,
) -> Option<bool> {
    let sheet = target_workbook.sheet("Road")?;
    let rows: Vec<String> = candidates
        .iter()
        .filter_map(|(_, row, _, _)| sheet.cell(*row, 2).map(|cell| cell.value.clone()))
        .collect();
    let mut result = None;
    for context in &record.contexts {
        match road_tag_coverage(&context.tag, &rows) {
            Some(false) => return Some(false),
            Some(true) => result = Some(true),
            None => {}
        }
    }
    result
}
