//! Windows maintenance operations: graceful close, data backup/import,
//! Restart Manager quiesce, autostart preservation, and WebView2 runtime check.
use crate::{
    core_service,
    database::Database,
    desktop_security::{
        check_install_path, current_user_sid, normalize_abs, set_install_permissions,
        strip_verbatim, wide,
    },
    desktop_startup::{lower_startup_task_for_installation, remove_startup_task_for_installation},
};
use serde_json::json;
use std::{
    ffi::{OsStr, OsString},
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, FreeLibrary, HANDLE,
            HLOCAL, HWND, LPARAM, LocalFree, WAIT_OBJECT_0, WPARAM,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            LibraryLoader::{
                GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
                LoadLibraryExW,
            },
            Registry::{
                HKEY, HKEY_USERS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE,
                RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
            },
            RestartManager::{
                CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
                RmStartSession,
            },
            SystemInformation::GetTickCount64,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
        UI::{
            Shell::CommandLineToArgvW,
            WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW,
                RegisterWindowMessageW,
            },
        },
    },
    core::{BOOL, HRESULT, PCWSTR, PWSTR, s, w},
};

fn canonical_lower(path: &Path) -> String {
    let norm = normalize_abs(path);
    let canon = fs::canonicalize(&norm).unwrap_or(norm);
    strip_verbatim(canon).to_string_lossy().to_ascii_lowercase()
}

fn canonical_display(path: &Path) -> PathBuf {
    let norm = normalize_abs(path);
    strip_verbatim(fs::canonicalize(&norm).unwrap_or(norm))
}

fn maintenance_message() -> u32 {
    // SAFETY: constant NUL-terminated window message name.
    unsafe { RegisterWindowMessageW(w!("InputFlux.GracefulUpgradeExit.v1")) }
}

fn legacy_maintenance_message() -> u32 {
    // SAFETY: constant NUL-terminated legacy PulseTrace upgrade message name.
    unsafe { RegisterWindowMessageW(w!("PulseTrace.GracefulUpgradeExit.v1")) }
}

struct CloseRequest {
    target: String,
    message: u32,
    legacy_message: u32,
    handles: Vec<HANDLE>,
}

unsafe extern "system" fn close_window_cb(window: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: CloseRequest lives on the caller's stack for the duration of EnumWindows.
    let req = unsafe { &mut *(lparam.0 as *mut CloseRequest) };
    let mut cls = [0u16; 128];
    // SAFETY: valid window and fixed stack buffer.
    let len = unsafe { GetClassNameW(window, &mut cls) } as usize;
    let cls_name = OsString::from_wide(&cls[..len]);
    if cls_name != "InputFlux.Desktop" && cls_name != "PulseTrace.Desktop" {
        return BOOL(1);
    }
    let mut pid = 0u32;
    // SAFETY: valid window and initialized pid output.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    // SAFETY: opens process with limited query + synchronize only.
    let Ok(proc_handle) = (unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    }) else {
        return BOOL(1);
    };
    let mut buf = vec![0u16; 32768];
    let mut size = buf.len() as u32;
    // SAFETY: valid handle and writable buffer.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    }
    .is_ok();
    let matched = ok
        && canonical_lower(&PathBuf::from(OsString::from_wide(&buf[..size as usize])))
            == req.target;
    if matched {
        // SAFETY: sends graceful exit message to matched InputFlux / legacy PulseTrace window.
        let _ = unsafe { PostMessageW(Some(window), req.message, WPARAM(0), LPARAM(0)) };
        // SAFETY: sends legacy PulseTrace graceful exit message to matched window.
        let _ = unsafe { PostMessageW(Some(window), req.legacy_message, WPARAM(0), LPARAM(0)) };
        req.handles.push(proc_handle);
    } else {
        // SAFETY: unmatched process handle closed immediately.
        unsafe {
            let _ = CloseHandle(proc_handle);
        }
    }
    BOOL(1)
}

