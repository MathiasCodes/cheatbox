//! Thin wrappers around the Win32 calls Cheatbox needs; the only place with
//! `unsafe` Win32 code.
//!
//! Window handles are passed around as `isize`, because `HWND` is not `Send` and
//! the hotkey handler and the request server need them as well.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use ::windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, HWND, RECT,
};
use ::windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use ::windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile,
};
use ::windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use ::windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use ::windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use ::windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use ::windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use ::windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetForegroundWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
};
use ::windows::core::{HSTRING, PWSTR};

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

impl From<RECT> for Rect {
    fn from(rect: RECT) -> Self {
        Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

/// Work area and effective DPI of a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorArea {
    pub work_area: Rect,
    pub dpi: u32,
}

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// The foreground window; 0 if there is none.
pub fn foreground_window() -> isize {
    // SAFETY: no arguments; returns a handle value or null.
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn is_visible(window: isize) -> bool {
    // SAFETY: an invalid handle only yields `false`.
    unsafe { IsWindowVisible(hwnd(window)) }.as_bool()
}

/// `ShowWindow(SW_SHOW)` or `ShowWindow(SW_HIDE)`. Dispatches messages to the
/// window synchronously, so no lock may be held that its handlers need.
pub fn show_window(window: isize, visible: bool) {
    let command = if visible { SW_SHOW } else { SW_HIDE };
    // SAFETY: an invalid handle only makes the call fail. The return value is the
    // previous visibility, not an error.
    let _ = unsafe { ShowWindow(hwnd(window), command) };
}

/// `SetForegroundWindow`; returns whether Windows moved the window to the foreground.
pub fn set_foreground(window: isize) -> bool {
    // SAFETY: an invalid handle only makes the call fail.
    unsafe { SetForegroundWindow(hwnd(window)) }.as_bool()
}

/// Title of `window`; empty if it has none or cannot be read.
pub fn window_title(window: isize) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer outlives the call; its length is passed implicitly.
    let length = unsafe { GetWindowTextW(hwnd(window), &mut buffer) };
    let length = usize::try_from(length).unwrap_or(0).min(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

/// Image file name (for example `Code.exe`) of the process owning `window`.
pub fn process_image_name(window: isize) -> Result<String, String> {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer for the duration of the call.
    let thread = unsafe { GetWindowThreadProcessId(hwnd(window), Some(&raw mut pid)) };
    if thread == 0 || pid == 0 {
        return Err(format!("cannot find the process of window 0x{window:X}"));
    }

    // SAFETY: plain call; the returned handle is owned and closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|error| format!("cannot open process {pid}: {error}"))?;
    // SAFETY: `process` is a valid handle that nothing else owns.
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer and its length match and outlive the call.
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut length,
        )
    }
    .map_err(|error| format!("cannot query the image name of process {pid}: {error}"))?;

    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Ok(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_owned())
}

/// Work area and DPI of the monitor that `window` is on (or nearest to).
pub fn monitor_area(window: isize) -> Option<MonitorArea> {
    // SAFETY: with `MONITOR_DEFAULTTONEAREST` a monitor is returned even for a null
    // or invalid window.
    let monitor = unsafe { MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `info` is a valid `MONITORINFO` with its size set.
    if !unsafe { GetMonitorInfoW(monitor, &raw mut info) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    // SAFETY: valid out pointers for the duration of the call.
    let dpi = match unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y)
    } {
        Ok(()) if dpi_x > 0 => dpi_x,
        _ => 96,
    };
    Some(MonitorArea {
        work_area: info.rcWork.into(),
        dpi,
    })
}

/// Outer rectangle of `window` in physical pixels.
pub fn window_rect(window: isize) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer for the duration of the call.
    unsafe { GetWindowRect(hwnd(window), &raw mut rect) }.ok()?;
    Some(rect.into())
}

/// DPI the window is currently scaled for.
pub fn window_dpi(window: isize) -> u32 {
    // SAFETY: an invalid handle yields 0.
    match unsafe { GetDpiForWindow(hwnd(window)) } {
        0 => 96,
        dpi => dpi,
    }
}

