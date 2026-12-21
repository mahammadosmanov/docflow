use std::{
    fs,
    path::Path,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

#[cfg(unix)]
use std::os::unix::fs::symlink;

use super::*;
use crate::rfi_code::find;

struct CountingOcr {
    full: AtomicUsize,
    identity: AtomicUsize,
    fail: bool,
}

impl CountingOcr {
    fn new(fail: bool) -> Self {
        Self {
            full: AtomicUsize::new(0),
            identity: AtomicUsize::new(0),
            fail,
        }
    }
}

impl OcrAdapter for CountingOcr {
    fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
        self.read_page(path, 0)
    }

    fn read_page(&self, _path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        self.full.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err(OcrFailure::Document("unreadable".to_string()));
        }
        Ok(OcrRead {
            matched: find(&format!("AZE-SUN-INT-QMS-RFI-CIV-{:04}", page_index + 1)),
            source: "ocr:full".to_string(),
        })
    }

    fn read_identity_page(&self, _path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
        self.identity.fetch_add(1, Ordering::SeqCst);
        Ok(OcrRead {
            matched: find(&format!("AZE-SUN-INT-QMS-RFI-MEC-{:04}", page_index + 1)),
            source: "ocr:fast-cover:confirmed:150dpi".to_string(),
        })
    }

    fn diagnostics(&self) -> String {
        "counting".to_string()
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    index: ScanIndex,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scans");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a.pdf"), b"one").unwrap();
    let index = ScanIndex::new(dir.path().join("index.sqlite3")).unwrap();
    Fixture {
        _dir: dir,
        root,
        index,
    }
}

#[test]
fn unchanged_files_are_answered_from_the_cache_with_identical_reads() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    let path = f.root.join("a.pdf");
    let first = cache.read_identity_page(&path, 2).unwrap();
    let second = cache.read_identity_page(&path, 2).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.matched.code, "AZE-SUN-INT-QMS-RFI-MEC-0003");
    assert_eq!(inner.identity.load(Ordering::SeqCst), 1);
    assert_eq!(cache.stats().reused, 1);
    assert_eq!(cache.stats().analyzed, 1);
    drop(cache);

    // A new cache object (a later preview) reuses the durable entry.
    let later = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    assert_eq!(later.read_identity_page(&path, 2).unwrap(), first);
    assert_eq!(inner.identity.load(Ordering::SeqCst), 1);
}

#[test]
fn a_changed_file_is_read_again() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let path = f.root.join("a.pdf");
    CachingOcr::new(&inner, &f.index, "owner", &f.root)
        .read_identity_page(&path, 0)
        .unwrap();
    fs::write(&path, b"longer content now").unwrap();
    CachingOcr::new(&inner, &f.index, "owner", &f.root)
        .read_identity_page(&path, 0)
        .unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn a_changed_file_is_read_again_within_one_run() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let path = f.root.join("a.pdf");
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    cache.read_identity_page(&path, 0).unwrap();
    fs::write(&path, b"changed content").unwrap();
    cache.read_identity_page(&path, 0).unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn identical_pdf_first_pages_reuse_only_within_matching_run_context() {
    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);

    let first = cache.read_identity_page(&f.root.join("a.pdf"), 0).unwrap();
    let duplicate = cache.read_identity_page(&second, 0).unwrap();
    assert_eq!(duplicate, first);
    assert_eq!(inner.identity.load(Ordering::SeqCst), 1);

    cache.read_identity_page(&f.root.join("a.pdf"), 1).unwrap();
    cache.read_identity_page(&second, 1).unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 3);
}

#[test]
fn concurrent_identical_pdf_first_pages_share_one_ocr_read() {
    struct SlowOcr(AtomicUsize);
    impl OcrAdapter for SlowOcr {
        fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
            self.read_page(path, 0)
        }
        fn read_page(&self, _path: &Path, page_index: usize) -> Result<OcrRead, OcrFailure> {
            self.0.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(40));
            Ok(OcrRead {
                matched: find(&format!("AZE-SUN-INT-QMS-RFI-MEC-{:04}", page_index + 1)),
                source: "ocr:slow".into(),
            })
        }
        fn diagnostics(&self) -> String {
            "slow".into()
        }
    }
    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let inner = SlowOcr(AtomicUsize::new(0));
    let cache = Arc::new(CachingOcr::new(&inner, &f.index, "owner", &f.root));
    let start = Arc::new(Barrier::new(3));
    let paths = [f.root.join("a.pdf"), second];
    thread::scope(|scope| {
        let threads: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let cache = Arc::clone(&cache);
                let start = Arc::clone(&start);
                scope.spawn(move || {
                    start.wait();
                    cache.read_identity_page(&path, 0).unwrap()
                })
            })
            .collect();
        start.wait();
        let reads: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        assert_eq!(reads[0], reads[1]);
    });
    assert_eq!(inner.0.load(Ordering::SeqCst), 1);
}

