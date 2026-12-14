#![allow(unused_imports)]
use super::*;

#[cfg(unix)]
pub(super) struct PlatformDirectory(File);

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
pub(super) fn unix_errno_pointer() -> *mut libc::c_int {
    // SAFETY: __error returns this thread's errno location, valid for the thread's lifetime.
    unsafe { libc::__error() }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(super) fn unix_errno_pointer() -> *mut libc::c_int {
    // SAFETY: __errno_location returns this thread's errno location, valid for the thread's lifetime.
    unsafe { libc::__errno_location() }
}

#[cfg(unix)]
pub(super) fn set_unix_errno(value: libc::c_int) {
    // SAFETY: the pointer addresses this thread's errno slot, which is valid to write.
    unsafe { *unix_errno_pointer() = value };
}

#[cfg(unix)]
pub(super) fn unix_errno() -> libc::c_int {
    // SAFETY: reads the same per-thread errno slot on the calling thread.
    unsafe { *unix_errno_pointer() }
}

#[cfg(unix)]
impl PlatformDirectory {
    pub(super) fn open_ambient(path: &Path, _access: DirectoryAccess) -> io::Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;

        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(path)
            .map(Self)
    }

    pub(super) fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    pub(super) fn metadata(&self) -> io::Result<std::fs::Metadata> {
        self.0.metadata()
    }

    pub(super) fn entry_names(&self) -> io::Result<Vec<OsString>> {
        self.entries(usize::MAX, |name, _| name)
    }

    pub(super) fn entries<T>(
        &self,
        limit: usize,
        map: impl Fn(OsString, EntryKind) -> T,
    ) -> io::Result<Vec<T>> {
        use std::os::fd::AsRawFd;

        let dot = c".";
        // SAFETY: self.0 is a live directory fd, and dot is a NUL-terminated string that outlives the call.
        let duplicated = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                dot.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if duplicated < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: duplicated is a fresh directory fd; fdopendir takes ownership of it on success.
        let stream = unsafe { libc::fdopendir(duplicated) };
        if stream.is_null() {
            // SAFETY: fdopendir failed, so duplicated is still owned here and is closed exactly once.
            unsafe { libc::close(duplicated) };
            return Err(io::Error::last_os_error());
        }
        struct DirectoryStream(*mut libc::DIR);
        impl Drop for DirectoryStream {
            fn drop(&mut self) {
                // SAFETY: stream came from fdopendir and is closed exactly once, when the wrapper drops.
                unsafe { libc::closedir(self.0) };
            }
        }
        let stream = DirectoryStream(stream);
        let mut names = Vec::new();
        loop {
            set_unix_errno(0);
            // SAFETY: stream is a live DIR* owned by DirectoryStream and is read only on this thread.
            let entry = unsafe { libc::readdir(stream.0) };
            if entry.is_null() {
                let errno = unix_errno();
                if errno == 0 {
                    break;
                }
                return Err(io::Error::from_raw_os_error(errno));
            }
            // SAFETY: readdir returned a non-null entry whose d_name is NUL-terminated; the name is copied before the next readdir.
            let name = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) };
            if name.to_bytes() == b"." || name.to_bytes() == b".." {
                continue;
            }
            use std::os::unix::ffi::OsStringExt;
            // SAFETY: this is the same live readdir record as the name above.
            let kind = match unsafe { (*entry).d_type } {
                libc::DT_REG => EntryKind::File,
                libc::DT_DIR => EntryKind::Directory,
                _ => EntryKind::Other,
            };
            names.push(map(OsString::from_vec(name.to_bytes().to_vec()), kind));
            if names.len() >= limit {
                break;
            }
        }
        Ok(names)
    }

    pub(super) fn identity(&self) -> io::Result<FilesystemObjectIdentity> {
        use std::os::unix::fs::MetadataExt;

        let metadata = self.0.metadata()?;
        Ok(FilesystemObjectIdentity::Unix {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }

    pub(super) fn open_dir_no_follow(
        &self,
        name: &OsStr,
        _access: DirectoryAccess,
    ) -> io::Result<Self> {
        let name = unix_name(name)?;
        // SAFETY: self.0 is a live directory fd, and name is a NUL-terminated path checked by unix_name.
        let descriptor = unsafe {
            libc::openat(
                std::os::fd::AsRawFd::as_raw_fd(&self.0),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if descriptor < 0 {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: descriptor is a fresh fd this value takes ownership of; the failure branch above handled errors.
            Ok(Self(unsafe {
                std::os::fd::FromRawFd::from_raw_fd(descriptor)
            }))
        }
    }

    pub(super) fn open_file_no_follow(&self, name: &OsStr, mutable: bool) -> io::Result<File> {
        let name = unix_name(name)?;
        let access = if mutable {
            libc::O_RDWR
        } else {
            libc::O_RDONLY
        };
        // SAFETY: self.0 is a live directory fd, and name is a NUL-terminated path checked by unix_name.
        let descriptor = unsafe {
            libc::openat(
                std::os::fd::AsRawFd::as_raw_fd(&self.0),
                name.as_ptr(),
                // A regular file may have been replaced by a FIFO after enumeration.
                access | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if descriptor < 0 {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: descriptor is a fresh fd this file takes ownership of; the failure branch above handled errors.
            Ok(unsafe { std::os::fd::FromRawFd::from_raw_fd(descriptor) })
        }
    }

    pub(super) fn create_file_new(&self, name: &OsStr) -> io::Result<File> {
        let name = unix_name(name)?;
        // SAFETY: self.0 is a live directory fd, and name is NUL-terminated; O_EXCL makes this open only a newly created file.
        let descriptor = unsafe {
            libc::openat(
                std::os::fd::AsRawFd::as_raw_fd(&self.0),
                name.as_ptr(),
                libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if descriptor < 0 {
            Err(io::Error::last_os_error())
        } else {
            // SAFETY: descriptor is a fresh fd this file takes ownership of; the failure branch above handled errors.
            Ok(unsafe { std::os::fd::FromRawFd::from_raw_fd(descriptor) })
        }
    }

    pub(super) fn create_dir(&self, name: &OsStr) -> io::Result<()> {
        let name = unix_name(name)?;
        // SAFETY: self.0 is a live directory fd, and name is NUL-terminated; mkdirat creates only inside that directory.
        if unsafe {
            libc::mkdirat(
                std::os::fd::AsRawFd::as_raw_fd(&self.0),
                name.as_ptr(),
                0o755,
            )
        } == 0
        {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(super) fn create_dir_identified(
        &self,
        name: &OsStr,
    ) -> io::Result<Option<FilesystemObjectIdentity>> {
        self.create_dir(name)?;
        Ok(self
            .open_dir_no_follow(name, DirectoryAccess::ReadWrite)
            .and_then(|directory| directory.identity())
            .ok())
    }

    pub(super) fn remove_file(&self, name: &OsStr) -> io::Result<()> {
        self.unlink(name, 0)
    }

    pub(super) fn remove_dir(&self, name: &OsStr) -> io::Result<()> {
        self.unlink(name, libc::AT_REMOVEDIR)
    }

    pub(super) fn unlink(&self, name: &OsStr, flags: i32) -> io::Result<()> {
        let name = unix_name(name)?;
        // SAFETY: self.0 is a live directory fd, and name is NUL-terminated; flags selects file or directory removal.
        if unsafe {
            libc::unlinkat(
                std::os::fd::AsRawFd::as_raw_fd(&self.0),
                name.as_ptr(),
                flags,
            )
        } == 0
        {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(super) fn rename(
        &self,
        source: &OsStr,
        destination_dir: &Self,
        destination: &OsStr,
        replace: bool,
    ) -> io::Result<()> {
        let source = unix_name(source)?;
        let destination = unix_name(destination)?;
        let source_fd = std::os::fd::AsRawFd::as_raw_fd(&self.0);
        let destination_fd = std::os::fd::AsRawFd::as_raw_fd(&destination_dir.0);
        let result = if replace {
            // SAFETY: both directory descriptors are live and both names are NUL-terminated; the kernel reads them only during the call.
            unsafe {
                libc::renameat(
                    source_fd,
                    source.as_ptr(),
                    destination_fd,
                    destination.as_ptr(),
                )
            }
        } else {
            rename_at_no_replace(source_fd, &source, destination_fd, &destination)
        };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(super) fn sync_all(&self) -> io::Result<()> {
        injected_directory_sync_failure()?;
        self.0.sync_all()
    }
}

#[cfg(target_os = "macos")]
pub(super) fn rename_at_no_replace(
    source_fd: i32,
    source: &std::ffi::CString,
    destination_fd: i32,
    destination: &std::ffi::CString,
) -> i32 {
    // SAFETY: both directory descriptors are live and both names are NUL-terminated, as for renameat.
    unsafe {
        libc::renameatx_np(
            source_fd,
            source.as_ptr(),
            destination_fd,
            destination.as_ptr(),
            libc::RENAME_EXCL,
        )
    }
}

#[cfg(target_os = "linux")]
pub(super) fn rename_at_no_replace(
    source_fd: i32,
    source: &std::ffi::CString,
    destination_fd: i32,
    destination: &std::ffi::CString,
) -> i32 {
    // SAFETY: the syscall reads only the two live descriptors and NUL-terminated names, with the given flags.
    unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            source_fd,
            source.as_ptr(),
            destination_fd,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        ) as i32
    }
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub(super) fn rename_at_no_replace(
    source_fd: i32,
    source: &std::ffi::CString,
    destination_fd: i32,
    destination: &std::ffi::CString,
) -> i32 {
    // SAFETY: both directory descriptors are live and both names are NUL-terminated, as for renameat.
    let linked = unsafe {
        libc::linkat(
            source_fd,
            source.as_ptr(),
            destination_fd,
            destination.as_ptr(),
            0,
        )
    };
    if linked != 0 {
        return linked;
    }
    // SAFETY: source_fd is still live and source is NUL-terminated.
    unsafe { libc::unlinkat(source_fd, source.as_ptr(), 0) }
}

#[cfg(unix)]
pub(super) fn unix_name(name: &OsStr) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;

    if name.is_empty() || name.as_bytes().contains(&0) || name == OsStr::new(".") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid capability-relative name",
        ));
    }
    std::ffi::CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "name contains NUL"))
}
