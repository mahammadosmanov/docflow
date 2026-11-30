//! Windows printing helpers split out of printing.rs.
use super::*;

const EXIF_ORIENTATION_TAG: u32 = 0x0112;
const EXIF_TYPE_SHORT: u16 = 3;

pub(super) struct GdiPlusRuntime(usize);

impl GdiPlusRuntime {
    pub(super) fn start() -> Result<Self, PrintFailure> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        let mut token = 0;
        // SAFETY: input is a live GdiplusStartupInput, and a null optional output pointer is accepted by GdiplusStartup.
        if unsafe { GdiplusStartup(&mut token, &input, null_mut()) } != GDI_PLUS_OK || token == 0 {
            return Err(PrintFailure::unsupported(
                "Windows image codecs are unavailable",
            ));
        }
        Ok(Self(token))
    }
}

impl Drop for GdiPlusRuntime {
    fn drop(&mut self) {
        // SAFETY: self.0 is the token returned by a successful GdiplusStartup, and it is shut down exactly once, in drop.
        unsafe {
            GdiplusShutdown(self.0);
        }
    }
}

pub(super) struct GdiPlusImage(*mut GpImage);

impl GdiPlusImage {
    /// Rotates or flips the decoded pixels to match the JPEG EXIF orientation,
    /// so the printed photo matches what the camera showed.
    pub(super) fn apply_exif_orientation(&self) -> Result<(), PrintFailure> {
        let mut size = 0u32;
        // SAFETY: self.0 is a live GDI+ image, and size is a live out-pointer.
        if unsafe { GdipGetPropertyItemSize(self.0, EXIF_ORIENTATION_TAG, &mut size) }
            != GDI_PLUS_OK
            || size < size_of::<PropertyItem>() as u32
        {
            return Ok(());
        }
        let mut buffer = AlignedBuffer::new(size as usize);
        // SAFETY: buffer holds size bytes and is aligned for PropertyItem; GDI+ writes at most size bytes.
        if unsafe { GdipGetPropertyItem(self.0, EXIF_ORIENTATION_TAG, size, buffer.as_mut_ptr()) }
            != GDI_PLUS_OK
        {
            return Ok(());
        }
        // SAFETY: GDI+ filled buffer with a PropertyItem header at its start.
        let item = unsafe { std::ptr::read_unaligned(buffer.as_ptr::<PropertyItem>()) };
        if item.r#type != EXIF_TYPE_SHORT || item.length < 2 || item.value.is_null() {
            return Ok(());
        }
        // SAFETY: the SHORT value lies inside buffer, which GDI+ sized from the item length (at least 2 bytes checked above).
        let orientation = unsafe { std::ptr::read_unaligned(item.value.cast::<u16>()) };
        let Some(flip) = exif_orientation_rotate_flip(orientation) else {
            return Ok(());
        };
        // SAFETY: self.0 is a live GDI+ image; flip is a valid RotateFlipType value (0 to 7).
        if unsafe { GdipImageRotateFlip(self.0, flip as RotateFlipType) } != GDI_PLUS_OK {
            return Err(PrintFailure::failed(
                "Windows could not apply the photo orientation",
            ));
        }
        Ok(())
    }

    pub(super) fn load(path: &Path) -> Result<Self, PrintFailure> {
        let path = wide_os(path.as_os_str());
        let mut image = null_mut();
        // SAFETY: path is a NUL-terminated UTF-16 string that lives across the call, and image is a live out-pointer; the result is null-checked.
        if unsafe { GdipLoadImageFromFile(path.as_ptr(), &mut image) } != GDI_PLUS_OK
            || image.is_null()
        {
            return Err(PrintFailure::unsupported(
                "Windows could not decode this image",
            ));
        }
        Ok(Self(image))
    }

    pub(super) fn frame_dimension(
        &self,
    ) -> Result<(Option<windows_sys::core::GUID>, u32), PrintFailure> {
        let mut dimension_count = 0;
        // SAFETY: self.0 is the image that load() created and that this wrapper owns until drop; dimension_count is a live out-parameter.
        if unsafe { GdipImageGetFrameDimensionsCount(self.0, &mut dimension_count) } != GDI_PLUS_OK
        {
            return Err(PrintFailure::failed(
                "Windows could not inspect image frames",
            ));
        }
        if dimension_count == 0 {
            return Ok((None, 1));
        }
        if dimension_count > 16 {
            return Err(PrintFailure::unsupported(
                "Windows image has too many frame dimensions",
            ));
        }
        let mut dimensions = vec![windows_sys::core::GUID::from_u128(0); dimension_count as usize];
        // SAFETY: dimensions has dimension_count GUID slots, the count reported by the query above.
        if unsafe {
            GdipImageGetFrameDimensionsList(self.0, dimensions.as_mut_ptr(), dimension_count)
        } != GDI_PLUS_OK
        {
            return Err(PrintFailure::failed(
                "Windows could not inspect image frame dimensions",
            ));
        }
        let mut selected = None;
        let mut selected_count = 0;
        for dimension in dimensions {
            let mut count = 0;
            // SAFETY: dimension is a GUID from the list above, and count is a live out-parameter.
            if unsafe { GdipImageGetFrameCount(self.0, &dimension, &mut count) } != GDI_PLUS_OK {
                return Err(PrintFailure::failed("Windows could not count image frames"));
            }
            if count > selected_count {
                selected = Some(dimension);
                selected_count = count;
            }
        }
        Ok((selected, selected_count))
    }

    pub(super) fn select_frame(
        &self,
        dimension: Option<&windows_sys::core::GUID>,
        frame: u32,
    ) -> Result<(), PrintFailure> {
        if let Some(dimension) = dimension
            // SAFETY: self.0 is the image that this wrapper owns, and dimension came from the frame list above.
            && unsafe { GdipImageSelectActiveFrame(self.0, dimension, frame) } != GDI_PLUS_OK
        {
            return Err(PrintFailure::failed(
                "Windows could not select an image frame",
            ));
        }
        Ok(())
    }

    pub(super) fn metrics(&self) -> Result<(i32, i32, f64, f64), PrintFailure> {
        let mut width = 0;
        let mut height = 0;
        let mut dpi_x = 0.0;
        let mut dpi_y = 0.0;
        // SAFETY: self.0 is a live image owned by this wrapper, and each out-parameter is a live local.
        if unsafe { GdipGetImageWidth(self.0, &mut width) } != GDI_PLUS_OK
            // SAFETY: self.0 is a live image owned by this wrapper, and each out-parameter is a live local.
            || unsafe { GdipGetImageHeight(self.0, &mut height) } != GDI_PLUS_OK
            // SAFETY: self.0 is a live image owned by this wrapper, and each out-parameter is a live local.
            || unsafe { GdipGetImageHorizontalResolution(self.0, &mut dpi_x) } != GDI_PLUS_OK
            // SAFETY: self.0 is a live image owned by this wrapper, and each out-parameter is a live local.
            || unsafe { GdipGetImageVerticalResolution(self.0, &mut dpi_y) } != GDI_PLUS_OK
            || width == 0
            || height == 0
        {
            return Err(PrintFailure::unsupported(
                "Windows image has invalid dimensions",
            ));
        }
        let width = i32::try_from(width)
            .map_err(|_| PrintFailure::unsupported("Windows image is too wide"))?;
        let height = i32::try_from(height)
            .map_err(|_| PrintFailure::unsupported("Windows image is too tall"))?;
        let dpi_x = if dpi_x.is_finite() && dpi_x >= 1.0 {
            f64::from(dpi_x)
        } else {
            96.0
        };
        let dpi_y = if dpi_y.is_finite() && dpi_y >= 1.0 {
            f64::from(dpi_y)
        } else {
            96.0
        };
        Ok((width, height, dpi_x, dpi_y))
    }
}

