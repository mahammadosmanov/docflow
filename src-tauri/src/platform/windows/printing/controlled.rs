//! Windows printing helpers split out of printing.rs.
use super::*;

pub(super) fn submit_controlled_pdf(
    job: &PrintJob,
    pdf_bytes: &[u8],
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<(), PrintFailure> {
    submit_controlled_pdf_inner(job, pdf_bytes, cancellation, deadline)
        .map_err(map_controlled_print_failure)
}

pub(super) struct WindowsControlledSubmitSignals<'a> {
    cancellation: &'a CancellationToken,
    deadline: Instant,
}

impl SubmitSignals for WindowsControlledSubmitSignals<'_> {
    fn sample(&self) -> SubmitSnapshot {
        SubmitSnapshot {
            cancelled: self.cancellation.is_cancelled(),
            deadline_expired: Instant::now() >= self.deadline,
        }
    }
}

pub(super) struct WindowsControlledSubmitEffects<'a> {
    context: &'a mut DeviceContext,
    devmode: *mut DEVMODEW,
    document_info: &'a DOCINFOW,
    document: &'a crate::windows_pdf::InMemoryPdf,
    pages: &'a [u32],
    settings: &'a PrintSettings,
    printer: &'a str,
    wait_for_completion: bool,
    cancellation: &'a CancellationToken,
    deadline: Instant,
}

impl ControlledSubmitEffects for WindowsControlledSubmitEffects<'_> {
    type JobId = u32;

    fn start_doc(&mut self) -> Result<Self::JobId, PrintFailure> {
        // SAFETY: self.context is the device context for this submission, and document_info points to a DOCINFOW that the caller keeps alive for the call.
        let job_id = unsafe { StartDocW(self.context.0, self.document_info) };
        if job_id <= 0 {
            Err(PrintFailure::failed("error.print.excelPrintJobRejected"))
        } else {
            u32::try_from(job_id)
                .map_err(|_| PrintFailure::failed("error.print.excelPrintJobRejected"))
        }
    }

    fn abort_doc(&mut self) -> bool {
        // SAFETY: self.context is the device context whose document start_doc began.
        (unsafe { AbortDoc(self.context.0) }) > 0
    }

    fn render_pages(&mut self) -> Result<(), PrintFailure> {
        render_in_memory_pdf_pages(
            self.context,
            self.devmode,
            InMemoryPdfRenderRequest {
                document: self.document,
                pages: self.pages,
                settings: self.settings,
                deadline: self.deadline,
                cancelled: &|| self.cancellation.is_cancelled(),
            },
        )
    }

    fn end_doc(&mut self) -> Result<(), PrintFailure> {
        // SAFETY: self.context is the device context whose document start_doc began, and EndDoc runs only after the pages were rendered.
        if unsafe { EndDoc(self.context.0) } > 0 {
            Ok(())
        } else {
            Err(PrintFailure::failed(
                "error.print.excelPrintCompletionUnconfirmed",
            ))
        }
    }

    fn observe_job(&mut self, job_id: Self::JobId) -> Result<(), PrintFailure> {
        if !self.wait_for_completion {
            return Ok(());
        }
        wait_for_job(self.printer, job_id, self.deadline, &|| {
            self.cancellation.is_cancelled()
        })
    }
}

pub(super) fn submit_controlled_pdf_inner(
    job: &PrintJob,
    pdf_bytes: &[u8],
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<(), PrintFailure> {
    if job.page_range != "all" {
        return Err(PrintFailure::unsupported_options(
            "error.print.worksheetPageRangeAllOnly",
        ));
    }

    let document = crate::windows_pdf::InMemoryPdf::load(pdf_bytes).map_err(|_| {
        PrintFailure::failed("error.print.excelExportMalformedPdf")
            .with_diagnostic("excel_pdf stage=native_load")
    })?;
    let page_count = document.page_count().map_err(|_| {
        PrintFailure::failed("error.print.excelExportMalformedPdf")
            .with_diagnostic("excel_pdf stage=native_page_count")
    })?;
    let pages = selected_pdf_pages("all", page_count)
        .map_err(|error| PrintFailure::failed(error.message))?;
    let mut devmode = validated_devmode(&job.printer, &job.settings())?;
    let printer = wide(&job.printer);
    let driver = wide("WINSPOOL");
    // SAFETY: driver and printer are NUL-terminated names, and devmode points to a buffer that the driver filled and validated.
    let hdc = unsafe {
        CreateDCW(
            driver.as_ptr(),
            printer.as_ptr(),
            null(),
            devmode.as_mut_ptr::<DEVMODEW>(),
        )
    };
    if hdc.is_null() {
        return Err(PrintFailure::failed(
            "error.print.excelPrinterContextUnavailable",
        ));
    }
    let mut context = DeviceContext(hdc);
    let title = wide("DocFlow - Excel worksheet");
    let document_info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: title.as_ptr(),
        lpszOutput: null(),
        lpszDatatype: null(),
        fwType: 0,
    };
    let signals = WindowsControlledSubmitSignals {
        cancellation,
        deadline,
    };
    let settings = job.settings();
    let mut effects = WindowsControlledSubmitEffects {
        context: &mut context,
        devmode: devmode.as_mut_ptr::<DEVMODEW>(),
        document_info: &document_info,
        document: &document,
        pages: &pages,
        settings: &settings,
        printer: &job.printer,
        wait_for_completion: job.waits_for_completion(),
        cancellation,
        deadline,
    };
    execute_controlled_submit(&signals, &mut effects)
}
