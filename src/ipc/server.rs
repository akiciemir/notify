//! Pipe server: only the current user may connect, remote clients are refused,
//! and a second server with the same name fails to start.

use std::sync::Arc;
use std::thread::JoinHandle;

use super::proto::{Request, Response};

/// Gets the request and the connecting process's exe name without extension.
pub type Handler = Arc<dyn Fn(Request, Option<String>) -> Response + Send + Sync>;

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use super::proto;

/// Owns a security descriptor that grants full access to one SID only.
struct Security {
    sd: PSECURITY_DESCRIPTOR,
}

// The descriptor is read-only after creation.
unsafe impl Send for Security {}

impl Security {
    fn for_current_user() -> std::io::Result<Security> {
        let sid = crate::win::sid::user_sid()
            .ok_or_else(|| std::io::Error::other("cannot read the user SID"))?;
        // Protected DACL: generic all for this user, nobody else.
        let sddl = crate::win::wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Security { sd })
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.sd,
            bInheritHandle: 0,
        }
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        unsafe { LocalFree(self.sd) };
    }
}

fn create(name: &[u16], security: &Security, first: bool) -> std::io::Result<HANDLE> {
    let attrs = security.attributes();
    let open_mode = PIPE_ACCESS_DUPLEX
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            &attrs,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    Ok(handle)
}

/// Exe file name without extension of the process on the other end of the pipe.
fn client_exe(pipe: HANDLE) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        if GetNamedPipeClientProcessId(pipe, &mut pid) == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
    }
}

/// Reads one request line (at most `proto::MAX_LINE` bytes) and answers it.
fn answer(pipe: &File, exe: Option<String>, handler: &Handler) -> std::io::Result<()> {
    let mut line = Vec::new();
    BufReader::new(pipe)
        .take(proto::MAX_LINE as u64)
        .read_until(b'\n', &mut line)?;
    if !line.ends_with(b"\n") && line.len() >= proto::MAX_LINE {
        // Too long. No answer: the client may still be blocked writing the rest, and a flush
        // would wait for it forever. Disconnecting fails its write instead.
        return Ok(());
    }
    let resp = match proto::decode(&line) {
        Ok(req) => handler(req, exe),
        Err(e) => Response::err(&e),
    };
    let mut out = pipe;
    out.write_all(proto::encode(&resp).as_bytes())?;
    unsafe { FlushFileBuffers(pipe.as_raw_handle()) };
    Ok(())
}

fn connection(handle: HANDLE, handler: Handler) {
    let exe = client_exe(handle);
    let pipe = unsafe { File::from_raw_handle(handle) };
    let _ = answer(&pipe, exe, &handler);
    unsafe { DisconnectNamedPipe(pipe.as_raw_handle()) };
    // Dropping `pipe` closes the handle.
}

