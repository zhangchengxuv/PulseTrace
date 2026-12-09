//! SCM management is reachable only through the separately launched installation
//! CLI. The service pipe exposes none of these operations.
use crate::{
    collector::{legacy_service_name, service_name},
    collector_protocol::identifier,
    collector_security::{Answer, secure_program, valid_sid},
};
use std::{
    mem::size_of,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::ERROR_SERVICE_DOES_NOT_EXIST,
        Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
        },
        System::{Com::CoTaskMemFree, Services::*},
        UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::PCWSTR,
};
struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: this owner closes only a successful SCM API handle.
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn protected_executable(id: &str) -> Answer<PathBuf> {
    // SAFETY: system-resolved folder, not an environment variable or client path.
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }
        .map_err(|_| "COLLECTOR_INSTALL_PATH")?;
    // SAFETY: shell returns a terminated allocated string, copied before freeing.
    let text = unsafe { folder.to_string() };
    // SAFETY: free the exact allocation returned by the shell.
    unsafe {
        CoTaskMemFree(Some(folder.0.cast()));
    }
    let root = PathBuf::from(text.map_err(|_| "COLLECTOR_INSTALL_PATH")?);
    let expected = root
        .join("InputFlux Collector")
        .join(id.to_ascii_lowercase())
        .join("InputFluxCollector.exe");
    let actual = std::env::current_exe().map_err(|_| "COLLECTOR_INSTALL_PATH")?;
    if !actual
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected.to_string_lossy())
    {
        return Err("COLLECTOR_INSTALL_PATH".into());
    }
    let mut next = Some(expected.as_path());
    while let Some(path) = next {
        let text: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: terminated path is retained for this synchronous attribute query.
        let flags = unsafe { GetFileAttributesW(PCWSTR(text.as_ptr())) };
        if flags == INVALID_FILE_ATTRIBUTES || flags & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err("COLLECTOR_INSTALL_PATH".into());
        }
        if path == root {
            break;
        }
        next = path.parent();
    }
    Ok(expected)
}
use std::os::windows::ffi::OsStrExt;
fn command(path: &Path, id: &str, owner: &str) -> String {
    format!(
        "\"{}\" --service {} {}",
        path.display(),
        id.to_ascii_lowercase(),
        owner
    )
}
fn status(service: &Service) -> Answer<SERVICE_STATUS_PROCESS> {
    let mut result = SERVICE_STATUS_PROCESS::default();
    // SAFETY: initialized aligned status is exclusively lent as a byte output.
    let buffer = unsafe {
        std::slice::from_raw_parts_mut(
            (&mut result as *mut SERVICE_STATUS_PROCESS).cast(),
            size_of::<SERVICE_STATUS_PROCESS>(),
        )
    };
    let mut needed = 0;
    // SAFETY: exact-sized status buffer and owned query-capable service handle.
    unsafe { QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, Some(buffer), &mut needed) }
        .map_err(|_| "COLLECTOR_SERVICE_QUERY")?;
    Ok(result)
}
fn verify(service: &Service, expected: &str) -> Answer<()> {
    let mut needed = 0;
    // SAFETY: first query obtains size only, without a destination.
    unsafe {
        let _ = QueryServiceConfigW(service.0, None, 0, &mut needed);
    }
    if needed < size_of::<QUERY_SERVICE_CONFIGW>() as u32 || needed > 65536 {
        return Err("COLLECTOR_SERVICE_IDENTITY".into());
    }
    let mut buffer = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
    let config = buffer.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
    // SAFETY: aligned allocation covers the requested configuration capacity.
    unsafe { QueryServiceConfigW(service.0, Some(config), needed, &mut needed) }
        .map_err(|_| "COLLECTOR_SERVICE_IDENTITY")?;
    // SAFETY: successful API initializes header and terminated in-buffer strings.
    let config = unsafe { &*config };
    // SAFETY: string remains borrowed from the live configuration allocation.
    let image =
        unsafe { config.lpBinaryPathName.to_string() }.map_err(|_| "COLLECTOR_SERVICE_IDENTITY")?;
    // SAFETY: same owned, live Windows configuration buffer.
    let account = unsafe { config.lpServiceStartName.to_string() }
        .map_err(|_| "COLLECTOR_SERVICE_IDENTITY")?;
    if !image.eq_ignore_ascii_case(expected)
        || !account.eq_ignore_ascii_case("LocalSystem")
        || config.dwServiceType != SERVICE_WIN32_OWN_PROCESS
    {
        return Err("COLLECTOR_SERVICE_IDENTITY".into());
    }
    Ok(())
}
fn stop(service: &Service) -> Answer<()> {
    if status(service)?.dwCurrentState == SERVICE_STOPPED {
        return Ok(());
    }
    let mut result = SERVICE_STATUS::default();
    // SAFETY: fixed STOP command to our verified owned service; never kills a PID.
    unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut result) }
        .map_err(|_| "COLLECTOR_SERVICE_STOP")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if status(service)?.dwCurrentState == SERVICE_STOPPED {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("COLLECTOR_SERVICE_STOP_TIMEOUT".into())
}
pub(crate) fn manage(operation: &str, id: &str, owner: &str) -> Answer<()> {
    if !identifier(id)
        || !valid_sid(owner)
        || !matches!(operation, "--install" | "--stop" | "--remove")
    {
        return Err("COLLECTOR_INVALID_INSTALLATION".into());
    }
    let path = protected_executable(id)?;
    let mut sealed = Vec::new();
    if operation == "--install" {
        let directory = path.parent().ok_or("COLLECTOR_INSTALL_PATH")?;
        let root = directory.parent().ok_or("COLLECTOR_INSTALL_PATH")?;
        sealed.push(secure_program(root)?);
        sealed.push(secure_program(directory)?);
        sealed.push(secure_program(&path)?);
    }
    let image = command(&path, id, owner);
    let name = wide(&service_name(id));
    let access = SC_MANAGER_CONNECT
        | if operation == "--install" {
            SC_MANAGER_CREATE_SERVICE
        } else {
            0
        };
    // SAFETY: local SCM with installation rights only for the explicit install CLI.
    let manager = Service(
        unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access) }
            .map_err(|_| "COLLECTOR_INSTALL_PERMISSION")?,
    );
    let rights = SERVICE_QUERY_CONFIG
        | SERVICE_QUERY_STATUS
        | SERVICE_STOP
        | if operation == "--install" {
            SERVICE_START | SERVICE_CHANGE_CONFIG
        } else {
            0
        }
        | if operation == "--remove" {
            0x00010000
        } else {
            0
        };
    // SAFETY: fixed service prefix and validated installation ID, no supplied path.
    let opened = unsafe { OpenServiceW(manager.0, PCWSTR(name.as_ptr()), rights) };
    let service = match opened {
        Ok(handle) => Service(handle),
        Err(error) if error.code().0 as u32 & 0xffff == ERROR_SERVICE_DOES_NOT_EXIST.0 => {
            if operation != "--install" {
                return Ok(());
            }
            let display = wide("InputFlux network collector");
            let image = wide(&image);
            // SAFETY: quoted protected executable, fixed SCM service type/account.
            Service(
                unsafe {
                    CreateServiceW(
                        manager.0,
                        PCWSTR(name.as_ptr()),
                        PCWSTR(display.as_ptr()),
                        rights,
                        SERVICE_WIN32_OWN_PROCESS,
                        SERVICE_AUTO_START,
                        SERVICE_ERROR_NORMAL,
                        PCWSTR(image.as_ptr()),
                        PCWSTR::null(),
                        None,
                        PCWSTR::null(),
                        PCWSTR::null(),
                        PCWSTR::null(),
                    )
                }
                .map_err(|_| "COLLECTOR_SERVICE_CREATE")?,
            )
        }
        Err(_) => return Err("COLLECTOR_INSTALL_PERMISSION".into()),
    };
    verify(&service, &image)?;
    match operation {
        "--install" => {
            remove_legacy_service(&manager, id);
            if status(&service)?.dwCurrentState == SERVICE_RUNNING {
                return Ok(());
            }
            // SAFETY: start only the verified fixed command; no extra SCM arguments.
            unsafe { StartServiceW(service.0, None) }.map_err(|_| "COLLECTOR_SERVICE_START")?;
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline {
                match status(&service)?.dwCurrentState {
                    SERVICE_RUNNING => return Ok(()),
                    SERVICE_STOPPED => return Err("COLLECTOR_SERVICE_START".into()),
                    _ => std::thread::sleep(Duration::from_millis(100)),
                }
            }
            Err("COLLECTOR_SERVICE_START_TIMEOUT".into())
        }
        "--stop" => stop(&service),
        "--remove" => {
            remove_legacy_service(&manager, id);
            stop(&service)?;
            // SAFETY: delete only our verified stopped service registration.
            unsafe { DeleteService(service.0) }.map_err(|_| "COLLECTOR_SERVICE_REMOVE".into())
        }
        _ => unreachable!(),
    }
}

