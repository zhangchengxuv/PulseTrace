//! Collector identity and handle ownership. Only Windows token identities are
//! accepted; caller-supplied account names or SIDs never authenticate a pipe.
use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, RevertToSelf, SECURITY_ATTRIBUTES,
            TOKEN_QUERY, TOKEN_USER, TokenSessionId, TokenUser,
        },
        System::{
            Pipes::{GetNamedPipeClientSessionId, ImpersonateNamedPipeClient},
            Threading::{GetCurrentProcess, GetCurrentThread, OpenProcessToken, OpenThreadToken},
        },
    },
    core::{PCWSTR, PWSTR},
};
pub(crate) type Answer<T> = Result<T, String>;
pub(crate) const PIPE_CLIENT_ACCESS: u32 = 0x0012019b;
pub(crate) struct Handle(pub HANDLE);
// SAFETY: collector handles are kernel process/token/event/pipe/mapping handles,
// not thread-affine GUI or owned-mutex handles. Their last owner closes them.
unsafe impl Send for Handle {}
// SAFETY: Windows supports concurrent operations on these kernel handles. Rust
// callers separately serialize mutable protocol buffers and overlapped I/O state.
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: this wrapper uniquely owns a successful Win32 kernel handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub sid: String,
    pub session: u32,
}
pub(crate) fn token_identity(token: HANDLE) -> Answer<Identity> {
    let mut length = 0;
    // SAFETY: query the required token buffer length without a destination.
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut length);
    }
    if length < size_of::<TOKEN_USER>() as u32 || length > 65536 {
        return Err("COLLECTOR_IDENTITY_UNAVAILABLE".into());
    }
    let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
    // SAFETY: aligned token buffer covers the requested byte length and remains
    // alive while its embedded SID is converted into owned text.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            length,
            &mut length,
        )
    }
    .map_err(|_| "COLLECTOR_IDENTITY_UNAVAILABLE")?;
    let mut sid = PWSTR::null();
    // SAFETY: successful TokenUser initializes TOKEN_USER and its in-buffer SID.
    unsafe { ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut sid) }
        .map_err(|_| "COLLECTOR_IDENTITY_UNAVAILABLE")?;
    // SAFETY: Windows returned a NUL-terminated allocated SID string. Conversion
    // finishes before the corresponding LocalFree below.
    let sid_text = unsafe { sid.to_string() };
    // SAFETY: ConvertSidToStringSidW allocated this exact local-memory pointer.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sid.0.cast())));
    }
    let sid = sid_text.map_err(|_| "COLLECTOR_IDENTITY_UNAVAILABLE")?;
    let mut session = 0u32;
    let mut returned = 0;
    // SAFETY: session information writes one initialized DWORD output.
    unsafe {
        GetTokenInformation(
            token,
            TokenSessionId,
            Some((&mut session as *mut u32).cast()),
            size_of::<u32>() as u32,
            &mut returned,
        )
    }
    .map_err(|_| "COLLECTOR_IDENTITY_UNAVAILABLE")?;
    if returned != size_of::<u32>() as u32 {
        return Err("COLLECTOR_IDENTITY_UNAVAILABLE".into());
    }
    Ok(Identity { sid, session })
}
pub(crate) fn process_identity(process: HANDLE) -> Answer<Identity> {
    let mut token = HANDLE::default();
    // SAFETY: request query access only; the resulting token is exclusively owned.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }
        .map_err(|_| "COLLECTOR_IDENTITY_UNAVAILABLE")?;
    let token = Handle(token);
    token_identity(token.0)
}
pub(crate) fn current_identity() -> Answer<Identity> {
    // SAFETY: pseudo-handle is borrowed and must not be closed by this function.
    process_identity(unsafe { GetCurrentProcess() })
}
struct Impersonation;
impl Drop for Impersonation {
    fn drop(&mut self) {
        // SAFETY: this scope owns the current thread's temporary pipe impersonation.
        // A failed revert must never allow later operations under the wrong identity.
        if unsafe { RevertToSelf() }.is_err() {
            std::process::abort();
        }
    }
}
pub(crate) fn pipe_identity(pipe: HANDLE) -> Answer<Identity> {
    // SAFETY: server calls only after reading a bounded hello from its own pipe.
    unsafe { ImpersonateNamedPipeClient(pipe) }.map_err(|_| "COLLECTOR_CLIENT_UNVERIFIED")?;
    let impersonation = Impersonation;
    let mut token = HANDLE::default();
    // SAFETY: inspect the thread's token as the service, without exercising any
    // client privilege or performing file/network operations while impersonating.
    unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &mut token) }
        .map_err(|_| "COLLECTOR_CLIENT_UNVERIFIED")?;
    let token = Handle(token);
    let identity = token_identity(token.0);
    drop(impersonation);
    let identity = identity?;
    let mut session = 0;
    // SAFETY: connected pipe has a fixed peer session, independently checked
    // against the token. Session zero callers cannot act as desktop clients.
    unsafe { GetNamedPipeClientSessionId(pipe, &mut session) }
        .map_err(|_| "COLLECTOR_CLIENT_UNVERIFIED")?;
    if session == 0 || session != identity.session {
        return Err("COLLECTOR_CLIENT_UNVERIFIED".into());
    }
    Ok(identity)
}
pub(crate) struct Security {
    descriptor: PSECURITY_DESCRIPTOR,
}
impl Security {
    pub fn new(sddl: &str) -> Answer<Self> {
        let wide: Vec<_> = sddl.encode_utf16().chain(Some(0)).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: length-bounded internal SDDL is terminated; Windows allocates output.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|_| "COLLECTOR_SECURITY_UNAVAILABLE")?;
        Ok(Self { descriptor })
    }
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: false.into(),
        }
    }
}
impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: descriptor is the exact allocation returned by the SDDL conversion.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
        }
    }
}
pub(crate) fn valid_sid(sid: &str) -> bool {
    sid.len() <= 184
        && sid.starts_with("S-1-")
        && sid[4..]
            .split('-')
            .all(|n| !n.is_empty() && n.len() <= 20 && n.bytes().all(|c| c.is_ascii_digit()))
}
pub(crate) fn secure_program(path: &std::path::Path) -> Answer<Handle> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Security::{
        Authorization::{SE_FILE_OBJECT, SetSecurityInfo},
        DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSID,
    };
    let descriptor = Security::new("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)")?;
    let text: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    use windows::Win32::Storage::FileSystem::*;
    // SAFETY: open the exact object without following a reparse point. Holding
    // each secured parent prevents replacement while its child is inspected.
    // Denying write/delete sharing also rejects outstanding writable handles.
    let handle = Handle(
        unsafe {
            CreateFileW(
                PCWSTR(text.as_ptr()),
                0x000e0080,
                FILE_SHARE_READ,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .map_err(|_| "COLLECTOR_INSTALL_PERMISSION")?,
    );
    let mut attributes = FILE_ATTRIBUTE_TAG_INFO::default();
    // SAFETY: owned file/directory handle and one exact initialized output record.
    unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileAttributeTagInfo,
            (&mut attributes as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    }
    .map_err(|_| "COLLECTOR_INSTALL_PATH")?;
    if attributes.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err("COLLECTOR_INSTALL_PATH".into());
    }
    let mut owner = PSID::default();
    let (mut defaulted, mut present) = (
        windows::core::BOOL::default(),
        windows::core::BOOL::default(),
    );
    let mut dacl = std::ptr::null_mut();
    // SAFETY: Windows parsed the owned SDDL descriptor, which outlives these views.
    unsafe {
        GetSecurityDescriptorOwner(descriptor.descriptor, &mut owner, &mut defaulted)
            .map_err(|_| "COLLECTOR_SECURITY_UNAVAILABLE")?;
        GetSecurityDescriptorDacl(
            descriptor.descriptor,
            &mut present,
            &mut dacl,
            &mut defaulted,
        )
        .map_err(|_| "COLLECTOR_SECURITY_UNAVAILABLE")?;
    }
    if !present.as_bool() || owner.is_invalid() || dacl.is_null() {
        return Err("COLLECTOR_SECURITY_UNAVAILABLE".into());
    }
    // SAFETY: installation-only caller supplies a verified non-reparse path under
    // the dedicated Program Files collector root. Never changes Program Files or
    // the user's UI/data directory. Administrator ownership prevents user WRITE_DAC.
    unsafe {
        SetSecurityInfo(
            handle.0,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            Some(owner),
            None,
            Some(dacl),
            None,
        )
    }
    .ok()
    .map_err(|_| "COLLECTOR_INSTALL_PERMISSION")?;
    Ok(handle)
}
pub(crate) fn pipe_security(sid: &str) -> Answer<Security> {
    if !valid_sid(sid) {
        return Err("COLLECTOR_IDENTITY_UNAVAILABLE".into());
    }
    // Data/attribute access and synchronization. Generic write would also grant
    // FILE_CREATE_PIPE_INSTANCE, allowing a user to impersonate a server instance.
    Security::new(&format!(
        "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x{PIPE_CLIENT_ACCESS:08x};;;{sid})"
    ))
}
pub(crate) fn map_security(sid: &str) -> Answer<Security> {
    if !valid_sid(sid) {
        return Err("COLLECTOR_IDENTITY_UNAVAILABLE".into());
    }
    Security::new(&format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{sid})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_identity_and_scoped_descriptors() {
        let identity = current_identity().unwrap();
        assert!(valid_sid(&identity.sid));
        assert!(identity.session > 0);
        let _ = pipe_security(&identity.sid).unwrap();
        let _ = map_security(&identity.sid).unwrap();
        for bad in ["", "S-1-", "S-1-5-21);(A;;GA;;;WD)", "S-1-5--2"] {
            assert!(!valid_sid(bad));
            assert!(pipe_security(bad).is_err());
        }
    }
}
