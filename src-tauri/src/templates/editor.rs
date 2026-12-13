//! Template editing for admins and granted editors (ADR 0055).
//!
//! Every write goes to Supabase, where row-level security and the publish
//! function decide who may change what. Published versions never change: an
//! edit always lands in a draft, which becomes visible to everyone only when
//! it is published.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    FileKind, MAX_TEMPLATE_BYTES, TemplateStore, anchors,
    copies::{self, CopySuggestion},
    field_map::{FieldDef, FieldMap, TextBlock, replace_in_block, scan, text_blocks},
    remap::{self, AnchorCheck, CheckStatus},
    sheets,
    structure::{self, Structure},
    verify_package,
};
use crate::errors::BackendError;

/// One template as an editor sees it, including unpublished drafts.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditableTemplate {
    pub template_id: String,
    pub code: String,
    pub title: String,
    pub discipline: String,
    pub category: String,
    pub file_kind: FileKind,
    pub current_version: Option<u32>,
    pub draft_version: Option<u32>,
}

/// The draft being edited, with the placeholders found in its file.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateDraft {
    pub revision: u32,
    pub template_id: String,
    pub version_id: String,
    pub version: u32,
    pub code: String,
    pub title: String,
    pub discipline: String,
    pub category: String,
    pub file_kind: FileKind,
    pub file_sha256: String,
    pub field_map: FieldMap,
    pub placeholders: Vec<String>,
    /// After a file replacement: where each marked cell is in the new file.
    pub checks: Vec<AnchorCheck>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftIdentity {
    pub version_id: String,
    pub revision: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveTemplate {
    pub template_id: String,
    pub version_id: String,
    pub revision: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreVersion {
    pub draft_version_id: String,
    pub revision: u32,
    pub code: String,
    pub version_id: String,
}

/// One version of a template as the version list shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionSummary {
    pub version_id: String,
    pub version: u32,
    pub status: String,
    pub published_at: Option<String>,
    pub note: String,
}

#[derive(Debug, Deserialize)]
struct VersionListRow {
    id: String,
    version: u32,
    status: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTemplate {
    pub code: String,
    pub title: String,
    pub discipline: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDraft {
    pub revision: u32,
    pub version_id: String,
    /// The new code; renaming keeps the template's history and versions.
    pub code: String,
    pub title: String,
    pub discipline: String,
    #[serde(default)]
    pub category: String,
    pub field_map: Value,
    #[serde(default)]
    pub file_sha256: Option<String>,
    #[serde(default)]
    pub replacement_resolutions: Vec<ReplacementResolution>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplacementResolution {
    key: String,
    action: ReplacementAction,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ReplacementAction {
    Move,
    Keep,
    Remove,
}

/// A field made from selected text, or plain replacement text.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewField {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditText {
    pub revision: u32,
    pub version_id: String,
    pub part: String,
    pub index: usize,
    /// UTF-16 offsets into the block's text, as the webview selected them.
    pub start: usize,
    pub end: usize,
    pub expected: String,
    /// New literal text, used when `field` is absent.
    #[serde(default)]
    pub replacement: String,
    #[serde(default)]
    pub field: Option<NewField>,
}

#[derive(Debug, Deserialize)]
struct TemplateRow {
    id: String,
    code: String,
    title: String,
    discipline: String,
    #[serde(default)]
    category: String,
    file_kind: FileKind,
    current_version: Option<u32>,
    #[serde(default)]
    doc_template_versions: Vec<VersionStub>,
}

#[derive(Debug, Deserialize)]
struct VersionStub {
    revision: Option<u32>,
    id: String,
    version: u32,
    status: String,
}

#[derive(Debug, Deserialize)]
struct VersionRow {
    revision: Option<u32>,
    id: String,
    template_id: String,
    version: u32,
    status: String,
    file_sha256: String,
    file_size: u64,
    storage_path: String,
    field_map: Value,
}

#[derive(Deserialize)]
struct DraftSnapshot {
    template: TemplateRow,
    version: VersionRow,
}

fn conflict() -> BackendError {
    BackendError::validation("error.templates.draftChanged")
}

fn revision(value: Option<u32>) -> Result<u32, BackendError> {
    value
        .filter(|n| *n > 0 && *n <= i32::MAX as u32)
        .ok_or_else(|| BackendError::validation("error.templates.migrationRequired"))
}

fn invalid(detail: impl std::fmt::Display) -> BackendError {
    BackendError::validation(format!("error.templates.invalid: {detail}"))
}

const REPLACEMENT_CHECKS: &str = "replacementChecks";

fn unresolved_replacement() -> BackendError {
    BackendError::validation("error.templates.replacementPending")
}

fn replacement_checks(value: &Value) -> Result<Vec<AnchorCheck>, BackendError> {
    let Some(stored) = value.get(REPLACEMENT_CHECKS) else {
        return Ok(Vec::new());
    };
    let checks: Vec<AnchorCheck> = serde_json::from_value(stored.clone())
        .map_err(|_| invalid("Replacement checks are invalid"))?;
    if checks.len() > super::MAX_FIELDS {
        return Err(invalid("There are too many replacement checks"));
    }
    Ok(checks)
}

pub(super) fn ensure_replacement_resolved(value: &Value) -> Result<(), BackendError> {
    if replacement_checks(value)?
        .iter()
        .any(|check| check.status != CheckStatus::Found)
    {
        return Err(unresolved_replacement());
    }
    Ok(())
}

fn resolve_replacement_checks(
    mut checks: Vec<AnchorCheck>,
    existing: &FieldMap,
    requested: &FieldMap,
    resolutions: &[ReplacementResolution],
    matches_file: bool,
) -> Result<Vec<AnchorCheck>, BackendError> {
    checks.retain(|check| check.status != CheckStatus::Found);
    if resolutions.len() > checks.len() || (!resolutions.is_empty() && !matches_file) {
        return Err(unresolved_replacement());
    }
    let anchor = |map: &FieldMap, key: &str| {
        map.fields
            .iter()
            .find(|field| field.key == key)
            .and_then(|field| field.anchor.clone())
    };
    for resolution in resolutions {
        let index = checks
            .iter()
            .position(|check| check.key == resolution.key)
            .ok_or_else(unresolved_replacement)?;
        let check = &checks[index];
        let requested_anchor = anchor(requested, &check.key);
        let valid = match resolution.action {
            ReplacementAction::Keep => {
                requested_anchor.is_some() && requested_anchor == anchor(existing, &check.key)
            }
            ReplacementAction::Move => {
                check.status == CheckStatus::Moved
                    && check.moved_to.is_some()
                    && requested_anchor == check.moved_to
            }
            ReplacementAction::Remove => requested_anchor.is_none(),
        };
        if !valid {
            return Err(unresolved_replacement());
        }
        checks.remove(index);
    }
    if checks
        .iter()
        .any(|check| anchor(existing, &check.key) != anchor(requested, &check.key))
    {
        return Err(unresolved_replacement());
    }
    Ok(checks)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn single<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, BackendError> {
    let rows: Vec<T> = serde_json::from_value(value)
        .map_err(|_| BackendError::request_failed("template response is invalid"))?;
    rows.into_iter()
        .next()
        .ok_or_else(|| BackendError::validation("error.templates.notFound"))
}

fn uuid_ok(value: &str) -> Result<&str, BackendError> {
    uuid::Uuid::parse_str(value)
        .map(|_| value)
        .map_err(|_| BackendError::invalid_params())
}

/// Code, title and discipline rules shared with the SQL constraints.
fn check_identity(code: Option<&str>, title: &str, discipline: &str) -> Result<(), BackendError> {
    let code_ok = code.is_none_or(|code| super::TEMPLATE_CODE.is_match(code));
    let title_ok = !title.trim().is_empty() && title.chars().count() <= 200;
    let discipline_ok = (2..=8).contains(&discipline.len())
        && discipline.bytes().all(|byte| byte.is_ascii_uppercase());
    if !code_ok {
        return Err(BackendError::validation("error.templates.codeInvalid"));
    }
    if !title_ok || !discipline_ok {
        return Err(BackendError::validation("error.templates.identityInvalid"));
    }
    Ok(())
}

/// A category is a folder path of up to three levels, such as
/// `Concrete/Civil`. Returns it trimmed, with one `/` between levels.
pub(super) fn normalize_category(raw: &str) -> Result<String, BackendError> {
    let invalid = || BackendError::validation("error.templates.categoryInvalid");
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    let levels = raw.split('/').map(str::trim).collect::<Vec<_>>();
    let level_ok = |level: &&str| {
        let length = level.chars().count();
        (1..=40).contains(&length)
            && *level != ".."
            && *level != "."
            && !level
                .chars()
                .any(|ch| ch.is_control() || "\\:*?\"<>|".contains(ch))
    };
    if levels.len() > 3 || !levels.iter().all(level_ok) {
        return Err(invalid());
    }
    Ok(levels.join("/"))
}

/// The file kind from a picked file's name, checked against its content.
pub fn file_kind_of(name: &str, bytes: &[u8]) -> Result<FileKind, BackendError> {
    let lower = name.to_ascii_lowercase();
    let kind = if lower.ends_with(".docx") {
        FileKind::Docx
    } else if lower.ends_with(".xlsx") {
        FileKind::Xlsx
    } else {
        return Err(BackendError::validation("error.templates.fileType"));
    };
    if bytes.is_empty() || bytes.len() as u64 > MAX_TEMPLATE_BYTES {
        return Err(BackendError::validation("error.templates.fileSize"));
    }
    verify_package(kind, bytes)?;
    Ok(kind)
}

impl TemplateStore {
    pub fn can_edit(&self, now: i64) -> bool {
        self.remote
            .rest("POST", "rpc/is_template_editor", Some(json!({})), now)
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    }

    pub fn editable(&self, now: i64) -> Result<Vec<EditableTemplate>, BackendError> {
        let rows: Vec<TemplateRow> = serde_json::from_value(self.remote.rest(
            "GET",
            "doc_templates?select=id,code,title,discipline,category,file_kind,current_version,\
             doc_template_versions(id,version,status)&archived=is.false&order=code.asc&limit=500",
            None,
            now,
        )?)
        .map_err(|_| BackendError::request_failed("template list is invalid"))?;
        Ok(rows
            .into_iter()
            .map(|row| EditableTemplate {
                draft_version: row
                    .doc_template_versions
                    .iter()
                    .filter(|version| version.status == "draft")
                    .map(|version| version.version)
                    .max(),
                template_id: row.id,
                code: row.code,
                title: row.title,
                discipline: row.discipline,
                category: row.category,
                file_kind: row.file_kind,
                current_version: row.current_version,
            })
            .collect())
    }

    fn template_row(&self, filter: &str, now: i64) -> Result<TemplateRow, BackendError> {
        single(self.remote.rest(
            "GET",
            &format!(
                "doc_templates?select=id,code,title,discipline,category,file_kind,current_version,\
                 doc_template_versions(id,version,status,revision)&{filter}&limit=1"
            ),
            None,
            now,
        )?)
    }

    fn version_row(&self, version_id: &str, now: i64) -> Result<VersionRow, BackendError> {
        single(self.remote.rest(
            "GET",
            &format!(
                "doc_template_versions?select=*&id=eq.{}&limit=1",
                uuid_ok(version_id)?
            ),
            None,
            now,
        )?)
    }

    fn checked_draft(&self, id: &str, expected: u32, now: i64) -> Result<VersionRow, BackendError> {
        let row = self.version_row(id, now)?;
        if row.status != "draft" {
            return Err(BackendError::validation("error.templates.notDraft"));
        }
        if row.id != id || revision(row.revision)? != expected {
            return Err(conflict());
        }
        Ok(row)
    }

    // The server repeats the compare under lock. Never reconstruct the result
    // with a second metadata read: that could belong to a later revision.
    fn commit_draft(
        &self,
        draft: &VersionRow,
        map: Value,
        metadata: Option<Value>,
        file: Option<Value>,
        now: i64,
    ) -> Result<TemplateDraft, BackendError> {
        let expected = revision(draft.revision)?;
        let response = self.remote.rest(
            "POST",
            "rpc/save_template_draft",
            Some(json!({
                "p_version_id": draft.id, "p_revision": expected, "p_field_map": map,
                "p_metadata": metadata, "p_file": file,
            })),
            now,
        )?;
        let snapshot: DraftSnapshot = serde_json::from_value(response)
            .map_err(|_| BackendError::validation("error.templates.editFailed"))?;
        if snapshot.version.id != draft.id
            || snapshot.template.id != draft.template_id
            || revision(snapshot.version.revision)? != expected + 1
        {
            return Err(conflict());
        }
        self.draft_of(&snapshot.template, snapshot.version, now)
    }

    /// The draft's file, checked against its recorded checksum and size.
    fn version_bytes(&self, version: &VersionRow, now: i64) -> Result<Vec<u8>, BackendError> {
        let bytes = self.remote.download(&version.storage_path, now)?;
        if sha256_hex(&bytes) != version.file_sha256 || bytes.len() as u64 != version.file_size {
            return Err(BackendError::request_failed(
                "template file does not match its checksum",
            ));
        }
        Ok(bytes)
    }

    /// The text of the draft's file, one block per paragraph or string.
    pub fn blocks(&self, version_id: &str, now: i64) -> Result<Vec<TextBlock>, BackendError> {
        let version = self.version_row(version_id, now)?;
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        let bytes = self.version_bytes(&version, now)?;
        text_blocks(template.file_kind, &bytes).map_err(invalid)
    }

    /// Dry run of the map on the draft's own file, so a marked cell that cannot
    /// be written, or an optional sheet that cannot be left out, is refused when
    /// the draft is saved or published, not when someone generates a document.
    fn check_against_file(
        &self,
        field_map: &FieldMap,
        version: &VersionRow,
        now: i64,
    ) -> Result<(), BackendError> {
        // A repeating row is tried with two lines, so cloning it is checked too.
        let anchored = field_map
            .fields
            .iter()
            .filter_map(|field| {
                field.anchor.as_ref().map(|anchor| {
                    (
                        anchor,
                        if anchor.repeat_columns.is_some() {
                            "x\nx"
                        } else {
                            ""
                        },
                    )
                })
            })
            .collect::<Vec<_>>();
        if anchored.is_empty() && field_map.optional_sheets.is_empty() {
            return Ok(());
        }
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        if !field_map.optional_sheets.is_empty() && template.file_kind != FileKind::Xlsx {
            return Err(invalid("Optional sheets work only in Excel files"));
        }
        let bytes = self.version_bytes(version, now)?;
        anchors::apply(template.file_kind, &bytes, &anchored).map_err(invalid)?;
        for name in &field_map.optional_sheets {
            sheets::remove_sheets(&bytes, std::slice::from_ref(name)).map_err(invalid)?;
        }
        sheets::remove_sheets(&bytes, &field_map.optional_sheets).map_err(invalid)?;
        Ok(())
    }

    /// The draft file's tables or sheets, for marking cells (ADR 0058).
    pub fn cells(&self, version_id: &str, now: i64) -> Result<Structure, BackendError> {
        let version = self.version_row(version_id, now)?;
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        let bytes = self.version_bytes(&version, now)?;
        structure::cells(template.file_kind, &bytes).map_err(invalid)
    }

    /// Compares the draft file with other filled copies of the same form and
    /// suggests the cells that change. The copies are only read, never stored.
    pub fn suggest_from_copies(
        &self,
        version_id: &str,
        files: &[(String, Vec<u8>)],
        now: i64,
    ) -> Result<Vec<CopySuggestion>, BackendError> {
        let version = self.version_row(version_id, now)?;
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        let mut copies = Vec::with_capacity(files.len());
        for (name, bytes) in files {
            if file_kind_of(name, bytes)? != template.file_kind {
                return Err(BackendError::validation("error.templates.fileType"));
            }
            copies.push(bytes.clone());
        }
        let base = self.version_bytes(&version, now)?;
        copies::compare(template.file_kind, &base, &copies).map_err(invalid)
    }

    /// Turns selected text into a field, or changes it, inside the draft's
    /// file. The edited file is uploaded as the draft's new file.
    pub fn edit_text(&self, request: &EditText, now: i64) -> Result<TemplateDraft, BackendError> {
        let version = self.checked_draft(&request.version_id, request.revision, now)?;
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        ensure_replacement_resolved(&version.field_map)?;
        let mut field_map = FieldMap::parse(&version.field_map).map_err(invalid)?;
        let replacement = match &request.field {
            Some(field) => {
                let def = FieldDef {
                    key: field.key.clone(),
                    label: field.label.trim().to_string(),
                    value: field.value.clone(),
                    options: Vec::new(),
                    multiline: false,
                    anchor: None,
                    ..FieldDef::default()
                };
                match field_map.fields.iter_mut().find(|item| item.key == def.key) {
                    Some(existing) => {
                        existing.label = def.label;
                        existing.value = def.value;
                    }
                    None => field_map.fields.push(def),
                }
                field_map.validate().map_err(invalid)?;
                format!("{{{{{}}}}}", field.key)
            }
            None => {
                if request.replacement.contains("{{")
                    || request.replacement.contains("}}")
                    || request.replacement.chars().count() > 4_000
                {
                    return Err(invalid("replacement text is not allowed"));
                }
                request.replacement.clone()
            }
        };
        let bytes = self.version_bytes(&version, now)?;
        let edited = replace_in_block(
            template.file_kind,
            &bytes,
            &request.part,
            request.index,
            request.start..request.end,
            &request.expected,
            &replacement,
        )
        .map_err(invalid)?;
        if edited.len() as u64 > MAX_TEMPLATE_BYTES {
            return Err(BackendError::validation("error.templates.fileSize"));
        }
        let (found, defaults) = scan(template.file_kind, &edited).map_err(invalid)?;
        field_map.merge_placeholders(&found, &defaults);
        field_map.validate().map_err(invalid)?;
        let (sha, path) = self.upload_file(
            &template.id,
            version.version,
            template.file_kind,
            &edited,
            now,
        )?;
        self.commit_draft(
            &version,
            field_map.to_value(),
            None,
            Some(json!({
                "file_sha256": sha, "file_size": edited.len(), "storage_path": path,
            })),
            now,
        )
    }

    fn draft_of(
        &self,
        template: &TemplateRow,
        version: VersionRow,
        now: i64,
    ) -> Result<TemplateDraft, BackendError> {
        let mut field_map = FieldMap::parse(&version.field_map).map_err(invalid)?;
        let bytes = self.version_bytes(&version, now)?;
        let (found, defaults) = scan(template.file_kind, &bytes).map_err(invalid)?;
        field_map.merge_placeholders(&found, &defaults);
        if version.status != "draft" || version.template_id != template.id {
            return Err(conflict());
        }
        Ok(TemplateDraft {
            revision: revision(version.revision)?,
            template_id: template.id.clone(),
            version_id: version.id,
            version: version.version,
            code: template.code.clone(),
            title: template.title.clone(),
            discipline: template.discipline.clone(),
            category: template.category.clone(),
            file_kind: template.file_kind,
            file_sha256: version.file_sha256,
            field_map,
            placeholders: found,
            checks: replacement_checks(&version.field_map)?,
        })
    }

    /// Opens the template's draft, creating one from the published version
    /// when none exists. The new draft reuses the published file.
    pub fn open_draft(&self, code: &str, now: i64) -> Result<TemplateDraft, BackendError> {
        check_identity(Some(code), "x", "GEN")?;
        let template = self.template_row(&format!("code=eq.{code}"), now)?;
        let latest = template
            .doc_template_versions
            .iter()
            .max_by_key(|version| version.version)
            .ok_or_else(|| BackendError::validation("error.templates.notFound"))?;
        if latest.status == "draft" {
            let version = self.checked_draft(&latest.id, revision(latest.revision)?, now)?;
            return self.draft_of(&template, version, now);
        }
        let published = self.version_row(&latest.id, now)?;
        revision(published.revision)?;
        FieldMap::parse(&published.field_map).map_err(invalid)?;
        ensure_replacement_resolved(&published.field_map)?;
        let created = single::<VersionRow>(self.remote.rest(
            "POST",
            "doc_template_versions",
            Some(json!({
                "template_id": template.id,
                "version": latest.version + 1,
                "status": "draft",
                "file_sha256": published.file_sha256,
                "file_size": published.file_size,
                "storage_path": published.storage_path,
                "field_map": published.field_map,
            })),
            now,
        )?)?;
        self.draft_of(&template, created, now)
    }

    fn upload_file(
        &self,
        template_id: &str,
        version: u32,
        kind: FileKind,
        bytes: &[u8],
        now: i64,
    ) -> Result<(String, String), BackendError> {
        let sha = sha256_hex(bytes);
        let path = format!("{template_id}/{version}/{sha}.{}", kind.extension());
        self.remote.upload(&path, kind, bytes, now)?;
        Ok((sha, path))
    }

    /// Creates a new template with version 1 as a draft.
    pub fn create(
        &self,
        request: &NewTemplate,
        file_name: &str,
        bytes: &[u8],
        now: i64,
    ) -> Result<TemplateDraft, BackendError> {
        check_identity(Some(&request.code), &request.title, &request.discipline)?;
        let category = normalize_category(&request.category)?;
        let kind = file_kind_of(file_name, bytes)?;
        let mut field_map = FieldMap::default();
        let (found, defaults) = scan(kind, bytes).map_err(invalid)?;
        field_map.merge_placeholders(&found, &defaults);
        field_map.validate().map_err(invalid)?;
        // Probe the migration before staging a new immutable object.
        self.remote.rest(
            "GET",
            "doc_template_versions?select=revision&limit=1",
            None,
            now,
        )?;
        let id = uuid::Uuid::new_v4().to_string();
        let (sha, path) = self.upload_file(&id, 1, kind, bytes, now)?;
        let response = self.remote.rest(
            "POST",
            "rpc/create_template_draft",
            Some(json!({
                "p_template_id": id, "p_field_map": field_map.to_value(),
                "p_metadata": {"code": request.code, "title": request.title.trim(),
                    "discipline": request.discipline, "category": category, "file_kind": kind},
                "p_file": {"file_sha256": sha, "file_size": bytes.len(), "storage_path": path},
            })),
            now,
        )?;
        let snapshot: DraftSnapshot = serde_json::from_value(response)
            .map_err(|_| BackendError::validation("error.templates.editFailed"))?;
        if snapshot.template.id != id
            || snapshot.version.version != 1
            || revision(snapshot.version.revision)? != 1
        {
            return Err(conflict());
        }
        self.draft_of(&snapshot.template, snapshot.version, now)
    }

    /// Puts a new file into a draft. Field settings are kept; new
    /// placeholders get fields.
    pub fn replace_file(
        &self,
        version_id: &str,
        revision: u32,
        file_name: &str,
        bytes: &[u8],
        now: i64,
    ) -> Result<TemplateDraft, BackendError> {
        let version = self.checked_draft(version_id, revision, now)?;
        let template =
            self.template_row(&format!("id=eq.{}", uuid_ok(&version.template_id)?), now)?;
        if file_kind_of(file_name, bytes)? != template.file_kind {
            return Err(BackendError::validation("error.templates.fileType"));
        }
        ensure_replacement_resolved(&version.field_map)?;
        let mut field_map = FieldMap::parse(&version.field_map).map_err(invalid)?;
        let anchored = field_map
            .fields
            .iter()
            .filter_map(|field| {
                field
                    .anchor
                    .clone()
                    .map(|anchor| (field.key.clone(), anchor))
            })
            .collect::<Vec<_>>();
        let checks = if anchored.is_empty() {
            Vec::new()
        } else {
            let old = self.version_bytes(&version, now)?;
            remap::check(template.file_kind, &old, bytes, &anchored).map_err(invalid)?
        };
        let (found, defaults) = scan(template.file_kind, bytes).map_err(invalid)?;
        field_map.merge_placeholders(&found, &defaults);
        field_map.validate().map_err(invalid)?;
        let mut stored = field_map.to_value();
        if !checks.is_empty() {
            stored[REPLACEMENT_CHECKS] = json!(checks);
        }
        let (sha, path) = self.upload_file(
            &template.id,
            version.version,
            template.file_kind,
            bytes,
            now,
        )?;
        self.commit_draft(
            &version,
            stored,
            None,
            Some(json!({
                "file_sha256": sha, "file_size": bytes.len(), "storage_path": path,
            })),
            now,
        )
    }

    /// Every version of the template, newest first.
    pub fn versions(&self, code: &str, now: i64) -> Result<Vec<VersionSummary>, BackendError> {
        check_identity(Some(code), "x", "GEN")?;
        let template = self.template_row(&format!("code=eq.{code}"), now)?;
        let rows: Vec<VersionListRow> = serde_json::from_value(self.remote.rest(
            "GET",
            &format!(
                "doc_template_versions?select=id,version,status,published_at,note\
                 &template_id=eq.{}&order=version.desc",
                uuid_ok(&template.id)?
            ),
            None,
            now,
        )?)
        .map_err(|_| BackendError::request_failed("template response is invalid"))?;
        let mut list = rows
            .into_iter()
            .map(|row| VersionSummary {
                version_id: row.id,
                version: row.version,
                status: row.status,
                published_at: row.published_at,
                note: row.note,
            })
            .collect::<Vec<_>>();
        list.sort_by_key(|item| std::cmp::Reverse(item.version));
        Ok(list)
    }

    /// Restore into the exact draft opened by the editor. If another editor
    /// published it meanwhile, never create a new draft on their behalf.
    pub fn restore_version(
        &self,
        request: &RestoreVersion,
        now: i64,
    ) -> Result<TemplateDraft, BackendError> {
        let code = &request.code;
        let version_id = &request.version_id;
        check_identity(Some(code), "x", "GEN")?;
        let template = self.template_row(&format!("code=eq.{code}"), now)?;
        let old = self.version_row(version_id, now)?;
        if old.template_id != template.id || old.status == "draft" {
            return Err(BackendError::validation("error.templates.notFound"));
        }
        let latest = template
            .doc_template_versions
            .iter()
            .max_by_key(|version| version.version)
            .ok_or_else(|| BackendError::validation("error.templates.notFound"))?;
        FieldMap::parse(&old.field_map).map_err(invalid)?;
        ensure_replacement_resolved(&old.field_map)?;
        if latest.id != request.draft_version_id || revision(latest.revision)? != request.revision {
            return Err(conflict());
        }
        if latest.status != "draft" {
            return Err(conflict());
        }
        let draft = self.checked_draft(&latest.id, request.revision, now)?;
        if draft.template_id != template.id {
            return Err(conflict());
        }
        FieldMap::parse(&draft.field_map).map_err(invalid)?;
        let mut map = old.field_map;
        if draft.field_map.get(REPLACEMENT_CHECKS).is_some() {
            map[REPLACEMENT_CHECKS] = json!([]);
        }
        self.commit_draft(&draft, map, None, Some(json!({
            "file_sha256": old.file_sha256, "file_size": old.file_size, "storage_path": old.storage_path,
        })), now)
    }

    pub fn save_draft(&self, request: &SaveDraft, now: i64) -> Result<TemplateDraft, BackendError> {
        check_identity(Some(&request.code), &request.title, &request.discipline)?;
        let category = normalize_category(&request.category)?;
        let field_map = FieldMap::parse(&request.field_map).map_err(invalid)?;
        let version = self.checked_draft(&request.version_id, request.revision, now)?;
        let existing = FieldMap::parse(&version.field_map).map_err(invalid)?;
        if request
            .file_sha256
            .as_ref()
            .is_some_and(|sha| sha != &version.file_sha256)
        {
            return Err(BackendError::validation("error.templates.draftChanged"));
        }
        let pending = resolve_replacement_checks(
            replacement_checks(&version.field_map)?,
            &existing,
            &field_map,
            &request.replacement_resolutions,
            request.file_sha256.as_deref() == Some(version.file_sha256.as_str()),
        )?;
        let mut resolved_map = field_map.clone();
        resolved_map
            .fields
            .retain(|field| !pending.iter().any(|check| check.key == field.key));
        self.check_against_file(&resolved_map, &version, now)?;
        let mut stored = field_map.to_value();
        if version.field_map.get(REPLACEMENT_CHECKS).is_some() {
            stored[REPLACEMENT_CHECKS] = json!(pending);
        }
        self.commit_draft(
            &version,
            stored,
            Some(json!({
                "code": request.code, "title": request.title.trim(),
                "discipline": request.discipline, "category": category,
            })),
            None,
            now,
        )
    }

    /// Removes a template from every user's library. Rows and files are kept
    /// (archived, not destroyed), so generated documents stay traceable.
    pub fn archive(
        &self,
        request: &ArchiveTemplate,
        now: i64,
    ) -> Result<super::TemplateStatus, BackendError> {
        if !(1..=i32::MAX as u32).contains(&request.revision) {
            return Err(BackendError::invalid_params());
        }
        self.remote.rest(
            "POST",
            "rpc/archive_template",
            Some(json!({
                "p_template_id": uuid_ok(&request.template_id)?,
                "p_version_id": uuid_ok(&request.version_id)?,
                "p_revision": request.revision,
            })),
            now,
        )?;
        Ok(self.sync(now))
    }

    /// Publishes a valid draft for everyone, then refreshes the local cache.
    pub fn publish(
        &self,
        version_id: &str,
        revision: u32,
        now: i64,
    ) -> Result<super::TemplateStatus, BackendError> {
        let version = self.checked_draft(version_id, revision, now)?;
        let field_map = FieldMap::parse(&version.field_map).map_err(invalid)?;
        ensure_replacement_resolved(&version.field_map)?;
        // Last check before everyone gets the version.
        self.check_against_file(&field_map, &version, now)?;
        self.remote.rest(
            "POST",
            "rpc/publish_template_version",
            Some(json!({"p_version_id": version.id, "p_revision": revision})),
            now,
        )?;
        Ok(self.sync(now))
    }
}

#[cfg(test)]
mod tests;
