//! Windows startup Run registry, Task Scheduler logon task, and early failure log.
use crate::desktop_security::{current_user_sid, normalize_abs, wide};
use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SERVICE_DISABLED,
            ERROR_SERVICE_NOT_ACTIVE, ERROR_SUCCESS, HLOCAL, LocalFree, MAX_PATH, VARIANT_BOOL,
            VARIANT_FALSE, VARIANT_TRUE, WIN32_ERROR,
        },
        Storage::FileSystem::{
            CREATE_NEW, CreateFileW, DeleteFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE,
            GetTempPathW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
            WriteFile,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateGuid, CoCreateInstance, StringFromGUID2},
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
                RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
                RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegSetValueExW,
            },
            SystemInformation::GetSystemTime,
            TaskScheduler::{
                IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TASK_ACTION_EXEC,
                TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_LUA,
                TASK_UPDATE, TaskScheduler,
            },
            Variant::VARIANT,
        },
        UI::Shell::CommandLineToArgvW,
    },
    core::{BSTR, Interface, PCWSTR, w},
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APPROVED_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const VALUE_NAME: PCWSTR = w!("InputFlux");
const LEGACY_VALUE_NAME: PCWSTR = w!("PulseTrace");

fn is_app_exe(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case("InputFlux.exe") || name.eq_ignore_ascii_case("PulseTrace.exe")
}
const SCHED_E_SERVICE_NOT_RUNNING: i32 = 0x8004_1315u32 as i32;