impl Drop for GdiPlusImage {
    fn drop(&mut self) {
        // SAFETY: self.0 is the image that load() created, and it is disposed exactly once, in drop.
        unsafe {
            GdipDisposeImage(self.0);
        }
    }
}

pub(super) fn print_image(
    job: &PrintJob,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), PrintFailure> {
    let _runtime = GdiPlusRuntime::start()?;
    let image = GdiPlusImage::load(Path::new(&job.path))?;
    image.apply_exif_orientation()?;
    let (frame_dimension, frame_count) = image.frame_dimension()?;
    validate_windows_image_frame_count(frame_count)?;
    if cancelled() {
        return Err(PrintFailure::cancelled(
            "cancelled before Windows image print submission",
            false,
        ));
    }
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
            "Windows could not create the image printer device context",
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
    // SAFETY: context is the device context from CreateDCW, and document is a live DOCINFOW whose title outlives the call.
    let job_id = unsafe { StartDocW(context.0, &document) };
    if job_id <= 0 {
        return Err(PrintFailure::failed("Windows rejected the image print job"));
    }
    let deadline = Instant::now() + Duration::from_secs(u64::from(job.timeout_minutes) * 60);
    let result = draw_image_frames(
        &mut context,
        devmode.as_mut_ptr::<DEVMODEW>(),
        &image,
        frame_dimension.as_ref(),
        frame_count,
        &job.settings(),
        deadline,
        cancelled,
    );
    if let Err(error) = result {
        // SAFETY: context is the device context whose document was started above.
        let _abort_requested = unsafe { AbortDoc(context.0) } > 0;
        return Err(windows_post_submission_failure(error));
    }
    // SAFETY: context is the device context whose document was started above, and EndDoc runs only after all frames were drawn.
    if unsafe { EndDoc(context.0) } <= 0 {
        return Err(PrintFailure::uncertain(
            "Windows could not confirm completion of the image spool submission",
        ));
    }
    observe_submitted_job(job, job_id as u32, deadline, cancelled)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_image_frames(
    context: &mut DeviceContext,
    devmode: *mut DEVMODEW,
    image: &GdiPlusImage,
    dimension: Option<&windows_sys::core::GUID>,
    frames: u32,
    settings: &PrintSettings,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), PrintFailure> {
    for frame in 0..frames {
        if cancelled() {
            return Err(PrintFailure::cancelled(
                "Windows image job was cancelled while rendering",
                false,
            ));
        }
        if Instant::now() >= deadline {
            return Err(PrintFailure::failed(
                "Windows image rendering exceeded the print timeout",
            ));
        }
        image.select_frame(dimension, frame)?;
        let (width, height, image_dpi_x, image_dpi_y) = image.metrics()?;
        reset_auto_orientation(context, devmode, settings, (width, height), false)?;
        // SAFETY: context.0 is a live device context, and the index constant is a valid GetDeviceCaps argument.
        let printable_width = unsafe { GetDeviceCaps(context.0, HORZRES as i32) };
        // SAFETY: context.0 is a live device context, and the index constant is a valid GetDeviceCaps argument.
        let printable_height = unsafe { GetDeviceCaps(context.0, VERTRES as i32) };
        // SAFETY: context.0 is a live device context, and the index constant is a valid GetDeviceCaps argument.
        let printer_dpi_x = unsafe { GetDeviceCaps(context.0, LOGPIXELSX as i32) };
        // SAFETY: context.0 is a live device context, and the index constant is a valid GetDeviceCaps argument.
        let printer_dpi_y = unsafe { GetDeviceCaps(context.0, LOGPIXELSY as i32) };
        let (destination_width, destination_height) = image_destination(
            width,
            height,
            image_dpi_x,
            image_dpi_y,
            printable_width,
            printable_height,
            printer_dpi_x,
            printer_dpi_y,
            &settings.scaling,
        )?;
        let x = (printable_width - destination_width) / 2;
        let y = (printable_height - destination_height) / 2;
        // SAFETY: context.0 is a live device context, and StartPage is paired with EndPage below.
        if unsafe { StartPage(context.0) } <= 0 {
            return Err(PrintFailure::failed(
                "Windows could not start an image page",
            ));
        }
        let mut graphics: *mut GpGraphics = null_mut();
        // SAFETY: context.0 is a live device context, and graphics is a live out-pointer that is null-checked.
        let drawn = if unsafe { GdipCreateFromHDC(context.0, &mut graphics) } != GDI_PLUS_OK
            || graphics.is_null()
        {
            false
        } else {
            // SAFETY: graphics was created above and is non-null, so this call only changes its interpolation mode.
            let interpolation =
                unsafe { GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic) }
                    == GDI_PLUS_OK;
            let result = interpolation
                // SAFETY: graphics and image.0 are live objects, and the destination rectangle is computed from the printable area above.
                && unsafe {
                    GdipDrawImageRectI(
                        graphics,
                        image.0,
                        x,
                        y,
                        destination_width,
                        destination_height,
                    )
                } == GDI_PLUS_OK;
            // SAFETY: graphics was created above and is deleted exactly once, here.
            unsafe {
                GdipDeleteGraphics(graphics);
            }
            result
        };
        // SAFETY: context.0 is the device context whose page StartPage began above.
        let ended = unsafe { EndPage(context.0) } > 0;
        if !drawn || !ended {
            return Err(PrintFailure::failed("Windows could not draw an image page"));
        }
    }
    Ok(())
}