fn close_application(exe: &Path) -> Result<(), String> {
    let mut request = CloseRequest {
        target: canonical_lower(exe),
        message: maintenance_message(),
        legacy_message: legacy_maintenance_message(),
        handles: Vec::new(),
    };
    // SAFETY: request lives on stack across synchronous EnumWindows.
    let _ = unsafe {
        EnumWindows(
            Some(close_window_cb),
            LPARAM((&mut request as *mut CloseRequest) as isize),
        )
    };
    let mut done = true;
    // SAFETY: monotonic tick counter.
    let end = unsafe { GetTickCount64() }.saturating_add(60_000);
    for handle in request.handles {
        // SAFETY: monotonic tick counter.
        let now = unsafe { GetTickCount64() };
        let wait = end.saturating_sub(now) as u32;
        // SAFETY: process handle opened with SYNCHRONIZE; closed right after wait.
        if unsafe { WaitForSingleObject(handle, wait) } != WAIT_OBJECT_0 {
            done = false;
        }
        // SAFETY: handle opened above.
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
    if !done {
        return Err("InputFlux is still running. Exit from its tray menu, resolve save errors, and retry. No process was forcibly terminated.".into());
    }
    Ok(())
}

fn collect_data_files(
    source: &Path,
    dir: &Path,
    dest: &Path,
    out: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if dir == source {
            let name = entry.file_name();
            if name.eq_ignore_ascii_case("backups")
                || name.eq_ignore_ascii_case("webview2")
                || name.eq_ignore_ascii_case("logs")
                || name.eq_ignore_ascii_case("updates")
            {
                continue;
            }
        }
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            return Err("Data migration refuses symbolic links".into());
        }
        if ft.is_dir() {
            collect_data_files(source, &path, dest, out)?;
        } else if ft.is_file() {
            let ext = path.extension().and_then(OsStr::to_str).unwrap_or("");
            if ext.eq_ignore_ascii_case("db")
                || ext.eq_ignore_ascii_case("sqlite3")
                || ext.eq_ignore_ascii_case("json")
            {
                let rel = path.strip_prefix(source).map_err(|e| e.to_string())?;
                out.push((path.clone(), dest.join(rel)));
            }
        }
    }
    Ok(())
}

fn copy_data(
    source: &Path,
    destination: &Path,
    importing: bool,
    version: &str,
) -> Result<(), String> {
    if !source.is_dir() {
        return Err("Source data directory not found".into());
    }
    let s = canonical_lower(source);
    let d = canonical_lower(destination);
    let safe_internal_backup = !importing && d.starts_with(&format!("{s}\\backups\\"));
    if s == d
        || (d.starts_with(&format!("{s}\\")) && !safe_internal_backup)
        || s.starts_with(&format!("{d}\\"))
    {
        return Err("Source and destination must be separate directories".into());
    }
    if destination.exists()
        && fs::read_dir(destination)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err("Destination is not empty; existing data was not overwritten".into());
    }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    collect_data_files(source, source, destination, &mut files)?;
    if importing && !source.join("monitor.db").exists() {
        return Err("Portable source must contain monitor.db".into());
    }
    let work = (|| -> Result<(), String> {
        for (from, to) in &files {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let ext = from.extension().and_then(OsStr::to_str).unwrap_or("");
            if ext.eq_ignore_ascii_case("db") || ext.eq_ignore_ascii_case("sqlite3") {
                let mut db = Database::default();
                db.call(
                    "backup_file",
                    &json!({"source": from.to_string_lossy(), "destination": to.to_string_lossy()}),
                )?;
            } else {
                fs::copy(from, to).map_err(|_| "Cannot copy configuration/archive".to_owned())?;
            }
        }
        if importing {
            let mut db = Database::default();
            db.call(
                "open",
                &json!({"file": destination.join("monitor.db").to_string_lossy()}),
            )?;
            let _verify_config = core_service::Service::new(destination.to_path_buf(), version)?;
        }
        let receipt = json!({
            "source": source.to_string_lossy(),
            "source_preserved": true,
            "sqlite_copy": "online_backup",
            "file_count": files.len(),
        });
        let text = serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())?;
        fs::write(destination.join("migration-receipt.json"), text)
            .map_err(|_| "Cannot write migration receipt".to_owned())?;
        Ok(())
    })();
    if let Err(err) = work {
        let _ = fs::write(
            destination.join("migration-failed.txt"),
            "Import/backup was incomplete. Original source is untouched. Use a new empty destination to retry.\n",
        );
        return Err(err);
    }
    Ok(())
}

