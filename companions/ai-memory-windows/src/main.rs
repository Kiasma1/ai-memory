#![windows_subsystem = "windows"]

mod logic;
mod ops;
mod tray_icons;
mod webview;

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, WPARAM,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CW_USEDEFAULT, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics,
    HICON, IMAGE_ICON, LoadImageW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, SetMenuDefaultItem, ShowWindow,
    TPM_BOTTOMALIGN, TPM_RIGHTALIGN, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WM_SIZE, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_OVERLAPPEDWINDOW,
};
use windows_core::{PCWSTR, w};

use crate::logic::{
    DASHBOARD_HOME_URL, DrainBackoff, LaunchMode, format_tray_tooltip, parse_cli_flags,
    tray_dot_for,
};
use crate::ops::{
    AppPaths, autostart_enabled, check_health, copy_to_clipboard, count_pending_spool,
    ensure_service_ready, read_auth_token, run_drain_loop, run_hot_backup, set_autostart,
    shell_open, start_service, stop_service, to_wide,
};
use crate::tray_icons::StatusIcons;
use crate::webview::WebViewHost;

const HOST_CLASS: PCWSTR = w!("AiMemoryWindowsHost");
const MAIN_CLASS: PCWSTR = w!("AiMemoryWindowsMain");
const MUTEX_NAME: PCWSTR = w!("Local\\ai-memory-windows-app");

const TRAY_UID: u32 = 1;
const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_APP_ACTIVATE: u32 = WM_APP + 2;
const WM_APP_STATUS_UPDATE: u32 = WM_APP + 3;
const WM_APP_OPEN_READY: u32 = WM_APP + 4;
const WM_APP_NOTIFY: u32 = WM_APP + 5;

const CMD_OPEN_WINDOW: usize = 1001;
const CMD_OPEN_BROWSER: usize = 1002;
const CMD_DRAIN_NOW: usize = 1003;
const CMD_BACKUP_NOW: usize = 1004;
const CMD_OPEN_LOGS: usize = 1005;
const CMD_RESTART_SERVICE: usize = 1006;
const CMD_STOP_SERVICE: usize = 1007;
const CMD_TOGGLE_AUTOSTART: usize = 1008;
const CMD_EXIT_KEEP_SERVICE: usize = 1009;
const CMD_STOP_AND_EXIT: usize = 1010;

#[derive(Debug, Clone, Copy, Default)]
struct LiveStatus {
    healthy: bool,
    draining: bool,
    pending: usize,
}

struct BalloonNotice {
    title: String,
    body: String,
    is_error: bool,
}

struct AppContext {
    paths: AppPaths,
    host_hwnd: HWND,
    main_hwnd: HWND,
    icons: StatusIcons,
    webview: WebViewHost,
    status: LiveStatus,
    shutdown: Arc<AtomicBool>,
    manual_drain_req: Arc<AtomicBool>,
    backup_running: Arc<AtomicBool>,
    taskbar_created_msg: u32,
    opening_in_progress: bool,
}

thread_local! {
    static APP: RefCell<Option<AppContext>> = const { RefCell::new(None) };
}

fn main() {
    // Keep loopback traffic clean inside this process and any child processes (including WebView2).
    unsafe {
        std::env::set_var("NO_PROXY", "localhost,127.0.0.1,::1");
        std::env::set_var("no_proxy", "localhost,127.0.0.1,::1");
        std::env::remove_var("AI_MEMORY_LLM_PROVIDER");
        std::env::remove_var("AI_MEMORY_LLM_MODEL");
    }

    let mode = parse_cli_flags(std::env::args());
    install_panic_logger();
    if mode == LaunchMode::SelfTest {
        run_self_test();
        return;
    }

    let Some(mutex_handle) = acquire_single_instance(mode) else {
        return;
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    run_gui(mode);

    unsafe {
        CoUninitialize();
        let _ = CloseHandle(mutex_handle);
    }
}

fn install_panic_logger() {
    let log_dir = AppPaths::resolve().log_dir;
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::create_dir_all(&log_dir);
        let path = log_dir.join("windows-desktop.log");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = std::io::Write::write_fmt(&mut file, format_args!("PANIC: {info}\r\n"));
        }
    }));
}

