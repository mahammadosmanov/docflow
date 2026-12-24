use std::{
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use rayon::prelude::*;

use crate::errors::BackendError;

/// Discovery and hashing can hit OneDrive or a network share, so they stay narrow.
const MAX_ANALYSIS_WORKERS: usize = 4;
/// OCR is CPU-bound, so capable machines may use more workers (ADR 0063).
const MAX_OCR_WORKERS: usize = 8;
const BYTES_PER_OCR_WORKER: u64 = 2 * 1024 * 1024 * 1024;

static POOLS: LazyLock<Vec<Result<rayon::ThreadPool, String>>> =
    LazyLock::new(|| (1..=MAX_OCR_WORKERS).map(create_pool).collect());

static OCR_WORKER_LIMIT: LazyLock<usize> =
    LazyLock::new(|| ocr_worker_limit(physical_memory_bytes()));

fn create_pool(workers: usize) -> Result<rayon::ThreadPool, String> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .thread_name(move |index| format!("docflow-analysis-{workers}-{index}"))
        .build()
        .map_err(|error| format!("analysis worker pool could not start: {error}"))
}

/// One worker per 2 GiB, rounded because firmware reserves part of the installed memory.
/// Unknown or small memory keeps the established four-worker limit.
fn ocr_worker_limit(memory: Option<u64>) -> usize {
    memory
        .map(|bytes| bytes.saturating_add(BYTES_PER_OCR_WORKER / 2) / BYTES_PER_OCR_WORKER)
        .and_then(|workers| usize::try_from(workers).ok())
        .unwrap_or(MAX_ANALYSIS_WORKERS)
        .clamp(MAX_ANALYSIS_WORKERS, MAX_OCR_WORKERS)
}

#[cfg(target_os = "macos")]
fn physical_memory_bytes() -> Option<u64> {
    let mut bytes = 0_u64;
    let mut length = std::mem::size_of::<u64>();
    // SAFETY: the name is NUL-terminated, and the output pointer and length describe a live u64.
    let status = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &raw mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    (status == 0 && length == std::mem::size_of::<u64>()).then_some(bytes)
}

#[cfg(target_os = "windows")]
fn physical_memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>()).ok()?,
        ..Default::default()
    };
    // SAFETY: status is a live, writable MEMORYSTATUSEX with its required length set.
    (unsafe { GlobalMemoryStatusEx(&raw mut status) } != 0).then_some(status.ullTotalPhys)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn physical_memory_bytes() -> Option<u64> {
    None
}

fn bounded_workers(item_count: usize, limit: usize) -> usize {
    thread::available_parallelism()
        .map_or(1, usize::from)
        .saturating_sub(1)
        .clamp(1, limit)
        .min(item_count.max(1))
}

pub(crate) fn worker_count(item_count: usize) -> usize {
    bounded_workers(item_count, MAX_ANALYSIS_WORKERS)
}

fn analysis_pool(workers: usize) -> Result<&'static rayon::ThreadPool, String> {
    let index = workers.clamp(1, MAX_OCR_WORKERS).saturating_sub(1);
    POOLS[index].as_ref().map_err(Clone::clone)
}

pub(crate) fn bounded_map<T, R, F>(items: &[T], map: F) -> Result<(usize, Vec<R>), String>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Send + Sync,
{
    let workers = worker_count(items.len());
    let pool = analysis_pool(workers)?;
    Ok((
        workers,
        pool.install(|| items.par_iter().map(map).collect()),
    ))
}

const CANCELLED: &str = "analysis cancelled";

/// Ends a stream from its `completed` callback once the user has cancelled.
pub(crate) fn stop_when(cancelled: bool) -> Result<(), String> {
    if cancelled {
        Err(CANCELLED.to_string())
    } else {
        Ok(())
    }
}