/// Moves `window` to a position in physical pixels without resizing or activating it.
pub fn move_window(window: isize, x: i32, y: i32) {
    // SAFETY: an invalid handle only makes the call fail; failure leaves the window
    // where it is, which is acceptable.
    let _ = unsafe {
        SetWindowPos(
            hwnd(window),
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// Creates or opens the named mutex `name`; returns the handle and whether the
/// mutex existed already.
pub fn create_mutex(name: &str) -> Result<(OwnedHandle, bool), String> {
    // SAFETY: plain call with a valid, null-terminated name.
    let handle = unsafe { CreateMutexW(None, false, &HSTRING::from(name)) }
        .map_err(|error| format!("cannot create mutex {name}: {error}"))?;
    // SAFETY: plain call, directly after `CreateMutexW`, which sets the last error
    // to `ERROR_ALREADY_EXISTS` when it opened an existing mutex.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: `handle` is a valid handle that nothing else owns.
    Ok((unsafe { OwnedHandle::from_raw_handle(handle.0) }, existed))
}

/// Terminal Services session of this process.
pub fn session_id() -> Result<u32, String> {
    let mut session = 0u32;
    // SAFETY: `session` is a valid out pointer for the duration of the call.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &raw mut session) }
        .map_err(|error| format!("cannot determine the session: {error}"))?;
    Ok(session)
}

/// The server end of an inbound named pipe with a single instance, reused for
/// one client after another.
pub struct PipeServer {
    handle: OwnedHandle,
}

impl PipeServer {
    /// Creates the pipe `name`; fails if a pipe with this name exists already.
    /// Remote clients are rejected.
    pub fn create(name: &str) -> Result<PipeServer, String> {
        // SAFETY: plain call with a valid, null-terminated name and default security.
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                512,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            return Err(format!(
                "cannot create pipe {name}: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: `handle` is a valid handle that nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        Ok(PipeServer { handle })
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    /// Waits until a client connects.
    pub fn accept(&self) -> Result<(), String> {
        // SAFETY: synchronous call on our own pipe handle.
        match unsafe { ConnectNamedPipe(self.raw(), None) } {
            Ok(()) => Ok(()),
            // The client connected between creating the pipe and this call.
            Err(error) if error.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
            Err(error) => Err(format!("cannot accept a client: {error}")),
        }
    }

    /// Reads from the connected client; 0 means the client closed its end.
    pub fn read(&self, buffer: &mut [u8]) -> Result<usize, String> {
        let mut read = 0u32;
        // SAFETY: synchronous read into `buffer`, which outlives the call.
        match unsafe { ReadFile(self.raw(), Some(buffer), Some(&raw mut read), None) } {
            Ok(()) => Ok(read as usize),
            Err(error) if error.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Err(error) => Err(format!("cannot read from the pipe: {error}")),
        }
    }

    /// Disconnects the client, so the next one can connect.
    pub fn disconnect(&self) {
        // SAFETY: plain call on our own pipe handle; failing means nobody is connected.
        let _ = unsafe { DisconnectNamedPipe(self.raw()) };
    }
}

/// Allows the server process of the pipe `client` to bring a window to the
/// foreground; Windows only lets the process the user works with do so.
pub fn allow_foreground_for_pipe_server(client: &File) -> Result<(), String> {
    let mut pid = 0u32;
    // SAFETY: `client` is an open pipe handle and `pid` a valid out pointer.
    unsafe { GetNamedPipeServerProcessId(HANDLE(client.as_raw_handle()), &raw mut pid) }
        .map_err(|error| format!("cannot determine the running instance: {error}"))?;
    // SAFETY: plain call.
    unsafe { AllowSetForegroundWindow(pid) }
        .map_err(|error| format!("cannot allow the running instance to show itself: {error}"))
}

/// Attaches to the console of the parent process if this process has no
/// standard output, so `--help` and errors are visible in a GUI build.
pub fn attach_parent_console() {
    if std::io::stdout().as_raw_handle().is_null() {
        // SAFETY: plain call; fails harmlessly without a parent console.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}
