//! Windows printing helpers split out of printing.rs.
use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct RequestedDevMode {
    pub(super) paper: Option<i16>,
    pub(super) orientation: Option<i16>,
    pub(super) color: Option<i16>,
    pub(super) duplex: Option<i16>,
}

pub(super) fn paper_size_code(name: &str) -> Option<i16> {
    match name {
        "A3" => Some(DMPAPER_A3 as i16),
        "A4" => Some(DMPAPER_A4 as i16),
        "A5" => Some(DMPAPER_A5 as i16),
        "Letter" => Some(DMPAPER_LETTER as i16),
        "Legal" => Some(DMPAPER_LEGAL as i16),
        _ => None,
    }
}

pub(super) fn requested_devmode(
    settings: &PrintSettings,
) -> Result<RequestedDevMode, PrintFailure> {
    // "match" keeps the driver paper here; print_pdf sets each page's paper.
    let paper = match settings.paper.as_str() {
        "auto" | "match" => None,
        other => Some(paper_size_code(other).ok_or_else(|| {
            PrintFailure::unsupported_options("Windows does not support the selected paper size")
        })?),
    };
    let orientation = match settings.orientation.as_str() {
        "auto" => None,
        "portrait" => Some(DMORIENT_PORTRAIT as i16),
        "landscape" => Some(DMORIENT_LANDSCAPE as i16),
        _ => {
            return Err(PrintFailure::unsupported_options(
                "Windows does not support the selected orientation",
            ));
        }
    };
    let color = match settings.color.as_str() {
        "printer" => None,
        "color" => Some(DMCOLOR_COLOR),
        "grayscale" => Some(DMCOLOR_MONOCHROME),
        _ => {
            return Err(PrintFailure::unsupported_options(
                "Windows does not support the selected color mode",
            ));
        }
    };
    let duplex = match settings.duplex.as_str() {
        "printer" => None,
        "simplex" => Some(DMDUP_SIMPLEX),
        "long" => Some(DMDUP_VERTICAL),
        "short" => Some(DMDUP_HORIZONTAL),
        _ => {
            return Err(PrintFailure::unsupported_options(
                "Windows does not support the selected duplex mode",
            ));
        }
    };
    if !matches!(settings.scaling.as_str(), "fit" | "actual" | "shrink") {
        return Err(PrintFailure::unsupported_options(
            "Windows does not support the selected scaling mode",
        ));
    }
    Ok(RequestedDevMode {
        paper,
        orientation,
        color,
        duplex,
    })
}

pub(super) fn validated_devmode(
    printer: &str,
    settings: &PrintSettings,
) -> Result<AlignedBuffer, PrintFailure> {
    let requested = requested_devmode(settings)?;
    let printer_name = wide(printer);
    let handle = PrinterHandle::open(printer)?;
    // SAFETY: a null output buffer with size zero only asks DocumentPropertiesW for the required size; the handle is open.
    let size = unsafe {
        DocumentPropertiesW(
            null_mut(),
            handle.0,
            printer_name.as_ptr(),
            null_mut(),
            null(),
            0,
        )
    };
    if size < size_of::<DEVMODEW>() as i32 {
        return Err(PrintFailure::unsupported_options(
            "Windows printer settings are unavailable",
        ));
    }
    let mut buffer = AlignedBuffer::new(size as usize);
    let devmode = buffer.as_mut_ptr::<DEVMODEW>();
    // SAFETY: devmode points into buffer, which has size bytes allocated, and DM_OUT_BUFFER asks the driver to fill it.
    if unsafe {
        DocumentPropertiesW(
            null_mut(),
            handle.0,
            printer_name.as_ptr(),
            devmode,
            null(),
            DM_OUT_BUFFER,
        )
    } < 0
    {
        return Err(PrintFailure::unsupported_options(
            "Windows printer defaults could not be read",
        ));
    }
    // SAFETY: devmode is the buffer that the successful query above filled, and it is borrowed exclusively here.
    unsafe {
        apply_requested_devmode(&mut *devmode, requested);
    }
    // SAFETY: devmode is the same filled buffer, passed as input and output, so the driver validates the requested options.
    if unsafe {
        DocumentPropertiesW(
            null_mut(),
            handle.0,
            printer_name.as_ptr(),
            devmode,
            devmode,
            DM_IN_BUFFER | DM_OUT_BUFFER,
        )
    } < 0
    {
        return Err(PrintFailure::unsupported_options(
            "the printer rejected the selected options",
        ));
    }
    // SAFETY: devmode still points into buffer, which lives while buffer is in scope, and was validated above.
    if let Some(name) = unsafe { devmode_mismatch(&*devmode, requested) } {
        return Err(PrintFailure::unsupported_options(format!(
            "error.print.optionUnsupported.{name}"
        )));
    }
    Ok(buffer)
}

pub(super) unsafe fn apply_requested_devmode(devmode: &mut DEVMODEW, requested: RequestedDevMode) {
    if let Some(value) = requested.paper {
        devmode.dmFields |= DM_PAPERSIZE;
        devmode.Anonymous1.Anonymous1.dmPaperSize = value;
    }
    if let Some(value) = requested.orientation {
        devmode.dmFields |= DM_ORIENTATION;
        devmode.Anonymous1.Anonymous1.dmOrientation = value;
    }
    if let Some(value) = requested.color {
        devmode.dmFields |= DM_COLOR;
        devmode.dmColor = value;
    }
    if let Some(value) = requested.duplex {
        devmode.dmFields |= DM_DUPLEX;
        devmode.dmDuplex = value;
    }
}

pub(super) unsafe fn devmode_mismatch(
    devmode: &DEVMODEW,
    requested: RequestedDevMode,
) -> Option<&'static str> {
    // SAFETY: reading a DEVMODEW union member is valid because the driver filled the structure the caller passes in.
    if requested
        .paper
        .is_some_and(|value| unsafe { devmode.Anonymous1.Anonymous1.dmPaperSize != value })
    {
        return Some("paper");
    }
    // SAFETY: reading a DEVMODEW union member is valid because the driver filled the structure the caller passes in.
    if requested
        .orientation
        .is_some_and(|value| unsafe { devmode.Anonymous1.Anonymous1.dmOrientation != value })
    {
        return Some("orientation");
    }
    if requested
        .color
        .is_some_and(|value| devmode.dmColor != value)
    {
        return Some("color");
    }
    if requested
        .duplex
        .is_some_and(|value| devmode.dmDuplex != value)
    {
        return Some("duplex");
    }
    None
}

/// For paper "match": every selected page must map to a known paper, and the
/// printer must accept each of those papers. Runs before anything is spooled.
pub(super) fn check_match_page_papers(
    printer: &str,
    settings: &PrintSettings,
    path: &Path,
    pages: &[u32],
) -> Result<(), PrintFailure> {
    if settings.paper != "match" {
        return Ok(());
    }
    let sizes = crate::windows_pdf::page_sizes_points(path, pages).map_err(PrintFailure::failed)?;
    let mut checked = HashSet::new();
    for (width, height) in sizes {
        let paper = crate::platform::windows_submission::paper_for_page(width, height).ok_or_else(
            || PrintFailure::unsupported_options("error.print.optionUnsupported.paper"),
        )?;
        if checked.insert(paper) {
            let probe = PrintSettings {
                paper: paper.to_string(),
                ..settings.clone()
            };
            validated_devmode(printer, &probe)?;
        }
    }
    Ok(())
}
