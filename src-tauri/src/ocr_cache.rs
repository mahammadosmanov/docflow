//! Durable per-page OCR identity cache. It is an optimization only: any index
//! problem, corrupt entry, or file outside the cached root falls back to a
//! fresh read, and failures are never stored. Entries are owner-scoped and keyed
//! by the file fingerprint (size, modified time, identity), so a changed file
//! is always read again. Mutating operations still pin and revalidate their own
//! hashes before Apply.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
};

use serde::{Deserialize, Serialize};

use crate::{
    cap_fs::{CapabilityRoot, DirectoryAccess, file_identity, sha256_stream},
    contracts::Plan,
    operations::process_scans::{OcrAdapter, OcrFailure, OcrRead},
    rfi_code::{RfiMatch, RfiMethod},
    scan_index::{FileFingerprint, ScanIndex, ScanIndexStats, ScanRun},
};

#[cfg(test)]
mod tests;

const OPERATION: &str = "ocr.page_cache";
pub(crate) const ENTRY_DISPLAY_LIMIT: u32 = 10_000;
const MAX_DUPLICATE_ENTRIES: usize = 256;
const MAX_DUPLICATE_HASH_BYTES: u64 = 32 * 1024 * 1024;

struct DuplicateFlight {
    result: Mutex<Option<Option<OcrRead>>>,
    ready: Condvar,
}

struct DuplicateLeader<'a> {
    flights: &'a Mutex<HashMap<(Mode, String), Arc<DuplicateFlight>>>,
    key: (Mode, String),
    flight: Arc<DuplicateFlight>,
    finished: bool,
}

impl DuplicateLeader<'_> {
    fn finish(&mut self, result: Option<OcrRead>) {
        self.flight.finish(result);
        self.finished = true;
        let mut flights = lock(self.flights);
        if flights
            .get(&self.key)
            .is_some_and(|active| Arc::ptr_eq(active, &self.flight))
        {
            flights.remove(&self.key);
        }
    }
}

impl Drop for DuplicateLeader<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.finish(None);
        }
    }
}

impl DuplicateFlight {
    fn new() -> Self {
        Self {
            result: Mutex::new(None),
            ready: Condvar::new(),
        }
    }

    fn finish(&self, result: Option<OcrRead>) {
        *lock(&self.result) = Some(result);
        self.ready.notify_all();
    }

