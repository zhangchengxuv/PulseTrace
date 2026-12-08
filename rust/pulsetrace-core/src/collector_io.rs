//! Local byte-pipe framing with bounded messages and cancellable overlapped I/O.
//! Pending buffers/OVERLAPPED storage survive cancellation until Windows reports
//! completion; a slow peer cannot keep a request alive indefinitely.
use crate::collector_security::{Answer, Handle, PIPE_CLIENT_ACCESS, Security, pipe_security};
use std::sync::Arc;
use windows::{
    Win32::{
        Foundation::WAIT_OBJECT_0,
        Storage::FileSystem::*,
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Pipes::*,
            SystemInformation::GetTickCount64,
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
        },
    },
    core::PCWSTR,
};
pub(crate) const MAX_REQUEST: usize = 64 * 1024;
pub(crate) const MAX_RESPONSE: usize = 96 * 1024 * 1024;
pub(crate) fn event() -> Answer<Arc<Handle>> {
    // SAFETY: unnamed manual-reset event is exclusively owned and non-inheritable.
    let handle = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|_| "COLLECTOR_IO_UNAVAILABLE")?;
    Ok(Arc::new(Handle(handle)))
}
pub(crate) fn signal(event: &Handle) {
    // SAFETY: kernel event remains alive through the caller's shared ownership.
    unsafe {
        let _ = SetEvent(event.0);
    }
}
fn tick() -> u64 {
    // SAFETY: system clock has no handle or buffer prerequisites.
    unsafe { GetTickCount64() }
}
pub(crate) struct Pipe {
    pub handle: Handle,
    stop: Arc<Handle>,
}
impl Pipe {
    pub fn server(name: &str, sid: &str, stop: Arc<Handle>, first: bool) -> Answer<Self> {
        let security = pipe_security(sid)?;
        Self::server_with(name, &security, stop, first)
    }
    fn server_with(
        name: &str,
        security: &Security,
        stop: Arc<Handle>,
        first: bool,
    ) -> Answer<Self> {
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        let attributes = security.attributes();
        let flags = PIPE_ACCESS_DUPLEX
            | FILE_FLAG_OVERLAPPED
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                FILE_FLAGS_AND_ATTRIBUTES(0)
            };
        // SAFETY: fixed local pipe name, non-inherited DACL and bounded kernel buffers;
        // remote clients are rejected by the pipe itself, before protocol handling.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                flags,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                32,
                65536,
                65536,
                2000,
                Some(&attributes),
            )
        };
        if handle.is_invalid() {
            return Err("COLLECTOR_PIPE_UNAVAILABLE".into());
        }
        Ok(Self {
            handle: Handle(handle),
            stop,
        })
    }
    pub fn client(name: &str, stop: Arc<Handle>) -> Answer<Self> {
        let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: local fixed pipe. Explicit data rights omit FILE_CREATE_PIPE_INSTANCE;
        // identification-only SQOS prevents a server from using the client's privilege.
        let opened = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                PIPE_CLIENT_ACCESS,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        }
        .map_err(|error| {
            format!(
                "COLLECTOR_PIPE_UNAVAILABLE: {}",
                error.code().0 as u32 & 0xffff
            )
        })?;
        Ok(Self {
            handle: Handle(opened),
            stop,
        })
    }
    fn finish(&self, overlap: &OVERLAPPED, pending: bool, timeout: u32) -> Answer<u32> {
        if pending {
            // SAFETY: both event handles and OVERLAPPED storage outlive the wait.
            let waited =
                unsafe { WaitForMultipleObjects(&[self.stop.0, overlap.hEvent], false, timeout) };
            if waited.0 != WAIT_OBJECT_0.0 + 1 {
                let mut ignored = 0;
                // SAFETY: request cancellation, then wait for final completion before its
                // buffer/OVERLAPPED is released, even when completion raced cancellation.
                unsafe {
                    let _ = CancelIoEx(self.handle.0, Some(overlap));
                    let _ = GetOverlappedResult(self.handle.0, overlap, &mut ignored, true);
                }
                return Err(if waited == WAIT_OBJECT_0 {
                    "COLLECTOR_STOPPED"
                } else {
                    "COLLECTOR_IO_TIMEOUT"
                }
                .into());
            }
        }
        let mut count = 0;
        // SAFETY: I/O completed or was synchronously successful. No buffers are reused
        // until the final completion status and byte count are obtained.
        unsafe { GetOverlappedResult(self.handle.0, overlap, &mut count, true) }
            .map_err(|_| "COLLECTOR_DISCONNECTED")?;
        Ok(count)
    }
    pub fn accept(&self) -> Answer<()> {
        let completed = event()?;
        let mut overlap = OVERLAPPED {
            hEvent: completed.0,
            ..Default::default()
        };
        // SAFETY: owned overlapped pipe and stable stack state survive completion.
        let result = unsafe { ConnectNamedPipe(self.handle.0, Some(&mut overlap)) };
        if let Err(error) = result {
            let code = error.code().0 as u32;
            if code == 0x80070217 {
                return Ok(());
            } // ERROR_PIPE_CONNECTED
            if code != 0x800703e5 {
                return Err("COLLECTOR_DISCONNECTED".into());
            }
            self.finish(&overlap, true, u32::MAX)?;
        } else {
            self.finish(&overlap, false, u32::MAX)?;
        }
        Ok(())
    }
    fn transfer(
        &self,
        input: Option<&[u8]>,
        output: Option<&mut [u8]>,
        deadline: u64,
    ) -> Answer<usize> {
        let left = deadline.saturating_sub(tick());
        if left == 0 {
            return Err("COLLECTOR_IO_TIMEOUT".into());
        }
        let completed = event()?;
        let mut overlap = OVERLAPPED {
            hEvent: completed.0,
            ..Default::default()
        };
        let capacity = input
            .as_ref()
            .map_or_else(|| output.as_ref().map_or(0, |v| v.len()), |v| v.len());
        // SAFETY: exactly one live span is borrowed for a bounded overlapped operation.
        // finish below waits through success or cancellation before either span drops.
        let result = unsafe {
            if let Some(bytes) = input {
                WriteFile(self.handle.0, Some(bytes), None, Some(&mut overlap))
            } else {
                ReadFile(self.handle.0, output, None, Some(&mut overlap))
            }
        };
        let pending = match result {
            Ok(()) => false,
            Err(error) if error.code().0 as u32 == 0x800703e5 => true,
            Err(_) => return Err("COLLECTOR_DISCONNECTED".into()),
        };
        let count =
            self.finish(&overlap, pending, left.min(u64::from(u32::MAX - 1)) as u32)? as usize;
        if count == 0 || count > capacity {
            return Err("COLLECTOR_DISCONNECTED".into());
        }
        Ok(count)
    }
    fn read_exact(&self, out: &mut [u8], deadline: u64) -> Answer<()> {
        let mut at = 0;
        while at < out.len() {
            at += self.transfer(None, Some(&mut out[at..]), deadline)?;
        }
        Ok(())
    }
    fn write_all(&self, bytes: &[u8], deadline: u64) -> Answer<()> {
        let mut at = 0;
        while at < bytes.len() {
            at += self.transfer(Some(&bytes[at..]), None, deadline)?;
        }
        Ok(())
    }
    pub fn read(&self, max: usize, timeout: u32) -> Answer<Vec<u8>> {
        let deadline = tick().saturating_add(u64::from(timeout));
        let mut header = [0u8; 4];
        self.read_exact(&mut header, deadline)?;
        let len = u32::from_le_bytes(header) as usize;
        if len == 0 || len > max {
            return Err("COLLECTOR_MESSAGE_CAPACITY".into());
        }
        let mut bytes = vec![0; len];
        self.read_exact(&mut bytes, deadline)?;
        Ok(bytes)
    }
    pub fn write(&self, bytes: &[u8], max: usize, timeout: u32) -> Answer<()> {
        if bytes.is_empty() || bytes.len() > max || bytes.len() > u32::MAX as usize {
            return Err("COLLECTOR_MESSAGE_CAPACITY".into());
        }
        let deadline = tick().saturating_add(u64::from(timeout));
        self.write_all(&(bytes.len() as u32).to_le_bytes(), deadline)?;
        self.write_all(bytes, deadline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collector_security::{current_identity, pipe_identity};
    #[test]
    fn native_local_pipe_identity_bounds_and_cancel() {
        let identity = current_identity().unwrap();
        let stop = event().unwrap();
        // SAFETY: read our process ID without opening or changing any process.
        let pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
        let name = format!("\\\\.\\pipe\\PulseTrace.Collector.Test.{pid}");
        let server = Pipe::server(&name, &identity.sid, stop.clone(), true).unwrap();
        let address = name.clone();
        let client_stop = event().unwrap();
        let fail_stop = stop.clone();
        let client = std::thread::spawn(move || {
            let client = match Pipe::client(&address, client_stop) {
                Ok(client) => client,
                Err(error) => {
                    signal(&fail_stop);
                    panic!("{error}")
                }
            };
            client.write(b"hello", MAX_REQUEST, 2000).unwrap();
            assert_eq!(client.read(MAX_RESPONSE, 2000).unwrap(), b"reply");
            client
                .write_all(&u32::MAX.to_le_bytes(), tick() + 2000)
                .unwrap();
        });
        server.accept().unwrap();
        assert!(
            Pipe::server(&name, &identity.sid, event().unwrap(), false).is_err(),
            "data access must not grant server-instance creation"
        );
        assert_eq!(server.read(MAX_REQUEST, 2000).unwrap(), b"hello");
        assert_eq!(pipe_identity(server.handle.0).unwrap(), identity);
        server.write(b"reply", MAX_RESPONSE, 2000).unwrap();
        assert_eq!(
            server.read(MAX_REQUEST, 2000).unwrap_err(),
            "COLLECTOR_MESSAGE_CAPACITY"
        );
        client.join().unwrap();
        let waiting =
            Pipe::server(&format!("{name}.cancel"), &identity.sid, stop.clone(), true).unwrap();
        let waiter = std::thread::spawn(move || waiting.accept());
        signal(&stop);
        assert_eq!(waiter.join().unwrap().unwrap_err(), "COLLECTOR_STOPPED");
    }
}