fn run_self_test() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let paths = AppPaths::resolve();
    let icons = match StatusIcons::create() {
        Ok(icons) => icons,
        Err(e) => {
            eprintln!("SELFTEST_FAIL icon creation: {e}");
            std::process::exit(1);
        }
    };
    drop(icons);

    let healthy = check_health();
    let pending = count_pending_spool(&paths.spool_dir);
    let autostart = autostart_enabled();
    let cli_exists = paths.cli_exe.is_file();
    let tip = format_tray_tooltip(healthy, false, pending);
    if tip.is_empty() || tip.encode_utf16().count() >= 64 {
        eprintln!("SELFTEST_FAIL invalid tooltip: {tip}");
        std::process::exit(1);
    }
    println!(
        "SELFTEST_OK CLI_EXISTS={cli_exists} HEALTHY={healthy} PENDING={pending} AUTOSTART={autostart} BACKUP_DIR={}",
        paths.backup_dir.display()
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());
}

fn acquire_single_instance(mode: LaunchMode) -> Option<HANDLE> {
    unsafe {
        let Ok(handle) = CreateMutexW(None, false, MUTEX_NAME) else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if mode == LaunchMode::Normal
                && let Ok(existing) = FindWindowW(HOST_CLASS, PCWSTR::null())
            {
                let _ = PostMessageW(Some(existing), WM_APP_ACTIVATE, WPARAM(0), LPARAM(0));
            }
            return None;
        }
        Some(handle)
    }
}

fn run_gui(mode: LaunchMode) {
    let paths = AppPaths::resolve();
    let icons = match StatusIcons::create() {
        Ok(icons) => icons,
        Err(_) => return,
    };

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let app_icon = unsafe {
        LoadImageW(
            Some(HINSTANCE(hinstance.0)),
            // Win32 MAKEINTRESOURCEW(1) matching build.rs icon resource id "1".
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            0,
            0,
            Default::default(),
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(icons.green)
    };

    unsafe {
        let host_wc = WNDCLASSW {
            lpfnWndProc: Some(host_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: HOST_CLASS,
            ..Default::default()
        };
        RegisterClassW(&host_wc);

        let main_wc = WNDCLASSW {
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: app_icon,
            lpszClassName: MAIN_CLASS,
            ..Default::default()
        };
        RegisterClassW(&main_wc);
    }

    let host_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            HOST_CLASS,
            w!("ai-memory host"),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .expect("create host window")
    };

    let (win_w, win_h) = (1280, 820);
    let (pos_x, pos_y) = unsafe {
        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        if sx > win_w && sy > win_h {
            ((sx - win_w) / 2, (sy - win_h) / 2)
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT)
        }
    };
    let main_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            MAIN_CLASS,
            w!("ai-memory 控制台"),
            WS_OVERLAPPEDWINDOW,
            pos_x,
            pos_y,
            win_w,
            win_h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .expect("create main window")
    };

    let shutdown = Arc::new(AtomicBool::new(false));
    let draining = Arc::new(AtomicBool::new(false));
    let manual_drain_req = Arc::new(AtomicBool::new(false));
    let backup_running = Arc::new(AtomicBool::new(false));
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let webview = WebViewHost::new(paths.webview_dir.clone(), paths.token_file.clone());

    add_tray_icon(host_hwnd, icons.red, false, false, 0);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(AppContext {
            paths: paths.clone(),
            host_hwnd,
            main_hwnd,
            icons,
            webview,
            status: LiveStatus::default(),
            shutdown: shutdown.clone(),
            manual_drain_req: manual_drain_req.clone(),
            backup_running: backup_running.clone(),
            taskbar_created_msg,
            opening_in_progress: false,
        });
    });

    // Background worker: ensures service starts on launch, polls health & spool every 4s,
    // and drives auto-drain with circuit-breaker backoff. Never blocks the Win32 UI thread.
    spawn_poller_thread(
        host_hwnd.0 as isize,
        paths,
        shutdown.clone(),
        draining,
        manual_drain_req,
    );

    if mode == LaunchMode::Normal {
        request_open_main_window();
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    shutdown.store(true, Ordering::SeqCst);
    remove_tray_icon(host_hwnd);
    APP.with(|cell| {
        if let Some(ctx) = cell.borrow_mut().take() {
            ctx.webview.close();
            unsafe {
                let _ = DestroyWindow(ctx.main_hwnd);
                let _ = DestroyWindow(ctx.host_hwnd);
            }
        }
    });
}

