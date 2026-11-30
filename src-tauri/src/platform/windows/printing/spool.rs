//! Windows printing helpers split out of printing.rs.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct SpoolJob {
    pub(super) id: u32,
    pub(super) document: String,
}

pub(super) fn job_ids(printer: &str) -> Result<HashSet<u32>, PrintFailure> {
    Ok(jobs(printer)?.into_iter().map(|job| job.id).collect())
}

pub(super) fn jobs(printer: &str) -> Result<Vec<SpoolJob>, PrintFailure> {
    let handle = PrinterHandle::open(printer)?;
    let mut needed = 0;
    let mut returned = 0;
    // SAFETY: a null buffer with size zero only asks EnumJobsW for the required size; handle is an open printer handle.
    unsafe {
        EnumJobsW(
            handle.0,
            0,
            u32::MAX,
            1,
            null_mut(),
            0,
            &mut needed,
            &mut returned,
        );
    }
    if needed == 0 {
        return Ok(Vec::new());
    }
    let mut buffer = AlignedBuffer::new(needed as usize);
    // SAFETY: buffer holds needed bytes, the size reported by the query above, and the count outputs are live locals.
    if unsafe {
        EnumJobsW(
            handle.0,
            0,
            u32::MAX,
            1,
            buffer.as_mut_bytes(),
            needed,
            &mut needed,
            &mut returned,
        )
    } == 0
    {
        return Err(PrintFailure::failed(
            "Windows print queue could not be enumerated",
        ));
    }
    // SAFETY: EnumJobsW succeeded and wrote returned JOB_INFO_1W records into buffer, which lives for this scope.
    let entries =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr::<JOB_INFO_1W>(), returned as usize) };
    Ok(entries
        .iter()
        .map(|entry| SpoolJob {
            id: entry.JobId,
            // SAFETY: pDocument points into the buffer that the call above filled; wide_ptr_to_string accepts null.
            document: unsafe { wide_ptr_to_string(entry.pDocument) }.unwrap_or_default(),
        })
        .collect())
}

/// Fast queue mode stops once the spooler holds an identified job: EndDoc
/// succeeded or the native application's job was found in the queue. Wait mode
/// observes the job until the spooler releases it.
pub(super) fn observe_submitted_job(
    job: &PrintJob,
    job_id: u32,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), PrintFailure> {
    if job.waits_for_completion() {
        wait_for_job(&job.printer, job_id, deadline, cancelled)
    } else {
        Ok(())
    }
}

pub(super) fn wait_for_job(
    printer: &str,
    job_id: u32,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), PrintFailure> {
    let observation_started = Instant::now();
    let handle = loop {
        match PrinterHandle::open(printer) {
            Ok(handle) => break handle,
            Err(_) if cancelled() => {
                return Err(windows_post_submission_cancellation(false));
            }
            Err(_) if Instant::now() >= deadline => {
                return Err(PrintFailure::uncertain(
                    "Windows spool job did not finish before its timeout",
                ));
            }
            Err(_) if observation_started.elapsed() < OBSERVATION_ERROR_GRACE => {
                thread::sleep(POLL_INTERVAL);
            }
            Err(_) => {
                return Err(windows_post_submission_observation_error(
                    WindowsPostSubmissionObservation::PrinterOpen,
                ));
            }
        }
    };
    let mut read_error_since = None;
    loop {
        if cancelled() {
            // SAFETY: handle is an open printer handle, and job_id is a job observed in this queue.
            let cancel_requested =
                unsafe { SetJobW(handle.0, job_id, 0, null(), JOB_CONTROL_CANCEL) } != 0;
            return Err(windows_post_submission_cancellation(cancel_requested));
        }
        if Instant::now() >= deadline {
            // SAFETY: handle is an open printer handle, and job_id is a job observed in this queue.
            let _ = unsafe { SetJobW(handle.0, job_id, 0, null(), JOB_CONTROL_CANCEL) };
            return Err(PrintFailure::uncertain(
                "Windows spool job did not finish before its timeout",
            ));
        }
        match job_status(handle.0, job_id) {
            // EndDoc succeeded before this observer starts. Windows printer
            // drivers normally remove a completed job immediately unless the
            // queue is configured to retain it. Absence without an observed
            // error is therefore the normal terminal "released by spooler"
            // state, not a reason to retry or stop subsequent jobs.
            Ok(status) => match classify_windows_submitted_job_observation(status) {
                WindowsSubmittedJobStatus::Complete => return Ok(()),
                WindowsSubmittedJobStatus::Uncertain => {
                    return Err(windows_post_submission_observation_error(
                        WindowsPostSubmissionObservation::StatusFault,
                    ));
                }
                WindowsSubmittedJobStatus::Pending => {
                    read_error_since = None;
                    thread::sleep(POLL_INTERVAL);
                }
            },
            Err(error) => {
                let first_error = read_error_since.get_or_insert_with(Instant::now);
                if first_error.elapsed() >= OBSERVATION_ERROR_GRACE {
                    return Err(error);
                }
                thread::sleep(POLL_INTERVAL);
            }
        }
    }
}

