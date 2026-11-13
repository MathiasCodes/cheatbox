//! Single instance: a named mutex per session, requests forwarded through a
//! named pipe, one line per request.

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::io::OwnedHandle;
use std::thread;
use std::time::{Duration, Instant};

use super::super::{Instance, Request};
use super::win32;

/// Mutex marking the running instance; `Local\` makes it per session.
const MUTEX_NAME: &str = r"Local\Cheatbox.Instance";
/// How long a second instance tries to reach the running one; it may still be
/// starting up or busy with another request.
const FORWARD_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_INTERVAL: Duration = Duration::from_millis(50);
/// Longest request line accepted.
const MAX_LINE: usize = 64;

/// Win32 errors that mean "try again": the pipe does not exist yet, or it is busy.
const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PIPE_BUSY: i32 = 231;

/// Keeps the instance mutex open while the process runs.
pub struct InstanceGuard {
    _mutex: OwnedHandle,
}

/// Name of the request pipe. Pipe names are global, so it contains the session.
fn pipe_name() -> Result<String, String> {
    Ok(format!(r"\\.\pipe\Cheatbox.{}", win32::session_id()?))
}

/// Determines whether another instance runs in this session.
pub fn acquire_instance() -> Result<Instance, String> {
    let (mutex, existed) = win32::create_mutex(MUTEX_NAME)?;
    if existed {
        Ok(Instance::Secondary)
    } else {
        Ok(Instance::Primary(InstanceGuard { _mutex: mutex }))
    }
}

/// Sends `request` to the running instance.
pub fn forward(request: Request) -> Result<(), String> {
    let name = pipe_name()?;
    let mut pipe =
        open_pipe(&name).map_err(|error| format!("cannot reach the running instance: {error}"))?;
    // Without this, Windows may refuse to bring the popup to the foreground. Not
    // fatal: the popup then shows up without the focus.
    let _ = win32::allow_foreground_for_pipe_server(&pipe);
    pipe.write_all(request.to_line().as_bytes())
        .map_err(|error| format!("cannot send the request: {error}"))
}

fn open_pipe(name: &str) -> io::Result<File> {
    let deadline = Instant::now() + FORWARD_TIMEOUT;
    loop {
        match OpenOptions::new().write(true).open(name) {
            Ok(file) => return Ok(file),
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(ERROR_FILE_NOT_FOUND | ERROR_PIPE_BUSY)
                ) && Instant::now() < deadline =>
            {
                thread::sleep(RETRY_INTERVAL);
            }
            Err(error) => return Err(error),
        }
    }
}

/// Creates the request pipe and serves it on its own thread; every valid request
/// is passed to `deliver`.
pub fn start_request_server(deliver: impl Fn(Request) + Send + 'static) -> Result<(), String> {
    let server = win32::PipeServer::create(&pipe_name()?)?;
    thread::Builder::new()
        .name("cheatbox-requests".to_string())
        .spawn(move || serve(&server, &deliver))
        .map(|_| ())
        .map_err(|error| format!("cannot start the request server: {error}"))
}

fn serve(server: &win32::PipeServer, deliver: &impl Fn(Request)) {
    loop {
        if let Err(error) = server.accept() {
            eprintln!("cheatbox: {error}");
            server.disconnect();
            thread::sleep(RETRY_INTERVAL);
            continue;
        }
        let line = read_line(server);
        server.disconnect();
        match line.as_deref().map(Request::parse_line) {
            Ok(Some(request)) => deliver(request),
            Ok(None) => eprintln!("cheatbox: ignoring an unknown request"),
            Err(error) => eprintln!("cheatbox: {error}"),
        }
    }
}

/// Reads up to the first line feed, the end of the input or [`MAX_LINE`] bytes.
fn read_line(server: &win32::PipeServer) -> Result<String, String> {
    let mut line = Vec::new();
    let mut buffer = [0u8; MAX_LINE];
    while line.len() < MAX_LINE && !line.contains(&b'\n') {
        let read = server.read(&mut buffer[..MAX_LINE - line.len()])?;
        if read == 0 {
            break;
        }
        line.extend_from_slice(&buffer[..read]);
    }
    let end = line.iter().position(|&b| b == b'\n').unwrap_or(line.len());
    Ok(String::from_utf8_lossy(&line[..end]).into_owned())
}
