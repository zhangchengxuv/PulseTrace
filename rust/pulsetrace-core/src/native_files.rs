#[cfg(windows)]
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
use std::{fs, io::Write, path::Path};

#[cfg(all(windows, feature = "sqlite"))]
pub fn publish_file(from: &Path, to: &Path, replace: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
        }
        let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: both terminated UTF-16 paths live for the synchronous move.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 8 | u32::from(replace)) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        if !replace && to.exists() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(from, to)
    }
}

pub fn atomic_write(
    path: &Path,
    bytes: &[u8],
    stage: &str,
    flush: &str,
    publish: &str,
) -> Result<(), String> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = Path::new(&temp);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    options.share_mode(0).custom_flags(0x80000000);
    let mut file = options
        .open(temp)
        .map_err(|e| format!("{stage}; Win32={}", e.raw_os_error().unwrap_or(0)))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("{flush}; Win32={}", e.raw_os_error().unwrap_or(0)))?;
    drop(file);
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
            fn GetLastError() -> u32;
        }
        let from: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: both paths are terminated UTF-16 buffers that remain alive for
        // the synchronous Windows atomic replace; no handles or pointers escape.
        unsafe {
            if MoveFileExW(from.as_ptr(), to.as_ptr(), 9) == 0 {
                return Err(format!("{publish}; Win32={}", GetLastError()));
            }
        }
    }
    #[cfg(not(windows))]
    fs::rename(temp, path)
        .map_err(|e| format!("{publish}; OS={}", e.raw_os_error().unwrap_or(0)))?;
    Ok(())
}