fn spawn_poller_thread(
    host_hwnd_raw: isize,
    paths: AppPaths,
    shutdown: Arc<AtomicBool>,
    draining: Arc<AtomicBool>,
    manual_drain_req: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        // Ensure background service is running on desktop/logon startup.
        if !check_health() {
            let _ = start_service(&paths);
        }

        let started_at = Instant::now();
        let mut backoff = DrainBackoff::default();

        while !shutdown.load(Ordering::Relaxed) {
            let healthy = check_health();
            let pending = count_pending_spool(&paths.spool_dir);
            let is_draining = draining.load(Ordering::Relaxed);
            post_status_update(host_hwnd_raw, healthy, is_draining, pending);

            let now_secs = started_at.elapsed().as_secs();
            let manual = manual_drain_req.swap(false, Ordering::AcqRel);
            if manual {
                backoff.reset_for_manual();
            }

            let should_run = if manual {
                !is_draining && pending > 0
            } else {
                backoff.should_auto_drain(healthy, is_draining, pending, now_secs)
            };

            if should_run {
                draining.store(true, Ordering::SeqCst);
                post_status_update(host_hwnd_raw, true, true, pending);
                if manual && !healthy {
                    let _ = ensure_service_ready(&paths, Duration::from_secs(6));
                }
                let (before, after) = run_drain_loop(&paths, &shutdown);
                draining.store(false, Ordering::SeqCst);
                backoff.record_result(before, after, started_at.elapsed().as_secs());
                post_status_update(host_hwnd_raw, check_health(), false, after);
            }

            for _ in 0..20 {
                if shutdown.load(Ordering::Relaxed) || manual_drain_req.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
}

fn post_status_update(host_hwnd_raw: isize, healthy: bool, draining: bool, pending: usize) {
    let flags = (usize::from(healthy)) | (usize::from(draining) << 1);
    unsafe {
        let _ = PostMessageW(
            Some(HWND(host_hwnd_raw as *mut _)),
            WM_APP_STATUS_UPDATE,
            WPARAM(flags),
            LPARAM(pending as isize),
        );
    }
}

fn request_open_main_window() {
    enum OpenAction {
        ShowNow(HWND, WebViewHost),
        WaitServer(isize, Box<AppPaths>),
        None,
    }
    let action = APP.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(ctx) = guard.as_mut() else {
            return OpenAction::None;
        };
        if ctx.status.healthy {
            return OpenAction::ShowNow(ctx.main_hwnd, ctx.webview.clone());
        }
        if ctx.opening_in_progress {
            return OpenAction::None;
        }
        ctx.opening_in_progress = true;
        OpenAction::WaitServer(ctx.host_hwnd.0 as isize, Box::new(ctx.paths.clone()))
    });

    match action {
        OpenAction::ShowNow(main_hwnd, webview) => {
            show_main_window_now(main_hwnd, &webview);
        }
        OpenAction::WaitServer(host_raw, paths) => {
            std::thread::spawn(move || {
                let ready = ensure_service_ready(&paths, Duration::from_secs(8));
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(host_raw as *mut _)),
                        WM_APP_OPEN_READY,
                        WPARAM(usize::from(ready)),
                        LPARAM(0),
                    );
                }
            });
        }
        OpenAction::None => {}
    }
}