pub(super) struct Bitmap {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) bgr: Vec<u8>,
}

pub(super) fn decode_png(path: &Path) -> Result<Bitmap, PrintFailure> {
    let file = File::open(path)
        .map_err(|_| PrintFailure::failed("Windows could not read a rendered PDF page"))?;
    decode_png_reader(BufReader::new(file))
}

pub(super) fn decode_png_bytes(bytes: &[u8]) -> Result<Bitmap, PrintFailure> {
    decode_png_reader(Cursor::new(bytes))
}

pub(super) fn decode_png_reader(reader: impl BufRead + Seek) -> Result<Bitmap, PrintFailure> {
    let mut decoder = png::Decoder::new(reader);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|_| PrintFailure::failed("Windows rendered an invalid PDF page"))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PrintFailure::failed("Windows PDF page is too large"))?;
    let mut source = vec![0; size];
    let info = reader
        .next_frame(&mut source)
        .map_err(|_| PrintFailure::failed("Windows could not decode a PDF page"))?;
    let width = i32::try_from(info.width)
        .map_err(|_| PrintFailure::failed("Windows PDF page is too wide"))?;
    let height = i32::try_from(info.height)
        .map_err(|_| PrintFailure::failed("Windows PDF page is too tall"))?;
    let source = &source[..info.buffer_size()];
    let stride = ((info.width as usize * 3) + 3) & !3;
    let total = stride
        .checked_mul(info.height as usize)
        .ok_or_else(|| PrintFailure::failed("Windows PDF page is too large"))?;
    let mut bgr = vec![0xff; total];
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Indexed => {
            return Err(PrintFailure::failed(
                "Windows PDF renderer returned an unsupported image format",
            ));
        }
    };
    for y in 0..info.height as usize {
        for x in 0..info.width as usize {
            let source_index = (y * info.width as usize + x) * channels;
            let target_index = y * stride + x * 3;
            let (red, green, blue) = match channels {
                1 | 2 => {
                    let value = source[source_index];
                    (value, value, value)
                }
                _ => (
                    source[source_index],
                    source[source_index + 1],
                    source[source_index + 2],
                ),
            };
            bgr[target_index] = blue;
            bgr[target_index + 1] = green;
            bgr[target_index + 2] = red;
        }
    }
    Ok(Bitmap { width, height, bgr })
}

