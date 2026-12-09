//! Streaming update GET transport. Only approved repository/CDN redirects may
//! be followed; default Windows proxy and TLS validation behavior is preserved.
use std::{ffi::c_void, mem::size_of, ptr};
use windows::{
    Win32::{
        Foundation::GetLastError, Networking::WinHttp::*, System::SystemInformation::GetTickCount64,
    },
    core::{PCWSTR, PWSTR, w},
};
type ResultOf<T> = Result<T, String>;
struct Internet(*mut c_void);
impl Internet {
    fn new(value: *mut c_void) -> ResultOf<Self> {
        if value.is_null() {
            Err(native_error("WinHTTP error "))
        } else {
            Ok(Self(value))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: each owned synchronous request closes before its parent handles.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn native_error(prefix: &str) -> String {
    // SAFETY: thread-local Windows last-error retrieval has no prerequisites.
    format!("{prefix}{}", unsafe { GetLastError() }.0)
}
fn call_error(prefix: &str, error: windows::core::Error) -> String {
    // Typed WinHTTP calls capture GetLastError in HRESULT_FROM_WIN32. Use that
    // captured value; formatting/dropping the error can change thread last-error.
    let code = error.code().0 as u32;
    let code = if code & 0xffff0000 == 0x80070000 {
        code & 0xffff
    } else {
        code
    };
    format!("{prefix}{code}")
}
fn tick() -> u64 {
    // SAFETY: system monotonic clock has no pointer prerequisites.
    unsafe { GetTickCount64() }
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
unsafe fn span(pointer: PWSTR, count: u32) -> Vec<u16> {
    if count == 0 {
        Vec::new()
    } else {
        // SAFETY: caller supplies a component span from successful CrackUrl and
        // retains its UTF-16 source until this copy finishes.
        unsafe { std::slice::from_raw_parts(pointer.0, count as usize) }.to_vec()
    }
}
fn header(request: &Internet, query: u32, name: PCWSTR) -> ResultOf<String> {
    let mut bytes = 0;
    // SAFETY: first query retrieves required byte capacity only.
    let _ =
        unsafe { WinHttpQueryHeaders(request.0, query, name, None, &mut bytes, ptr::null_mut()) };
    if bytes == 0 || bytes > 16384 {
        return Err("Invalid update redirect".into());
    }
    let mut value = vec![0u16; (bytes as usize).div_ceil(2)];
    // SAFETY: writable UTF-16 buffer is sized from the byte capacity above.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            query,
            name,
            Some(value.as_mut_ptr().cast()),
            &mut bytes,
            ptr::null_mut(),
        )
    }
    .map_err(|_| "Missing redirect")?;
    value.truncate(value.iter().position(|c| *c == 0).unwrap_or(value.len()));
    Ok(String::from_utf16_lossy(&value))
}
pub(crate) fn receive(
    mut url: String,
    version: &str,
    limit: u64,
    mut ready: impl FnMut() -> bool,
    mut sink: impl FnMut(&[u8]) -> ResultOf<()>,
) -> ResultOf<()> {
    let agent = wide(&format!("PulseTrace/{version}"));
    // SAFETY: terminated agent, default proxy detection, synchronous session.
    let session = Internet::new(unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    })?;
    // SAFETY: fixed original millisecond timeouts on this live session. Preserve
    // the former transport's handling of this advisory timeout call.
    let _ = unsafe { WinHttpSetTimeouts(session.0, 5000, 5000, 8000, 8000) };
    let deadline = tick() + 10 * 60 * 1000;
    for redirects in 0..=5 {
        if !ready() {
            return Err("Update cancelled".into());
        }
        if !crate::update::trusted_url(&url, redirects > 0) {
            return Err("Untrusted update URL or redirect".into());
        }
        let encoded = wide(&url);
        let mut parts = URL_COMPONENTS {
            dwStructSize: size_of::<URL_COMPONENTS>() as u32,
            dwHostNameLength: u32::MAX,
            dwUrlPathLength: u32::MAX,
            dwExtraInfoLength: u32::MAX,
            ..Default::default()
        };
        // SAFETY: output components borrow bounded spans from this live source.
        if unsafe { WinHttpCrackUrl(&encoded[..encoded.len() - 1], 0, &mut parts) }.is_err()
            || parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS
            || parts.nPort != 443
        {
            return Err("HTTPS required".into());
        }
        // SAFETY: successful CrackUrl initialized these component pointers/lengths.
        let (mut host, mut path, extra) = unsafe {
            (
                span(parts.lpszHostName, parts.dwHostNameLength),
                span(parts.lpszUrlPath, parts.dwUrlPathLength),
                span(parts.lpszExtraInfo, parts.dwExtraInfoLength),
            )
        };
        host.push(0);
        path.extend_from_slice(&extra);
        path.push(0);
        // SAFETY: terminated host, validated HTTPS port, session outlives connection.
        let connection =
            Internet::new(unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0) })?;
        // SAFETY: fixed GET and terminated path; parent connection remains alive.
        let request = Internet::new(unsafe {
            WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        })?;
        // SAFETY: one DWORD option, keeping redirects under explicit URL policy.
        let _ = unsafe {
            WinHttpSetOption(
                Some(request.0.cast_const()),
                WINHTTP_OPTION_REDIRECT_POLICY,
                Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()),
            )
        };
        let accept: Vec<u16> = "Accept: application/json, application/octet-stream;q=0.9\r\n"
            .encode_utf16()
            .collect();
        // SAFETY: synchronous GET borrows headers, no upload body or context.
        if let Err(error) = unsafe { WinHttpSendRequest(request.0, Some(&accept), None, 0, 0, 0) } {
            return Err(call_error("Network/proxy/TLS error ", error));
        }
        // SAFETY: synchronous receive on an owned request, no reserved parameter.
        if let Err(error) = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) } {
            return Err(call_error("Network/proxy/TLS error ", error));
        }
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        // SAFETY: fixed numeric status query into exactly one DWORD output.
        let _ = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut size,
                ptr::null_mut(),
            )
        };
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            url = header(&request, WINHTTP_QUERY_LOCATION, PCWSTR::null())?;
            continue;
        }
        if status != 200 {
            let mut remaining = [0u16; 32];
            let mut bytes = size_of_val(&remaining) as u32;
            // SAFETY: fixed custom header into bounded UTF-16 buffer. Only a
            // successful exact "0" matches the old API-quota diagnosis.
            let exhausted = status == 403
                && unsafe {
                    WinHttpQueryHeaders(
                        request.0,
                        WINHTTP_QUERY_CUSTOM,
                        w!("X-RateLimit-Remaining"),
                        Some(remaining.as_mut_ptr().cast()),
                        &mut bytes,
                        ptr::null_mut(),
                    )
                }
                .is_ok()
                && remaining[0] == b'0' as u16
                && remaining[1] == 0;
            return Err(if status == 429 || exhausted {
                "UPDATE_RATE_LIMITED: Release API quota exhausted; retry later or use the release page".into()
            } else {
                format!("Release server HTTP {status}")
            });
        }
        let mut buffer = [0u8; 65536];
        let mut total = 0u64;
        loop {
            if !ready() {
                return Err("Update cancelled".into());
            }
            if tick() > deadline {
                return Err("Update request timed out".into());
            }
            let mut count = 0;
            // SAFETY: live request writes only into the provided initialized chunk.
            if let Err(error) = unsafe {
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                )
            } {
                return Err(call_error("Download interrupted ", error));
            }
            if count as usize > buffer.len() {
                return Err("Response exceeds expected size".into());
            }
            total = total
                .checked_add(count as u64)
                .ok_or("Response exceeds expected size")?;
            if total > limit {
                return Err("Response exceeds expected size".into());
            }
            if count == 0 {
                return Ok(());
            }
            sink(&buffer[..count as usize])?;
        }
    }
    Err("Too many update redirects".into())
}
