//! Windows installation directory validation, user SID lookup, and ACL sealing.
use std::{
    ffi::OsStr,
    fs,
    os::windows::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HLOCAL, LocalFree},
        Security::{
            ACL, Authorization::*, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl,
            GetTokenInformation, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TEMPORARY,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_DELETE_ON_CLOSE, FILE_GENERIC_WRITE,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileAttributesW,
            GetVolumeInformationW, OPEN_EXISTING,
        },
        System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcessToken},
    },
    core::{BOOL, PCWSTR, PWSTR},
};

const FILE_PERSISTENT_ACLS: u32 = 0x0000_0008;
const WRITE_DAC_MASK: u32 = 0x0004_0000;
const DELETE_MASK: u32 = 0x0001_0000;

pub(crate) fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

pub(crate) fn normalize_abs(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn root_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => out.push(comp.as_os_str()),
            _ => break,
        }
    }
    out
}

pub(crate) fn current_user_sid() -> Result<String, String> {
    let mut token = windows::Win32::Foundation::HANDLE::default();
    // SAFETY: current process pseudo-handle and initialized output token handle.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|_| "Cannot identify installation user".to_owned())?;
    let mut size = 0u32;
    // SAFETY: first call queries required TokenUser buffer size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut size) };
    let mut bytes = vec![0u8; size as usize];
    // SAFETY: buffer has queried capacity; token is closed unconditionally below.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(bytes.as_mut_ptr().cast()),
            size,
            &mut size,
        )
    };
    // SAFETY: token was opened above.
    unsafe {
        let _ = CloseHandle(token);
    }
    ok.map_err(|_| "Cannot read user identity".to_owned())?;
    if bytes.len() < std::mem::size_of::<TOKEN_USER>() {
        return Err("Cannot read user identity".into());
    }
    // SAFETY: GetTokenInformation succeeded with TokenUser layout.
    let sid = unsafe { (*(bytes.as_ptr().cast::<TOKEN_USER>())).User.Sid };
    let mut text = PWSTR::null();
    // SAFETY: sid points into live `bytes`; ConvertSidToStringSidW allocates `text`.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }
        .map_err(|_| "Invalid user identity".to_owned())?;
    // SAFETY: `text` is NUL-terminated UTF-16 allocated by LocalAlloc.
    let result = unsafe { text.to_string() }.map_err(|_| "Invalid user identity".to_owned());
    // SAFETY: `text` was allocated by ConvertSidToStringSidW.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
    }
    result
}

fn has_app_executable(dir: &Path) -> bool {
    dir.join("InputFlux.exe").exists() || dir.join("PulseTrace.exe").exists()
}

pub(crate) fn check_install_path(directory: &Path) -> Result<(), String> {
    let path = normalize_abs(directory);
    let root = root_path(&path);
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
    if path == root
        || name.eq_ignore_ascii_case("Program Files")
        || name.eq_ignore_ascii_case("Windows")
    {
        return Err("Choose a dedicated PulseTrace directory".into());
    }
    let drive = wide(root.as_os_str());
    let mut flags = 0u32;
    // SAFETY: valid NUL-terminated root path and initialized flags output.
    let vol_ok = unsafe {
        GetVolumeInformationW(
            PCWSTR(drive.as_ptr()),
            None,
            None,
            None,
            Some(&mut flags),
            None,
        )
    }
    .is_ok();
    if !vol_ok || (flags & FILE_PERSISTENT_ACLS) == 0 {
        return Err(
            "Installation requires an available local filesystem with persistent ACL support"
                .into(),
        );
    }
    if has_app_executable(&path) {
        let wide_path = wide(path.as_os_str());
        // SAFETY: valid path; opens directory handle solely to test WRITE_DAC access.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide_path.as_ptr()),
                WRITE_DAC_MASK,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        };
        let Ok(handle) = handle else {
            return Err("Cannot update installation permissions; choose another directory or explicitly run the installer with the required rights".into());
        };
        // SAFETY: handle opened above.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Ok(());
    }
    if path.exists() {
        let entries = fs::read_dir(&path).map_err(|_| {
            "Choose an empty application directory or an existing PulseTrace installation"
                .to_owned()
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_name().eq_ignore_ascii_case("data") {
                return Err(
                    "Choose an empty application directory or an existing PulseTrace installation"
                        .into(),
                );
            }
        }
    }
    fs::create_dir_all(&path).map_err(|_| {
        "Installation directory is not writable; choose another location or explicitly authorize an elevated installation"
            .to_owned()
    })?;
    // SAFETY: process ID query has no prerequisites.
    let pid = unsafe { GetCurrentProcessId() };
    let probe = path.join(format!(".pulsetrace-write-test-{pid}"));
    let wide_probe = wide(probe.as_os_str());
    // SAFETY: creates a temporary delete-on-close probe file to verify write access.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide_probe.as_ptr()),
            FILE_GENERIC_WRITE.0 | DELETE_MASK,
            Default::default(),
            None,
            CREATE_NEW,
            FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE,
            None,
        )
    };
    let Ok(handle) = handle else {
        return Err("Installation directory is not writable; choose another location or explicitly authorize an elevated installation".into());
    };
    // SAFETY: handle opened above.
    unsafe {
        let _ = CloseHandle(handle);
    }
    Ok(())
}

