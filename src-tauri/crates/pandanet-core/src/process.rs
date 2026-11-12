//! Xray process management: spawn, supervise, stop, version.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug)]
pub struct XrayHandle {
    child: Mutex<Child>,
    pub pid: u32,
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
    Ok(XrayHandle {
        child: Mutex::new(child),
        pid,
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
