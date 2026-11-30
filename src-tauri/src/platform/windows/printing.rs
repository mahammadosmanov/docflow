use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::File,
    io::{BufRead, BufReader, Cursor, Seek},
    mem::{size_of, size_of_val},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::GetLastError,
    Graphics::{
        Gdi::{
            BI_RGB, BITMAPINFO, COLORONCOLOR, CreateDCW, DEVMODEW, DIB_RGB_COLORS, DM_COLOR,
            DM_DUPLEX, DM_IN_BUFFER, DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERSIZE, DMCOLOR_COLOR,
            DMCOLOR_MONOCHROME, DMDUP_HORIZONTAL, DMDUP_SIMPLEX, DMDUP_VERTICAL,
            DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DMPAPER_A3, DMPAPER_A4, DMPAPER_A5,
            DMPAPER_LEGAL, DMPAPER_LETTER, DeleteDC, GetDeviceCaps, HALFTONE, HORZRES, LOGPIXELSX,
            LOGPIXELSY, ResetDCW, SetStretchBltMode, StretchDIBits, VERTRES,
        },
        GdiPlus::{
            GdipCreateFromHDC, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRectI,
            GdipGetImageHeight, GdipGetImageHorizontalResolution, GdipGetImageVerticalResolution,
            GdipGetImageWidth, GdipGetPropertyItem, GdipGetPropertyItemSize,
            GdipImageGetFrameCount, GdipImageGetFrameDimensionsCount,
            GdipImageGetFrameDimensionsList, GdipImageRotateFlip, GdipImageSelectActiveFrame,
            GdipLoadImageFromFile, GdipSetInterpolationMode, GdiplusShutdown, GdiplusStartup,
            GdiplusStartupInput, GpGraphics, GpImage, InterpolationModeHighQualityBicubic,
            Ok as GDI_PLUS_OK, PropertyItem, RotateFlipType,
        },
        Printing::{
            ClosePrinter, DocumentPropertiesW, EnumJobsW, EnumPrintersW, GetDefaultPrinterW,
            GetJobW, JOB_CONTROL_CANCEL, JOB_INFO_1W, OpenPrinterW, PRINTER_ENUM_CONNECTIONS,
            PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_4W, SetJobW,
        },
    },
    Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
    UI::{
        Shell::{ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_COMMAND, AssocQueryStringW, ShellExecuteW},
        WindowsAndMessaging::SW_HIDE,
    },
};

use crate::page_range::{PageRangeCapability, selected_pdf_pages};
use crate::platform::controlled_submit::{
    ControlledSubmitEffects, SubmitSignals, SubmitSnapshot, execute_controlled_submit,
};
use crate::platform::excel::{ControlledPdfSubmitter, ExportedWorksheetPdf};
use crate::platform::{
    WindowsJobQueryError, WindowsPostSubmissionObservation, WindowsSubmittedJobStatus,
    classify_windows_job_query_error, classify_windows_submitted_job_observation,
    consume_controlled_page_bytes, exif_orientation_rotate_flip, map_controlled_print_failure,
    select_windows_submitted_job, validate_windows_image_frame_count,
    windows_post_submission_cancellation, windows_post_submission_failure,
    windows_post_submission_observation_error,
};
use crate::print_queue::{
    PrintAdapter, PrintFailure, PrintJob, PrintJobSupport, PrintSettings, PrinterInventory,
};
use crate::progress::CancellationToken;

mod controlled;
mod devmode;
mod image;
mod native_handler;
mod pdf;
mod spool;
mod util;
use self::controlled::*;
use self::devmode::*;
use self::image::*;
use self::native_handler::*;
use self::pdf::*;
use self::spool::*;
use self::util::*;

const PDF_DPI: i32 = 300;
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const HANDLER_JOB_TIMEOUT: Duration = Duration::from_secs(30);
const OBSERVATION_ERROR_GRACE: Duration = Duration::from_secs(3);
const CONTROLLED_IMAGE_FORMATS: &[&str] = &["png", "jpg", "jpeg", "bmp", "tif", "tiff"];
// Set when a native file was submitted but its spool job was never identified.
// Until a title-matched job is confirmed, an untitled new job is not adopted.
static NATIVE_RECEIPT_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct WindowsPrintAdapter;

impl PrintAdapter for WindowsPrintAdapter {
    fn inventory(&self) -> Result<PrinterInventory, PrintFailure> {
        Ok(PrinterInventory {
            printers: enumerate_printers()?,
            default_printer: default_printer(),
        }
        .normalized())
    }