fn quiesce_data(data: &Path) -> Result<(), String> {
    let database = data.join("monitor.db");
    if !database.exists() {
        return Ok(());
    }
    let mut session = 0u32;
    let mut key = [0u16; (CCH_RM_SESSION_KEY + 1) as usize];
    // SAFETY: starts a Restart Manager session with stack buffer; ended below.
    if unsafe { RmStartSession(&mut session, Some(0), PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
        return Err("Cannot inspect data owners".into());
    }
    let work = (|| -> Result<(), String> {
        let wide_db = wide(database.as_os_str());
        let files = [PCWSTR(wide_db.as_ptr())];
        // SAFETY: registers single live NUL-terminated path with open RM session.
        if unsafe { RmRegisterResources(session, Some(&files), None, None) } != ERROR_SUCCESS {
            return Err("Cannot inspect database handles".into());
        }
        let (mut needed, mut count, mut reason) = (0u32, 0u32, 0u32);
        // SAFETY: queries required RM_PROCESS_INFO buffer count.
        let rc = unsafe { RmGetList(session, &mut needed, &mut count, None, &mut reason) };
        if rc == ERROR_MORE_DATA {
            let mut processes = vec![RM_PROCESS_INFO::default(); needed as usize];
            count = needed;
            // SAFETY: buffer matches queried count.
            if unsafe {
                RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    Some(processes.as_mut_ptr()),
                    &mut reason,
                )
            } != ERROR_SUCCESS
            {
                return Err("Database owner list changed; retry".into());
            }
            for proc in &processes[..count as usize] {
                let mut exe_buf = vec![0u16; 32768];
                let mut size = exe_buf.len() as u32;
                // SAFETY: limited process query for owner executable name.
                let known = unsafe {
                    if let Ok(h) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION,
                        false,
                        proc.Process.dwProcessId,
                    ) {
                        let ok = QueryFullProcessImageNameW(
                            h,
                            PROCESS_NAME_WIN32,
                            PWSTR(exe_buf.as_mut_ptr()),
                            &mut size,
                        )
                        .is_ok();
                        let _ = CloseHandle(h);
                        ok
                    } else {
                        false
                    }
                };
                let exe = PathBuf::from(OsString::from_wide(&exe_buf[..size as usize]));
                if !known
                    || !exe.file_name().is_some_and(|n| {
                        n.eq_ignore_ascii_case("InputFlux.exe")
                            || n.eq_ignore_ascii_case("PulseTrace.exe")
                    })
                {
                    return Err(
                        "Database is in use by another process. Close it before migration.".into(),
                    );
                }
                close_application(&exe)?;
            }
        } else if rc != ERROR_SUCCESS {
            return Err("Cannot determine whether data is in use".into());
        }
        Ok(())
    })();
    // SAFETY: session was started above.
    unsafe {
        let _ = RmEndSession(session);
    }
    work
}

