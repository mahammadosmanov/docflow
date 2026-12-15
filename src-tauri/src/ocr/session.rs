use super::*;

impl PdfOcrSession {
    #[cfg(target_os = "macos")]
    pub(super) fn open(path: &Path) -> Result<Self, OcrFailure> {
        use std::{os::unix::ffi::OsStrExt, ptr::NonNull};

        unsafe extern "C" {
            fn docflow_pdf_session_open(path: *const std::ffi::c_char) -> *mut std::ffi::c_void;
        }
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| OcrFailure::Document("PDF path contains NUL".to_string()))?;
        // SAFETY: path is a NUL-terminated C string that lives across the call; a null handle is rejected by NonNull::new below.
        let document = unsafe { docflow_pdf_session_open(path.as_ptr()) };
        Ok(Self {
            document: NonNull::new(document)
                .ok_or_else(|| OcrFailure::Document("PDFKit could not open the PDF".into()))?,
        })
    }

    #[cfg(target_os = "windows")]
    pub(super) fn open(path: &Path) -> Result<Self, OcrFailure> {
        let document =
            crate::windows_pdf::InMemoryPdf::open_path(path).map_err(OcrFailure::Document)?;
        Ok(Self { document })
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub(super) fn open(_path: &Path) -> Result<Self, OcrFailure> {
        Ok(Self {})
    }

    #[cfg(target_os = "macos")]
    pub(super) fn page_text(&self, _path: &Path, page_index: usize) -> Result<String, OcrFailure> {
        use std::ffi::{CStr, c_char};

        unsafe extern "C" {
            fn docflow_pdf_session_page_text(
                document: *mut std::ffi::c_void,
                page_index: usize,
                output: *mut *mut c_char,
            ) -> i32;
            fn docflow_pdfkit_free(value: *mut c_char);
        }
        let mut output = std::ptr::null_mut();
        // SAFETY: the document handle is live for this session, and output is a writable out-pointer owned by the bridge.
        let status = unsafe {
            docflow_pdf_session_page_text(self.document.as_ptr(), page_index, &mut output)
        };
        if status != 0 || output.is_null() {
            return Err(OcrFailure::Document(format!(
                "PDFKit could not read page {} ({status})",
                page_index + 1
            )));
        }
        // SAFETY: status was checked above, so output is a NUL-terminated string allocated by the bridge and freed below.
        let text = unsafe { CStr::from_ptr(output) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: output came from the bridge and is freed exactly once here, after its contents were copied.
        unsafe { docflow_pdfkit_free(output) };
        Ok(text)
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn page_text(&self, path: &Path, page_index: usize) -> Result<String, OcrFailure> {
        page_text(path, page_index)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn render_page_gray(
        &self,
        path: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<GrayImage, String> {
        self.render_page_gray_with_kind(path, dpi, page_index)
            .map(|(image, _)| image)
    }

    #[cfg(target_os = "macos")]
    fn render_page_gray_with_kind(
        &self,
        _path: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<(GrayImage, bool), String> {
        use std::slice;

        unsafe extern "C" {
            fn docflow_pdf_session_render_page_gray_bytes(
                document: *mut std::ffi::c_void,
                dpi: i32,
                page_index: usize,
                output: *mut *mut u8,
                output_length: *mut usize,
                width: *mut usize,
                height: *mut usize,
                output_kind: *mut i32,
            ) -> i32;
        }

        let mut output = std::ptr::null_mut();
        let mut output_length = 0;
        let mut width = 0;
        let mut height = 0;
        let mut output_kind = 0;
        // SAFETY: output pointers are writable for the duration of the bridge call, and the
        // document handle remains live for this session.
        let status = unsafe {
            docflow_pdf_session_render_page_gray_bytes(
                self.document.as_ptr(),
                dpi,
                page_index,
                &mut output,
                &mut output_length,
                &mut width,
                &mut height,
                &mut output_kind,
            )
        };
        struct PdfKitBuffer(*mut u8);
        impl Drop for PdfKitBuffer {
            fn drop(&mut self) {
                unsafe extern "C" {
                    fn docflow_pdfkit_free_bytes(value: *mut u8);
                }
                if !self.0.is_null() {
                    // SAFETY: this pointer is owned by the PDFKit bridge and freed once here.
                    unsafe { docflow_pdfkit_free_bytes(self.0) };
                }
            }
        }
        let _buffer = PdfKitBuffer(output);
        if status != 0 {
            return Err(format!("PDFKit render failed ({status})"));
        }
        if output.is_null() {
            return Err("PDFKit returned empty render data".to_string());
        }
        if output_length == 0 || output_length > 100_000_000 {
            return Err("PDFKit render data exceeds the byte limit".to_string());
        }

        // SAFETY: successful bridge calls return a buffer of output_length bytes, freed by _buffer.
        let bytes = unsafe { slice::from_raw_parts(output, output_length) };
        match output_kind {
            1 => {
                let pixel_count = width
                    .checked_mul(height)
                    .filter(|count| *count > 0 && *count <= 100_000_000)
                    .ok_or_else(|| {
                        "PDFKit grayscale dimensions exceed the pixel limit".to_string()
                    })?;
                if output_length != pixel_count {
                    return Err("PDFKit grayscale byte count does not match dimensions".to_string());
                }
                Ok((
                    GrayImage {
                        width,
                        height,
                        pixels: bytes.to_vec(),
                    },
                    true,
                ))
            }
            2 => super::read_png_gray_bytes(bytes).map(|image| (image, false)),
            _ => Err("PDFKit returned an unknown render format".to_string()),
        }
    }

    #[cfg(target_os = "windows")]
    pub(super) fn render_page_gray(
        &self,
        _path: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<GrayImage, String> {
        let page_index = u32::try_from(page_index)
            .map_err(|_| "Windows PDF page index is out of range".to_string())?;
        let bytes = self.document.render_page_png_bytes(dpi, page_index)?;
        super::read_png_gray_bytes(&bytes)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub(super) fn render_page_gray(
        &self,
        path: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<GrayImage, String> {
        let temporary = tempfile::tempdir().map_err(|error| format!("OCR render temp: {error}"))?;
        let rendered = temporary.path().join("page.png");
        self.render_page_png(path, &rendered, dpi, page_index)?;
        super::read_png_gray(&rendered)
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn render_page_png(
        &self,
        _path: &Path,
        output: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<(), String> {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};

        unsafe extern "C" {
            fn docflow_pdf_session_render_page(
                document: *mut std::ffi::c_void,
                output: *const std::ffi::c_char,
                dpi: i32,
                page_index: usize,
            ) -> i32;
        }
        let output = CString::new(output.as_os_str().as_bytes())
            .map_err(|_| "image path contains NUL".to_string())?;
        // SAFETY: the document handle is live, and output is a NUL-terminated path that lives across the call.
        let status = unsafe {
            docflow_pdf_session_render_page(
                self.document.as_ptr(),
                output.as_ptr(),
                dpi,
                page_index,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("PDFKit render failed ({status})"))
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub(super) fn render_page_png(
        &self,
        path: &Path,
        output: &Path,
        dpi: i32,
        page_index: usize,
    ) -> Result<(), String> {
        render_page_png(path, output, dpi, page_index)
    }
}

#[cfg(target_os = "macos")]
impl Drop for PdfOcrSession {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn docflow_pdf_session_close(document: *mut std::ffi::c_void);
        }
        // SAFETY: the document handle was created by docflow_pdf_session_open and is closed exactly once, in Drop.
        unsafe { docflow_pdf_session_close(self.document.as_ptr()) };
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn make_fixture_pdf(directory: &Path, color_type: png::ColorType, pixels: &[u8]) -> PathBuf {
        let input = directory.join("fixture.png");
        let output = directory.join("fixture.pdf");
        let file = fs::File::create(&input).expect("fixture PNG create");
        let mut encoder = png::Encoder::new(file, 32, 24);
        encoder.set_color(color_type);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("fixture PNG header");
        writer.write_image_data(pixels).expect("fixture PNG pixels");
        drop(writer);

        unsafe extern "C" {
            fn docflow_pdf_from_png(
                input: *const std::ffi::c_char,
                output: *const std::ffi::c_char,
            ) -> i32;
        }
        use std::os::unix::ffi::OsStrExt;
        let output_path = output.clone();
        let input = std::ffi::CString::new(input.as_os_str().as_bytes()).unwrap();
        let output = std::ffi::CString::new(output.as_os_str().as_bytes()).unwrap();
        // SAFETY: both paths are NUL-terminated and live across the bridge call.
        let status = unsafe { docflow_pdf_from_png(input.as_ptr(), output.as_ptr()) };
        assert_eq!(status, 0);
        output_path
    }

    #[test]
    fn gray_render_matches_legacy_png_decode() {
        let temporary = tempfile::tempdir().unwrap();
        let pixels = (0..(32 * 24))
            .map(|index| (index % 32) as u8 * 8)
            .collect::<Vec<_>>();
        let pdf_path = make_fixture_pdf(temporary.path(), png::ColorType::Grayscale, &pixels);
        let session = PdfOcrSession::open(&pdf_path).unwrap();
        let actual = session.render_page_gray(&pdf_path, 150, 0).unwrap();
        let legacy_png = temporary.path().join("legacy.png");
        session
            .render_page_png(&pdf_path, &legacy_png, 150, 0)
            .unwrap();
        let expected = super::super::read_png_gray(&legacy_png).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn rgb_gray_render_matches_legacy_png_and_uses_bitmap_fast_path() {
        let temporary = tempfile::tempdir().unwrap();
        let pixels = (0..(32 * 24))
            .flat_map(|index| {
                [
                    (index * 37 % 256) as u8,
                    (index * 73 % 256) as u8,
                    (index * 109 % 256) as u8,
                ]
            })
            .collect::<Vec<_>>();
        let pdf_path = make_fixture_pdf(temporary.path(), png::ColorType::Rgb, &pixels);
        let session = PdfOcrSession::open(&pdf_path).unwrap();
        let (actual, used_fast_path) = session
            .render_page_gray_with_kind(&pdf_path, 150, 0)
            .unwrap();
        let legacy_png = temporary.path().join("legacy.png");
        session
            .render_page_png(&pdf_path, &legacy_png, 150, 0)
            .unwrap();
        let expected = super::super::read_png_gray(&legacy_png).unwrap();
        assert!(
            used_fast_path,
            "opaque RGB bitmap fast path was not reached"
        );
        assert_eq!(actual, expected);
    }

    #[test]
    fn gray_render_preserves_native_errors() {
        let temporary = tempfile::tempdir().unwrap();
        let pixels = (0..(32 * 24))
            .map(|index| (index % 32) as u8 * 8)
            .collect::<Vec<_>>();
        let pdf_path = make_fixture_pdf(temporary.path(), png::ColorType::Grayscale, &pixels);
        let session = PdfOcrSession::open(&pdf_path).unwrap();
        assert_eq!(
            session.render_page_gray(&pdf_path, 71, 0).unwrap_err(),
            "PDFKit render failed (-1)"
        );
        assert_eq!(
            session.render_page_gray(&pdf_path, 150, 1).unwrap_err(),
            "PDFKit render failed (-2)"
        );
    }
}
