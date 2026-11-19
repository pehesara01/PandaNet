//! Xray process management: spawn, supervise, stop, version.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// Windows Job-Object support: xray is placed in a job with
/// JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE so that if the PandaNet process
/// itself is terminated (Task Manager kill, crash, logoff), Windows
/// kills xray.exe too — no orphan cores, no ports held forever.
#[cfg(windows)]
mod job {
    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_ops: u64,
        write_ops: u64,
        other_ops: u64,
        read_bytes: u64,
        write_bytes: u64,
        other_bytes: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct ExtendedLimitInformation {
        basic: BasicLimitInformation,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(
            attrs: *mut core::ffi::c_void,
            name: *const u16,
        ) -> *mut core::ffi::c_void;
        fn SetInformationJobObject(
            job: *mut core::ffi::c_void,
            class: i32,
            info: *mut core::ffi::c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(
            job: *mut core::ffi::c_void,
            process: *mut core::ffi::c_void,
        ) -> i32;
        fn CloseHandle(obj: *mut core::ffi::c_void) -> i32;
    }

    /// Create a kill-on-close job and put `pid`'s process into it.
    /// Returns the job handle as an isize (Send+Sync), best-effort:
    /// `None` when the OS refuses (older systems, nested jobs) — in
    /// that case we simply fall back to explicit kill.
    pub fn assign_kill_on_close(process: std::os::windows::io::RawHandle) -> Option<isize> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: ExtendedLimitInformation = std::mem::zeroed();
            info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                &mut info as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<ExtendedLimitInformation>() as u32,
            ) == 0
                || AssignProcessToJobObject(job, process) == 0
            {
                CloseHandle(job);
                return None;
            }
            Some(job as isize)
        }
    }

    pub fn close(handle: isize) {
        unsafe {
            CloseHandle(handle as *mut core::ffi::c_void);
        }
    }
}

#[derive(Debug)]
pub struct XrayHandle {
    child: Mutex<Child>,
    pub pid: u32,
    /// Kill-on-close job object handle (Windows) keeping xray tied to
    /// our lifetime. `None` on non-Windows or when creation failed.
    #[cfg(windows)]
    job: Option<isize>,
}

impl XrayHandle {
    pub fn is_alive(&self) -> bool {
        let mut guard = match self.child.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        // try_wait: None => still running
        matches!(guard.try_wait(), Ok(None))
    }

    pub fn kill(&self) {
        let mut guard = match self.child.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        // kill() errors on an already-exited process: harmless
        let _ = guard.kill();
        let _ = guard.wait();
    }
}

impl Drop for XrayHandle {
    fn drop(&mut self) {
        self.kill();
        // closing the job kills any straggler (Windows) — also the
        // safety net if kill() above raced
        #[cfg(windows)]
        if let Some(h) = self.job.take() {
            job::close(h);
        }
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
fn no_window(cmd: &mut Command) -> &mut Command {
    cmd
}

/// Spawn `xray run -c <config>` with output redirected to a log file.
pub fn spawn_xray(
    xray_path: &Path,
    config_path: &Path,
    log_path: &Path,
) -> std::io::Result<XrayHandle> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)?;

    let mut cmd = Command::new(xray_path);
    cmd.args(["run", "-c"])
        .arg(config_path)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .stdin(Stdio::null());
    no_window(&mut cmd);

    let child = cmd.spawn()?;
    let pid = child.id();

    // tie xray to our lifetime (Windows): if PandaNet dies, xray dies
    #[cfg(windows)]
    let job = {
        use std::os::windows::io::AsRawHandle;
        job::assign_kill_on_close(child.as_raw_handle())
    };

    Ok(XrayHandle {
        child: Mutex::new(child),
        pid,
        #[cfg(windows)]
        job,
    })
}