pub(super) fn draw_bitmap(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    bitmap: &Bitmap,
    scaling: &str,
) -> Result<(), PrintFailure> {
    // SAFETY: hdc is a live device context from the caller, and the index constant is a valid GetDeviceCaps argument.
    let printable_width = unsafe { GetDeviceCaps(hdc, HORZRES as i32) };
    // SAFETY: hdc is a live device context from the caller, and the index constant is a valid GetDeviceCaps argument.
    let printable_height = unsafe { GetDeviceCaps(hdc, VERTRES as i32) };
    // SAFETY: hdc is a live device context from the caller, and the index constant is a valid GetDeviceCaps argument.
    let dpi_x = unsafe { GetDeviceCaps(hdc, LOGPIXELSX as i32) };
    // SAFETY: hdc is a live device context from the caller, and the index constant is a valid GetDeviceCaps argument.
    let dpi_y = unsafe { GetDeviceCaps(hdc, LOGPIXELSY as i32) };
    if printable_width <= 0 || printable_height <= 0 {
        return Err(PrintFailure::unsupported_options(
            "Windows printer has no printable page area",
        ));
    }
    let scale = page_scale(
        bitmap.width,
        bitmap.height,
        printable_width,
        printable_height,
        dpi_x,
        dpi_y,
        scaling,
    )?;
    let width = (f64::from(bitmap.width) * scale).round() as i32;
    let height = (f64::from(bitmap.height) * scale).round() as i32;
    let x = (printable_width - width) / 2;
    let y = (printable_height - height) / 2;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
    info.bmiHeader.biWidth = bitmap.width;
    info.bmiHeader.biHeight = -bitmap.height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 24;
    info.bmiHeader.biCompression = BI_RGB;
    // SAFETY: hdc is a live device context, and the mode constant is a valid SetStretchBltMode argument.
    unsafe {
        SetStretchBltMode(hdc, if scale < 1.0 { HALFTONE } else { COLORONCOLOR });
    }
    // SAFETY: hdc is a live device context, and bgr holds the pixel rows that info describes.
    let copied = unsafe {
        StretchDIBits(
            hdc,
            x,
            y,
            width,
            height,
            0,
            0,
            bitmap.width,
            bitmap.height,
            bitmap.bgr.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            windows_sys::Win32::Graphics::Gdi::SRCCOPY,
        )
    };
    if copied <= 0 {
        Err(PrintFailure::failed(
            "Windows could not draw a rendered PDF page",
        ))
    } else {
        Ok(())
    }
}

