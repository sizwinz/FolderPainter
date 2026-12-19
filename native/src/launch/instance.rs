//! Current-user/session-only single-instance handoff. No shell commands,
//! registry operations or profile I/O occur here. Use one message per client.
//! The primary owns the first pipe instance until the receiver is dropped.

use super::{APP_ID, Intent, wire, wire::Owner};
use std::{
    io,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_PIPE_BUSY,
        ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
        WAIT_TIMEOUT,
    },
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenElevation,
        TokenSessionId, TokenUser,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
            GetNamedPipeServerProcessId, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_TYPE_MESSAGE,
        },
        Threading::{
            CreateEventW, GetCurrentProcess, OpenProcess, OpenProcessToken,
            PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

const QUEUE: usize = 16;
const IO_MS: u32 = 1_500;
const RESPONSE_OK: u8 = 1;
const STARTING: u8 = 2;

pub(super) struct Receiver {
    requests: mpsc::Receiver<Intent>,
    ready: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Receiver {
    pub(super) fn ready(&self) {
        self.ready.store(true, Ordering::Release);
    }

    pub(super) fn try_next(&self) -> Result<Option<Intent>, String> {
        match self.requests.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err("FolderPainter launcher stopped. Restart the app.".into())
            }
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(super) fn claim(root: &Path, initial: &Intent) -> Result<Option<Receiver>, String> {
    let hash = wire::profile_hash(APP_ID, root)?;
    let bytes = wire::encode(initial)?;
    open_or_forward(&hash, &bytes)
        .map_err(|error| format!("Cannot open the FolderPainter session: {error}"))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Only freshly acquired real handles are passed here, never a pseudo-handle.
fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: Win32 transferred a valid uniquely owned handle to us.
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

fn success(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// Every token information buffer is aligned and large enough for the Win32
// struct plus SECURITY_MAX_SID_SIZE (68 bytes). No token is impersonated.
fn owner(process: HANDLE) -> io::Result<Owner> {
    let mut image = vec![0u16; 32_768];
    let mut chars = image.len() as u32;
    let mut token = null_mut();
    // SAFETY: the process is live for the call; each output pointer points
    // to appropriately sized writable storage.
    unsafe {
        success(QueryFullProcessImageNameW(
            process,
            0,
            image.as_mut_ptr(),
            &mut chars,
        ))?;
        success(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
    }
    let token = owned(token)?;
    image.truncate(chars as usize);
    let mut info = [0usize; 32];
    let mut size = 0;
    let mut sid_text = null_mut();
    // SAFETY: TOKEN_USER is pointer-aligned and the embedded SID is read
    // before the backing buffer is dropped. Win32 owns the allocated UTF-16
    // result until our matching LocalFree, including the invalid-data case.
    let sid = unsafe {
        success(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            info.as_mut_ptr().cast(),
            size_of::<[usize; 32]>() as u32,
            &mut size,
        ))?;
        let user = &*info.as_ptr().cast::<TOKEN_USER>();
        success(ConvertSidToStringSidW(user.User.Sid, &mut sid_text))?;
        let mut len = 0;
        while *sid_text.add(len) != 0 {
            len += 1;
        }
        let result = String::from_utf16(std::slice::from_raw_parts(sid_text, len));
        LocalFree(sid_text.cast());
        result.map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?
    };
    // TokenSessionId and TOKEN_ELEVATION both contain exactly one DWORD.
    let integer = |class| -> io::Result<u32> {
        let mut value = 0u32;
        let mut size = 0;
        // SAFETY: only the two DWORD-valued classes immediately below use this.
        unsafe {
            success(GetTokenInformation(
                token.as_raw_handle(),
                class,
                (&mut value as *mut u32).cast(),
                4,
                &mut size,
            ))?;
        }
        Ok(value)
    };
    Ok(Owner {
        sid,
        session: integer(TokenSessionId)?,
        elevation: integer(TokenElevation)?,
        image,
    })
}

fn verify_peer(pipe: HANDLE, expected: &Owner, is_server: bool) -> io::Result<u32> {
    let mut pid = 0u32;
    // SAFETY: the connected pipe is retained by the caller and pid is writable.
    unsafe {
        success(if is_server {
            GetNamedPipeServerProcessId(pipe, &mut pid)
        } else {
            GetNamedPipeClientProcessId(pipe, &mut pid)
        })?;
    }
    // SAFETY: owned() takes sole responsibility for this limited process handle.
    let process = owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    if !expected.accepts(&owner(process.as_raw_handle())?) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(pid)
}

fn create_pipe(name: &[u16], me: &Owner) -> io::Result<OwnedHandle> {
    // A protected DACL allows only the current user's SID. No anonymous,
    // Everyone, network or inherited access. The SID comes from our own token.
    let sddl = wide(&format!("D:P(A;;GA;;;{})", me.sid));
    let mut sd = null_mut();
    // SAFETY: the ACL and all pointers outlive CreateNamedPipeW. Win32 copies
    // the descriptor; the allocation is freed for every create result.
    unsafe {
        success(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        ))?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let result = owned(CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            32,
            wire::MAX_FRAME as u32,
            IO_MS,
            &attrs,
        ));
        LocalFree(sd);
        result
    }
}

fn open_or_forward(hash: &str, bytes: &[u8]) -> io::Result<Option<Receiver>> {
    // SAFETY: GetCurrentProcess returns a borrowed pseudo-handle.
    let me = owner(unsafe { GetCurrentProcess() })?;
    let name = wide(&format!(
        r"\\.\pipe\FolderPainter.v1.{}.{}.{}",
        me.sid, me.session, hash
    ));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match create_pipe(&name, &me) {
            Ok(pipe) => {
                let (tx, requests) = mpsc::sync_channel(QUEUE);
                let stopped = Arc::new(AtomicBool::new(false));
                let stop = stopped.clone();
                let ready = Arc::new(AtomicBool::new(false));
                let initialized = ready.clone();
                let worker = thread::Builder::new()
                    .name("folderpainter-launch".into())
                    .spawn(move || {
                        serve(pipe.as_raw_handle(), &me, tx, &stop, &initialized);
                    })?;
                return Ok(Some(Receiver {
                    requests,
                    ready,
                    stopped,
                    worker: Some(worker),
                }));
            }
            Err(e)
                if matches!(
                    e.raw_os_error().map(|x| x as u32),
                    Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
                ) => {}
            Err(e) => return Err(e),
        }
        // Prevent a pipe server from impersonating this caller. Verify server
        // user, session, elevation and application image BEFORE sending a path.
        // SAFETY: name is NUL-terminated and CreateFileW receives no borrowed
        // writable memory; a new client handle is closed by owned().
        let client = owned(unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            )
        });
        match client {
            Ok(pipe) => {
                let h = pipe.as_raw_handle();
                let pid = verify_peer(h, &me, true)?;
                // SAFETY: only the verified local foreground peer is allowed.
                // No guarantee the OS grants focus; do not fail delivery on it.
                unsafe {
                    AllowSetForegroundWindow(pid);
                }
                write(h, bytes)?;
                let mut ack = [0];
                let count = read(h, &mut ack)?;
                let _ = write(h, &[0]); // server may now disconnect without discarding ACK
                if count == 1 && ack[0] == STARTING && Instant::now() < deadline {
                    // Only retry an explicit "not queued" response. A lost ACK
                    // may mean the request actually succeeded; never replay it.
                    drop(pipe);
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                if count == 1 && ack[0] == RESPONSE_OK {
                    return Ok(None);
                }
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "FolderPainter is busy or rejected the request. Try again.",
                ));
            }
            Err(e)
                if matches!(
                    e.raw_os_error().map(|x| x as u32),
                    Some(ERROR_PIPE_BUSY | ERROR_FILE_NOT_FOUND)
                ) =>
            {
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn serve(
    pipe: HANDLE,
    me: &Owner,
    tx: SyncSender<Intent>,
    stopped: &AtomicBool,
    ready: &AtomicBool,
) {
    let mut frame = vec![0u8; wire::MAX_FRAME];
    while !stopped.load(Ordering::Acquire) {
        // SAFETY: the overlapped operation stays alive through completion.
        let connected = operation(pipe, Some(stopped), |ov| unsafe {
            ConnectNamedPipe(pipe, ov)
        });
        if let Err(e) = connected
            && e.raw_os_error().map(|code| code as u32) != Some(ERROR_PIPE_CONNECTED)
        {
            if stopped.load(Ordering::Acquire) {
                break;
            }
            // A client can exit between opening and ConnectNamedPipe.
            // SAFETY: server owns the handle and has no outstanding operation.
            unsafe {
                DisconnectNamedPipe(pipe);
            }
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        if verify_peer(pipe, me, false).is_ok()
            && let Ok(n) = read(pipe, &mut frame)
        {
            // Reject unrecognized verbs without passing them to the CLI.
            // Filesystem validation is repeated when the foreground UI is idle.
            let ack = if stopped.load(Ordering::Acquire) {
                0
            } else if !ready.load(Ordering::Acquire) {
                STARTING
            } else {
                u8::from(wire::enqueue(&frame[..n], &tx))
            };
            if write(pipe, &[ack]).is_ok() {
                let _ = read(pipe, &mut [0]);
            }
        }
        // SAFETY: one request per connection. The transfer has completed or
        // been cancelled and drained before we reuse this server instance.
        unsafe {
            DisconnectNamedPipe(pipe);
        }
    }
}

fn read(pipe: HANDLE, buffer: &mut [u8]) -> io::Result<usize> {
    // SAFETY: operation() drains pending I/O before returning the slice.
    operation(pipe, None, |ov| unsafe {
        ReadFile(
            pipe,
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            null_mut(),
            ov,
        )
    })
}

fn write(pipe: HANDLE, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: operation() drains pending I/O before returning the slice.
    let sent = operation(pipe, None, |ov| unsafe {
        WriteFile(pipe, bytes.as_ptr(), bytes.len() as u32, null_mut(), ov)
    })?;
    if sent == bytes.len() {
        Ok(())
    } else {
        Err(io::ErrorKind::WriteZero.into())
    }
}

/// All I/O except the idle server accept is bounded. Cancellation must be
/// drained before either the stack OVERLAPPED or its data buffer is dropped.
fn operation(
    pipe: HANDLE,
    idle: Option<&AtomicBool>,
    begin: impl FnOnce(*mut OVERLAPPED) -> i32,
) -> io::Result<usize> {
    // SAFETY: unnamed manual-reset event, owned through completion/cancellation.
    let event = owned(unsafe { CreateEventW(null(), 1, 0, null()) })?;
    let mut ov = OVERLAPPED {
        hEvent: event.as_raw_handle(),
        ..Default::default()
    };
    let mut count = 0;
    if begin(&mut ov) == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error().map(|x| x as u32) != Some(ERROR_IO_PENDING) {
            return Err(error);
        }
    }
    loop {
        let timeout = if idle.is_some() { 150 } else { IO_MS };
        // SAFETY: ov and the supplied buffer remain valid through the final
        // wait. No pointer escapes this function.
        let done = unsafe { GetOverlappedResultEx(pipe, &ov, &mut count, timeout, 0) };
        if done != 0 {
            return Ok(count as usize);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error().map(|x| x as u32) == Some(WAIT_TIMEOUT)
            && idle.is_some_and(|flag| !flag.load(Ordering::Acquire))
        {
            continue;
        }
        // SAFETY: cancellation is scoped to this operation; completion races
        // are allowed. GetOverlappedResult keeps the buffers alive until done.
        unsafe {
            CancelIoEx(pipe, &ov);
            GetOverlappedResult(pipe, &ov, &mut count, 1);
        }
        return Err(error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_session_handoff_queues_focus_import_and_folder_without_real_profile() {
        let dir = tempfile::tempdir().unwrap();
        let primary = claim(dir.path(), &Intent::Focus).unwrap().expect("primary");
        primary.ready();
        for i in [
            Intent::Focus,
            Intent::ReviewDirectory(None),
            Intent::SelectFolder(dir.path().to_path_buf()),
        ] {
            assert!(claim(dir.path(), &i).unwrap().is_none());
            assert_eq!(primary.try_next().unwrap(), Some(i));
        }
        let other = claim(&dir.path().join("portable"), &Intent::Focus).unwrap();
        assert!(other.is_some());
        assert_eq!(primary.try_next().unwrap(), None);
        drop(primary);
        assert!(claim(dir.path(), &Intent::Focus).unwrap().is_some());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn racing_launch_waits_for_readiness_and_does_not_retarget_modal() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = super::super::Inbox {
            receiver: claim(dir.path(), &Intent::Focus).unwrap().expect("primary"),
        };
        let path = dir.path().to_path_buf();
        let secondary = thread::spawn(move || claim(&path, &Intent::ReviewDirectory(None)));
        thread::sleep(Duration::from_millis(100));
        assert_eq!(inbox.next_if_idle(true).unwrap(), None);
        inbox.ready();
        assert!(secondary.join().unwrap().unwrap().is_none());
        assert_eq!(inbox.next_if_idle(false).unwrap(), None);
        assert_eq!(
            inbox.next_if_idle(true).unwrap(),
            Some(Intent::ReviewDirectory(None))
        );
        assert_eq!(inbox.next_if_idle(true).unwrap(), None);
    }
}