/// Keeps a user cancellation distinct from a failed analysis.
pub(crate) fn stream_error(error: String) -> BackendError {
    if error == CANCELLED {
        BackendError::cancelled()
    } else {
        BackendError::request_failed(error)
    }
}

/// Streams results in completion order and returns them in input order.
/// An error from `completed` stops the run: items already in progress finish, no new item starts.
pub(crate) fn bounded_map_stream<T, R, F, C>(
    items: &[T],
    map: F,
    completed: C,
) -> Result<(usize, Vec<R>), String>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Send + Sync,
    C: FnMut(usize, &R) -> Result<(), String>,
{
    map_stream(items, worker_count(items.len()), map, completed)
}

/// [`bounded_map_stream`] with the wider worker limit for CPU-bound page OCR.
pub(crate) fn bounded_ocr_stream<T, R, F, C>(
    items: &[T],
    map: F,
    completed: C,
) -> Result<(usize, Vec<R>), String>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Send + Sync,
    C: FnMut(usize, &R) -> Result<(), String>,
{
    let workers = bounded_workers(items.len(), *OCR_WORKER_LIMIT);
    map_stream(items, workers, map, completed)
}

fn map_stream<T, R, F, C>(
    items: &[T],
    workers: usize,
    map: F,
    mut completed: C,
) -> Result<(usize, Vec<R>), String>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Send + Sync,
    C: FnMut(usize, &R) -> Result<(), String>,
{
    let pool = analysis_pool(workers)?;
    let (sender, receiver) = std::sync::mpsc::channel::<(usize, R)>();
    let mut ordered = std::iter::repeat_with(|| None)
        .take(items.len())
        .collect::<Vec<_>>();
    let stopped = AtomicBool::new(false);
    let stop = &stopped;
    thread::scope(|scope| -> Result<(), String> {
        let worker = scope.spawn(move || {
            pool.install(|| {
                items.par_iter().enumerate().for_each(|(index, item)| {
                    if !stop.load(Ordering::Relaxed) {
                        let _ = sender.send((index, map(item)));
                    }
                });
            });
        });
        for (index, result) in receiver {
            if let Err(error) = completed(index, &result) {
                stop.store(true, Ordering::Relaxed);
                return Err(error);
            }
            ordered[index] = Some(result);
        }
        worker
            .join()
            .map_err(|_| "analysis worker pool panicked".to_string())?;
        Ok(())
    })?;
    let results = ordered
        .into_iter()
        .map(|result| result.ok_or_else(|| "analysis worker did not return a result".to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((workers, results))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_stopped_stream_does_not_start_the_remaining_items() {
        let items = (0..400).collect::<Vec<_>>();
        let started = AtomicUsize::new(0);
        let result = bounded_map_stream(
            &items,
            |_| {
                started.fetch_add(1, Ordering::SeqCst);
                thread::sleep(std::time::Duration::from_millis(2));
            },
            |_, _| Err("stopped".to_string()),
        );
        assert_eq!(result.unwrap_err(), "stopped");
        assert!(
            started.load(Ordering::SeqCst) < items.len() / 2,
            "{} of {} items started after the stop",
            started.load(Ordering::SeqCst),
            items.len()
        );
    }

    #[test]
    fn an_uninterrupted_stream_keeps_every_result_in_order() {
        let items = (0..100).collect::<Vec<_>>();
        let (_, results) = bounded_map_stream(&items, |item| item * 2, |_, _| Ok(())).unwrap();
        assert_eq!(
            results,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
    }

    #[test]
    fn ocr_workers_scale_with_memory_and_keep_the_old_floor() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(ocr_worker_limit(None), 4);
        assert_eq!(ocr_worker_limit(Some(4 * GIB)), 4);
        assert_eq!(ocr_worker_limit(Some(12 * GIB)), 6);
        assert_eq!(ocr_worker_limit(Some(16 * GIB - GIB / 4)), 8);
        assert_eq!(ocr_worker_limit(Some(64 * GIB)), 8);
    }
}
