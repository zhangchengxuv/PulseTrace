//! Update files retain streaming hashing and the original Authenticode policy.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    mem::size_of,
    os::windows::ffi::OsStrExt,
    path::Path,
};
use windows::{
    Win32::{
        Foundation::HWND,
        Security::{Cryptography::*, WinTrust::*},
    },
    core::PCWSTR,
};
struct Algorithm(BCRYPT_ALG_HANDLE);
impl Drop for Algorithm {
    fn drop(&mut self) {
        // SAFETY: uniquely owned successful CNG algorithm; its hash is gone first.
        unsafe {
            let _ = BCryptCloseAlgorithmProvider(self.0, 0);
        }
    }
}
struct Hash(BCRYPT_HASH_HANDLE);
impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: successful unique hash handle; backing bytes and algorithm live.
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub(crate) fn sha256_file(file: &Path) -> Result<String, String> {
    let mut algorithm = BCRYPT_ALG_HANDLE::default();
    // SAFETY: fixed SHA-256 algorithm, no custom provider, initialized output.
    if unsafe {
        BCryptOpenAlgorithmProvider(
            &mut algorithm,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
    }
    .0 < 0
    {
        return Err("SHA-256 unavailable".into());
    }
    let algorithm = Algorithm(algorithm);
    let (mut size, mut received) = ([0u8; 4], 0);
    // SAFETY: the queried object property is one ULONG, returned into four bytes.
    if unsafe {
        BCryptGetProperty(
            BCRYPT_HANDLE(algorithm.0.0),
            BCRYPT_OBJECT_LENGTH,
            Some(&mut size),
            &mut received,
            0,
        )
    }
    .0 < 0
        || received != 4
    {
        return Err("SHA-256 state unavailable".into());
    }
    let size = u32::from_ne_bytes(size) as usize;
    if size > 16 * 1024 * 1024 {
        return Err("SHA-256 state unavailable".into());
    }
    let mut object = vec![0u8; size];
    let mut hash = BCRYPT_HASH_HANDLE::default();
    // SAFETY: stable backing allocation lives longer than the owned hash handle.
    if unsafe { BCryptCreateHash(algorithm.0, &mut hash, Some(&mut object), None, 0) }.0 < 0 {
        return Err("Cannot create SHA-256".into());
    }
    let hash = Hash(hash);
    let mut input = File::open(file).map_err(|_| "Cannot read downloaded file")?;
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer).map_err(|_| "File read failed")?;
        if count == 0 {
            break;
        }
        // SAFETY: CNG borrows only the initialized portion of this read buffer.
        if unsafe { BCryptHashData(hash.0, &buffer[..count], 0) }.0 < 0 {
            return Err("SHA-256 failed".into());
        }
    }
    let mut digest = [0u8; 32];
    // SAFETY: SHA-256 produces exactly the supplied 32-byte digest.
    if unsafe { BCryptFinishHash(hash.0, &mut digest, 0) }.0 < 0 {
        return Err("SHA-256 finalization failed".into());
    }
    Ok(hex(&digest))
}
pub(crate) fn pe64(file: &Path) -> bool {
    let valid = (|| -> std::io::Result<bool> {
        let mut input = File::open(file)?;
        let mut dos = [0u8; 64];
        input.read_exact(&mut dos)?;
        let offset = i32::from_le_bytes(dos[60..64].try_into().expect("four bytes"));
        if &dos[..2] != b"MZ" || !(64..=1024 * 1024).contains(&offset) {
            return Ok(false);
        }
        input.seek(SeekFrom::Start(offset as u64))?;
        let mut nt = [0u8; 264];
        input.read_exact(&mut nt)?;
        Ok(&nt[..4] == b"PE\0\0"
            && u16::from_le_bytes([nt[4], nt[5]]) == 0x8664
            && u16::from_le_bytes([nt[24], nt[25]]) == 0x20b)
    })();
    valid.unwrap_or(false)
}
pub(crate) fn trusted_installer(file: &Path, pin: &[u8]) -> bool {
    if pin.len() != 64 || !pe64(file) {
        return false;
    }
    let name: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: exact native structures and live terminated path. No UI; preserve
    // chain revocation checks. The state is closed after inspecting its signer.
    let trust = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast(),
        )
    };
    let valid = (|| -> bool {
        if trust != 0 {
            return false;
        }
        // SAFETY: state belongs to the completed WinVerifyTrust call above.
        let provider = unsafe { WTHelperProvDataFromStateData(data.hWVTStateData) };
        if provider.is_null() {
            return false;
        }
        // SAFETY: trust provider owns this chain until WTD_STATEACTION_CLOSE.
        let signer = unsafe { WTHelperGetProvSignerFromChain(provider, 0, false, 0) };
        if signer.is_null() {
            return false;
        }
        // SAFETY: valid provider-owned signer, first certificate only after bounds.
        let signer = unsafe { &*signer };
        if signer.csCertChain == 0 || signer.pasCertChain.is_null() {
            return false;
        }
        // SAFETY: csCertChain establishes that element zero exists.
        let certificate = unsafe { (*signer.pasCertChain).pCert };
        if certificate.is_null() {
            return false;
        }
        let (mut digest, mut length) = ([0u8; 32], 32);
        // SAFETY: borrowed live certificate and a correctly sized SHA-256 output.
        unsafe {
            CertGetCertificateContextProperty(
                certificate,
                CERT_SHA256_HASH_PROP_ID,
                Some(digest.as_mut_ptr().cast()),
                &mut length,
            )
        }
        .is_ok()
            && length == 32
            && hex(&digest).as_bytes() == pin
    })();
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: close exactly the trust state created above, including failed trust.
    unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut data as *mut WINTRUST_DATA).cast(),
        );
    }
    valid
}