pub(super) fn page_scale(
    image_width: i32,
    image_height: i32,
    printable_width: i32,
    printable_height: i32,
    dpi_x: i32,
    dpi_y: i32,
    scaling: &str,
) -> Result<f64, PrintFailure> {
    if image_width <= 0
        || image_height <= 0
        || printable_width <= 0
        || printable_height <= 0
        || dpi_x <= 0
        || dpi_y <= 0
    {
        return Err(PrintFailure::unsupported_options(
            "Windows printer has invalid page metrics",
        ));
    }
    let fit = f64::min(
        f64::from(printable_width) / f64::from(image_width),
        f64::from(printable_height) / f64::from(image_height),
    );
    let actual = f64::min(f64::from(dpi_x), f64::from(dpi_y)) / f64::from(PDF_DPI);
    match scaling {
        "fit" => Ok(fit),
        "shrink" => Ok(fit.min(actual)),
        "actual" => Ok(actual),
        _ => Err(PrintFailure::unsupported_options(
            "Windows does not support the selected scaling mode",
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn image_destination(
    image_width: i32,
    image_height: i32,
    image_dpi_x: f64,
    image_dpi_y: f64,
    printable_width: i32,
    printable_height: i32,
    printer_dpi_x: i32,
    printer_dpi_y: i32,
    scaling: &str,
) -> Result<(i32, i32), PrintFailure> {
    if image_width <= 0
        || image_height <= 0
        || image_dpi_x <= 0.0
        || image_dpi_y <= 0.0
        || printable_width <= 0
        || printable_height <= 0
        || printer_dpi_x <= 0
        || printer_dpi_y <= 0
    {
        return Err(PrintFailure::unsupported_options(
            "Windows printer or image has invalid page metrics",
        ));
    }
    let actual_width = f64::from(image_width) * f64::from(printer_dpi_x) / image_dpi_x;
    let actual_height = f64::from(image_height) * f64::from(printer_dpi_y) / image_dpi_y;
    let fit = f64::min(
        f64::from(printable_width) / actual_width,
        f64::from(printable_height) / actual_height,
    );
    let scale = match scaling {
        "fit" => fit,
        "shrink" => fit.min(1.0),
        "actual" => 1.0,
        _ => {
            return Err(PrintFailure::unsupported_options(
                "Windows does not support the selected scaling mode",
            ));
        }
    };
    Ok((
        (actual_width * scale).round().max(1.0) as i32,
        (actual_height * scale).round().max(1.0) as i32,
    ))
}
