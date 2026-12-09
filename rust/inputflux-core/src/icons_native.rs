//! Display-only local EXE resources, using the same GDI+ PNG encoder as the
//! existing UI. No process is executed and no icon is persisted here.
use std::ptr;
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        Graphics::GdiPlus::*,
        Security::Cryptography::{
            CRYPT_STRING, CRYPT_STRING_BASE64, CRYPT_STRING_NOCRLF, CryptBinaryToStringA,
        },
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{
                STATFLAG_NONAME, STATSTG,
                StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream},
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::{
            Shell::ExtractIconExW,
            WindowsAndMessaging::{DestroyIcon, HICON},
        },
    },
    core::{GUID, PCWSTR, PSTR},
};
struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: the extracted icon is owned and outlives its bitmap conversion.
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}
struct Gdi(usize);
impl Drop for Gdi {
    fn drop(&mut self) {
        // SAFETY: this token belongs to one successful startup and all images
        // created with it have already been disposed by reverse local drop order.
        unsafe {
            GdiplusShutdown(self.0);
        }
    }
}
struct Image(*mut GpBitmap);
impl Drop for Image {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: bitmap is uniquely owned; its GDI+ startup remains alive.
            unsafe {
                let _ = GdipDisposeImage(self.0.cast());
            }
        }
    }
}
struct Locked(HGLOBAL);
impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: constructed only after a successful GlobalLock. The owning
        // delete-on-release stream remains alive until this guard is dropped.
        unsafe {
            let _ = GlobalUnlock(self.0);
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn encode(bytes: &[u8]) -> Option<String> {
    let flags = CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_NOCRLF);
    let mut size = 0;
    // SAFETY: bounded PNG bytes are borrowed; first call only queries capacity.
    if !unsafe { CryptBinaryToStringA(bytes, flags, None, &mut size) }.as_bool() {
        return None;
    }
    let mut encoded = vec![0; size as usize];
    // SAFETY: writable buffer has precisely the capacity queried above. Windows
    // returns the written character count excluding the terminating NUL.
    if !unsafe { CryptBinaryToStringA(bytes, flags, Some(PSTR(encoded.as_mut_ptr())), &mut size) }
        .as_bool()
    {
        return None;
    }
    encoded.truncate(size as usize);
    Some(format!(
        "data:image/png;base64,{}",
        String::from_utf8(encoded).ok()?
    ))
}
fn extract(path: &str) -> Option<String> {
    let id = crate::rankings::identity(path, "");
    let path = id["path"].as_str()?;
    if !id["key"].as_str()?.starts_with("exe:")
        || path.len() < 4
        || !path.get(path.len() - 4..)?.eq_ignore_ascii_case(".exe")
    {
        return None;
    }
    let root = wide(path.get(..3)?);
    // SAFETY: canonical identity guarantees a local drive-qualified path. The
    // root query rejects mapped remote drives before resource extraction.
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == 4 {
        return None;
    }
    let path = wide(path);
    let mut icon = HICON::default();
    // SAFETY: fixed icon index and one initialized small-icon output slot.
    if unsafe { ExtractIconExW(PCWSTR(path.as_ptr()), 0, None, Some(&mut icon), 1) } == 0
        || icon.is_invalid()
    {
        return None;
    }
    let icon = Icon(icon);
    let mut token = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    // SAFETY: matching native structure with no callbacks or hooks. Token is
    // retained until every bitmap and stream created below has been released.
    if unsafe { GdiplusStartup(&mut token, &input, ptr::null_mut()) } != Ok {
        return None;
    }
    let _gdi = Gdi(token);
    let mut bitmap = ptr::null_mut();
    // SAFETY: extracted icon is alive; bitmap output is uniquely owned on success.
    let status = unsafe { GdipCreateBitmapFromHICON(icon.0, &mut bitmap) };
    let bitmap = Image(bitmap);
    if status != Ok || bitmap.0.is_null() {
        return None;
    }
    // SAFETY: null HGLOBAL requests a new, delete-on-release owned memory stream.
    let stream = unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }.ok()?;
    let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    // SAFETY: bitmap, stream and PNG encoder ID are alive and valid. No optional
    // encoder parameters are supplied, preserving the original rendering.
    if unsafe { GdipSaveImageToStream(bitmap.0.cast(), &stream, &png, ptr::null()) } != Ok {
        return None;
    }
    let mut stat = STATSTG::default();
    // SAFETY: initialized output, NONAME avoids allocating a stream name.
    unsafe { stream.Stat(&mut stat, STATFLAG_NONAME) }.ok()?;
    if stat.cbSize == 0 || stat.cbSize >= 65536 {
        return None;
    }
    // SAFETY: stream is the memory stream created above and remains owned.
    let memory = unsafe { GetHGlobalFromStream(&stream) }.ok()?;
    // SAFETY: the live stream owns this global allocation. Validate its allocation
    // size independently before constructing any borrowed byte slice.
    if unsafe { GlobalSize(memory) } < stat.cbSize as usize {
        return None;
    }
    // SAFETY: live global allocation is unlocked again before stream destruction.
    let bytes = unsafe { GlobalLock(memory) };
    if bytes.is_null() {
        return None;
    }
    let _locked = Locked(memory);
    // SAFETY: stat length is nonzero, under 64 KiB and within the locked block.
    encode(unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), stat.cbSize as usize) })
}
pub(crate) fn application_icon(path: &str) -> String {
    extract(path).unwrap_or_default()
}
