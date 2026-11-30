//! Windows printing helpers split out of printing.rs.
use super::*;

pub(super) fn print_pdf(job: &PrintJob, cancelled: &dyn Fn() -> bool) -> Result<(), PrintFailure> {
    let mut devmode = validated_devmode(&job.printer, &job.settings())?;
    let page_count =
        crate::windows_pdf::page_count(Path::new(&job.path)).map_err(PrintFailure::failed)?;
    let pages = selected_pdf_pages(&job.settings().page_range, page_count)
        .map_err(|error| PrintFailure::failed(error.message))?;
    check_match_page_papers(&job.printer, &job.settings(), Path::new(&job.path), &pages)?;
    let temporary = tempfile::Builder::new()
        .prefix("docflow-print-")
        .tempdir()
        .map_err(|_| PrintFailure::failed("Windows print workspace is unavailable"))?;
    let printer = wide(&job.printer);
    let driver = wide("WINSPOOL");
    // SAFETY: driver and printer are NUL-terminated names that live across the call, and devmode points to a buffer the driver filled.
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
            "Windows could not create the printer device context",
        ));
    }
    let mut context = DeviceContext(hdc);
    let title = wide(&format!("DocFlow - {}", display_name(&job.path)));
    let document = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: title.as_ptr(),
        lpszOutput: null(),
        lpszDatatype: null(),
        fwType: 0,
    };
    // SAFETY: context.0 is a valid device context from CreateDCW, and document is a live DOCINFOW whose title outlives the call.
    let job_id = unsafe { StartDocW(context.0, &document) };
    if job_id <= 0 {
        return Err(PrintFailure::failed("Windows rejected the PDF print job"));
    }
    let deadline = Instant::now() + Duration::from_secs(u64::from(job.timeout_minutes) * 60);
    let result = render_pdf_pages(
        &mut context,
        devmode.as_mut_ptr::<DEVMODEW>(),
        PdfRenderRequest {
            path: Path::new(&job.path),
            settings: &job.settings(),
            pages,
            temporary: &temporary,
            deadline,
            cancelled,
        },
    );
    if let Err(error) = result {
        // SAFETY: context.0 is the device context whose document was started above.
        let _abort_requested = unsafe { AbortDoc(context.0) } > 0;
        return Err(windows_post_submission_failure(error));
    }
    // SAFETY: context.0 is the device context whose document was started above, and EndDoc runs only after a successful print.
    if unsafe { EndDoc(context.0) } <= 0 {
        return Err(PrintFailure::uncertain(
            "Windows could not confirm completion of the PDF spool submission",
        ));
    }
    observe_submitted_job(job, job_id as u32, deadline, cancelled)
}

pub(super) struct PdfRenderRequest<'a> {
    path: &'a Path,
    settings: &'a PrintSettings,
    pages: Vec<u32>,
    temporary: &'a tempfile::TempDir,
    deadline: Instant,
    cancelled: &'a dyn Fn() -> bool,
}

pub(super) fn render_pdf_pages(
    context: &mut DeviceContext,
    devmode: *mut DEVMODEW,
    request: PdfRenderRequest<'_>,
) -> Result<(), PrintFailure> {
    let PdfRenderRequest {
        path,
        settings,
        pages,
        temporary,
        deadline,
        cancelled,
    } = request;
    for page in pages {
        if cancelled() {
            return Err(PrintFailure::cancelled(
                "Windows PDF job was cancelled while rendering",
                false,
            ));
        }
        if Instant::now() >= deadline {
            return Err(PrintFailure::failed(
                "Windows PDF rendering exceeded the print timeout",
            ));
        }
        let image_path = temporary.path().join(format!("page-{page}.png"));
        crate::windows_pdf::render_page_png(path, &image_path, PDF_DPI, page)
            .map_err(PrintFailure::failed)?;
        let bitmap = decode_png(&image_path)?;
        let match_paper = settings.paper == "match";
        reset_auto_orientation(
            context,
            devmode,
            settings,
            (bitmap.width, bitmap.height),
            match_paper,
        )?;
        // SAFETY: context.0 is a live device context, and StartPage is paired with EndPage below.
        if unsafe { StartPage(context.0) } <= 0 {
            return Err(PrintFailure::failed("Windows could not start a PDF page"));
        }
        let printed = draw_bitmap(context.0, &bitmap, &settings.scaling);
        // SAFETY: context.0 is the device context whose page StartPage began above.
        let ended = unsafe { EndPage(context.0) } > 0;
        printed?;
        if !ended {
            return Err(PrintFailure::failed("Windows could not finish a PDF page"));
        }
    }
    Ok(())
}

