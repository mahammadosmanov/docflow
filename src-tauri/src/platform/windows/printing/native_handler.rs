//! Windows printing helpers split out of printing.rs.
use super::*;

pub(super) fn print_with_native_application(
    job: &PrintJob,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), PrintFailure> {
    let deadline = Instant::now() + Duration::from_secs(u64::from(job.timeout_minutes) * 60);
    if job.verb == "print"
        && WindowsPrintAdapter.inventory()?.default_printer.as_deref() != Some(job.printer.as_str())
    {
        return Err(PrintFailure::failed(
            "the default printer changed after preview",
        ));
    }
    let known_jobs = job_ids(&job.printer)?;
    let verb = wide(&job.verb);
    let file = wide_os(Path::new(&job.path).as_os_str());
    let parameters = (job.verb == "printto").then(|| wide(&format!("\"{}\"", job.printer)));
    // SAFETY: verb, file, and parameters are NUL-terminated strings that outlive the call, and a null window handle is allowed.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ref().map_or(null(), |value| value.as_ptr()),
            null(),
            SW_HIDE,
        )
    };
    if result as isize <= 32 {
        return Err(PrintFailure::failed(
            "the native Windows application rejected the print request",
        ));
    }
    let acquisition_deadline = std::cmp::min(Instant::now() + HANDLER_JOB_TIMEOUT, deadline);
    let title = display_name(&job.path).to_ascii_lowercase();
    let mut enumeration_error_since = None;
    let job_id = loop {
        if cancelled() {
            return Err(PrintFailure::cancelled(
                "the native application was started but no spool job was identified",
                true,
            ));
        }
        let observed = match jobs(&job.printer) {
            Ok(observed) => {
                enumeration_error_since = None;
                observed
            }
            Err(_) => {
                let first_error = enumeration_error_since.get_or_insert_with(Instant::now);
                if first_error.elapsed() >= OBSERVATION_ERROR_GRACE {
                    NATIVE_RECEIPT_PENDING.store(true, Ordering::SeqCst);
                    return Err(windows_post_submission_observation_error(
                        WindowsPostSubmissionObservation::JobEnumeration,
                    ));
                }
                thread::sleep(POLL_INTERVAL);
                continue;
            }
        };
        let candidates = observed
            .into_iter()
            .map(|candidate| (candidate.id, candidate.document))
            .collect::<Vec<_>>();
        let allow_untitled_fallback = !NATIVE_RECEIPT_PENDING.load(Ordering::SeqCst);
        if let Some(job_id) =
            select_windows_submitted_job(&known_jobs, &candidates, &title, allow_untitled_fallback)
        {
            break job_id;
        }
        if Instant::now() >= acquisition_deadline {
            NATIVE_RECEIPT_PENDING.store(true, Ordering::SeqCst);
            return Err(PrintFailure::submitted_unconfirmed(
                "the native application did not expose an identifiable spool job",
            ));
        }
        thread::sleep(POLL_INTERVAL);
    };
    let result = observe_submitted_job(job, job_id, deadline, cancelled);
    if result.is_ok() {
        NATIVE_RECEIPT_PENDING.store(false, Ordering::SeqCst);
    }
    result
}

pub(super) fn has_print_handler(extension: &str, action: &str) -> bool {
    let association = wide(&format!(".{extension}"));
    let verb = wide(action);
    let mut length = 32_768;
    let mut command = vec![0_u16; length as usize];
    // SAFETY: association and verb are NUL-terminated strings, and command has the length passed in.
    (unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_COMMAND,
            association.as_ptr(),
            verb.as_ptr(),
            command.as_mut_ptr(),
            &mut length,
        )
    }) >= 0
        && length > 1
        && wide_buffer_to_string(&command).is_some()
}