pub(super) fn job_status(handle: PRINTER_HANDLE, job_id: u32) -> Result<Option<u32>, PrintFailure> {
    for _ in 0..3 {
        let mut needed = 0;
        // SAFETY: a null buffer with length zero only asks GetJobW for the required length; handle is an open printer handle.
        unsafe {
            GetJobW(handle, job_id, 1, null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            // SAFETY: GetJobW just failed on this thread, so GetLastError returns its error code.
            return match classify_windows_job_query_error(unsafe { GetLastError() }) {
                WindowsJobQueryError::Released => Ok(None),
                WindowsJobQueryError::RetryWithLargerBuffer | WindowsJobQueryError::Uncertain => {
                    Err(windows_post_submission_observation_error(
                        WindowsPostSubmissionObservation::JobRead,
                    ))
                }
            };
        }
        let mut buffer = AlignedBuffer::new(needed as usize);
        // SAFETY: buffer holds needed bytes, the size from the query above, and the output counter is a live local.
        if unsafe {
            GetJobW(
                handle,
                job_id,
                1,
                buffer.as_mut_bytes(),
                needed,
                &mut needed,
            )
        } != 0
        {
            // SAFETY: GetJobW succeeded and wrote a JOB_INFO_1W at the start of buffer, which is at least that large.
            return Ok(Some(unsafe { (*buffer.as_ptr::<JOB_INFO_1W>()).Status }));
        }
        // SAFETY: the buffered GetJobW call just failed on this thread, so GetLastError returns its error code.
        match classify_windows_job_query_error(unsafe { GetLastError() }) {
            // EPSON and other fast-purging drivers can release the record
            // between the sizing call and the buffered GetJob call.
            WindowsJobQueryError::Released => return Ok(None),
            WindowsJobQueryError::RetryWithLargerBuffer => continue,
            WindowsJobQueryError::Uncertain => {
                return Err(windows_post_submission_observation_error(
                    WindowsPostSubmissionObservation::JobRead,
                ));
            }
        }
    }
    Err(windows_post_submission_observation_error(
        WindowsPostSubmissionObservation::JobRead,
    ))
}

pub(super) struct AlignedBuffer(Vec<usize>);

impl AlignedBuffer {
    pub(super) fn new(bytes: usize) -> Self {
        Self(vec![0; bytes.div_ceil(size_of::<usize>())])
    }

    pub(super) fn as_mut_bytes(&mut self) -> *mut u8 {
        self.0.as_mut_ptr().cast()
    }

    pub(super) fn as_ptr<T>(&self) -> *const T {
        self.0.as_ptr().cast()
    }

    pub(super) fn as_mut_ptr<T>(&mut self) -> *mut T {
        self.0.as_mut_ptr().cast()
    }
}
