//! Windows printing helpers split out of printing.rs.
use super::*;

pub(super) fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(super) fn safe_extension(extension: &str) -> bool {
    !extension.is_empty()
        && extension.len() <= 16
        && extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

pub(super) fn display_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("document")
        .to_string()
}

pub(super) fn wide(value: &str) -> Vec<u16> {
    wide_os(OsStr::new(value))
}

pub(super) fn wide_os(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

pub(super) fn wide_buffer_to_string(buffer: &[u16]) -> Option<String> {
    let length = buffer.iter().position(|value| *value == 0)?;
    if length == 0 {
        None
    } else {
        Some(String::from_utf16_lossy(&buffer[..length]))
    }
}

pub(super) unsafe fn wide_ptr_to_string(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    // SAFETY: the caller guarantees pointer is readable up to a NUL terminator, and the loop stops at 32_768 units.
    while length < 32_768 && unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    if length == 0 || length == 32_768 {
        None
    } else {
        // SAFETY: the first length units were read above and stay within the same allocation.
        Some(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(pointer, length)
        }))
    }
}