#[test]
fn failed_duplicate_flight_wakes_waiter_without_caching_failure() {
    struct FailFirst(AtomicUsize);
    impl OcrAdapter for FailFirst {
        fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
            self.read_page(path, 0)
        }
        fn read_page(&self, _path: &Path, _page_index: usize) -> Result<OcrRead, OcrFailure> {
            if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                thread::sleep(Duration::from_millis(40));
                return Err(OcrFailure::Document("first attempt failed".into()));
            }
            Ok(OcrRead {
                matched: find("AZE-SUN-INT-QMS-RFI-MEC-0001"),
                source: "ocr:retry".into(),
            })
        }
        fn diagnostics(&self) -> String {
            "fail first".into()
        }
    }
    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let inner = FailFirst(AtomicUsize::new(0));
    let cache = Arc::new(CachingOcr::new(&inner, &f.index, "owner", &f.root));
    let start = Arc::new(Barrier::new(3));
    let paths = [f.root.join("a.pdf"), second];
    thread::scope(|scope| {
        let threads: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let cache = Arc::clone(&cache);
                let start = Arc::clone(&start);
                scope.spawn(move || {
                    start.wait();
                    cache.read_identity_page(&path, 0)
                })
            })
            .collect();
        start.wait();
        let results: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|result| result.is_err()).count(), 1);
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    });
    assert_eq!(inner.0.load(Ordering::SeqCst), 2);
}

#[test]
fn follower_rechecks_file_hash_after_waiting_for_duplicate() {
    use std::sync::mpsc;

    struct BlockOcr {
        entered: mpsc::Sender<()>,
        release: std::sync::Mutex<mpsc::Receiver<()>>,
        calls: AtomicUsize,
    }
    impl OcrAdapter for BlockOcr {
        fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
            self.read_page(path, 0)
        }
        fn read_page(&self, _path: &Path, _page_index: usize) -> Result<OcrRead, OcrFailure> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            if call == 0 {
                self.entered.send(()).unwrap();
                lock(&self.release).recv().unwrap();
            }
            Ok(OcrRead {
                matched: find("AZE-SUN-INT-QMS-RFI-MEC-0001"),
                source: format!("ocr:{call}"),
            })
        }
        fn diagnostics(&self) -> String {
            "block".into()
        }
    }

    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let inner = BlockOcr {
        entered: entered_tx,
        release: std::sync::Mutex::new(release_rx),
        calls: AtomicUsize::new(0),
    };
    let cache = Arc::new(CachingOcr::new(&inner, &f.index, "owner", &f.root));
    thread::scope(|scope| {
        let leader_cache = Arc::clone(&cache);
        let leader_path = f.root.join("a.pdf");
        let leader = scope.spawn(move || leader_cache.read_identity_page(&leader_path, 0).unwrap());
        entered_rx.recv().unwrap();
        let follower_cache = Arc::clone(&cache);
        let follower_path = second.clone();
        let follower = scope.spawn(move || {
            follower_cache
                .read_identity_page(&follower_path, 0)
                .unwrap()
        });
        thread::sleep(Duration::from_millis(40));
        fs::write(&second, b"changed while waiting").unwrap();
        release_tx.send(()).unwrap();
        let _ = leader.join().unwrap();
        let follower_read = follower.join().unwrap();
        assert_eq!(follower_read.source, "ocr:1");
    });
    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn duplicate_leader_unwind_wakes_follower_and_allows_retry() {
    use std::sync::mpsc;

    struct PanicOnce {
        entered: mpsc::Sender<()>,
        release: std::sync::Mutex<mpsc::Receiver<()>>,
        calls: AtomicUsize,
    }
    impl OcrAdapter for PanicOnce {
        fn read(&self, path: &Path) -> Result<OcrRead, OcrFailure> {
            self.read_page(path, 0)
        }
        fn read_page(&self, _path: &Path, _page_index: usize) -> Result<OcrRead, OcrFailure> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.entered.send(()).unwrap();
                lock(&self.release).recv().unwrap();
                panic!("leader panic");
            }
            Ok(OcrRead {
                matched: find("AZE-SUN-INT-QMS-RFI-MEC-0001"),
                source: "ocr:retry".into(),
            })
        }
        fn diagnostics(&self) -> String {
            "panic once".into()
        }
    }

    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let inner = PanicOnce {
        entered: entered_tx,
        release: std::sync::Mutex::new(release_rx),
        calls: AtomicUsize::new(0),
    };
    let cache = Arc::new(CachingOcr::new(&inner, &f.index, "owner", &f.root));
    thread::scope(|scope| {
        let leader_cache = Arc::clone(&cache);
        let leader_path = f.root.join("a.pdf");
        let leader = scope.spawn(move || {
            std::panic::catch_unwind(|| leader_cache.read_identity_page(&leader_path, 0))
        });
        entered_rx.recv().unwrap();
        let follower_cache = Arc::clone(&cache);
        let follower_path = second;
        let follower = scope.spawn(move || {
            follower_cache
                .read_identity_page(&follower_path, 0)
                .unwrap()
        });
        thread::sleep(Duration::from_millis(40));
        release_tx.send(()).unwrap();
        assert!(leader.join().unwrap().is_err());
        assert_eq!(follower.join().unwrap().source, "ocr:retry");
    });
    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
}

