//! Identity of a configuration file, used to avoid deleting a replacement.
use std::fs::File;
use std::io;

#[cfg(unix)]
pub fn identity(file: &File) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    use std::time::UNIX_EPOCH;
    let metadata = file.metadata()?;
    let birth = metadata
        .created()?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| io::Error::other("file creation time precedes epoch"))?;
    Ok(format!(
        "unix:{}:{}:{}",
        metadata.dev(),
        metadata.ino(),
        birth.as_nanos()
    ))
}

#[cfg(windows)]
pub fn identity(file: &File) -> io::Result<String> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    #[derive(Default)]
    struct FileInformation {
        attributes: u32,
        creation_low: u32,
        creation_high: u32,
        access_low: u32,
        access_high: u32,
        write_low: u32,
        write_high: u32,
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(
            handle: *mut std::ffi::c_void,
            info: *mut FileInformation,
        ) -> i32;
    }
    let mut info = FileInformation::default();
    // SAFETY: the open File owns a valid handle, and info points to a correctly
    // laid out writable BY_HANDLE_FILE_INFORMATION for the duration of the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(format!(
        "windows:{}:{}:{}:{}:{}",
        info.volume, info.index_high, info.index_low, info.creation_high, info.creation_low
    ))
}

#[cfg(not(any(unix, windows)))]
pub fn identity(_file: &File) -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file identity is unavailable",
    ))
}
