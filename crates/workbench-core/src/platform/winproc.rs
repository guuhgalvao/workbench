//! Win32 calls of the process supervisor: the Job Object that ties the
//! services to the tray, process handles, named events (the clean stop of
//! `mysqld`) and the owners of the listening TCP ports. All `unsafe` of the
//! supervisor lives here.

use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, HANDLE, NO_ERROR, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CreateEventW, CreateProcessW, DETACHED_PROCESS, EVENT_MODIFY_STATE,
    GetExitCodeProcess, OpenEventW, OpenProcess, OpenThread, PROCESS_INFORMATION,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, ResumeThread, STARTUPINFOW, SetEvent, THREAD_SUSPEND_RESUME,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

use crate::error::{Error, Result};
use crate::platform::winapi::wide;

/// A process creation flag: start suspended (assigned to the job before it runs).
pub const CREATE_SUSPENDED: u32 = 0x0000_0004;
/// A process creation flag: no console window.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// An owned Win32 handle, closed on drop.
#[derive(Debug)]
struct Owned(HANDLE);

// SAFETY: a kernel handle can be used and closed from any thread.
unsafe impl Send for Owned {}
// SAFETY: the calls made on it (wait, terminate, set) are thread-safe.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is owned and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// ------------------------------------------------------------------ job

/// A Job Object with `KILL_ON_JOB_CLOSE`: when the last handle closes (the
/// tray exits or dies), Windows ends every process in it.
#[derive(Debug)]
pub struct Job(Owned);

impl Job {
    pub fn new() -> Result<Job> {
        // SAFETY: an unnamed job with default security; the limit structure
        // lives for the call.
        unsafe {
            let h = CreateJobObjectW(None, PCWSTR::null())
                .map_err(|e| Error::win32("CreateJobObjectW", e))?;
            let job = Job(Owned(h));
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast::<c_void>(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .map_err(|e| Error::win32("SetInformationJobObject", e))?;
            Ok(job)
        }
    }

    /// Puts a child started with [`CREATE_SUSPENDED`] in the job, then lets
    /// it run: it never runs outside the job.
    pub fn adopt(&self, child: &Child) -> Result<()> {
        let process = HANDLE(child.as_raw_handle());
        // SAFETY: `process` is the live handle owned by `child`.
        unsafe { AssignProcessToJobObject(self.0.0, process) }
            .map_err(|e| Error::win32("AssignProcessToJobObject", e))?;
        resume_threads(child.id())
    }

    /// True when `pid` runs in this job: a child of a service, as the
    /// server that `mysqld` starts under its monitor process, is in it too.
    pub fn contains(&self, pid: u32) -> bool {
        // SAFETY: the process handle is owned and closed; `inside` outlives
        // the call.
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let h = Owned(h);
            let mut inside = windows::core::BOOL(0);
            IsProcessInJob(h.0, Some(self.0.0), &mut inside).is_ok() && inside.as_bool()
        }
    }
}

/// Resumes the threads of a process started suspended.
fn resume_threads(pid: u32) -> Result<()> {
    // SAFETY: a thread snapshot, walked with a sized THREADENTRY32; every
    // handle opened is closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
            .map_err(|e| Error::win32("CreateToolhelp32Snapshot", e))?;
        let snap = Owned(snap);
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut resumed = 0;
        let mut ok = Thread32First(snap.0, &mut entry).is_ok();
        while ok {
            if entry.th32OwnerProcessID == pid
                && let Ok(t) = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)
            {
                let t = Owned(t);
                if ResumeThread(t.0) != u32::MAX {
                    resumed += 1;
                }
            }
            ok = Thread32Next(snap.0, &mut entry).is_ok();
        }
        if resumed == 0 {
            return Err(Error::Service {
                name: format!("PID {pid}"),
                message: "could not resume the process after putting it in the job".into(),
            });
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ process

/// A handle to a running process, to wait for it and end it from any thread.
#[derive(Debug)]
pub struct Process {
    handle: Owned,
    pub pid: u32,
}

impl Process {
    /// Opens `pid` to wait for it and end it.
    pub fn open(pid: u32) -> Result<Process> {
        // SAFETY: plain OpenProcess; the handle is owned.
        let h = unsafe {
            OpenProcess(
                PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
        }
        .map_err(|e| Error::win32("OpenProcess", e))?;
        Ok(Process {
            handle: Owned(h),
            pid,
        })
    }

    /// Waits up to `timeout` for the process to end. `Some(exit code)` when it did.
    pub fn wait(&self, timeout: Duration) -> Option<u32> {
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is live for the call.
        let r = unsafe { WaitForSingleObject(self.handle.0, ms) };
        if r == WAIT_OBJECT_0 {
            self.exit_code()
        } else {
            debug_assert!(r == WAIT_TIMEOUT || r.0 != 0);
            None
        }
    }

    fn exit_code(&self) -> Option<u32> {
        let mut code = 0u32;
        // SAFETY: the handle is live; `code` outlives the call.
        unsafe { GetExitCodeProcess(self.handle.0, &mut code) }
            .ok()
            .map(|_| code)
    }

    /// Ends the process at once (no clean stop).
    pub fn terminate(&self) -> Result<()> {
        // SAFETY: the handle has PROCESS_TERMINATE.
        unsafe { TerminateProcess(self.handle.0, 1) }
            .map_err(|e| Error::win32("TerminateProcess", e))
    }
}

/// The full path of the program of `pid`, when it can be read.
pub fn process_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: the handle is owned; the buffer outlives the call and its
    // size is passed in UTF-16 units.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let h = Owned(h);
        let mut buf = vec![0u16; 32_768];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(
            &buf[..len as usize],
        )))
    }
}

