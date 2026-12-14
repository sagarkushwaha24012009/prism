use crate::protocol::{IpcRequest, IpcResponse, MAX_IPC_MESSAGE_BYTES};
use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL,
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, SetNamedPipeHandleState,
    WaitNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Returns a per-user scoped Windows Named Pipe path.
pub fn default_pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
    let sanitized: String = user
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!(r"\\.\pipe\PRISM.Runtime.v1.{sanitized}")
}

/// Builds a `SECURITY_ATTRIBUTES` restricting access to Interactive / Current User + SYSTEM.
struct PipeSecurity {
    sd: PSECURITY_DESCRIPTOR,
}

impl PipeSecurity {
    fn current_user_only() -> Option<Self> {
        // SDDL: Allow full access to Authenticated Users / Interactive / Local System, deny Network.
        // Using SY (System) + IU (Interactive User) + CO (Creator Owner) keeps access local & per-session.
        let sddl = to_wide("D:(A;;GA;;;SY)(A;;GA;;;IU)(A;;GA;;;CO)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        };
        if ok.is_ok() {
            Some(Self { sd })
        } else {
            None
        }
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        if !self.sd.0.is_null() {
            unsafe {
                let _ = LocalFree(HLOCAL(self.sd.0));
            }
        }
    }
}

pub struct NamedPipeServer {
    pipe_name: String,
    wide_name: Vec<u16>,
}

impl NamedPipeServer {
    pub fn new(pipe_name: impl Into<String>) -> Self {
        let pipe_name = pipe_name.into();
        let wide_name = to_wide(&pipe_name);
        Self {
            pipe_name,
            wide_name,
        }
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    fn create_instance(&self, first: bool) -> PrismResult<HANDLE> {
        let sec = PipeSecurity::current_user_only();
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sec.as_ref().map_or(null_mut(), |s| s.sd.0),
            bInheritHandle: false.into(),
        };
        let open_mode = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                Default::default()
            };
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(self.wide_name.as_ptr()),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                65536,
                65536,
                2000,
                if sec.is_some() { Some(&mut sa) } else { None },
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            return Err(PrismError::Ipc(format!(
                "CreateNamedPipeW failed: {:?}",
                err
            )));
        }
        Ok(handle)
    }

    /// Runs a blocking accept loop on the current thread, calling `handler` per request line.
    /// Returns when `handler` signals shutdown via `should_stop`.
    pub fn serve_loop<F>(&self, mut handler: F) -> PrismResult<()>
    where
        F: FnMut(IpcRequest) -> (IpcResponse, bool),
    {
        let mut first = true;
        loop {
            let pipe = self.create_instance(first)?;
            first = false;
            let connected = unsafe { ConnectNamedPipe(pipe, None) };
            let ok_conn = connected.is_ok()
                || unsafe { GetLastError() } == windows::Win32::Foundation::ERROR_PIPE_CONNECTED;

            let mut stop_server = false;
            if ok_conn {
                if let Ok(line) = read_line_from_handle(pipe) {
                    let resp = match IpcRequest::decode_line(&line) {
                        Ok(req) => {
                            let (r, stop) = handler(req);
                            stop_server = stop;
                            r
                        }
                        Err(e) => IpcResponse::err(0, e.to_string()),
                    };
                    if let Ok(bytes) = resp.encode_line() {
                        let _ = write_all_to_handle(pipe, &bytes);
                        unsafe {
                            let _ = FlushFileBuffers(pipe);
                        }
                    }
                }
            }
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
            if stop_server {
                break;
            }
        }
        Ok(())
    }
}

pub struct NamedPipeClient {
    wide_name: Vec<u16>,
    timeout_ms: u32,
}

impl NamedPipeClient {
    pub fn new(pipe_name: impl AsRef<str>, timeout_ms: u32) -> Self {
        Self {
            wide_name: to_wide(pipe_name.as_ref()),
            timeout_ms,
        }
    }

    pub fn send(&self, req: &IpcRequest) -> PrismResult<IpcResponse> {
        let payload = req.encode_line()?;
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_millis(self.timeout_ms.max(50) as u64);

        let handle = loop {
            let attempt = unsafe {
                CreateFileW(
                    PCWSTR(self.wide_name.as_ptr()),
                    (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
            };
            match attempt {
                Ok(h) => break h,
                Err(e) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(PrismError::Ipc(format!(
                            "Failed connecting to runtime pipe: {e}"
                        )));
                    }
                    let _ = unsafe { WaitNamedPipeW(PCWSTR(self.wide_name.as_ptr()), 50) };
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
        };

        let mode = PIPE_READMODE_BYTE;
        unsafe {
            let _ = SetNamedPipeHandleState(handle, Some(&mode), None, None);
        }

        let res = (|| {
            write_all_to_handle(handle, &payload)?;
            let line = read_line_from_handle(handle)?;
            IpcResponse::decode_line(&line)
        })();

        unsafe {
            let _ = CloseHandle(handle);
        }
        res
    }
}

fn write_all_to_handle(handle: HANDLE, mut data: &[u8]) -> PrismResult<()> {
    while !data.is_empty() {
        let mut written = 0u32;
        unsafe {
            WriteFile(handle, Some(data), Some(&mut written), None)
                .map_err(|e| PrismError::Ipc(format!("Pipe WriteFile failed: {e}")))?;
        }
        if written == 0 {
            return Err(PrismError::Ipc("Pipe WriteFile wrote 0 bytes".into()));
        }
        data = &data[written as usize..];
    }
    Ok(())
}

fn read_line_from_handle(handle: HANDLE) -> PrismResult<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        let mut read = 0u32;
        let res = unsafe { ReadFile(handle, Some(&mut chunk), Some(&mut read), None) };
        if res.is_err() && buf.is_empty() {
            return Err(PrismError::Ipc("Pipe ReadFile failed".into()));
        }
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read as usize]);
        if buf.contains(&b'\n') || buf.len() >= MAX_IPC_MESSAGE_BYTES {
            break;
        }
    }
    String::from_utf8(buf).map_err(|e| PrismError::Ipc(format!("Invalid UTF-8 over pipe: {e}")))
}