#[test]
#[ignore = "synthetic timing benchmark; run directly with --ignored --nocapture"]
fn benchmark_identical_pdf_first_page_coalescing() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let cache = Arc::new(CachingOcr::new(&inner, &f.index, "owner", &f.root));
    let start = Arc::new(Barrier::new(33));
    let paths: Vec<_> = (0..32)
        .map(|index| {
            let path = f.root.join(format!("duplicate-{index}.pdf"));
            fs::write(&path, b"synthetic-identical-pdf-payload-v1").unwrap();
            path
        })
        .collect();
    let began = std::time::Instant::now();
    thread::scope(|scope| {
        let threads: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let cache = Arc::clone(&cache);
                let start = Arc::clone(&start);
                scope.spawn(move || {
                    start.wait();
                    cache.read_identity_page(&path, 0).unwrap()
                })
            })
            .collect();
        start.wait();
        for thread in threads {
            thread.join().unwrap();
        }
    });
    eprintln!(
        "32 identical PDFs: {:?}, OCR calls: {}",
        began.elapsed(),
        inner.identity.load(Ordering::SeqCst)
    );
    assert_eq!(inner.identity.load(Ordering::SeqCst), 1);
}

#[test]
fn duplicate_hash_cache_is_bounded_per_wrapper() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);

    for index in 0..=MAX_DUPLICATE_ENTRIES {
        let path = f.root.join(format!("{index}.pdf"));
        fs::write(&path, index.to_string()).unwrap();
        cache.read_identity_page(&path, 0).unwrap();
    }

    assert_eq!(lock(&cache.duplicates).len(), MAX_DUPLICATE_ENTRIES);
}