/// Must NEVER be called while `APP` is borrowed: `ShowWindow` synchronously dispatches
/// `WM_SIZE` / `WM_ACTIVATE` into `main_wnd_proc` on the same thread.
fn show_main_window_now(main_hwnd: HWND, webview: &WebViewHost) {
    unsafe {
        let _ = ShowWindow(main_hwnd, SW_SHOW);
        let _ = ShowWindow(main_hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(main_hwnd);
    }
    webview.open(main_hwnd);
}

fn trigger_open_in_browser() {
    let Some(paths) = APP.with(|cell| cell.borrow().as_ref().map(|c| c.paths.clone())) else {
        return;
    };
    std::thread::spawn(move || {
        let _ = ensure_service_ready(&paths, Duration::from_secs(8));
        if let Some(tok) = read_auth_token(&paths.token_file) {
            let _ = copy_to_clipboard(&tok);
        }
        shell_open(DASHBOARD_HOME_URL);
    });
}

fn trigger_hot_backup() {
    let task = APP.with(|cell| {
        let guard = cell.borrow();
        let ctx = guard.as_ref()?;
        if ctx.backup_running.swap(true, Ordering::SeqCst) {
            return None;
        }
        Some((
            ctx.host_hwnd.0 as isize,
            ctx.paths.clone(),
            ctx.backup_running.clone(),
        ))
    });
    let Some((host_raw, paths, flag)) = task else {
        return;
    };
    std::thread::spawn(move || {
        let notice = match run_hot_backup(&paths) {
            Ok(dest) => BalloonNotice {
                title: "ai-memory 热备份完成".into(),
                body: format!("已保存到 {}", dest.display()),
                is_error: false,
            },
            Err(err) => BalloonNotice {
                title: "ai-memory 热备份失败".into(),
                body: err,
                is_error: true,
            },
        };
        flag.store(false, Ordering::SeqCst);
        let boxed = Box::into_raw(Box::new(notice));
        unsafe {
            let _ = PostMessageW(
                Some(HWND(host_raw as *mut _)),
                WM_APP_NOTIFY,
                WPARAM(0),
                LPARAM(boxed as isize),
            );
        }
    });
}

fn trigger_service_restart() {
    let task = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|c| (c.host_hwnd.0 as isize, c.paths.clone()))
    });
    let Some((host_raw, paths)) = task else {
        return;
    };
    std::thread::spawn(move || {
        stop_service(&paths);
        let ok = ensure_service_ready(&paths, Duration::from_secs(8));
        post_status_update(host_raw, ok, false, count_pending_spool(&paths.spool_dir));
    });
}

fn trigger_service_stop(exit_after: bool) {
    let task = APP.with(|cell| {
        let guard = cell.borrow();
        let ctx = guard.as_ref()?;
        Some((
            ctx.host_hwnd.0 as isize,
            ctx.paths.clone(),
            ctx.shutdown.clone(),
        ))
    });
    let Some((host_raw, paths, shutdown)) = task else {
        return;
    };
    if exit_after {
        shutdown.store(true, Ordering::SeqCst);
        let hide_target = APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|ctx| (ctx.main_hwnd, ctx.webview.clone()))
        });
        if let Some((main_hwnd, webview)) = hide_target {
            webview.close();
            unsafe {
                let _ = ShowWindow(main_hwnd, SW_HIDE);
            }
        }
        stop_service(&paths);
        unsafe {
            PostQuitMessage(0);
        }
        return;
    }
    std::thread::spawn(move || {
        stop_service(&paths);
        post_status_update(
            host_raw,
            check_health(),
            false,
            count_pending_spool(&paths.spool_dir),
        );
    });
}

