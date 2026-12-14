use super::*;
use crate::cap_fs::{CapabilityRoot, EntryKind, sha256_stream};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
};

const MAX_ENTRIES: usize = 10_000;
const MAX_FILES: usize = 1_000;
const MAX_DEPTH: usize = 12;
const MAX_FILE: u64 = 32 << 20;
const MAX_BYTES: u64 = 256 << 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    selection_id: String,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Stage {
    Original,
    Signed,
    Mail,
    Supporting,
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Evidence {
    path: String,
    stage: Stage,
    duplicate_group: Option<usize>,
    checked: bool,
    #[serde(skip)]
    digest: Option<String>,
}

#[derive(Serialize, Default)]
struct Row {
    code: String,
    files: Vec<Evidence>,
    conflict: bool,
    incomplete: bool,
}

#[derive(Serialize)]
struct Dashboard {
    rows: Vec<Row>,
    partial: bool,
    visited: usize,
}

impl NativeBackend {
    pub(super) fn dashboard(&self, params: Value) -> Result<Value, BackendError> {
        let caller = self.caller_identity()?;
        let Request { selection_id } = decode(params)?;
        if selection_id.len() != 36 {
            return Err(BackendError::invalid_params());
        }
        let root = self.selections.dashboard_root(&selection_id, &caller)?;
        let result = discover(&root);
        self.selections
            .dashboard_root(&selection_id, &self.caller_identity()?)?;
        encode(result)
    }
}

fn exact(value: &str) -> bool {
    crate::rfi_code::full_code_regex()
        .captures(value)
        .is_some_and(|m| m[2].len() == 4)
}

fn digest(root: &CapabilityRoot, path: &Path, remaining: &mut u64) -> io::Result<String> {
    let mut file = root.authorize(path)?.anchor()?.open_read()?;
    let before = file.metadata()?;
    let size = before.len();
    if !before.is_file() || size == 0 || size > MAX_FILE || size > *remaining {
        return Err(io::Error::other("unavailable or over budget"));
    }
    *remaining -= size;
    let mut stream = (&mut file).take(size);
    let hash = sha256_stream(&mut stream)?;
    if stream.limit() != 0
        || file.metadata()?.len() != size
        || before.modified()? != file.metadata()?.modified()?
    {
        return Err(io::Error::other("file changed"));
    }
    Ok(hash)
}

fn classify(stem: &str, extension: &str, parent: &str) -> Stage {
    if matches!(extension, "eml" | "msg") {
        return Stage::Mail;
    }
    let marker = stem
        .split_once([' ', '_'])
        .filter(|(head, _)| exact(head))
        .map_or(stem, |(_, label)| label);
    let label = if exact(stem) { parent } else { marker };
    match label.to_ascii_lowercase().as_str() {
        "signed" | "signed by worley" if extension == "pdf" => Stage::Signed,
        "original" | "originals" => Stage::Original,
        "sketch" | "supporting" | "copy" | "attachment" => Stage::Supporting,
        _ if exact(stem) && matches!(extension, "doc" | "docx") => Stage::Original,
        _ => Stage::Unknown,
    }
}

fn has_rfi_identity_hint(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    if upper.contains("RFI") {
        return true;
    }
    ["CIV", "ELE", "MEC", "PRC"].iter().any(|discipline| {
        upper.match_indices(discipline).any(|(start, _)| {
            let before = upper[..start].chars().next_back();
            let after = start + discipline.len();
            let separator = upper.as_bytes().get(after).copied();
            let suffix = upper.as_bytes().get(after + 1).copied();
            !before.is_some_and(|char| char.is_ascii_alphabetic())
                && matches!(separator, Some(b'-' | b'_' | b' '))
                && suffix.is_some_and(|byte| byte.is_ascii_digit())
        })
    })
}

fn discover(root: &CapabilityRoot) -> Dashboard {
    let mut rows = BTreeMap::<String, Row>::new();
    let mut remaining = MAX_BYTES;
    let mut partial = false;
    let mut visited = 0;
    let mut count = 0;
    let root_path = root.canonical().to_owned();
    let root_code = root_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| exact(name))
        .map(str::to_owned);
    let mut pending = vec![(root_path, root_code.clone(), 0)];
    if let Some(code) = root_code {
        rows.entry(code).or_default();
    }
    'walk: while let Some((dir, inherited, depth)) = pending.pop() {
        let Ok(mut entries) = root
            .authorize_directory(&dir)
            .and_then(|d| d.bounded_entries(MAX_ENTRIES - visited + 1))
        else {
            partial = true;
            continue;
        };
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, kind) in entries {
            if visited == MAX_ENTRIES || count == MAX_FILES {
                partial = true;
                break 'walk;
            }
            visited += 1;
            let Some(name) = name.to_str() else {
                partial = true;
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = dir.join(name);
            let relative = path.strip_prefix(root.canonical()).expect("joined child");
            if relative.as_os_str().len() > 512 || name.chars().any(char::is_control) {
                partial = true;
                continue;
            }
            match kind {
                EntryKind::Directory => {
                    if depth >= MAX_DEPTH {
                        partial = true;
                        continue;
                    }
                    let mut code = inherited.clone();
                    if exact(name) {
                        if let Some(other) = &code
                            && other != name
                        {
                            rows.get_mut(other)
                                .expect("inherited code row exists")
                                .conflict = true;
                            partial = true;
                            continue;
                        }
                        code = Some(name.to_owned());
                        rows.entry(name.to_owned()).or_default();
                    }
                    pending.push((path, code, depth + 1));
                    continue;
                }
                EntryKind::Other => {
                    partial = true;
                    continue;
                }
                EntryKind::File => {}
            }
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            let ext = ext.to_ascii_lowercase();
            if !matches!(
                ext.as_str(),
                "doc" | "docx" | "pdf" | "eml" | "msg" | "xls" | "xlsx" | "jpg" | "jpeg" | "png"
            ) {
                continue;
            }
            let head = stem.split([' ', '_']).next().unwrap_or_default();
            let explicit = exact(head).then_some(head);
            if let (Some(inherited), Some(explicit)) = (inherited.as_deref(), explicit)
                && inherited != explicit
            {
                rows.get_mut(inherited)
                    .expect("inherited code row exists")
                    .conflict = true;
                partial = true;
                continue;
            }
            if explicit.is_none() && has_rfi_identity_hint(stem) {
                partial = true;
                continue;
            }
            let Some(code) = inherited.as_deref().or(explicit) else {
                continue;
            };
            let row = rows.entry(code.to_owned()).or_default();
            let stage = classify(
                stem,
                &ext,
                dir.file_name().and_then(|s| s.to_str()).unwrap_or_default(),
            );
            let digest = digest(root, &path, &mut remaining).ok();
            partial |= digest.is_none();
            row.files.push(Evidence {
                path: relative.to_string_lossy().into_owned(),
                stage,
                duplicate_group: None,
                checked: digest.is_some(),
                digest,
            });
            count += 1;
        }
    }
    let mut hashes = BTreeMap::<String, usize>::new();
    for file in rows.values().flat_map(|row| &row.files) {
        if let Some(hash) = &file.digest {
            *hashes.entry(hash.clone()).or_default() += 1;
        }
    }
    let groups: BTreeMap<_, _> = hashes
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .enumerate()
        .map(|(i, (hash, _))| (hash, i + 1))
        .collect();
    let rows = rows
        .into_iter()
        .map(|(code, mut row)| {
            row.code = code;
            row.files.sort_by(|a, b| a.path.cmp(&b.path));
            for file in &mut row.files {
                file.duplicate_group = file
                    .digest
                    .as_ref()
                    .and_then(|hash| groups.get(hash))
                    .copied();
            }
            for stage in [
                Stage::Original,
                Stage::Signed,
                Stage::Mail,
                Stage::Supporting,
            ] {
                let matches: Vec<_> = row.files.iter().filter(|f| f.stage == stage).collect();
                if matches.is_empty() {
                    row.incomplete = true;
                    continue;
                }
                let distinct_checked_hashes: BTreeSet<_> = matches
                    .iter()
                    .filter_map(|file| file.digest.as_deref())
                    .collect();
                if matches!(stage, Stage::Original | Stage::Signed)
                    && distinct_checked_hashes.len() > 1
                {
                    row.conflict = true;
                }
            }
            row.incomplete |= row.conflict
                || row
                    .files
                    .iter()
                    .any(|f| !f.checked || f.stage == Stage::Unknown);
            row
        })
        .collect();
    Dashboard {
        rows,
        partial,
        visited,
    }
}