pub(super) struct InMemoryPdfRenderRequest<'a> {
    pub(super) document: &'a crate::windows_pdf::InMemoryPdf,
    pub(super) pages: &'a [u32],
    pub(super) settings: &'a PrintSettings,
    pub(super) deadline: Instant,
    pub(super) cancelled: &'a dyn Fn() -> bool,
}

pub(super) fn render_in_memory_pdf_pages(
    context: &mut DeviceContext,
    devmode: *mut DEVMODEW,
    request: InMemoryPdfRenderRequest<'_>,
) -> Result<(), PrintFailure> {
    for &page in request.pages {
        if (request.cancelled)() {
            return Err(PrintFailure::cancelled(
                "Windows PDF job was cancelled while rendering",
                false,
            ));
        }
        if Instant::now() >= request.deadline {
            return Err(PrintFailure::failed(
                "Windows PDF rendering exceeded the print timeout",
            ));
        }
        let bitmap = consume_controlled_page_bytes(
            || {
                request
                    .document
                    .render_page_png_bytes(PDF_DPI, page)
                    .map_err(PrintFailure::failed)
            },
            decode_png_bytes,
        )?;
        reset_auto_orientation(
            context,
            devmode,
            request.settings,
            (bitmap.width, bitmap.height),
            false,
        )?;
        // SAFETY: context.0 is a live device context, and StartPage is paired with EndPage below.
        if unsafe { StartPage(context.0) } <= 0 {
            return Err(PrintFailure::failed("Windows could not start a PDF page"));
        }
        let printed = draw_bitmap(context.0, &bitmap, &request.settings.scaling);
        // SAFETY: context.0 is the device context whose page StartPage began above.
        let ended = unsafe { EndPage(context.0) } > 0;
        printed?;
        if !ended {
            return Err(PrintFailure::failed("Windows could not finish a PDF page"));
        }
    }
    Ok(())
}

/// Sets orientation (when "auto") and, when `match_paper` is true, the paper
/// that fits this page. Both changes share one `ResetDCW` call.
pub(super) fn reset_auto_orientation(
    context: &mut DeviceContext,
    devmode: *mut DEVMODEW,
    settings: &PrintSettings,
    page_pixels: (i32, i32),
    match_paper: bool,
) -> Result<(), PrintFailure> {
    let (width, height) = page_pixels;
    let set_orientation = settings.orientation == "auto";
    let orientation = if width > height {
        DMORIENT_LANDSCAPE as i16
    } else {
        DMORIENT_PORTRAIT as i16
    };
    let paper = if match_paper {
        // Pixels at PDF_DPI back to points (1/72 inch).
        let to_points = |pixels: i32| pixels as f32 * 72.0 / PDF_DPI as f32;
        let name = crate::platform::windows_submission::paper_for_page(
            to_points(width),
            to_points(height),
        )
        .ok_or_else(|| PrintFailure::unsupported_options("error.print.optionUnsupported.paper"))?;
        paper_size_code(name)
    } else {
        None
    };
    if !set_orientation && paper.is_none() {
        return Ok(());
    }
    // SAFETY: devmode points to the driver-filled DEVMODEW buffer that the caller owns, and these reads only inspect its flags and fields.
    let already_set = unsafe {
        let fields = (*devmode).dmFields;
        let orientation_ok = !set_orientation
            || ((fields & DM_ORIENTATION) != 0
                && (*devmode).Anonymous1.Anonymous1.dmOrientation == orientation);
        let paper_ok = match paper {
            None => true,
            Some(code) => {
                (fields & DM_PAPERSIZE) != 0 && (*devmode).Anonymous1.Anonymous1.dmPaperSize == code
            }
        };
        orientation_ok && paper_ok
    };
    if already_set {
        return Ok(());
    }
    // SAFETY: devmode points to the driver-filled DEVMODEW buffer that the caller owns, and only the orientation and paper fields change.
    unsafe {
        if set_orientation {
            (*devmode).dmFields |= DM_ORIENTATION;
            (*devmode).Anonymous1.Anonymous1.dmOrientation = orientation;
        }
        if let Some(code) = paper {
            (*devmode).dmFields |= DM_PAPERSIZE;
            (*devmode).Anonymous1.Anonymous1.dmPaperSize = code;
        }
    }
    // SAFETY: context.0 is a live device context, and devmode is the buffer whose orientation was just updated.
    let reset = unsafe { ResetDCW(context.0, devmode) };
    if reset.is_null() {
        Err(PrintFailure::unsupported_options(
            "the printer rejected automatic page orientation",
        ))
    } else {
        context.0 = reset;
        Ok(())
    }
}