    fn inspect(
        &self,
        path: &Path,
        printer: &str,
        settings: &PrintSettings,
    ) -> Result<PrintJobSupport, PrintFailure> {
        let inventory = self.inventory()?;
        if !inventory.contains(printer) {
            return Err(PrintFailure::failed("printer is not available"));
        }
        let extension = extension(path);
        if extension == "pdf" {
            let _ = validated_devmode(printer, settings)?;
            let page_count = crate::windows_pdf::page_count(path).map_err(PrintFailure::failed)?;
            return Ok(PrintJobSupport::controlled_pdf(Some(page_count)));
        }
        if CONTROLLED_IMAGE_FORMATS.contains(&extension.as_str()) {
            let _runtime = GdiPlusRuntime::start()?;
            let image = GdiPlusImage::load(path)?;
            image.apply_exif_orientation()?;
            let (_, frame_count) = image.frame_dimension()?;
            validate_windows_image_frame_count(frame_count)?;
            let _ = validated_devmode(printer, settings)?;
            return Ok(PrintJobSupport::single_page());
        }
        if !safe_extension(&extension) {
            return Err(PrintFailure::unsupported(
                "Windows has no approved native print route for this file type",
            ));
        }
        if has_print_handler(&extension, "printto") {
            return Ok(PrintJobSupport::native_application());
        }
        if inventory.default_printer.as_deref() == Some(printer)
            && has_print_handler(&extension, "print")
        {
            return Ok(PrintJobSupport {
                verb: "print".to_string(),
                settings_limited: true,
                page_range: PageRangeCapability::AllOnly,
            });
        }
        Err(PrintFailure::unsupported(
            "the native application required to print this file type is unavailable",
        ))
    }

    fn submit(&self, job: &PrintJob, cancelled: &dyn Fn() -> bool) -> Result<(), PrintFailure> {
        if cancelled() {
            return Err(PrintFailure::cancelled(
                "cancelled before Windows print submission",
                false,
            ));
        }
        let path = Path::new(&job.path);
        if job.verb == "docflow" {
            if extension(path) == "pdf" {
                print_pdf(job, cancelled)
            } else {
                print_image(job, cancelled)
            }
        } else {
            print_with_native_application(job, cancelled)
        }
    }
}

#[derive(Default)]
pub(crate) struct WindowsControlledPdfSubmitter;

impl ControlledPdfSubmitter for WindowsControlledPdfSubmitter {
    fn submit_pdf(
        &self,
        job: &PrintJob,
        pdf: &ExportedWorksheetPdf,
        cancellation: CancellationToken,
        deadline: Instant,
    ) -> Result<(), PrintFailure> {
        submit_controlled_pdf(job, pdf.validated_bytes()?, &cancellation, deadline)
    }
}

fn enumerate_printers() -> Result<Vec<String>, PrintFailure> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let mut needed = 0;
    let mut returned = 0;
    // SAFETY: a null buffer with size zero only asks EnumPrintersW for the required size; nothing is written.
    unsafe {
        EnumPrintersW(flags, null(), 4, null_mut(), 0, &mut needed, &mut returned);
    }
    if needed == 0 {
        return Ok(Vec::new());
    }
    let mut buffer = AlignedBuffer::new(needed as usize);
    // SAFETY: buffer holds needed bytes, the size reported by the query above, and the count outputs are live locals.
    let ok = unsafe {
        EnumPrintersW(
            flags,
            null(),
            4,
            buffer.as_mut_bytes(),
            needed,
            &mut needed,
            &mut returned,
        )
    };
    if ok == 0 {
        return Err(PrintFailure::failed("Windows printer enumeration failed"));
    }
    // SAFETY: EnumPrintersW succeeded and wrote `returned` PRINTER_INFO_4W records into buffer, which lives for this scope.
    let entries = unsafe {
        std::slice::from_raw_parts(buffer.as_ptr::<PRINTER_INFO_4W>(), returned as usize)
    };
    Ok(entries
        .iter()
        // SAFETY: pPrinterName points into the buffer that the call above filled; wide_ptr_to_string accepts null and NUL-terminated UTF-16.
        .filter_map(|entry| unsafe { wide_ptr_to_string(entry.pPrinterName) })
        .collect())
}

fn default_printer() -> Option<String> {
    let mut length = 0;
    // SAFETY: a null buffer with length zero only asks GetDefaultPrinterW for the required length.
    unsafe {
        GetDefaultPrinterW(null_mut(), &mut length);
    }
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0_u16; length as usize];
    // SAFETY: buffer has length u16 units, the length reported by the query above.
    let ok = unsafe { GetDefaultPrinterW(buffer.as_mut_ptr(), &mut length) };
    if ok == 0 {
        None
    } else {
        wide_buffer_to_string(&buffer)
    }
}

struct PrinterHandle(PRINTER_HANDLE);

impl PrinterHandle {
    fn open(printer: &str) -> Result<Self, PrintFailure> {
        let printer = wide(printer);
        let mut handle = PRINTER_HANDLE::default();
        // SAFETY: printer is a NUL-terminated UTF-16 name that lives across the call, and handle is a live out-parameter.
        if unsafe { OpenPrinterW(printer.as_ptr(), &mut handle, null()) } == 0 {
            return Err(PrintFailure::failed("Windows could not open the printer"));
        }
        Ok(Self(handle))
    }
}

impl Drop for PrinterHandle {
    fn drop(&mut self) {
        // SAFETY: self.0 came from a successful OpenPrinterW and is closed exactly once, here.
        unsafe {
            ClosePrinter(self.0);
        }
    }
}

struct DeviceContext(windows_sys::Win32::Graphics::Gdi::HDC);

impl Drop for DeviceContext {
    fn drop(&mut self) {
        // SAFETY: the context came from CreateDCW and is deleted exactly once, here.
        unsafe {
            DeleteDC(self.0);
        }
    }
}

#[cfg(test)]
mod tests;