/// Starts listening on `name`. Fails when another server already owns the name.
/// Each connection is answered on its own thread.
pub fn serve(name: &str, handler: Handler) -> std::io::Result<JoinHandle<()>> {
    let wide = crate::win::wide(name);
    let security = Security::for_current_user()?;
    let first = create(&wide, &security, true)?;
    let first = first as isize;
    let thread = std::thread::Builder::new()
        .name("notify-pipe".into())
        .spawn(move || {
            let mut current = first as HANDLE;
            loop {
                let connected = unsafe { ConnectNamedPipe(current, std::ptr::null_mut()) } != 0
                    || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                // The next instance exists before this one can close, so clients never
                // see "no such pipe" while the server runs.
                let next = loop {
                    match create(&wide, &security, false) {
                        Ok(h) => break h,
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    }
                };
                if connected {
                    let handle = current as isize;
                    let handler = handler.clone();
                    std::thread::spawn(move || connection(handle as HANDLE, handler));
                } else {
                    unsafe { CloseHandle(current) };
                }
                current = next;
            }
        })?;
    Ok(thread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::client;
    use crate::ipc::proto::{self, Request};
    use std::io::{BufRead, BufReader, Write};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn name() -> String {
        static N: AtomicU32 = AtomicU32::new(0);
        format!(
            r"\\.\pipe\aea-notify-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        )
    }

    fn ping() -> Request {
        Request::Ping { v: 1 }
    }

    fn echo() -> Handler {
        Arc::new(|req, exe| match req {
            Request::Ping { .. } => Response {
                ok: true,
                id: Some(7),
                error: exe,
            },
            _ => Response::err("unexpected"),
        })
    }

    #[test]
    fn server_echo() {
        let name = name();
        serve(&name, echo()).unwrap();
        let resp = client::request(&name, &ping(), 2000).unwrap();
        assert!(resp.ok);
        assert_eq!(resp.id, Some(7));
        // The handler saw this test binary's name.
        assert!(
            resp.error
                .is_some_and(|exe| !exe.is_empty() && !exe.ends_with(".exe"))
        );
    }

    #[test]
    fn bad_json_does_not_kill_server() {
        let name = name();
        serve(&name, echo()).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)
            .unwrap();
        f.write_all(b"garbage\n").unwrap();
        let mut line = String::new();
        BufReader::new(&f).read_line(&mut line).unwrap();
        let resp: Response = serde_json::from_str(line.trim()).unwrap();
        assert!(!resp.ok);
        drop(f);
        assert_eq!(client::request(&name, &ping(), 2000).unwrap().id, Some(7));
    }

    #[test]
    fn oversized_line_is_refused() {
        let name = name();
        serve(&name, echo()).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)
            .unwrap();
        let big = vec![b'a'; proto::MAX_LINE + 10];
        let _ = f.write_all(&big);
        let mut line = String::new();
        let _ = BufReader::new(&f).read_line(&mut line);
        if !line.is_empty() {
            let resp: Response = serde_json::from_str(line.trim()).unwrap();
            assert!(!resp.ok);
        }
        drop(f);
        assert!(client::request(&name, &ping(), 2000).unwrap().ok);
    }

    #[test]
    fn huge_request_fails_instead_of_hanging() {
        let name = name();
        serve(&name, echo()).unwrap();
        let req = Request::Send {
            v: 1,
            source: Some("cli".into()),
            app: None,
            title: "t".into(),
            body: Some("x".repeat(200 * 1024)),
            priority: None,
            tags: vec![],
            url: None,
            icon: None,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let pipe = name.clone();
        std::thread::spawn(move || {
            let _ = tx.send(client::request(&pipe, &req, 2000));
        });
        let result = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("client hung on a 200 KiB request");
        assert!(result.is_err(), "{result:?}");
        assert!(client::request(&name, &ping(), 2000).unwrap().ok);
    }

    #[test]
    fn second_server_refused() {
        let name = name();
        serve(&name, echo()).unwrap();
        assert!(serve(&name, echo()).is_err());
    }

    #[test]
    fn unreachable_when_no_server() {
        assert!(matches!(
            client::request(&name(), &ping(), 200),
            Err(client::ClientError::Unreachable)
        ));
    }

    #[test]
    fn concurrent_sends_both_stored() {
        let dir = tempfile::tempdir().unwrap();
        let (db, _) = crate::db::Db::open(&dir.path().join("notify.db")).unwrap();
        let db = Arc::new(Mutex::new(db));
        let cfg = crate::config::Config::default();
        let shared = db.clone();
        let handler: Handler = Arc::new(move |req, exe| {
            let Some(inc) = proto::to_incoming(req) else {
                return Response::err("not send");
            };
            let ctx = crate::pipeline::Context {
                now_ms: 1,
                local: crate::quiet::LocalTime {
                    weekday: crate::config::Weekday::Mon,
                    minute: 0,
                },
                quiet: crate::quiet::QuietState::default(),
                fullscreen: false,
            };
            let db = shared.lock().unwrap();
            let app = exe.unwrap_or_else(|| "pipe".into());
            match crate::pipeline::process(&db, &cfg, inc, &app, &ctx) {
                Ok(a) => Response::ok(a.id),
                Err(e) => Response::err(&e),
            }
        });
        let name = name();
        serve(&name, handler).unwrap();
        let workers: Vec<_> = (0..2)
            .map(|w| {
                let name = name.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        let req = Request::Send {
                            v: 1,
                            source: Some("cli".into()),
                            app: None,
                            title: format!("w{w} #{i}"),
                            body: None,
                            priority: None,
                            tags: vec![],
                            url: None,
                            icon: None,
                        };
                        let resp = client::request(&name, &req, 5000).unwrap();
                        assert!(resp.ok, "{resp:?}");
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        assert_eq!(db.lock().unwrap().max_id().unwrap(), 100);
    }
}