/// Run `xray version` and return the version string (e.g. "26.11.9").
pub fn xray_version(xray_path: &Path) -> std::io::Result<String> {
    let out = no_window(&mut Command::new(xray_path)).arg("version").output()?;
    if !out.status.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("xray version failed: {}", String::from_utf8_lossy(&out.stderr)),
        ));
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    // "Xray 26.11.9 (Xray, Penetrates Everything.) ..."
    let ver = txt
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("?")
        .to_string();
    Ok(ver)
}

/// Spawn `sing-box run -c <config>` (VPN/TUN layer). Same lifecycle
/// guarantees as xray: log file, no console window, kill-on-close job.
pub fn spawn_singbox(
    bin_path: &Path,
    config_path: &Path,
    log_path: &Path,
) -> std::io::Result<XrayHandle> {
    spawn_tracked(bin_path, &["run", "-c"], config_path, log_path)
}

/// Run `<bin> <pre-args> <config>` with stdout+stderr → log file and the
/// child tied to our lifetime (Windows job object).
fn spawn_tracked(
    bin_path: &Path,
    pre_args: &[&str],
    config_path: &Path,
    log_path: &Path,
) -> std::io::Result<XrayHandle> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)?;

    let mut cmd = Command::new(bin_path);
    cmd.args(pre_args)
        .arg(config_path)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .stdin(Stdio::null());
    no_window(&mut cmd);

    let child = cmd.spawn()?;
    let pid = child.id();

    #[cfg(windows)]
    let job = {
        use std::os::windows::io::AsRawHandle;
        job::assign_kill_on_close(child.as_raw_handle())
    };

    Ok(XrayHandle {
        child: Mutex::new(child),
        pid,
        #[cfg(windows)]
        job,
    })
}

/// Locate the sing-box binary (VPN layer): explicit override, then the
/// app's `tun/` data dir, then next to the app binary (portable layout).
pub fn find_singbox(explicit: Option<&Path>, exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    let names = if cfg!(windows) {
        ["sing-box.exe", "sing-box"]
    } else {
        ["sing-box", "sing-box.exe"]
    };
    for dir in [data_dir, exe_dir].into_iter().flatten() {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Last N lines of the xray log — used for friendly error messages.
pub fn log_tail(log_path: &Path, lines: usize) -> String {
    let txt = std::fs::read_to_string(log_path).unwrap_or_default();
    let tail: Vec<&str> = txt.lines().rev().take(lines).collect();
    let mut out = tail;
    out.reverse();
    out.join("\n")
}

/// Wait until the process has exited (returns Some(exit status)) or the
/// timeout passes (returns None = still alive = good).
pub fn wait_for_exit(handle: &XrayHandle, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if !handle.is_alive() {
            return Some(std::process::ExitStatus::default());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Locate a usable xray binary: explicit path first, then next to the app
/// binary (bundled sidecar), then a data dir.
pub fn find_xray(explicit: Option<&Path>, exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    let exe_name = if cfg!(windows) { "xray.exe" } else { "xray" };
    if let Some(dir) = exe_dir {
        let p = dir.join(exe_name);
        if p.is_file() {
            return Some(p);
        }
        // sidecar dev naming
        let p2 = dir.join(format!("xray-{}", std::env::consts::ARCH));
        if p2.is_file() {
            return Some(p2);
        }
        // tauri sidecar / CI portable naming: xray-x86_64-pc-windows-msvc.exe
        let p3 = dir.join(format!(
            "xray-{}-pc-windows-msvc{}",
            std::env::consts::ARCH,
            std::env::consts::EXE_SUFFIX
        ));
        if p3.is_file() {
            return Some(p3);
        }
    }
    if let Some(dir) = data_dir {
        let p = dir.join(exe_name);
        if p.is_file() {
            return Some(p);
        }
    }
    // PATH fallback (dev convenience)
    if let Ok(path) = which_xray(exe_name) {
        return Some(path);
    }
    None
}

fn which_xray(name: &str) -> std::io::Result<PathBuf> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    for dir in path_env.split(':') {
        let p = Path::new(dir).join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::NotFound, "xray not in PATH"))
}