fn apply_acl(path: &Path, sddl: &str) -> Result<(), String> {
    let mut wide_path = wide(path.as_os_str());
    // SAFETY: valid NUL-terminated path.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide_path.as_ptr())) };
    if attrs != u32::MAX && (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
        return Err("Refusing to change permissions through a reparse point".into());
    }
    let wide_sddl = wide(OsStr::new(sddl));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid SDDL string; descriptor freed unconditionally below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(wide_sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|_| "Cannot build installation ACL".to_owned())?;
    let mut present = BOOL(0);
    let mut defaulted = BOOL(0);
    let mut acl: *mut ACL = std::ptr::null_mut();
    // SAFETY: descriptor was created above and remains alive through SetNamedSecurityInfoW.
    let dacl_ok =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) };
    let rc = if dacl_ok.is_ok() {
        // SAFETY: `wide_path` is mutable NUL-terminated UTF-16; `acl` borrows from `descriptor`.
        unsafe {
            SetNamedSecurityInfoW(
                PWSTR(wide_path.as_mut_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(acl),
                None,
            )
        }
    } else {
        windows::Win32::Foundation::WIN32_ERROR(1)
    };
    // SAFETY: descriptor allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    if rc != ERROR_SUCCESS {
        return Err(format!(
            "Cannot secure installation directory; choose a writable location or run the installer with the required permissions. Win32 {}",
            rc.0
        ));
    }
    Ok(())
}

fn walk_seal(root: &Path, dir: &Path, program_acl: &str, data_acl: &str) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if dir == root && entry.file_name().eq_ignore_ascii_case("data") {
            continue;
        }
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_dir() && !file_type.is_symlink() {
            walk_seal(root, &path, program_acl, data_acl)?;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let ext = path.extension().and_then(OsStr::to_str).unwrap_or("");
        let uninstall_record =
            name_str.to_ascii_lowercase().starts_with("unins") && ext.eq_ignore_ascii_case("dat");
        apply_acl(
            &path,
            if uninstall_record {
                data_acl
            } else {
                program_acl
            },
        )?;
    }
    Ok(())
}

pub(crate) fn set_install_permissions(app: &Path, sid: &str, unlock: bool) -> Result<(), String> {
    let wide_sid = wide(OsStr::new(sid));
    let mut parsed = PSID::default();
    // SAFETY: validates SID syntax and frees the allocated SID immediately.
    unsafe { ConvertStringSidToSidW(PCWSTR(wide_sid.as_ptr()), &mut parsed) }
        .map_err(|_| "Invalid original-user SID".to_owned())?;
    // SAFETY: `parsed` was allocated by ConvertStringSidToSidW.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(parsed.0)));
    }
    let root = fs::canonicalize(normalize_abs(app)).unwrap_or_else(|_| normalize_abs(app));
    let root = strip_verbatim(root);
    if root == root_path(&root) || !has_app_executable(&root) {
        return Err("Permissions can only be set on an InputFlux installation".into());
    }
    let perm = if unlock { "0x1301bf" } else { "GRGX" };
    let program_acl = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;{perm};;;{sid})");
    let data_acl = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;{sid})");
    // Children first: the program directory is sealed only after all updates are complete.
    walk_seal(&root, &root, &program_acl, &data_acl)?;
    apply_acl(&root, &program_acl)?;
    let data = root.join("data");
    if data.exists() {
        apply_acl(&data, &data_acl)?;
    }
    Ok(())
}

pub(crate) fn strip_verbatim(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        if let Some(unc) = stripped.strip_prefix("UNC\\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        return PathBuf::from(stripped);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_path_accepts_empty_and_existing_app_dirs() {
        // SAFETY: current process ID query has no prerequisites.
        let pid = unsafe { GetCurrentProcessId() };
        let base = std::env::temp_dir().join(format!("inputflux-sec-test-{pid}"));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let empty = base.join("fresh");
        assert!(check_install_path(&empty).is_ok());

        let with_inputflux = base.join("existing-new");
        fs::create_dir_all(&with_inputflux).unwrap();
        fs::write(with_inputflux.join("InputFlux.exe"), b"stub").unwrap();
        fs::write(with_inputflux.join("other.dll"), b"stub").unwrap();
        assert!(check_install_path(&with_inputflux).is_ok());

        let with_legacy = base.join("existing-old");
        fs::create_dir_all(&with_legacy).unwrap();
        fs::write(with_legacy.join("PulseTrace.exe"), b"stub").unwrap();
        fs::write(with_legacy.join("other.dll"), b"stub").unwrap();
        assert!(check_install_path(&with_legacy).is_ok());

        let unrelated = base.join("unrelated");
        fs::create_dir_all(&unrelated).unwrap();
        fs::write(unrelated.join("notes.txt"), b"hello").unwrap();
        assert!(check_install_path(&unrelated).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
