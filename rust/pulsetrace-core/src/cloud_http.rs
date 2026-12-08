//! WinHTTP WebDAV transport. Redirect, TLS, authentication, cancellation and
//! response bounds retain the existing desktop transport contract.
use serde_json::Value;
use std::{ffi::c_void, mem::size_of, ptr, slice};
use windows::{
    Win32::{Networking::WinHttp::*, System::SystemInformation::GetTickCount64},
    core::PCWSTR,
};
type Answer<T> = Result<T, String>;
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: each wrapper exclusively owns one synchronous WinHTTP handle. Local
            // declaration order closes request, connection and session in that order.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn tick() -> u64 {
    // SAFETY: this monotonic system clock has no pointer prerequisites.
    unsafe { GetTickCount64() }
}
fn check(success: bool, ready: &mut impl FnMut() -> bool) -> Answer<()> {
    if !ready() {
        Err("CLOUD_CANCELLED".into())
    } else if !success {
        Err("CLOUD_NETWORK_OR_TLS_FAILED".into())
    } else {
        Ok(())
    }
}
fn option(h: &Handle, key: u32, value: u32) -> bool {
    // SAFETY: option borrows a four-byte DWORD for this synchronous call only.
    unsafe { WinHttpSetOption(Some(h.0.cast_const()), key, Some(&value.to_ne_bytes())) }.is_ok()
}
fn text<'a>(p: &'a Value, k: &str) -> Answer<&'a str> {
    p[k].as_str().ok_or_else(|| "CLOUD_INVALID_TEXT".into())
}
pub fn request(p: &Value, body: &[u8], mut ready: impl FnMut() -> bool) -> Answer<(u32, Vec<u8>)> {
    let url = wide(text(p, "url")?);
    let method = text(p, "method")?;
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        dwUserNameLength: u32::MAX,
        dwPasswordLength: u32::MAX,
        ..Default::default()
    };
    // SAFETY: URL components borrow slices of this live UTF-16 input; the API
    // initializes all requested pointers and lengths before a successful return.
    if unsafe { WinHttpCrackUrl(&url[..url.len() - 1], 0, &mut parts) }.is_err()
        || parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS
        || parts.dwUserNameLength != 0
        || parts.dwPasswordLength != 0
        || parts.dwExtraInfoLength != 0
    {
        return Err("CLOUD_HTTPS_REQUIRED".into());
    }
    // SAFETY: successful CrackUrl returned nonempty component spans inside url.
    let host = if parts.dwHostNameLength == 0 {
        &[]
    } else {
        // SAFETY: a nonempty host span is supplied by successful CrackUrl.
        unsafe { slice::from_raw_parts(parts.lpszHostName.0, parts.dwHostNameLength as usize) }
    };
    let host: Vec<_> = host.iter().copied().chain(Some(0)).collect();
    let path = if parts.dwUrlPathLength == 0 {
        wide("/")
    } else {
        // SAFETY: the nonempty path points into live input and is copied before use.
        unsafe { slice::from_raw_parts(parts.lpszUrlPath.0, parts.dwUrlPathLength as usize) }
            .iter()
            .copied()
            .chain(Some(0))
            .collect()
    };
    // SAFETY: fixed NUL-terminated agent; automatic proxy has no explicit strings.
    let session = Handle(unsafe {
        WinHttpOpen(
            windows::core::w!("PulseTrace WebDAV/1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    check(!session.0.is_null(), &mut ready)?;
    check(
        // SAFETY: initialized owned session, fixed millisecond timeout values.
        unsafe { WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 10000) }.is_ok(),
        &mut ready,
    )?;
    let protocols = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
    if !option(&session, WINHTTP_OPTION_SECURE_PROTOCOLS, protocols) {
        check(
            option(
                &session,
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
            ),
            &mut ready,
        )?;
    }
    // SAFETY: host is terminated and session lives beyond this owned connection.
    let connection =
        Handle(unsafe { WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parts.nPort, 0) });
    check(!connection.0.is_null(), &mut ready)?;
    let verb = wide(method);
    // SAFETY: verb/path are terminated; parent handles outlive this request.
    let request = Handle(unsafe {
        WinHttpOpenRequest(
            connection.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    check(!request.0.is_null(), &mut ready)?;
    check(
        option(
            &request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        ),
        &mut ready,
    )?;
    check(
        option(
            &request,
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        ),
        &mut ready,
    )?;
    let account = wide(text(p, "account")?);
    let password = wide(text(p, "password")?);
    check(
        // SAFETY: credentials are terminated and borrowed only during this call;
        // certificate validation remains enabled and redirects remain disabled.
        unsafe {
            WinHttpSetCredentials(
                request.0,
                WINHTTP_AUTH_TARGET_SERVER,
                WINHTTP_AUTH_SCHEME_BASIC.0,
                PCWSTR(account.as_ptr()),
                PCWSTR(password.as_ptr()),
                ptr::null_mut(),
            )
        }
        .is_ok(),
        &mut ready,
    )?;
    let mut headers = format!(
        "Depth: {}\r\nContent-Type: application/octet-stream\r\n",
        if p["depth"].as_u64() == Some(1) { 1 } else { 0 }
    );
    if p["create_only"].as_bool() == Some(true) {
        headers.push_str("If-None-Match: *\r\n");
    }
    let headers: Vec<_> = headers.encode_utf16().collect();
    let total = u32::try_from(body.len()).map_err(|_| "CLOUD_UPLOAD_INTERRUPTED")?;
    check(
        // SAFETY: headers are length-delimited, upload body follows via WriteData.
        unsafe { WinHttpSendRequest(request.0, Some(&headers), None, 0, total, 0) }.is_ok(),
        &mut ready,
    )?;
    let deadline = tick().wrapping_add(180000);
    let mut offset = 0;
    while offset < body.len() {
        let chunk = (body.len() - offset).min(65536);
        let mut written = 0;
        check(
            // SAFETY: this exact readable body chunk is borrowed synchronously.
            unsafe {
                WinHttpWriteData(
                    request.0,
                    Some(body[offset..].as_ptr().cast()),
                    chunk as u32,
                    &mut written,
                )
            }
            .is_ok(),
            &mut ready,
        )?;
        if written == 0 || written as usize > chunk || tick() > deadline {
            return Err("CLOUD_UPLOAD_INTERRUPTED".into());
        }
        offset += written as usize;
    }
    check(
        // SAFETY: synchronous request; no reserved data is supplied.
        unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) }.is_ok(),
        &mut ready,
    )?;
    let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
    check(
        // SAFETY: numeric status writes at most the initialized DWORD output.
        unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut size,
                ptr::null_mut(),
            )
        }
        .is_ok(),
        &mut ready,
    )?;
    let limit = if method == "PROPFIND" {
        2 * 1024 * 1024
    } else {
        128 * 1024 * 1024 + 52
    };
    let mut out = Vec::new();
    let mut buffer = [0u8; 65536];
    loop {
        let mut count = 0;
        check(
            // SAFETY: owned request writes within the supplied initialized buffer capacity.
            unsafe {
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut count,
                )
            }
            .is_ok(),
            &mut ready,
        )?;
        if count == 0 {
            break;
        }
        let count = count as usize;
        if count > buffer.len() || out.len() + count > limit || tick() > deadline {
            return Err("CLOUD_RESPONSE_LIMIT".into());
        }
        out.extend_from_slice(&buffer[..count]);
    }
    Ok((status, out))
}