/// True while `pid` is a running process.
pub fn is_running(pid: u32) -> bool {
    match Process::open(pid) {
        Ok(p) => p.wait(Duration::ZERO).is_none(),
        Err(_) => false,
    }
}

// ------------------------------------------------------------------ events

/// One argument quoted for a Windows command line (the rules of
/// `CommandLineToArgvW`): quotes only when needed, backslashes doubled
/// before a quote.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Starts a program that outlives the caller (the tray, opened by `wb`)
/// without passing it any handle: `std::process::Command` lets the child
/// inherit every inheritable handle, and a pipe of the caller kept open by
/// the tray would make a script that reads the output of `wb` wait for the
/// tray to exit. Returns the PID.
pub fn spawn_detached(exe: &Path, args: &[String]) -> Result<u32> {
    let mut line: Vec<String> = vec![quote_arg(&exe.to_string_lossy())];
    line.extend(args.iter().map(|a| quote_arg(a)));
    let mut line = wide(std::ffi::OsStr::new(&line.join(" ")));
    let app = wide(exe.as_os_str());
    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: the strings are NUL-terminated and live for the call (the
    // command line is mutable, as CreateProcessW asks); no handle is
    // inherited; the two handles returned are closed.
    unsafe {
        CreateProcessW(
            PCWSTR(app.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )
        .map_err(|e| Error::win32("CreateProcessW", e))?;
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(pi.dwProcessId)
}

/// Sets the named event `name` of this session. `Ok(false)` when no
/// process has created it (yet).
pub fn signal_event(name: &str) -> Result<bool> {
    let w = wide(std::ffi::OsStr::new(name));
    // SAFETY: `w` is NUL-terminated and outlives the call; the handle is owned.
    unsafe {
        let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(w.as_ptr())) else {
            return Ok(false);
        };
        let h = Owned(h);
        SetEvent(h.0).map_err(|e| Error::win32("SetEvent", e))?;
        Ok(true)
    }
}

/// The signals of PostgreSQL on Windows (`src/include/port/win32_port.h`):
/// `SIGINT` is the "fast" shutdown of `pg_ctl stop -m fast`.
pub const PG_SIGINT: u8 = 2;

/// Sends signal `sig` to the PostgreSQL process `pid` the way `pg_ctl`
/// does on Windows (`pgkill` in `src/port/kill.c`): one byte through the
/// pipe `\\.\pipe\pgsignal_<pid>`, answered with the same byte.
/// `Ok(false)` when there is no such pipe (not a postmaster, or not yet).
pub fn pg_signal(pid: u32, sig: u8) -> Result<bool> {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY};
    use windows::Win32::System::Pipes::CallNamedPipeW;
    let name = wide(std::ffi::OsStr::new(&format!(r"\\.\pipe\pgsignal_{pid}")));
    let input = sig;
    let mut answer: u8 = 0;
    let mut read: u32 = 0;
    // pg_ctl retries a busy pipe; three tries of one second each.
    for _ in 0..3 {
        // SAFETY: the buffers are one byte each and live for the call.
        let r = unsafe {
            CallNamedPipeW(
                PCWSTR(name.as_ptr()),
                Some(&input as *const u8 as *const c_void),
                1,
                Some(&mut answer as *mut u8 as *mut c_void),
                1,
                &mut read,
                1000,
            )
        };
        match r.ok() {
            Ok(()) => {
                if read != 1 || answer != sig {
                    return Err(Error::BadData {
                        what: format!("pgsignal_{pid}"),
                        message: format!("unexpected answer {answer} ({read} bytes)"),
                    });
                }
                return Ok(true);
            }
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(false),
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => continue,
            Err(e) => return Err(Error::win32("CallNamedPipeW (pgsignal)", e)),
        }
    }
    Err(Error::BadData {
        what: format!("pgsignal_{pid}"),
        message: "the signal pipe stayed busy".into(),
    })
}

/// A named event this process waits on (the fake service of the tests).
#[derive(Debug)]
pub struct NamedEvent(Owned);

impl NamedEvent {
    pub fn create(name: &str) -> Result<NamedEvent> {
        let w = wide(std::ffi::OsStr::new(name));
        // SAFETY: `w` outlives the call; auto-reset, not signaled.
        let h = unsafe { CreateEventW(None, false, false, PCWSTR(w.as_ptr())) }
            .map_err(|e| Error::win32("CreateEventW", e))?;
        Ok(NamedEvent(Owned(h)))
    }

    /// True when the event was set within `timeout`.
    pub fn wait(&self, timeout: Duration) -> bool {
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is live for the call.
        unsafe { WaitForSingleObject(self.0.0, ms) == WAIT_OBJECT_0 }
    }
}

// ------------------------------------------------------------------ ports

/// A listening TCP socket (or a bound UDP one) and the process that owns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub addr: IpAddr,
    pub port: u16,
    pub pid: u32,
}