fn update_existing_autostart(app: &Path, sid: &str, remove: bool) -> Result<(), String> {
    let exe = canonical_display(&app.join("InputFlux.exe"));
    let legacy_exe = canonical_display(&app.join("PulseTrace.exe"));
    if !exe.exists() && !legacy_exe.exists() {
        return Err("Not an InputFlux installation".into());
    }
    let subkey = wide(OsStr::new(&format!(
        "{sid}\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
    )));
    let mut key = HKEY::default();
    // SAFETY: opens HKEY_USERS\<SID>\...\Run for query/set; closed below.
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_USERS,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut key,
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if rc != ERROR_SUCCESS {
        return Err("Cannot access original user's existing startup preference".into());
    }
    let mut found_owned = false;
    let mut had_legacy = false;
    let mut had_current = false;
    let exe_lower = canonical_lower(&exe);
    let legacy_lower = canonical_lower(&legacy_exe);
    for (val_name, is_legacy) in [(w!("InputFlux"), false), (w!("PulseTrace"), true)] {
        let mut text = vec![0u16; 32768];
        let mut bytes = (text.len() * 2) as u32;
        let mut kind = REG_VALUE_TYPE(0);
        // SAFETY: queries Run value into fixed buffer.
        let qrc = unsafe {
            RegQueryValueExW(
                key,
                val_name,
                None,
                Some(&mut kind),
                Some(text.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if qrc != ERROR_SUCCESS || kind != REG_SZ {
            continue;
        }
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let mut argc = 0i32;
        let cmd_wide = wide(&OsString::from_wide(&text[..len]));
        // SAFETY: parses command line; freed below.
        let argv = unsafe { CommandLineToArgvW(PCWSTR(cmd_wide.as_ptr()), &mut argc) };
        let owned = if !argv.is_null() && argc > 0 {
            // SAFETY: argv[0] is valid NUL-terminated UTF-16.
            let arg0 = unsafe { (*argv).to_string() }.ok();
            arg0.is_some_and(|a| {
                let p = Path::new(&a);
                let c = canonical_lower(p);
                c == exe_lower
                    || c == legacy_lower
                    || (is_legacy
                        && p.file_name()
                            .is_some_and(|n| n.eq_ignore_ascii_case("PulseTrace.exe")))
            })
        } else {
            false
        };
        if !argv.is_null() {
            // SAFETY: allocated by CommandLineToArgvW.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(argv.cast())));
            }
        }
        if owned {
            found_owned = true;
            if is_legacy {
                had_legacy = true;
            } else {
                had_current = true;
            }
        }
    }
    let mut write_rc = ERROR_SUCCESS;
    if found_owned {
        if remove {
            if had_current {
                // SAFETY: key open with KEY_SET_VALUE.
                write_rc = unsafe { RegDeleteValueW(key, w!("InputFlux")) };
            }
            if had_legacy {
                // SAFETY: removes legacy PulseTrace Run entry on uninstall.
                let _ = unsafe { RegDeleteValueW(key, w!("PulseTrace")) };
            }
        } else {
            let target = if exe.exists() { &exe } else { &legacy_exe };
            let command = format!("\"{}\" --background", target.to_string_lossy());
            let w_cmd = wide(OsStr::new(&command));
            // SAFETY: slice matches UTF-16 buffer byte length.
            let raw =
                unsafe { std::slice::from_raw_parts(w_cmd.as_ptr().cast::<u8>(), w_cmd.len() * 2) };
            // SAFETY: key open with KEY_SET_VALUE.
            write_rc = unsafe { RegSetValueExW(key, w!("InputFlux"), None, REG_SZ, Some(raw)) };
            if write_rc == ERROR_SUCCESS && had_legacy {
                // SAFETY: removes migrated legacy PulseTrace Run entry.
                let _ = unsafe { RegDeleteValueW(key, w!("PulseTrace")) };
            }
        }
    }
    // SAFETY: key opened above.
    unsafe {
        let _ = RegCloseKey(key);
    }
    if found_owned && write_rc != ERROR_SUCCESS {
        return Err("Cannot preserve the existing startup preference".into());
    }
    Ok(())
}

fn runtime_check(self_exe: &Path) -> i32 {
    let loader = self_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("WebView2Loader.dll");
    let w_loader = wide(loader.as_os_str());
    // SAFETY: loads companion WebView2Loader.dll from same directory to query browser version.
    let Ok(dll) = (unsafe {
        LoadLibraryExW(
            PCWSTR(w_loader.as_ptr()),
            None,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    }) else {
        return 2;
    };
    type CheckFn = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
    // SAFETY: standard exported WebView2Loader.dll symbol.
    let proc = unsafe { GetProcAddress(dll, s!("GetAvailableCoreWebView2BrowserVersionString")) };
    let ok = if let Some(addr) = proc {
        // SAFETY: signature matches GetAvailableCoreWebView2BrowserVersionString.
        let func: CheckFn = unsafe { std::mem::transmute(addr) };
        let mut version = PWSTR::null();
        // SAFETY: passes null folder and receives CoTaskMemAlloc version string.
        let hr = unsafe { func(PCWSTR::null(), &mut version) };
        let valid = hr.is_ok() && !version.is_null();
        if !version.is_null() {
            // SAFETY: version allocated by WebView2Loader via CoTaskMemAlloc.
            unsafe { CoTaskMemFree(Some(version.0.cast())) };
        }
        valid
    } else {
        false
    };
    // SAFETY: dll loaded above.
    unsafe {
        let _ = FreeLibrary(dll);
    }
    if ok { 0 } else { 2 }
}

pub(crate) fn run(args: &[String], version: &str) -> Result<i32, String> {
    if args.len() == 3 && args[1] == "--write-user-sid" {
        let sid = current_user_sid()?;
        fs::write(&args[2], sid).map_err(|_| "Cannot save original-user identity".to_owned())?;
        return Ok(0);
    }
    if args.len() == 3 && args[1] == "--check-install-path" {
        check_install_path(Path::new(&args[2]))?;
        return Ok(0);
    }
    if args.len() == 5 && args[1] == "--permissions" {
        set_install_permissions(Path::new(&args[2]), &args[3], args[4] == "unlock")?;
        return Ok(0);
    }
    if args.len() == 5 && args[1] == "--existing-autostart" {
        let remove = args[4] == "remove";
        update_existing_autostart(Path::new(&args[2]), &args[3], remove)?;
        // SAFETY: STA COM initialization paired with CoUninitialize below.
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok() {
            let exe = canonical_display(&Path::new(&args[2]).join("InputFlux.exe"));
            let target = if exe.exists() {
                exe
            } else {
                canonical_display(&Path::new(&args[2]).join("PulseTrace.exe"))
            };
            let res = if remove {
                remove_startup_task_for_installation(&args[3], &target)
            } else {
                lower_startup_task_for_installation(&args[3], &target)
            };
            // SAFETY: paired with CoInitializeEx above.
            unsafe { CoUninitialize() };
            res?;
        }
        return Ok(0);
    }
    if args.len() == 3 && args[1] == "--quiesce-data" {
        quiesce_data(Path::new(&args[2]))?;
        return Ok(0);
    }
    if args.len() == 3 && args[1] == "--close" {
        close_application(Path::new(&args[2]))?;
        return Ok(0);
    }
    if args.len() == 4 && (args[1] == "--backup" || args[1] == "--import") {
        copy_data(
            Path::new(&args[2]),
            Path::new(&args[3]),
            args[1] == "--import",
            version,
        )?;
        return Ok(0);
    }
    if args.len() == 2 && args[1] == "--runtime-check" {
        return Ok(runtime_check(Path::new(&args[0])));
    }
    Ok(2)
}
