use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{PCWSTR, w};

use crate::logic::{
    HEALTH_ADDR, autostart_command, backup_filename, http_health_ok_response, strip_verbatim_prefix,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_REG_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const AUTOSTART_VALUE_NAME: PCWSTR = w!("ai-memory-windows");
const LEGACY_TRAY_VALUE_NAME: PCWSTR = w!("ai-memory-tray");

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub self_exe: PathBuf,
    pub cli_exe: PathBuf,
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub spool_dir: PathBuf,
    pub log_dir: PathBuf,
    pub token_file: PathBuf,
    pub webview_dir: PathBuf,
    pub backup_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let raw_self = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ai-memory-windows.exe"));
        let self_exe = PathBuf::from(strip_verbatim_prefix(&raw_self.to_string_lossy()));

        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"));

        let cli_beside = self_exe
            .parent()
            .map(|dir| dir.join("ai-memory.exe"))
            .filter(|p| p.is_file());
        let cli_default = local_app_data
            .join("Programs")
            .join("ai-memory")
            .join("ai-memory.exe");
        let cli_exe = cli_beside.unwrap_or(cli_default);

        let data_dir = std::env::var_os("AI_MEMORY_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| local_app_data.join("ai-memory"));
        let config_path = data_dir.join("config.toml");
        let spool_dir = data_dir.join("hook-spool");
        let log_dir = data_dir.join("logs");
        let token_file = data_dir.join("auth-tokens").join("default");
        let webview_dir = data_dir.join("webview2");
        let backup_dir = if Path::new(r"D:\").exists() {
            PathBuf::from(r"D:\ai-memory-backups")
        } else {
            data_dir.join("backups")
        };

        Self {
            self_exe,
            cli_exe,
            data_dir,
            config_path,
            spool_dir,
            log_dir,
            token_file,
            webview_dir,
            backup_dir,
        }
    }

    pub fn service_host_state_file(&self) -> PathBuf {
        self.data_dir.join("service-host.json")
    }

    pub fn service_host_stop_file(&self) -> PathBuf {
        self.data_dir.join("service-host.stop")
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Zero-dependency loopback HTTP GET `/healthz` with 800ms timeout.
/// Immune to system HTTP_PROXY / TLS revocation issues.
pub fn check_health() -> bool {
    let Ok(addr) = HEALTH_ADDR.parse::<SocketAddr>() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(800)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
    let req = b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1:49374\r\nConnection: close\r\n\r\n";
    if stream.write_all(req).is_err() {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .ok()
        .is_some_and(|n| n > 0 && http_health_ok_response(&status_line))
}

pub fn count_pending_spool(spool_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(spool_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .count()
}

pub fn read_auth_token(token_file: &Path) -> Option<String> {
    let raw = fs::read_to_string(token_file).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn start_service(paths: &AppPaths) -> Result<(), String> {
    if !paths.cli_exe.is_file() {
        return Err(format!("未找到 {}", paths.cli_exe.display()));
    }
    // Clear any leftover stop request file so the fresh supervisor does not exit immediately.
    let _ = fs::remove_file(paths.service_host_stop_file());

    let mut cmd = Command::new(&paths.cli_exe);
    cmd.arg("--data-dir")
        .arg(&paths.data_dir)
        .arg("--config")
        .arg(&paths.config_path)
        .arg("service-host")
        .env("NO_PROXY", "localhost,127.0.0.1,::1")
        .env("no_proxy", "localhost,127.0.0.1,::1")
        .env_remove("AI_MEMORY_LLM_PROVIDER")
        .env_remove("AI_MEMORY_LLM_MODEL")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("启动 service-host 失败: {e}"))
}

pub fn ensure_service_ready(paths: &AppPaths, timeout: Duration) -> bool {
    if check_health() {
        return true;
    }
    if start_service(paths).is_err() {
        return false;
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(350));
        if check_health() {
            return true;
        }
    }
    check_health()
}

/// Cooperatively stop `ai-memory service-host` via `service-host.stop` (matching
/// `crates/ai-memory-cli/src/commands/service_host.rs`), falling back to terminating
/// only recorded `supervisor_pid` / `server_pid` if the supervisor does not answer in time.
pub fn stop_service(paths: &AppPaths) {
    let state_path = paths.service_host_state_file();
    let stop_path = paths.service_host_stop_file();
    let recorded_pids = read_host_pids(&state_path);

    if state_path.is_file() || check_health() {
        let _ = fs::write(&stop_path, b"stop");
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !state_path.is_file() && !check_health() {
                let _ = fs::remove_file(&stop_path);
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // Fallback: terminate only the exact PIDs recorded in service-host.json.
    for pid in recorded_pids {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 0);
                let _ = CloseHandle(handle);
            }
        }
    }
    let _ = fs::remove_file(&stop_path);
    let _ = fs::remove_file(&state_path);
}

pub fn read_host_pids(state_path: &Path) -> Vec<u32> {
    let Ok(text) = fs::read_to_string(state_path) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    if let Some(pid) = extract_json_u32(&text, "supervisor_pid") {
        pids.push(pid);
    }
    if let Some(pid) = extract_json_u32(&text, "server_pid") {
        pids.push(pid);
    }
    pids
}

pub fn extract_json_u32(json: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
}

/// Drain queued hook spool entries until empty or two consecutive rounds make zero progress.
/// Returns `(before, after)`.
pub fn run_drain_loop(paths: &AppPaths, shutdown: &Arc<AtomicBool>) -> (usize, usize) {
    let initial = count_pending_spool(&paths.spool_dir);
    if initial == 0 || !paths.cli_exe.is_file() {
        return (initial, initial);
    }
    let token = read_auth_token(&paths.token_file);
    let mut stalled = 0u32;
    let mut current = initial;

    for _ in 0..40 {
        if shutdown.load(Ordering::Relaxed) || current == 0 {
            break;
        }
        let mut cmd = Command::new(&paths.cli_exe);
        cmd.arg("--data-dir")
            .arg(&paths.data_dir)
            .arg("hook-drain")
            .env("NO_PROXY", "localhost,127.0.0.1,::1")
            .env("no_proxy", "localhost,127.0.0.1,::1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(tok) = token.as_deref() {
            cmd.env("AI_MEMORY_AUTH_TOKEN", tok);
        }
        let _ = cmd.status();

        let after = count_pending_spool(&paths.spool_dir);
        if after >= current {
            stalled += 1;
            if stalled >= 2 {
                current = after;
                break;
            }
        } else {
            stalled = 0;
        }
        current = after;
    }
    (initial, current)
}

/// Create a gzipped hot backup under `D:\ai-memory-backups\` (or fallback `<data_dir>\backups`).
pub fn run_hot_backup(paths: &AppPaths) -> Result<PathBuf, String> {
    if !paths.cli_exe.is_file() {
        return Err(format!("未找到 {}", paths.cli_exe.display()));
    }
    fs::create_dir_all(&paths.backup_dir)
        .map_err(|e| format!("创建备份目录失败 {}: {e}", paths.backup_dir.display()))?;

    let st = unsafe { GetLocalTime() };
    let filename = backup_filename(
        st.wYear,
        st.wMonth,
        st.wDay,
        st.wHour,
        st.wMinute,
        st.wSecond,
    );
    let dest = paths.backup_dir.join(filename);

    let output = Command::new(&paths.cli_exe)
        .arg("--data-dir")
        .arg(&paths.data_dir)
        .arg("--config")
        .arg(&paths.config_path)
        .arg("backup")
        .arg("--to")
        .arg(&dest)
        .env("NO_PROXY", "localhost,127.0.0.1,::1")
        .env("no_proxy", "localhost,127.0.0.1,::1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("执行备份失败: {e}"))?;

    if output.status.success() && dest.is_file() {
        Ok(dest)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if stderr.is_empty() {
            format!("备份命令返回退出码 {:?}", output.status.code())
        } else {
            stderr
        })
    }
}

pub fn autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_REG_PATH,
            Some(0),
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut len = 0u32;
        let exists = RegQueryValueExW(hkey, AUTOSTART_VALUE_NAME, None, None, None, Some(&mut len))
            .is_ok()
            && len > 2;
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_REG_PATH,
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("打开注册表 Run 项失败: {e}"))?;

        let result = if enabled {
            let cmd = autostart_command(exe_path);
            let wide = to_wide(&cmd);
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr().cast::<u8>(),
                wide.len() * std::mem::size_of::<u16>(),
            );
            // Also clean up any legacy PowerShell tray Run entry when enabling the native exe.
            let _ = RegDeleteValueW(hkey, LEGACY_TRAY_VALUE_NAME);
            RegSetValueExW(hkey, AUTOSTART_VALUE_NAME, Some(0), REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("写入开机自启失败: {e}"))
        } else {
            let _ = RegDeleteValueW(hkey, AUTOSTART_VALUE_NAME);
            Ok(())
        };
        let _ = RegCloseKey(hkey);
        result
    }
}

pub fn copy_to_clipboard(text: &str) -> bool {
    let wide = to_wide(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), ptr.cast::<u8>(), byte_len);
        let _ = GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hmem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(HGLOBAL(hmem.0)));
        }
        let _ = CloseClipboard();
        ok
    }
}

pub fn shell_open(target: &str) {
    let wide = to_wide(target);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_service_host_pids_from_json() {
        let s = r#"{"supervisor_pid":12345,"server_pid":67890}"#;
        assert_eq!(extract_json_u32(s, "supervisor_pid"), Some(12345));
        assert_eq!(extract_json_u32(s, "server_pid"), Some(67890));
        let none_server = r#"{"supervisor_pid": 42, "server_pid": null}"#;
        assert_eq!(extract_json_u32(none_server, "supervisor_pid"), Some(42));
        assert_eq!(extract_json_u32(none_server, "server_pid"), None);
    }
}