fn table(family: u32) -> Result<Vec<u8>> {
    grow("GetExtendedTcpTable", |ptr, size| {
        // SAFETY: `ptr` has `size` bytes when given; the call fills it or
        // says how much it needs.
        unsafe { GetExtendedTcpTable(ptr, size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0) }
    })
}

fn udp_table(family: u32) -> Result<Vec<u8>> {
    grow("GetExtendedUdpTable", |ptr, size| {
        // SAFETY: as in `table`.
        unsafe { GetExtendedUdpTable(ptr, size, false, family, UDP_TABLE_OWNER_PID, 0) }
    })
}

/// Calls an IP Helper table function with a buffer that grows until the
/// table fits.
fn grow(
    op: &'static str,
    mut call: impl FnMut(Option<*mut c_void>, &mut u32) -> u32,
) -> Result<Vec<u8>> {
    let mut size = 0u32;
    let mut buf: Vec<u8> = Vec::new();
    for _ in 0..8 {
        let ptr = if buf.is_empty() {
            None
        } else {
            Some(buf.as_mut_ptr().cast::<c_void>())
        };
        let r = call(ptr, &mut size);
        if r == NO_ERROR.0 && !buf.is_empty() {
            return Ok(buf);
        }
        if r == ERROR_INSUFFICIENT_BUFFER.0 || (r == NO_ERROR.0 && buf.is_empty()) {
            buf = vec![0u8; size as usize + 4096];
            size = buf.len() as u32;
            continue;
        }
        return Err(Error::win32(
            op,
            windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(r)),
        ));
    }
    Err(Error::win32(
        op,
        windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
            ERROR_INSUFFICIENT_BUFFER.0,
        )),
    ))
}

/// The rows of a `MIB_TCP*TABLE_OWNER_PID` or `MIB_UDP*TABLE_OWNER_PID`
/// (a `u32` count, then rows).
fn rows<T: Copy>(buf: &[u8]) -> Vec<T> {
    if buf.len() < 4 {
        return Vec::new();
    }
    let n = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    // The rows start at the alignment of T after the count.
    let start = align_of::<T>().max(4);
    (0..n)
        .filter_map(|i| {
            let off = start + i * size_of::<T>();
            (off + size_of::<T>() <= buf.len())
                // SAFETY: in bounds; read unaligned, T is plain data.
                .then(|| unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off).cast::<T>()) })
        })
        .collect()
}

fn port_of(raw: u32) -> u16 {
    u16::from_be((raw & 0xFFFF) as u16)
}

/// Every listening TCP socket (IPv4 and IPv6) with its owner.
pub fn tcp_listeners() -> Result<Vec<Listener>> {
    let mut out = Vec::new();
    let v4 = table(AF_INET.0 as u32)?;
    for r in rows::<MIB_TCPROW_OWNER_PID>(&v4) {
        out.push(Listener {
            addr: IpAddr::V4(Ipv4Addr::from(u32::from_be(r.dwLocalAddr))),
            port: port_of(r.dwLocalPort),
            pid: r.dwOwningPid,
        });
    }
    let v6 = table(AF_INET6.0 as u32)?;
    for r in rows::<MIB_TCP6ROW_OWNER_PID>(&v6) {
        out.push(Listener {
            addr: IpAddr::V6(Ipv6Addr::from(r.ucLocalAddr)),
            port: port_of(r.dwLocalPort),
            pid: r.dwOwningPid,
        });
    }
    Ok(out)
}