#[test]
fn duplicate_hash_cache_does_not_cross_wrappers() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let path = f.root.join("a.pdf");
    let first = CachingOcr::new(&inner, &f.index, "owner", &f.root)
        .read_identity_page(&path, 0)
        .unwrap();
    let other = f.root.join("other.pdf");
    fs::copy(&path, &other).unwrap();
    let second = CachingOcr::new(&inner, &f.index, "owner", &f.root)
        .read_identity_page(&other, 0)
        .unwrap();

    assert_eq!(first, second);
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn changed_duplicate_source_is_not_reused() {
    let f = fixture();
    let second = f.root.join("b.pdf");
    fs::write(&second, b"one").unwrap();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    let first = cache.read_identity_page(&f.root.join("a.pdf"), 0).unwrap();

    fs::write(f.root.join("a.pdf"), b"changed").unwrap();
    let changed = cache.read_identity_page(&f.root.join("a.pdf"), 0).unwrap();
    let duplicate = cache.read_identity_page(&second, 0).unwrap();

    assert_eq!(first, changed);
    assert_eq!(changed, duplicate);
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn oversized_pdf_is_not_hashed_for_duplicate_reuse() {
    let f = fixture();
    let second = f.root.join("b.pdf");
    let size = MAX_DUPLICATE_HASH_BYTES + 1;
    fs::OpenOptions::new()
        .write(true)
        .open(f.root.join("a.pdf"))
        .unwrap()
        .set_len(size)
        .unwrap();
    fs::File::create(&second).unwrap().set_len(size).unwrap();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);

    cache.read_identity_page(&f.root.join("a.pdf"), 0).unwrap();
    cache.read_identity_page(&second, 0).unwrap();

    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[cfg(unix)]
#[test]
fn symlink_components_bypass_duplicate_hash_cache() {
    let f = fixture();
    let canonical_root = fs::canonicalize(&f.root).unwrap();
    let linked = canonical_root.join("linked");
    let linked_again = canonical_root.join("linked-again");
    symlink(&f.root, &linked).unwrap();
    symlink(&f.root, &linked_again).unwrap();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "owner", &canonical_root);

    cache.read_identity_page(&linked.join("a.pdf"), 0).unwrap();
    cache
        .read_identity_page(&linked_again.join("a.pdf"), 0)
        .unwrap();

    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn modes_pages_and_owners_never_share_entries() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let path = f.root.join("a.pdf");
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    let identity = cache.read_identity_page(&path, 0).unwrap();
    let full = cache.read_page(&path, 0).unwrap();
    assert_ne!(identity.source, full.source);
    cache.read_identity_page(&path, 1).unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
    assert_eq!(inner.full.load(Ordering::SeqCst), 1);

    CachingOcr::new(&inner, &f.index, "someone-else", &f.root)
        .read_identity_page(&path, 0)
        .unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 3);
}

#[test]
fn failures_are_never_cached() {
    let f = fixture();
    let inner = CountingOcr::new(true);
    let path = f.root.join("a.pdf");
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    assert!(cache.read_page(&path, 0).is_err());
    assert!(cache.read_page(&path, 0).is_err());
    assert_eq!(inner.full.load(Ordering::SeqCst), 2);
}

#[test]
fn files_outside_the_root_bypass_the_cache() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let outside = f._dir.path().join("elsewhere.pdf");
    fs::write(&outside, b"x").unwrap();
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    cache.read_identity_page(&outside, 0).unwrap();
    cache.read_identity_page(&outside, 0).unwrap();
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn a_corrupt_entry_falls_back_to_a_fresh_read() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let path = f.root.join("a.pdf");
    let cache = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    cache.read_identity_page(&path, 0).unwrap();
    // Same key and engine profile, wrong shape.
    let fingerprint = FileFingerprint::read(&path).unwrap();
    cache
        .with_run(Mode::Identity, |run| {
            run.record_success(Path::new("a.pdf#p0"), &fingerprint, &"garbage")
                .ok()
        })
        .unwrap();
    drop(cache);
    let again = CachingOcr::new(&inner, &f.index, "owner", &f.root);
    assert!(again.read_identity_page(&path, 0).is_ok());
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn an_unreadable_index_never_blocks_reading() {
    let f = fixture();
    let inner = CountingOcr::new(false);
    let cache = CachingOcr::new(&inner, &f.index, "", &f.root); // invalid owner key
    assert!(cache.read_identity_page(&f.root.join("a.pdf"), 0).is_ok());
    assert!(cache.read_identity_page(&f.root.join("a.pdf"), 0).is_ok());
    assert_eq!(inner.identity.load(Ordering::SeqCst), 2);
}

#[test]
fn page_cache_profiles_use_analysis_revision_instead_of_release_version() {
    let profiles = [
        profile(Mode::Full),
        profile(Mode::Cover),
        profile(Mode::Identity),
    ];
    let suffix = profiles[0].strip_prefix("full-").unwrap();
    assert_eq!(suffix.len(), 16);
    assert!(suffix.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(profiles[1], format!("cover-{suffix}"));
    assert_eq!(profiles[2], format!("identity-{suffix}"));
}