fn show_context_menu(hwnd: HWND) {
    let snapshot = APP.with(|cell| {
        cell.borrow().as_ref().map(|c| {
            (
                c.status,
                c.backup_running.load(Ordering::Relaxed),
                autostart_enabled(),
                c.paths.backup_dir.display().to_string(),
            )
        })
    });
    let Some((status, backup_busy, auto_on, backup_dir_label)) = snapshot else {
        return;
    };

    let status_text = if !status.healthy {
        "状态：已停止".to_owned()
    } else if status.draining {
        format!("状态：正在回灌（剩余 {} 条）", status.pending)
    } else if status.pending > 0 {
        format!("状态：运行中（待回灌 {} 条）", status.pending)
    } else {
        "状态：运行中 (127.0.0.1:49374)".to_owned()
    };

    let drain_text = if status.draining {
        "正在回灌积压事件...".to_owned()
    } else if status.pending > 0 {
        format!("立即回灌积压事件（{} 条）", status.pending)
    } else {
        "立即回灌积压事件（无积压）".to_owned()
    };

    let backup_text = if backup_busy {
        "正在执行热备份...".to_owned()
    } else {
        format!("立即热备份（{backup_dir_label}）")
    };

    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let append = |flags, id, text: &str| {
            let w = to_wide(text);
            let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
        };

        append(MF_STRING | MF_GRAYED, 0, &status_text);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        append(MF_STRING, CMD_OPEN_WINDOW, "打开主窗口");
        let _ = SetMenuDefaultItem(menu, CMD_OPEN_WINDOW as u32, 0);
        append(MF_STRING, CMD_OPEN_BROWSER, "在默认浏览器中打开（自动复制密码）");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        let drain_flags = if status.healthy && status.pending > 0 && !status.draining {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        append(drain_flags, CMD_DRAIN_NOW, &drain_text);
        let backup_flags = if backup_busy {
            MF_STRING | MF_GRAYED
        } else {
            MF_STRING
        };
        append(backup_flags, CMD_BACKUP_NOW, &backup_text);
        append(MF_STRING, CMD_OPEN_LOGS, "打开日志目录");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        append(MF_STRING, CMD_RESTART_SERVICE, "启动 / 重启服务");
        let stop_flags = if status.healthy {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        append(stop_flags, CMD_STOP_SERVICE, "停止服务");
        let auto_flags = MF_STRING | if auto_on { MF_CHECKED } else { MF_UNCHECKED };
        append(auto_flags, CMD_TOGGLE_AUTOSTART, "开机自启");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        append(MF_STRING, CMD_EXIT_KEEP_SERVICE, "退出托盘（保活后台服务）");
        append(MF_STRING, CMD_STOP_AND_EXIT, "停止服务并退出");

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        // Win32 KB135788: ensure clicking outside the tray menu dismisses it reliably.
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn add_tray_icon(hwnd: HWND, icon: HICON, healthy: bool, draining: bool, pending: usize) {
    let nid = build_nid(hwnd, icon, healthy, draining, pending, None);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn update_tray_icon(
    hwnd: HWND,
    icon: HICON,
    healthy: bool,
    draining: bool,
    pending: usize,
    notice: Option<&BalloonNotice>,
) {
    let nid = build_nid(hwnd, icon, healthy, draining, pending, notice);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn build_nid(
    hwnd: HWND,
    icon: HICON,
    healthy: bool,
    draining: bool,
    pending: usize,
    notice: Option<&BalloonNotice>,
) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: icon,
        ..Default::default()
    };
    let tip = format_tray_tooltip(healthy, draining, pending);
    write_wide_buf(&mut nid.szTip, &tip);

    if let Some(n) = notice {
        nid.uFlags |= NIF_INFO;
        nid.dwInfoFlags = if n.is_error { NIIF_ERROR } else { NIIF_INFO };
        write_wide_buf(&mut nid.szInfoTitle, &n.title);
        write_wide_buf(&mut nid.szInfo, &n.body);
    }
    nid
}

fn write_wide_buf(buf: &mut [u16], text: &str) {
    buf.fill(0);
    let max = buf.len().saturating_sub(1);
    for (dst, ch) in buf.iter_mut().take(max).zip(text.encode_utf16()) {
        *dst = ch;
    }
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = (lparam.0 as u32) & 0xFFFF;
            if ev == WM_LBUTTONDBLCLK {
                request_open_main_window();
            } else if ev == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_ACTIVATE => {
            request_open_main_window();
            LRESULT(0)
        }
        WM_APP_STATUS_UPDATE => {
            let healthy = (wparam.0 & 1) != 0;
            let draining = (wparam.0 & 2) != 0;
            let pending = lparam.0.max(0) as usize;
            let ui = APP.with(|cell| {
                let mut guard = cell.borrow_mut();
                let ctx = guard.as_mut()?;
                ctx.status = LiveStatus {
                    healthy,
                    draining,
                    pending,
                };
                let icon = ctx.icons.for_dot(tray_dot_for(healthy, draining, pending));
                Some((ctx.host_hwnd, icon))
            });
            if let Some((host_hwnd, icon)) = ui {
                update_tray_icon(host_hwnd, icon, healthy, draining, pending, None);
            }
            LRESULT(0)
        }
        WM_APP_OPEN_READY => {
            let ready = wparam.0 != 0;
            enum OpenReadyAction {
                Show(HWND, WebViewHost),
                NotifyFail(HWND, HICON, usize, BalloonNotice),
                None,
            }
            let action = APP.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(ctx) = guard.as_mut() else {
                    return OpenReadyAction::None;
                };
                ctx.opening_in_progress = false;
                if ready {
                    ctx.status.healthy = true;
                    OpenReadyAction::Show(ctx.main_hwnd, ctx.webview.clone())
                } else {
                    let notice = BalloonNotice {
                        title: "ai-memory 启动超时".into(),
                        body: format!(
                            "未能连上 127.0.0.1:49374，请检查 {}",
                            ctx.paths.log_dir.display()
                        ),
                        is_error: true,
                    };
                    OpenReadyAction::NotifyFail(
                        ctx.host_hwnd,
                        ctx.icons.red,
                        ctx.status.pending,
                        notice,
                    )
                }
            });
            match action {
                OpenReadyAction::Show(main_hwnd, webview) => {
                    show_main_window_now(main_hwnd, &webview);
                }
                OpenReadyAction::NotifyFail(host_hwnd, icon, pending, notice) => {
                    update_tray_icon(host_hwnd, icon, false, false, pending, Some(&notice));
                }
                OpenReadyAction::None => {}
            }
            LRESULT(0)
        }
        WM_APP_NOTIFY => {
            let notice = unsafe { Box::from_raw(lparam.0 as *mut BalloonNotice) };
            let ui = APP.with(|cell| {
                let guard = cell.borrow();
                let ctx = guard.as_ref()?;
                let s = ctx.status;
                let icon = ctx
                    .icons
                    .for_dot(tray_dot_for(s.healthy, s.draining, s.pending));
                Some((ctx.host_hwnd, icon, s))
            });
            if let Some((host_hwnd, icon, s)) = ui {
                update_tray_icon(
                    host_hwnd,
                    icon,
                    s.healthy,
                    s.draining,
                    s.pending,
                    Some(&notice),
                );
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                CMD_OPEN_WINDOW => request_open_main_window(),
                CMD_OPEN_BROWSER => trigger_open_in_browser(),
                CMD_DRAIN_NOW => {
                    APP.with(|cell| {
                        if let Some(ctx) = cell.borrow().as_ref() {
                            ctx.manual_drain_req.store(true, Ordering::Release);
                        }
                    });
                }
                CMD_BACKUP_NOW => trigger_hot_backup(),
                CMD_OPEN_LOGS => {
                    let log_dir = APP.with(|cell| {
                        cell.borrow().as_ref().map(|ctx| ctx.paths.log_dir.clone())
                    });
                    if let Some(dir) = log_dir {
                        let _ = std::fs::create_dir_all(&dir);
                        shell_open(&dir.to_string_lossy());
                    }
                }
                CMD_RESTART_SERVICE => trigger_service_restart(),
                CMD_STOP_SERVICE => trigger_service_stop(false),
                CMD_TOGGLE_AUTOSTART => {
                    let info = APP.with(|cell| {
                        cell.borrow().as_ref().map(|ctx| {
                            let s = ctx.status;
                            let icon = ctx
                                .icons
                                .for_dot(tray_dot_for(s.healthy, s.draining, s.pending));
                            (ctx.host_hwnd, icon, s, ctx.paths.self_exe.clone())
                        })
                    });
                    if let Some((host_hwnd, icon, s, self_exe)) = info {
                        let next = !autostart_enabled();
                        if let Err(err) = set_autostart(next, &self_exe) {
                            let notice = BalloonNotice {
                                title: "开机自启设置失败".into(),
                                body: err,
                                is_error: true,
                            };
                            update_tray_icon(
                                host_hwnd,
                                icon,
                                s.healthy,
                                s.draining,
                                s.pending,
                                Some(&notice),
                            );
                        }
                    }
                }
                CMD_EXIT_KEEP_SERVICE => unsafe {
                    PostQuitMessage(0);
                },
                CMD_STOP_AND_EXIT => trigger_service_stop(true),
                _ => {}
            }
            LRESULT(0)
        }
        _ => {
            let readd = APP.with(|cell| {
                let guard = cell.borrow();
                let ctx = guard.as_ref()?;
                if ctx.taskbar_created_msg != 0 && msg == ctx.taskbar_created_msg {
                    let s = ctx.status;
                    let icon = ctx
                        .icons
                        .for_dot(tray_dot_for(s.healthy, s.draining, s.pending));
                    Some((ctx.host_hwnd, icon, s))
                } else {
                    None
                }
            });
            if let Some((host_hwnd, icon, s)) = readd {
                add_tray_icon(host_hwnd, icon, s.healthy, s.draining, s.pending);
                LRESULT(0)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let webview = APP.with(|cell| cell.borrow().as_ref().map(|ctx| ctx.webview.clone()));
            if let Some(wv) = webview {
                wv.resize(hwnd);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // Destroy WebView2 completely on close (keeping ~5 MB idle tray footprint)
            // and hide the window instead of exiting. Drop APP borrow before Win32/COM calls.
            let webview = APP.with(|cell| cell.borrow().as_ref().map(|ctx| ctx.webview.clone()));
            if let Some(wv) = webview {
                wv.close();
            }
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod wnd_reentrancy_tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageW;

    /// Regression test for the Win32 `RefCell` re-entrancy panic:
    /// `WM_APP_OPEN_READY` calls `ShowWindow(SW_SHOW)` which synchronously dispatches
    /// `WM_SIZE` into `main_wnd_proc` on the exact same thread. Before dropping the
    /// `APP` mutable borrow prior to Win32 calls, this panicked with `BorrowError`.
    #[test]
    fn show_resize_and_close_never_reenter_refcell_borrow() {
        let paths = AppPaths::resolve();
        let icons = StatusIcons::create().expect("create icons");
        let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let test_host_cls = w!("AiMemoryTestHostReentrancy");
        let test_main_cls = w!("AiMemoryTestMainReentrancy");

        unsafe {
            let _ = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(host_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: test_host_cls,
                ..Default::default()
            });
            let _ = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(main_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: test_main_cls,
                ..Default::default()
            });
            let host_hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                test_host_cls,
                w!("test host"),
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("host window");
            let main_hwnd = CreateWindowExW(
                Default::default(),
                test_main_cls,
                w!("test main"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                400,
                300,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("main window");

            APP.with(|cell| {
                *cell.borrow_mut() = Some(AppContext {
                    paths: paths.clone(),
                    host_hwnd,
                    main_hwnd,
                    icons,
                    webview: WebViewHost::new(paths.webview_dir.clone(), paths.token_file.clone()),
                    status: LiveStatus {
                        healthy: true,
                        draining: false,
                        pending: 0,
                    },
                    shutdown: Arc::new(AtomicBool::new(false)),
                    manual_drain_req: Arc::new(AtomicBool::new(false)),
                    backup_running: Arc::new(AtomicBool::new(false)),
                    taskbar_created_msg: 0,
                    opening_in_progress: true,
                });
            });

            // Simulate both re-entrancy paths:
            // 1. WM_APP_OPEN_READY -> ShowWindow -> synchronous WM_SIZE -> WM_CLOSE
            // 2. request_open_main_window (healthy=true) -> ShowWindow -> synchronous WM_SIZE -> WM_CLOSE
            let _ = SendMessageW(host_hwnd, WM_APP_OPEN_READY, Some(WPARAM(1)), Some(LPARAM(0)));
            let _ = SendMessageW(main_hwnd, WM_SIZE, Some(WPARAM(0)), Some(LPARAM(0)));
            let _ = SendMessageW(main_hwnd, WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0)));
            request_open_main_window();
            let _ = SendMessageW(main_hwnd, WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0)));

            APP.with(|cell| {
                if let Some(ctx) = cell.borrow_mut().take() {
                    ctx.webview.close();
                }
            });
            let _ = DestroyWindow(main_hwnd);
            let _ = DestroyWindow(host_hwnd);
        }
    }
}
