//! Pipe client for `notify send`, `notify open` and `notify --quit`.

use super::proto::{Request, Response};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// No daemon is listening.
    Unreachable,
    Io(String),
}

use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Pipes::WaitNamedPipeW;

use super::proto;

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PIPE_BUSY: i32 = 231;

fn open(name: &str, timeout_ms: u32) -> Result<std::fs::File, ClientError> {
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
        {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                return Err(ClientError::Unreachable);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(ClientError::Io("pipe busy".into()));
                }
                let wide = crate::win::wide(name);
                unsafe { WaitNamedPipeW(wide.as_ptr(), left.as_millis().max(1) as u32) };
            }
            Err(e) => return Err(ClientError::Io(e.to_string())),
        }
    }
}

/// Sends one request and waits for its response.
/// shortcut: `timeout_ms` covers connecting only; a daemon that accepts and never answers blocks the read.
pub fn request(name: &str, req: &Request, timeout_ms: u32) -> Result<Response, ClientError> {
    let io = |e: std::io::Error| ClientError::Io(e.to_string());
    let mut f = open(name, timeout_ms)?;
    f.write_all(proto::encode(req).as_bytes()).map_err(io)?;
    let mut line = String::new();
    BufReader::new(&f).read_line(&mut line).map_err(io)?;
    serde_json::from_str(line.trim()).map_err(|e| ClientError::Io(format!("bad response: {e}")))
}

/// Like [`request`], but starts `notify.exe --daemon` when nothing listens and retries for 3 s.
pub fn send_with_autostart(req: &Request) -> Result<Response, ClientError> {
    let name = crate::win::sid::pipe_name();
    match request(&name, req, 2000) {
        Err(ClientError::Unreachable) => {}
        other => return other,
    }
    crate::win::launch::spawn_self(&["--daemon"])
        .map_err(|e| ClientError::Io(format!("start daemon: {e}")))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        std::thread::sleep(Duration::from_millis(100));
        match request(&name, req, 500) {
            Err(ClientError::Unreachable) if Instant::now() < deadline => {}
            other => return other,
        }
    }
}

/// Cuts `s` to at most `max_bytes` on a char boundary. The CLI sends a little more than the
/// daemon keeps, so the daemon still sees the excess and marks the entry as cut.
pub fn clip(mut s: String, max_bytes: usize) -> String {
    if s.len() > max_bytes {
        let mut end = max_bytes;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// Reads all of stdin as bytes; invalid UTF-8 is replaced, not refused.
pub fn read_body(input: &mut impl Read) -> String {
    let mut bytes = Vec::new();
    let _ = input.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_utf8_stdin_is_lossy() {
        let mut input: &[u8] = &[0x66, 0xFF];
        assert_eq!(read_body(&mut input), "f\u{FFFD}");
        let mut text: &[u8] = "çok satır\nikinci".as_bytes();
        assert_eq!(read_body(&mut text), "çok satır\nikinci");
    }

    #[test]
    fn clip_keeps_char_boundary() {
        assert_eq!(clip("abc".into(), 10), "abc");
        assert_eq!(clip("aağ".into(), 3), "aa");
        assert_eq!(clip("x".repeat(200 * 1024), 8196).len(), 8196);
    }
}