    fn wait(&self) -> Option<OcrRead> {
        let mut result = lock(&self.result);
        while result.is_none() {
            result = self
                .ready
                .wait(result)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        result.as_ref().and_then(Clone::clone)
    }
}

pub(crate) fn stored_entries(index: &ScanIndex, owner: &str) -> Option<u32> {
    index.entry_count(owner, OPERATION, ENTRY_DISPLAY_LIMIT + 1)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Mode {
    Full,
    Cover,
    Identity,
}

/// The build fingerprints OCR, PDF, and dependency inputs independently of the release version.
fn profile(mode: Mode) -> String {
    let name = match mode {
        Mode::Full => "full",
        Mode::Cover => "cover",
        Mode::Identity => "identity",
    };
    format!("{name}-{}", env!("DOCFLOW_OCR_REVISION"))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedRead {
    code: String,
    discipline: String,
    number: String,
    method: String,
    confidence: f64,
    source: String,
}

fn method_name(method: RfiMethod) -> &'static str {
    match method {
        RfiMethod::Strict => "strict",
        RfiMethod::Repaired => "repaired",
        RfiMethod::OcrAlias => "ocr_alias",
        RfiMethod::Fuzzy => "fuzzy",
        RfiMethod::Miss => "miss",
    }
}

fn method_from(name: &str) -> Option<RfiMethod> {
    Some(match name {
        "strict" => RfiMethod::Strict,
        "repaired" => RfiMethod::Repaired,
        "ocr_alias" => RfiMethod::OcrAlias,
        "fuzzy" => RfiMethod::Fuzzy,
        "miss" => RfiMethod::Miss,
        _ => return None,
    })
}

impl CachedRead {
    fn from_read(read: &OcrRead) -> Self {
        Self {
            code: read.matched.code.clone(),
            discipline: read.matched.discipline.clone(),
            number: read.matched.number.clone(),
            method: method_name(read.matched.method).to_string(),
            confidence: read.matched.confidence,
            source: read.source.clone(),
        }
    }

    fn into_read(self) -> Option<OcrRead> {
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return None;
        }
        Some(OcrRead {
            matched: RfiMatch {
                code: self.code,
                discipline: self.discipline,
                number: self.number,
                method: method_from(&self.method)?,
                confidence: self.confidence,
            },
            source: self.source,
        })
    }
}

pub struct CachingOcr<'a, A: OcrAdapter> {
    inner: &'a A,
    index: &'a ScanIndex,
    owner_id: String,
    root: PathBuf,
    engine_revision: Option<String>,
    guarded_root: Option<CapabilityRoot>,
    runs: Mutex<HashMap<Mode, Option<Arc<ScanRun<'a>>>>>,
    duplicates: Mutex<HashMap<(Mode, String), OcrRead>>,
    duplicate_flights: Mutex<HashMap<(Mode, String), Arc<DuplicateFlight>>>,
    reused: AtomicU64,
    analyzed: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl<'a, A: OcrAdapter> CachingOcr<'a, A> {
    pub fn new(inner: &'a A, index: &'a ScanIndex, owner_id: &str, root: &Path) -> Self {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        Self {
            inner,
            index,
            owner_id: owner_id.to_string(),
            guarded_root: CapabilityRoot::open_with_access(&root, DirectoryAccess::ReadOnly).ok(),
            root,
            engine_revision: inner.cache_engine_revision(),
            runs: Mutex::new(HashMap::new()),
            duplicates: Mutex::new(HashMap::new()),
            duplicate_flights: Mutex::new(HashMap::new()),
            reused: AtomicU64::new(0),
            analyzed: AtomicU64::new(0),
        }
    }

    pub fn stats(&self) -> ScanIndexStats {
        ScanIndexStats {
            reused: self.reused.load(Ordering::Relaxed),
            analyzed: self.analyzed.load(Ordering::Relaxed),
            ..ScanIndexStats::default()
        }
    }

    pub(crate) fn attach_stats(&self, plan: &mut Plan) {
        let stats = self.stats();
        plan.meta.insert(
            "ocrCache".to_string(),
            serde_json::json!({"reused": stats.reused, "analyzed": stats.analyzed}),
        );
    }

    fn key(&self, path: &Path, page_index: usize) -> Option<PathBuf> {
        let relative = match path.strip_prefix(&self.root) {
            Ok(relative) => relative.to_path_buf(),
            Err(_) => std::fs::canonicalize(path)
                .ok()?
                .strip_prefix(&self.root)
                .ok()?
                .to_path_buf(),
        };
        Some(PathBuf::from(format!(
            "{}#p{page_index}",
            relative.to_string_lossy()
        )))
    }

    fn fingerprint(&self, path: &Path) -> Option<FileFingerprint> {
        FileFingerprint::read(path).ok()
    }

    fn duplicate_eligible(&self, path: &Path, page_index: usize) -> bool {
        page_index == 0
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    }

    fn stable_hash(
        &self,
        path: &Path,
        expected: &FileFingerprint,
    ) -> Option<(String, FileFingerprint)> {
        let guarded_path = self.guarded_path(path)?;
        let anchored = self
            .guarded_root
            .as_ref()?
            .authorize(&guarded_path)
            .ok()?
            .anchor()
            .ok()?;
        let file = anchored.open_read().ok()?;
        if file_identity(&file).ok()? != expected.identity {
            return None;
        }
        if file.metadata().ok()?.len() > MAX_DUPLICATE_HASH_BYTES {
            return None;
        }
        let hash = sha256_stream(&file).ok()?;
        let current = FileFingerprint::read(path).ok()?;
        (current == *expected).then_some((hash, current))
    }

    fn guarded_path(&self, path: &Path) -> Option<PathBuf> {
        if !path.is_absolute() {
            return None;
        }
        let canonical = fs::canonicalize(path).ok()?;
        if !canonical.starts_with(&self.root) {
            return None;
        }
        let mut component = PathBuf::new();
        for part in path.components() {
            component.push(part.as_os_str());
            if fs::symlink_metadata(&component)
                .ok()?
                .file_type()
                .is_symlink()
                && {
                    let resolved = fs::canonicalize(&component).ok()?;
                    resolved == self.root
                        || resolved.starts_with(&self.root)
                        || !self.root.starts_with(&resolved)
                }
            {
                return None;
            }
        }
        Some(canonical)
    }

    fn with_run<T>(&self, mode: Mode, action: impl FnOnce(&ScanRun<'a>) -> Option<T>) -> Option<T> {
        let engine = self.engine_revision.as_deref()?;
        let run = {
            let mut runs = lock(&self.runs);
            Arc::clone(
                runs.entry(mode)
                    .or_insert_with(|| {
                        self.index
                            .begin_run(
                                &self.owner_id,
                                OPERATION,
                                &format!("{}-{engine}", profile(mode)),
                                &self.root,
                                false,
                            )
                            .ok()
                            .map(|(run, _)| Arc::new(run))
                    })
                    .as_ref()?,
            )
        };
        action(&run)
    }

    fn cached_read(
        &self,
        mode: Mode,
        path: &Path,
        page_index: usize,
        read: impl FnOnce() -> Result<OcrRead, OcrFailure>,
    ) -> Result<OcrRead, OcrFailure> {
        let (Some(key), Some(fingerprint)) = (self.key(path, page_index), self.fingerprint(path))
        else {
            return read();
        };
        let hit = self.with_run(mode, |run| {
            run.lookup::<CachedRead>(&key, &fingerprint)
                .ok()
                .flatten()
                .and_then(CachedRead::into_read)
        });
        if let Some(hit) = hit {
            self.reused.fetch_add(1, Ordering::Relaxed);
            return Ok(hit);
        }

        let duplicate_hash = (self.engine_revision.is_some()
            && self.duplicate_eligible(path, page_index))
        .then(|| self.stable_hash(path, &fingerprint))
        .flatten();
        let flight = if let Some((hash, _)) = &duplicate_hash {
            let key = (mode, hash.clone());
            let duplicates = lock(&self.duplicates);
            if let Some(hit) = duplicates.get(&key).cloned() {
                drop(duplicates);
                self.reused.fetch_add(1, Ordering::Relaxed);
                return Ok(hit);
            }
            let mut flights = lock(&self.duplicate_flights);
            if let Some(active) = flights.get(&key) {
                let active = Arc::clone(active);
                drop(flights);
                drop(duplicates);
                if let Some(hit) = active.wait()
                    && self
                        .stable_hash(path, &fingerprint)
                        .is_some_and(|(current, _)| current == key.1)
                {
                    self.reused.fetch_add(1, Ordering::Relaxed);
                    return Ok(hit);
                }
                let fresh = read()?;
                self.analyzed.fetch_add(1, Ordering::Relaxed);
                return Ok(fresh);
            }
            if flights.len() < MAX_DUPLICATE_ENTRIES {
                let flight = Arc::new(DuplicateFlight::new());
                flights.insert(key.clone(), Arc::clone(&flight));
                Some(DuplicateLeader {
                    flights: &self.duplicate_flights,
                    key,
                    flight,
                    finished: false,
                })
            } else {
                None
            }
        } else {
            None
        };

        let fresh = read()?;
        self.analyzed.fetch_add(1, Ordering::Relaxed);

        if let Some((hash, _)) = duplicate_hash {
            let Some((post_hash, post_fingerprint)) = self.stable_hash(path, &fingerprint) else {
                return Ok(fresh);
            };
            if post_hash != hash {
                return Ok(fresh);
            }
            let duplicate_key = (mode, hash);
            let recorded = self.with_run(mode, |run| {
                run.record_success(&key, &post_fingerprint, &CachedRead::from_read(&fresh))
                    .ok()
            });
            if recorded.is_some() {
                let mut duplicates = lock(&self.duplicates);
                if duplicates.len() >= MAX_DUPLICATE_ENTRIES
                    && let Some(key) = duplicates.keys().next().cloned()
                {
                    duplicates.remove(&key);
                }
                duplicates.insert(duplicate_key, fresh.clone());
            }
            if let Some(mut flight) = flight {
                flight.finish(recorded.is_some().then(|| fresh.clone()));
            }
            return Ok(fresh);
        }

        let _ = self.with_run(mode, |run| {
            run.record_success(&key, &fingerprint, &CachedRead::from_read(&fresh))
                .ok()
        });
        Ok(fresh)
    }
}

impl<A: OcrAdapter> Drop for CachingOcr<'_, A> {
    /// Close the index runs so later previews are not treated as interrupted.
    fn drop(&mut self) {
        let stats = self.stats();
        for (_, run) in lock(&self.runs).drain() {
            if let Some(run) = run
                && let Ok(run) = Arc::try_unwrap(run)
            {
                let _ = run.complete(&stats);
            }
        }
    }
}

impl<A: OcrAdapter> OcrAdapter for CachingOcr<'_, A> {
    fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }

    fn read_page(&self, path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        self.cached_read(Mode::Full, path, page_index, || {
            self.inner.read_page(path, page_index)
        })
    }

    fn read_cover_page(&self, path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        self.cached_read(Mode::Cover, path, page_index, || {
            self.inner.read_cover_page(path, page_index)
        })
    }

    fn read_identity_page(&self, path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        self.cached_read(Mode::Identity, path, page_index, || {
            self.inner.read_identity_page(path, page_index)
        })
    }

    fn supports_page_scan(&self) -> bool {
        self.inner.supports_page_scan()
    }

    fn inspect_pdf(&self, path: &Path) -> Option<Result<crate::pdf::PdfInspection, String>> {
        self.inner.inspect_pdf(path)
    }

    fn supports_page_previews(&self) -> bool {
        self.inner.supports_page_previews()
    }

    fn supports_parallel_analysis(&self) -> bool {
        self.inner.supports_parallel_analysis()
    }

    fn supports_orientation(&self) -> bool {
        self.inner.supports_orientation()
    }

    fn detect_orientation(
        &self,
        path: &Path,
        page_index: usize,
    ) -> Result<crate::operations::pdf_orientation::OrientationDetection, String> {
        self.inner.detect_orientation(path, page_index)
    }

    fn diagnostics(&self) -> String {
        self.inner.diagnostics()
    }
}