fn remove_legacy_service(manager: &Service, id: &str) {
    let legacy = wide(&legacy_service_name(id));
    let rights = SERVICE_QUERY_STATUS | SERVICE_STOP | 0x00010000;
    // SAFETY: best-effort cleanup of legacy PulseTraceCollector-<id> service during migration.
    let Ok(handle) = (unsafe { OpenServiceW(manager.0, PCWSTR(legacy.as_ptr()), rights) }) else {
        return;
    };
    let service = Service(handle);
    let _ = stop(&service);
    // SAFETY: deletes stopped legacy PulseTrace collector service registration.
    let _ = unsafe { DeleteService(service.0) };
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn management_requires_protected_installation_and_valid_identity() {
        assert!(manage("--install", "../bad", "S-1-5-21-1").is_err());
        assert!(
            manage(
                "--install",
                "0123456789abcdef0123456789abcdef",
                "S-1-5-21-1\" --other"
            )
            .is_err()
        );
        // Running a build-tree executable cannot register or control a service.
        assert!(
            manage(
                "--install",
                "0123456789abcdef0123456789abcdef",
                "S-1-5-21-1"
            )
            .is_err()
        );
        let image = command(
            Path::new(r"C:\Program Files\InputFlux Collector\id\InputFluxCollector.exe"),
            "ABCDEF0123456789ABCDEF0123456789",
            "S-1-5-21-1",
        );
        assert!(image.starts_with('"'));
        assert!(image.contains(".exe\" --service abcdef"));
    }
}