/// Every bound UDP socket (IPv4 and IPv6) with its owner (phase 10: who
/// holds port 53).
pub fn udp_endpoints() -> Result<Vec<Listener>> {
    let mut out = Vec::new();
    let v4 = udp_table(AF_INET.0 as u32)?;
    for r in rows::<MIB_UDPROW_OWNER_PID>(&v4) {
        out.push(Listener {
            addr: IpAddr::V4(Ipv4Addr::from(u32::from_be(r.dwLocalAddr))),
            port: port_of(r.dwLocalPort),
            pid: r.dwOwningPid,
        });
    }
    let v6 = udp_table(AF_INET6.0 as u32)?;
    for r in rows::<MIB_UDP6ROW_OWNER_PID>(&v6) {
        out.push(Listener {
            addr: IpAddr::V6(Ipv6Addr::from(r.ucLocalAddr)),
            port: port_of(r.dwLocalPort),
            pid: r.dwOwningPid,
        });
    }
    Ok(out)
}

// ------------------------------------------------------------------ processes

/// The PIDs of the processes called `names` running from `dir`. Paths are
/// compared after resolving junctions: a process started through `current`
/// runs from the version folder.
pub fn running_under(dir: &Path, names: &[&str]) -> Vec<u32> {
    let Ok(dir) = std::fs::canonicalize(dir) else {
        return Vec::new();
    };
    let mut out: Vec<u32> = names
        .iter()
        .filter_map(|n| processes_named(n).ok())
        .flatten()
        .filter(|(_, path)| {
            path.as_ref()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .is_some_and(|p| p.starts_with(&dir))
        })
        .map(|(pid, _)| pid)
        .collect();
    out.sort_unstable();
    out
}

/// The running processes whose program is `name` (`mysqld.exe`), with
/// their path when it can be read.
pub fn processes_named(name: &str) -> Result<Vec<(u32, Option<PathBuf>)>> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: a process snapshot walked with a sized PROCESSENTRY32W.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .map_err(|e| Error::win32("CreateToolhelp32Snapshot", e))?;
        let snap = Owned(snap);
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap.0, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]);
            if exe.eq_ignore_ascii_case(name) {
                out.push((e.th32ProcessID, process_path(e.th32ProcessID)));
            }
            ok = Process32NextW(snap.0, &mut e).is_ok();
        }
    }
    Ok(out)
}

/// A module (the program or a DLL, a `.node` addon) loaded by a process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedModule {
    pub pid: u32,
    /// `node.exe`.
    pub process: String,
    pub path: PathBuf,
}

/// The modules loaded by the processes this user can read (Toolhelp). A
/// loaded file cannot be deleted, although its folder can be renamed: the
/// cleanup checks this list before removing a folder. Processes that refuse
/// the snapshot (elevated, protected) are left out.
pub fn loaded_modules() -> Vec<LoadedModule> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W, Process32FirstW,
        Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
    };
    fn text(buf: &[u16]) -> String {
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
    let mut procs = Vec::new();
    // SAFETY: a process snapshot walked with a sized PROCESSENTRY32W.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let snap = Owned(snap);
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap.0, &mut e).is_ok();
        while ok {
            if e.th32ProcessID > 4 {
                procs.push((e.th32ProcessID, text(&e.szExeFile)));
            }
            ok = Process32NextW(snap.0, &mut e).is_ok();
        }
    }
    let mut out = Vec::new();
    for (pid, process) in procs {
        // SAFETY: a module snapshot of one process walked with a sized
        // MODULEENTRY32W; a refused snapshot is skipped.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
            else {
                continue;
            };
            let snap = Owned(snap);
            let mut m = MODULEENTRY32W {
                dwSize: size_of::<MODULEENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Module32FirstW(snap.0, &mut m).is_ok();
            while ok {
                out.push(LoadedModule {
                    pid,
                    process: process.clone(),
                    path: PathBuf::from(text(&m.szExePath)),
                });
                ok = Module32NextW(snap.0, &mut m).is_ok();
            }
        }
    }
    out
}