fn hkey_or_default(raw: usize) -> HKEY {
    if raw == 0 {
        HKEY_CURRENT_USER
    } else {
        HKEY(raw as *mut std::ffi::c_void)
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    let a = normalize_abs(a).to_string_lossy().to_ascii_lowercase();
    let b = normalize_abs(b).to_string_lossy().to_ascii_lowercase();
    a == b
}

fn quote_arg(arg: &OsStr) -> String {
    let input = arg.to_string_lossy();
    let mut quoted = String::with_capacity(input.len() + 2);
    quoted.push('"');
    let mut slashes = 0usize;
    for ch in input.chars() {
        if ch == '\\' {
            slashes += 1;
            continue;
        }
        let repeat = slashes * if ch == '"' { 2 } else { 1 };
        for _ in 0..repeat {
            quoted.push('\\');
        }
        if ch == '"' {
            quoted.push('\\');
        }
        quoted.push(ch);
        slashes = 0;
    }
    for _ in 0..(slashes * 2) {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}

fn startup_args(exe: &Path, data: &Path) -> String {
    if data.as_os_str().is_empty()
        || exe
            .parent()
            .is_some_and(|parent| same_path(data, &parent.join("data")))
    {
        return "--background".into();
    }
    format!("--background --data-dir {}", quote_arg(data.as_os_str()))
}

fn run_command(exe: &Path, data: &Path) -> String {
    format!("{} {}", quote_arg(exe.as_os_str()), startup_args(exe, data))
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

pub(crate) fn startup_task_xml(sid: &str, exe: &Path, data: &Path) -> String {
    let user = xml_escape(sid);
    let path = xml_escape(&exe.to_string_lossy());
    let args = xml_escape(&startup_args(exe, data));
    format!(
        "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>\
<Principals><Principal id=\"InputFluxUser\"><UserId>{user}</UserId>\
<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings>\
<Actions Context=\"InputFluxUser\"><Exec><Command>{path}</Command><Arguments>{args}</Arguments></Exec></Actions></Task>"
    )
}

fn delete_value(root: HKEY, key: PCWSTR) -> Result<(), String> {
    // SAFETY: caller supplies a valid HKEY (or HKCU) and constant NUL-terminated names.
    let rc = unsafe { RegDeleteKeyValueW(root, key, VALUE_NAME) };
    // SAFETY: also remove legacy PulseTrace startup entry during migration.
    let _ = unsafe { RegDeleteKeyValueW(root, key, LEGACY_VALUE_NAME) };
    if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND || rc == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("InputFlux startup registry: Win32 {}", rc.0))
    }
}

fn write_run(root: HKEY, text: &str) -> Result<(), String> {
    let mut key = HKEY::default();
    // SAFETY: valid root HKEY and constant subkey path; closed below on success.
    let rc = unsafe {
        RegCreateKeyExW(
            root,
            RUN_KEY,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(format!("InputFlux startup registry: Win32 {}", rc.0));
    }
    let w = wide(OsStr::new(text));
    // SAFETY: `w` is NUL-terminated UTF-16; slice bytes match its exact size.
    let bytes = unsafe { std::slice::from_raw_parts(w.as_ptr().cast::<u8>(), w.len() * 2) };
    // SAFETY: `key` is open with KEY_SET_VALUE; closed unconditionally below.
    let write_rc = unsafe { RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(bytes)) };
    if write_rc == ERROR_SUCCESS {
        // SAFETY: remove legacy PulseTrace Run entry once InputFlux entry is written.
        let _ = unsafe { RegDeleteKeyValueW(root, RUN_KEY, LEGACY_VALUE_NAME) };
    }
    // SAFETY: `key` opened above.
    unsafe {
        let _ = RegCloseKey(key);
    }
    if write_rc != ERROR_SUCCESS {
        return Err(format!("InputFlux startup registry: Win32 {}", write_rc.0));
    }
    Ok(())
}

fn read_run_raw_named(root: HKEY, value_name: PCWSTR) -> Option<String> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut size = 0u32;
    // SAFETY: queries string byte length without writing output.
    if unsafe {
        RegGetValueW(
            root,
            RUN_KEY,
            value_name,
            flags,
            None,
            None,
            Some(&mut size),
        )
    } != ERROR_SUCCESS
        || size == 0
        || size > 65536
    {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buf` holds at least `size` bytes.
    if unsafe {
        RegGetValueW(
            root,
            RUN_KEY,
            value_name,
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    } != ERROR_SUCCESS
    {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned(),
    )
}

fn read_run_raw(root: HKEY) -> Option<String> {
    read_run_raw_named(root, VALUE_NAME).or_else(|| read_run_raw_named(root, LEGACY_VALUE_NAME))
}

pub(crate) fn read_startup_run(root_raw: usize) -> Value {
    let root = hkey_or_default(root_raw);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut size = 0u32;
    // SAFETY: queries existence of Run value only.
    let registered = unsafe {
        RegGetValueW(
            root,
            RUN_KEY,
            VALUE_NAME,
            flags,
            None,
            None,
            Some(&mut size),
        )
    } == ERROR_SUCCESS;
    let mut blocked = false;
    if registered {
        let mut bsize = 0u32;
        // SAFETY: queries StartupApproved binary size.
        if unsafe {
            RegGetValueW(
                root,
                APPROVED_KEY,
                VALUE_NAME,
                RRF_RT_REG_BINARY,
                None,
                None,
                Some(&mut bsize),
            )
        } == ERROR_SUCCESS
            && bsize > 0
            && bsize <= 65536
        {
            let mut approval = vec![0u8; bsize as usize];
            // SAFETY: `approval` matches queried byte capacity.
            if unsafe {
                RegGetValueW(
                    root,
                    APPROVED_KEY,
                    VALUE_NAME,
                    RRF_RT_REG_BINARY,
                    None,
                    Some(approval.as_mut_ptr().cast()),
                    Some(&mut bsize),
                )
            } == ERROR_SUCCESS
                && bsize > 0
            {
                blocked = (approval[0] & 1) != 0;
            }
        }
    }
    json!({"registered": registered, "blocked": blocked})
}

pub(crate) fn set_startup_run(
    enabled: bool,
    exe: &Path,
    data: &Path,
    root_raw: usize,
) -> Result<(), String> {
    let root = hkey_or_default(root_raw);
    if !enabled {
        return delete_value(root, RUN_KEY);
    }
    write_run(root, &run_command(exe, data))?;
    delete_value(root, APPROVED_KEY)
}

pub(crate) fn calibrate_startup_run(exe: &Path, root_raw: usize) -> Result<bool, String> {
    let root = hkey_or_default(root_raw);
    let Some(command) = read_run_raw(root) else {
        return Ok(false);
    };
    let wide_cmd = wide(OsStr::new(&command));
    let mut argc = 0i32;
    // SAFETY: valid NUL-terminated command line; returned array freed below.
    let argv = unsafe { CommandLineToArgvW(PCWSTR(wide_cmd.as_ptr()), &mut argc) };
    if argv.is_null() {
        return Ok(false);
    }
    let mut args = Vec::with_capacity(argc.max(0) as usize);
    for i in 0..argc.max(0) as usize {
        // SAFETY: CommandLineToArgvW returned `argc` valid NUL-terminated pointers.
        let p = unsafe { *argv.add(i) };
        // SAFETY: `p` is a valid NUL-terminated UTF-16 string inside the LocalAlloc block.
        if let Ok(s) = unsafe { p.to_string() } {
            args.push(s);
        }
    }
    // SAFETY: `argv` was allocated by CommandLineToArgvW.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(argv.cast())));
    }
    if (args.len() != 2 && args.len() != 4)
        || args[1] != "--background"
        || (args.len() == 4 && args[2] != "--data-dir")
    {
        return Ok(false);
    }
    let old = PathBuf::from(&args[0]);
    if !old.is_absolute() || !old.file_name().is_some_and(is_app_exe) || same_path(exe, &old) {
        return Ok(false);
    }
    if std::fs::metadata(&old).is_ok() {
        return Ok(false);
    }
    let mut data = PathBuf::new();
    if args.len() == 4 {
        data = PathBuf::from(&args[3]);
        if !data.is_absolute() {
            return Ok(false);
        }
        if old
            .parent()
            .is_some_and(|parent| same_path(&data, &parent.join("data")))
        {
            data.clear();
        }
    }
    write_run(root, &run_command(exe, &data))?;
    Ok(true)
}

struct TaskAccess {
    sid: String,
    name: BSTR,
    folder: ITaskFolder,
    existing: Option<IRegisteredTask>,
}

fn hresult_err(hr: windows::core::HRESULT) -> (i32, String) {
    (
        hr.0,
        format!("InputFlux Task Scheduler: 0x{:08X}", hr.0 as u32),
    )
}

impl TaskAccess {
    fn open(sid: String) -> Result<Self, (i32, String)> {
        let name = BSTR::from(format!("InputFlux-{sid}"));
        // SAFETY: standard TaskScheduler COM activation; caller initialized COM on thread.
        let service: ITaskService =
            unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| hresult_err(e.code()))?;
        // SAFETY: local Task Scheduler connection with empty VARIANT arguments.
        unsafe {
            service.Connect(
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
            )
        }
        .map_err(|e| hresult_err(e.code()))?;
        // SAFETY: root task folder lookup.
        let folder =
            unsafe { service.GetFolder(&BSTR::from("\\")) }.map_err(|e| hresult_err(e.code()))?;
        // SAFETY: query existing task by name; missing file/path is treated as absent.
        let existing = match unsafe { folder.GetTask(&name) } {
            Ok(task) => Some(task),
            Err(e)
                if e.code() == ERROR_FILE_NOT_FOUND.to_hresult()
                    || e.code() == ERROR_PATH_NOT_FOUND.to_hresult() =>
            {
                None
            }
            Err(e) => return Err(hresult_err(e.code())),
        };
        Ok(Self {
            sid,
            name,
            folder,
            existing,
        })
    }

    fn status(&self) -> Result<Value, (i32, String)> {
        let mut enabled = VARIANT_FALSE;
        if let Some(task) = &self.existing {
            // SAFETY: live IRegisteredTask COM pointer.
            enabled = unsafe { task.Enabled() }.map_err(|e| hresult_err(e.code()))?;
        }
        Ok(json!({
            "available": true,
            "registered": self.existing.is_some(),
            "enabled": enabled == VARIANT_TRUE,
        }))
    }

    fn owns(&self, exact: Option<&Path>) -> Result<bool, (i32, String)> {
        let Some(task) = &self.existing else {
            return Ok(false);
        };
        // SAFETY: COM getters on live IRegisteredTask and its child collections.
        let definition = unsafe { task.Definition() }.map_err(|e| hresult_err(e.code()))?;
        // SAFETY: live ITaskDefinition.
        let actions = unsafe { definition.Actions() }.map_err(|e| hresult_err(e.code()))?;
        let mut count = 0i32;
        // SAFETY: live IActionCollection.
        unsafe { actions.Count(&mut count) }.map_err(|e| hresult_err(e.code()))?;
        if count != 1 {
            return Ok(false);
        }
        // SAFETY: 1-based COM collection index validated by count == 1.
        let action = unsafe { actions.get_Item(1) }.map_err(|e| hresult_err(e.code()))?;
        let mut kind = Default::default();
        // SAFETY: live IAction.
        unsafe { action.Type(&mut kind) }.map_err(|e| hresult_err(e.code()))?;
        if kind != TASK_ACTION_EXEC {
            return Ok(false);
        }
        let exec: IExecAction = action.cast().map_err(|e| hresult_err(e.code()))?;
        let mut path_bstr = BSTR::new();
        // SAFETY: live IExecAction.
        unsafe { exec.Path(&mut path_bstr) }.map_err(|e| hresult_err(e.code()))?;
        let exe = PathBuf::from(path_bstr.to_string());
        Ok(exe.is_absolute()
            && exe.file_name().is_some_and(is_app_exe)
            && exact.is_none_or(|e| same_path(&exe, e)))
    }

    fn delete_legacy_task(&self) {
        let legacy = BSTR::from(format!("PulseTrace-{}", self.sid));
        // SAFETY: best-effort cleanup of legacy PulseTrace-<sid> logon task during migration.
        let _ = unsafe { self.folder.DeleteTask(&legacy, 0) };
    }

    fn remove(&mut self) -> Result<(), (i32, String)> {
        self.delete_legacy_task();
        if self.existing.is_none() {
            return Ok(());
        }
        if !self.owns(None)? {
            return Err((0, "Startup task name already in use".into()));
        }
        // SAFETY: owned InputFlux task in root folder.
        unsafe { self.folder.DeleteTask(&self.name, 0) }.map_err(|e| hresult_err(e.code()))?;
        self.existing = None;
        Ok(())
    }

    fn enable(&mut self, exe: &Path, data: &Path) -> Result<(), (i32, String)> {
        self.delete_legacy_task();
        if self.existing.is_some() && !self.owns(None)? {
            return Err((0, "Startup task name already in use".into()));
        }
        let xml = BSTR::from(startup_task_xml(&self.sid, exe, data));
        let principal = VARIANT::from(self.sid.as_str());
        // SAFETY: registers current-user LeastPrivilege logon task from escaped XML.
        let task = unsafe {
            self.folder.RegisterTask(
                &self.name,
                &xml,
                TASK_CREATE_OR_UPDATE.0,
                &principal,
                &VARIANT::default(),
                TASK_LOGON_INTERACTIVE_TOKEN,
                &VARIANT::default(),
            )
        }
        .map_err(|e| hresult_err(e.code()))?;
        self.existing = Some(task);
        Ok(())
    }

    fn lower_privilege(&mut self, exe: &Path) -> Result<(), (i32, String)> {
        if !self.owns(Some(exe))? {
            return Ok(());
        }
        let was_enabled = self.status()?["enabled"] == true;
        let task = self.existing.as_ref().expect("owned task");
        // SAFETY: live IRegisteredTask.
        let definition = unsafe { task.Definition() }.map_err(|e| hresult_err(e.code()))?;
        // SAFETY: live ITaskDefinition.
        let principal = unsafe { definition.Principal() }.map_err(|e| hresult_err(e.code()))?;
        let mut level = Default::default();
        // SAFETY: live IPrincipal.
        unsafe { principal.RunLevel(&mut level) }.map_err(|e| hresult_err(e.code()))?;
        if level == TASK_RUNLEVEL_LUA {
            return Ok(());
        }
        // SAFETY: lowers run level to LeastPrivilege (LUA).
        unsafe { principal.SetRunLevel(TASK_RUNLEVEL_LUA) }.map_err(|e| hresult_err(e.code()))?;
        let account = VARIANT::from(self.sid.as_str());
        // SAFETY: updates existing task definition in place.
        let updated = unsafe {
            self.folder.RegisterTaskDefinition(
                &self.name,
                &definition,
                TASK_UPDATE.0,
                &account,
                &VARIANT::default(),
                TASK_LOGON_INTERACTIVE_TOKEN,
                &VARIANT::default(),
            )
        }
        .map_err(|e| hresult_err(e.code()))?;
        let flag: VARIANT_BOOL = if was_enabled {
            VARIANT_TRUE
        } else {
            VARIANT_FALSE
        };
        // SAFETY: preserves prior enabled/disabled state.
        unsafe { updated.SetEnabled(flag) }.map_err(|e| hresult_err(e.code()))?;
        self.existing = Some(updated);
        Ok(())
    }
}

fn is_scheduler_offline(hr: i32) -> bool {
    hr == ERROR_SERVICE_NOT_ACTIVE.to_hresult().0
        || hr == ERROR_SERVICE_DISABLED.to_hresult().0
        || hr == WIN32_ERROR(1722).to_hresult().0
        || hr == SCHED_E_SERVICE_NOT_RUNNING
}

pub(crate) fn read_startup_task() -> Value {
    let work = || -> Result<Value, String> {
        let sid = current_user_sid()?;
        TaskAccess::open(sid)
            .and_then(|t| t.status())
            .map_err(|(_, m)| m)
    };
    work().unwrap_or_else(|_| json!({"available": false, "registered": false, "enabled": false}))
}

pub(crate) fn set_startup_mode(mode: &str, exe: &Path, data: &Path) -> Result<Value, String> {
    let mut task = current_user_sid()
        .ok()
        .and_then(|sid| TaskAccess::open(sid).ok());
    if mode == "task" && task.is_none() {
        let sid = current_user_sid()?;
        task = Some(TaskAccess::open(sid).map_err(|(_, m)| m)?);
    }
    if mode == "task" {
        let t = task.as_mut().expect("task opened");
        let existed = t.status().map_err(|(_, m)| m)?["registered"] == true;
        t.enable(exe, data).map_err(|(_, m)| m)?;
        if let Err(e) = set_startup_run(false, exe, data, 0) {
            if !existed {
                let _ = t.remove();
            }
            return Err(e);
        }
    } else {
        if let Some(t) = task.as_mut() {
            t.remove().map_err(|(_, m)| m)?;
        }
        set_startup_run(mode == "run", exe, data, 0)?;
    }
    match task {
        Some(t) => t.status().map_err(|(_, m)| m),
        None => Ok(json!({"available": false, "registered": false, "enabled": false})),
    }
}

pub(crate) fn remove_startup_task_for_installation(sid: &str, exe: &Path) -> Result<(), String> {
    let work = || -> Result<(), (i32, String)> {
        let mut task = TaskAccess::open(sid.to_owned())?;
        if task.owns(Some(exe))? {
            task.remove()?;
        }
        Ok(())
    };
    match work() {
        Ok(()) => Ok(()),
        Err((hr, _)) if is_scheduler_offline(hr) => Ok(()),
        Err((_, msg)) => Err(msg),
    }
}

pub(crate) fn lower_startup_task_for_installation(sid: &str, exe: &Path) -> Result<(), String> {
    let work = || -> Result<(), (i32, String)> {
        let mut task = TaskAccess::open(sid.to_owned())?;
        task.lower_privilege(exe)
    };
    match work() {
        Ok(()) => Ok(()),
        Err((hr, _)) if is_scheduler_offline(hr) => Ok(()),
        Err((_, msg)) => Err(msg),
    }
}

pub(crate) fn write_startup_error(stage: &str, error: u32) {
    let mut temp = [0u16; (MAX_PATH + 1) as usize];
    // SAFETY: fixed-size MAX_PATH+1 stack buffer.
    let count = unsafe { GetTempPathW(Some(&mut temp)) } as usize;
    if count == 0 || count >= temp.len() {
        return;
    }
    let dir = PathBuf::from(OsString::from_wide(&temp[..count]));
    let path = dir.join("InputFlux-startup-error.log");
    // SAFETY: CoCreateGuid has no prerequisites.
    let Ok(guid) = (unsafe { CoCreateGuid() }) else {
        return;
    };
    let mut guid_buf = [0u16; 40];
    // SAFETY: 40-char buffer satisfies StringFromGUID2 requirement (>=39).
    let n = unsafe { StringFromGUID2(&guid, &mut guid_buf) };
    if n <= 1 {
        return;
    }
    let tmp_name = format!(
        "{}.tmp",
        OsString::from_wide(&guid_buf[..(n as usize - 1)]).to_string_lossy()
    );
    let temporary = dir.join(tmp_name);
    // SAFETY: GetSystemTime has no prerequisites.
    let utc = unsafe { GetSystemTime() };
    let mut message = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z InputFlux startup failed\nStage: {stage}\n",
        utc.wYear, utc.wMonth, utc.wDay, utc.wHour, utc.wMinute, utc.wSecond
    );
    if error != 0 {
        message.push_str(&format!("System code: {error}\n"));
    }
    let w_tmp = wide(temporary.as_os_str());
    let w_path = wide(path.as_os_str());
    // SAFETY: creates unique temp file in %TEMP%, writes message, and atomically replaces target.
    let Ok(file) = (unsafe {
        CreateFileW(
            PCWSTR(w_tmp.as_ptr()),
            FILE_GENERIC_WRITE.0,
            Default::default(),
            None,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }) else {
        return;
    };
    let mut written = 0u32;
    // SAFETY: `file` is open for write; `message` bytes remain valid during WriteFile.
    let saved = unsafe { WriteFile(file, Some(message.as_bytes()), Some(&mut written), None) }
        .is_ok()
        && written as usize == message.len();
    // SAFETY: `file` opened above.
    unsafe {
        let _ = CloseHandle(file);
    }
    // SAFETY: atomic rename over target on write success.
    let moved = saved
        && unsafe {
            MoveFileExW(
                PCWSTR(w_tmp.as_ptr()),
                PCWSTR(w_path.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .is_ok();
    if !moved {
        // SAFETY: best-effort cleanup of temp file.
        unsafe {
            let _ = DeleteFileW(PCWSTR(w_tmp.as_ptr()));
        }
    }
}
