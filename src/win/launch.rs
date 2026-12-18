//! Opening things for the user: the center window, a web page, a file in Explorer.

use std::os::windows::process::CommandExt;
use std::path::Path;

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::wide;

/// No console window for the child.
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Stops this process's standard handles from being inherited. Inherited handles are already
/// inheritable here, and a daemon holding a caller's stdout pipe keeps that caller waiting
/// for end of file until the daemon exits.
pub fn stop_std_inheritance() {
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let h = unsafe { GetStdHandle(which) };
        if !h.is_null() && h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

/// Starts this exe with `args`: no console, no standard handles, in the exe's folder.
pub fn spawn_self(args: &[&str]) -> std::io::Result<()> {
    use std::process::Stdio;
    let exe = std::env::current_exe()?;
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    stop_std_inheritance();
    std::process::Command::new(&exe)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map(|_| ())
}

/// Starts `notify.exe center [--id N]`; that process brings an open center to the front itself.
pub fn center(id: Option<i64>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // The daemon got the hotkey or tray click; let the new window take the foreground.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let id = id.map(|i| i.to_string());
    let mut args = vec!["center"];
    if let Some(id) = &id {
        args.extend(["--id", id.as_str()]);
    }
    if let Err(e) = spawn_self(&args) {
        crate::log::line(&format!("start center: {e}"));
    }
}

/// Shows `path` selected in Explorer. Never runs it.
pub fn reveal(path: &Path) {
    let arg = format!("/select,\"{}\"", path.display());
    if let Err(e) = std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
    {
        crate::log::line(&format!("reveal {}: {e}", path.display()));
    }
}

/// Opens an `http(s)` URL in the default browser; anything else is ignored.
pub fn url(url: &str) {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return;
    }
    let (verb, target) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_handles_not_inherited() {
        use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE_FLAG_INHERIT};
        use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
        stop_std_inheritance();
        let h = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let mut flags = 0u32;
        if !h.is_null() && unsafe { GetHandleInformation(h, &mut flags) } != 0 {
            assert_eq!(flags & HANDLE_FLAG_INHERIT, 0);
        }
    }
}