/// The processes under `pid` (children, their children…), from a snapshot.
/// A PID can be reused after its process ends: callers keep only the ones
/// in their Job ([`Job::contains`]).
pub fn descendants(pid: u32) -> Result<Vec<u32>> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    let mut parent_of: Vec<(u32, u32)> = Vec::new();
    // SAFETY: a process snapshot walked with a sized PROCESSENTRY32W.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .map_err(|e| Error::win32("CreateToolhelp32Snapshot", e))?;
        let snap = Owned(snap);
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap.0, &mut e).is_ok();
        while ok {
            parent_of.push((e.th32ProcessID, e.th32ParentProcessID));
            ok = Process32NextW(snap.0, &mut e).is_ok();
        }
    }
    let mut out = Vec::new();
    let mut todo = vec![pid];
    while let Some(p) = todo.pop() {
        for &(child, parent) in &parent_of {
            if parent == p && child != pid && child != 0 && !out.contains(&child) {
                out.push(child);
                todo.push(child);
            }
        }
    }
    Ok(out)
}

/// Ends `pid` at once, when it can be opened.
pub fn terminate_pid(pid: u32) -> Result<()> {
    Process::open(pid)?.terminate()
}

// ------------------------------------------------------------------ windows services

/// A Windows service (read only: Workbench never manages them).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinService {
    pub name: String,
    pub display: String,
    pub running: bool,
    pub pid: Option<u32>,
    /// Starts with Windows.
    pub automatic: bool,
}

/// The Windows services whose name starts with `prefix` (`postgresql`),
/// through the Service Control Manager with only `SC_MANAGER_CONNECT` and
/// `SC_MANAGER_ENUMERATE_SERVICE` (no administrator).
pub fn windows_services(prefix: &str) -> Result<Vec<WinService>> {
    let pfx = prefix.to_ascii_lowercase();
    let wanted = |name: &str| name.to_ascii_lowercase().starts_with(&pfx);
    enumerate_services(&wanted, &wanted)
}

/// Every Windows service, asking how it starts (one more call for each) only
/// for the ones `configured` picks; the others come with `automatic` false.
pub fn all_windows_services(configured: impl Fn(&str) -> bool) -> Result<Vec<WinService>> {
    enumerate_services(&|_| true, &configured)
}

fn enumerate_services(
    keep: &dyn Fn(&str) -> bool,
    configured: &dyn Fn(&str) -> bool,
) -> Result<Vec<WinService>> {
    use windows::Win32::System::Services::{
        CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW,
        OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_ENUM_PROCESS_INFO,
        SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_QUERY_CONFIG,
        SERVICE_RUNNING, SERVICE_STATE_ALL, SERVICE_WIN32,
    };
    let mut out = Vec::new();
    // SAFETY: SCM handles are closed; the buffers are sized by the calls
    // that fill them, and read only within the count returned.
    unsafe {
        let scm = OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
        )
        .map_err(|e| Error::win32("OpenSCManagerW", e))?;
        let mut needed = 0u32;
        let mut count = 0u32;
        let mut resume = 0u32;
        let mut buf: Vec<u8> = vec![0u8; 256 * 1024];
        let r = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(&mut buf),
            &mut needed,
            &mut count,
            Some(&mut resume),
            PCWSTR::null(),
        );
        if r.is_err() && needed as usize > buf.len() {
            buf = vec![0u8; needed as usize + 4096];
            resume = 0;
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(&mut buf),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            )
            .map_err(|e| {
                let _ = CloseServiceHandle(scm);
                Error::win32("EnumServicesStatusExW", e)
            })?;
        }
        let rows = std::slice::from_raw_parts(
            buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
            count as usize,
        );
        for row in rows {
            let name = row.lpServiceName.to_string().unwrap_or_default();
            if !keep(&name) {
                continue;
            }
            let display = row.lpDisplayName.to_string().unwrap_or_default();
            let st = row.ServiceStatusProcess;
            let running = st.dwCurrentState == SERVICE_RUNNING;
            let mut automatic = false;
            let w = wide(std::ffi::OsStr::new(&name));
            if configured(&name)
                && let Ok(svc) = OpenServiceW(scm, PCWSTR(w.as_ptr()), SERVICE_QUERY_CONFIG)
            {
                let mut need = 0u32;
                let _ = QueryServiceConfigW(svc, None, 0, &mut need);
                if need > 0 {
                    let mut cfg = vec![0u8; need as usize];
                    let p = cfg.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
                    if QueryServiceConfigW(svc, Some(p), need, &mut need).is_ok() {
                        automatic = (*p).dwStartType == SERVICE_AUTO_START;
                    }
                }
                let _ = CloseServiceHandle(svc);
            }
            out.push(WinService {
                name,
                display,
                running,
                pid: (running && st.dwProcessId != 0).then_some(st.dwProcessId),
                automatic,
            });
        }
        let _ = CloseServiceHandle(scm);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(test)]
mod tests;
