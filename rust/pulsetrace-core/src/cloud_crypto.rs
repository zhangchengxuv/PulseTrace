//! Windows CNG/DPAPI compatibility with the existing PTDAV001 archive format.
use std::{ffi::c_void, ptr};
type Handle = *mut c_void;
#[repr(C)]
struct Auth {
    size: u32,
    version: u32,
    nonce: *mut u8,
    nonce_len: u32,
    aad: *mut u8,
    aad_len: u32,
    tag: *mut u8,
    tag_len: u32,
    mac: *mut u8,
    mac_len: u32,
    aad_count: u32,
    data_count: u64,
    flags: u32,
}
#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}
#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(
        out: *mut Handle,
        name: *const u16,
        provider: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(alg: Handle, flags: u32) -> i32;
    fn BCryptGenRandom(alg: Handle, bytes: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptDeriveKeyPBKDF2(
        alg: Handle,
        password: *const u8,
        password_len: u32,
        salt: *const u8,
        salt_len: u32,
        iterations: u64,
        key: *mut u8,
        key_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptSetProperty(
        alg: Handle,
        name: *const u16,
        value: *const u8,
        len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptGenerateSymmetricKey(
        alg: Handle,
        out: *mut Handle,
        object: *mut u8,
        object_len: u32,
        secret: *const u8,
        secret_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
    fn BCryptEncrypt(
        key: Handle,
        input: *const u8,
        input_len: u32,
        auth: *mut Auth,
        iv: *mut u8,
        iv_len: u32,
        output: *mut u8,
        output_len: u32,
        written: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptDecrypt(
        key: Handle,
        input: *const u8,
        input_len: u32,
        auth: *mut Auth,
        iv: *mut u8,
        iv_len: u32,
        output: *mut u8,
        output_len: u32,
        written: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptHash(
        alg: Handle,
        secret: *const u8,
        secret_len: u32,
        data: *const u8,
        len: u32,
        output: *mut u8,
        output_len: u32,
    ) -> i32;
}
#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(p: Handle) -> Handle;
}
pub fn wipe(bytes: &mut [u8]) {
    for b in bytes {
        // SAFETY: each reference is unique and writable. Volatile stores retain erasure.
        unsafe { ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}
struct Secret([u8; 32]);
impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0)
    }
}
struct Algorithm(Handle);
impl Drop for Algorithm {
    fn drop(&mut self) {
        // SAFETY: owns the successful CNG algorithm handle exactly once.
        unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
    }
}
struct Key(Handle);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: owns the successful CNG key handle exactly once.
        unsafe { BCryptDestroyKey(self.0) };
    }
}
fn check(code: i32) -> Result<(), String> {
    if code < 0 {
        Err("CLOUD_CRYPTO_FAILED".into())
    } else {
        Ok(())
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
impl Algorithm {
    fn new(name: &str, flags: u32) -> Result<Self, String> {
        let name = wide(name);
        let mut h = ptr::null_mut();
        // SAFETY: terminated name and output handle live through synchronous CNG call.
        check(unsafe { BCryptOpenAlgorithmProvider(&mut h, name.as_ptr(), ptr::null(), flags) })?;
        Ok(Self(h))
    }
}
pub fn random(bytes: &mut [u8]) -> Result<(), String> {
    // SAFETY: caller owns the entire output slice; bounded length fits Windows ULONG.
    check(unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            bytes.as_mut_ptr(),
            u32::try_from(bytes.len()).map_err(|_| "CLOUD_CRYPTO_FAILED")?,
            2,
        )
    })
}
pub fn sha256(bytes: &[u8]) -> Result<String, String> {
    let alg = Algorithm::new("SHA256", 0)?;
    let mut out = [0u8; 32];
    // SAFETY: CNG reads the borrowed bytes and writes exactly 32 bytes to out.
    check(unsafe {
        BCryptHash(
            alg.0,
            ptr::null(),
            0,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).map_err(|_| "CLOUD_CRYPTO_FAILED")?,
            out.as_mut_ptr(),
            32,
        )
    })?;
    Ok(out.iter().map(|c| format!("{c:02x}")).collect())
}
pub fn identity() -> Result<String, String> {
    let mut b = [0u8; 16];
    random(&mut b)?;
    Ok(sha256(&b)?[..32].into())
}
pub fn crypt(data: &[u8], password: &str, encrypt: bool) -> Result<Vec<u8>, String> {
    const HEADER: usize = 52;
    const LIMIT: usize = 128 * 1024 * 1024;
    const MAGIC: &[u8] = b"PTDAV001";
    if !(12..=1024).contains(&password.len()) {
        return Err("CLOUD_ENCRYPTION_PASSWORD_REQUIRED".into());
    }
    if data.len() > if encrypt { LIMIT } else { LIMIT + HEADER }
        || (!encrypt && (data.len() < HEADER || &data[..8] != MAGIC))
    {
        return Err("CLOUD_ARCHIVE_FORMAT".into());
    }
    let mut prefix = [0u8; HEADER];
    if encrypt {
        prefix[..8].copy_from_slice(MAGIC);
        random(&mut prefix[8..36])?;
    } else {
        prefix.copy_from_slice(&data[..HEADER]);
    }
    let sha = Algorithm::new("SHA256", 8)?;
    let mut secret = Secret([0; 32]);
    // SAFETY: all password/salt/key buffers have the explicit CNG lengths and
    // remain alive; the secret is cleared on every return path.
    check(unsafe {
        BCryptDeriveKeyPBKDF2(
            sha.0,
            password.as_ptr(),
            password.len() as u32,
            prefix[8..].as_ptr(),
            16,
            200000,
            secret.0.as_mut_ptr(),
            32,
            0,
        )
    })?;
    let aes = Algorithm::new("AES", 0)?;
    let property = wide("ChainingMode");
    let mode = wide("ChainingModeGCM");
    // SAFETY: both property strings are terminated UTF-16; the byte length
    // includes the GCM mode terminator, matching the original Windows call.
    check(unsafe {
        BCryptSetProperty(
            aes.0,
            property.as_ptr(),
            mode.as_ptr().cast(),
            (mode.len() * 2) as u32,
            0,
        )
    })?;
    let mut h = ptr::null_mut();
    // SAFETY: secret has 32 bytes; CNG allocates the key object and initializes h.
    check(unsafe {
        BCryptGenerateSymmetricKey(aes.0, &mut h, ptr::null_mut(), 0, secret.0.as_ptr(), 32, 0)
    })?;
    let key = Key(h);
    let mut auth = Auth {
        size: std::mem::size_of::<Auth>() as u32,
        version: 1,
        nonce: prefix[24..].as_mut_ptr(),
        nonce_len: 12,
        aad: prefix.as_mut_ptr(),
        aad_len: 24,
        tag: prefix[36..].as_mut_ptr(),
        tag_len: 16,
        mac: ptr::null_mut(),
        mac_len: 0,
        aad_count: 0,
        data_count: 0,
        flags: 0,
    };
    let input = if encrypt { data } else { &data[HEADER..] };
    let mut out = vec![0u8; input.len() + if encrypt { HEADER } else { 0 }];
    let offset = if encrypt { HEADER } else { 0 };
    let mut written = 0;
    // SAFETY: CNG only borrows the initialized auth structure and disjoint
    // input/output buffers. Prefix contains the nonce, AAD and mutable GCM tag.
    let code = unsafe {
        if encrypt {
            BCryptEncrypt(
                key.0,
                input.as_ptr(),
                input.len() as u32,
                &mut auth,
                ptr::null_mut(),
                0,
                out[offset..].as_mut_ptr(),
                input.len() as u32,
                &mut written,
                0,
            )
        } else {
            BCryptDecrypt(
                key.0,
                input.as_ptr(),
                input.len() as u32,
                &mut auth,
                ptr::null_mut(),
                0,
                out.as_mut_ptr(),
                out.len() as u32,
                &mut written,
                0,
            )
        }
    };
    if code < 0 {
        wipe(&mut out);
        return Err(if encrypt {
            "CLOUD_CRYPTO_FAILED"
        } else {
            "CLOUD_PASSWORD_OR_INTEGRITY_FAILED"
        }
        .into());
    }
    if encrypt {
        out[..HEADER].copy_from_slice(&prefix);
    }
    Ok(out)
}
pub fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    protect_named(bytes, encrypt, "PulseTrace cloud")
}
pub(crate) fn protect_named(bytes: &[u8], encrypt: bool, label: &str) -> Result<Vec<u8>, String> {
    let input = Blob {
        len: u32::try_from(bytes.len()).map_err(|_| "CLOUD_FILE_SIZE_OR_READ_FAILED")?,
        data: bytes.as_ptr().cast_mut(),
    };
    let mut output = Blob {
        len: 0,
        data: ptr::null_mut(),
    };
    let desc = wide(label);
    // SAFETY: DPAPI borrows input and allocates output via LocalAlloc. UI is
    // forbidden. The returned buffer is copied, wiped and freed before return.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                desc.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(if encrypt {
                "CLOUD_CREDENTIAL_STORE_FAILED"
            } else {
                "CLOUD_CREDENTIAL_READ_FAILED"
            }
            .into());
        }
        let borrowed = if output.len == 0 {
            &mut []
        } else {
            std::slice::from_raw_parts_mut(output.data, output.len as usize)
        };
        let result = borrowed.to_vec();
        wipe(borrowed);
        LocalFree(output.data.cast());
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn abi() {
        assert_eq!(std::mem::size_of::<Auth>(), 88);
        assert_eq!(std::mem::offset_of!(Auth, data_count), 72);
        assert_eq!(std::mem::size_of::<Blob>(), 16);
    }
}
