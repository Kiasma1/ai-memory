use std::path::Path;

pub const DASHBOARD_ORIGIN: &str = "http://127.0.0.1:49374";
pub const DASHBOARD_HOME_URL: &str = "http://127.0.0.1:49374/web";
pub const HEALTH_ADDR: &str = "127.0.0.1:49374";
pub const AMBER_PENDING_THRESHOLD: usize = 50;
pub const AUTO_DRAIN_COOLDOWN_SECS: u64 = 30;
pub const AUTO_DRAIN_MAX_STALLS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    Normal,
    Minimized,
    SelfTest,
}

pub fn parse_cli_flags<I, S>(args: I) -> LaunchMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut mode = LaunchMode::Normal;
    for arg in args {
        match arg.as_ref() {
            "--self-test" => return LaunchMode::SelfTest,
            "--minimized" | "--tray" => mode = LaunchMode::Minimized,
            _ => {}
        }
    }
    mode
}

/// Strict loopback origin check for WebView2 Basic Authentication and in-app navigation.
///
/// Only `http://127.0.0.1:49374` (optionally followed by `/`, `?`, or `#`) is accepted.
/// Rejects subdomain/suffix lookalikes (`127.0.0.1:49374.evil`, `127.0.0.1:493740`),
/// userinfo (`127.0.0.1:49374@evil`), HTTPS/other schemes, backslashes, and control chars.
pub fn is_local_dashboard_url(url: &str) -> bool {
    if url.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'\\') {
        return false;
    }
    let Some(rest) = strip_ascii_prefix_ignore_case(url, DASHBOARD_ORIGIN) else {
        return false;
    };
    rest.is_empty() || matches!(rest.as_bytes()[0], b'/' | b'?' | b'#')
}

/// Strict scheme allowlist for handing external links to the system default browser.
/// Prevents `file://`, `javascript:`, `ms-msdt:`, or control-character injection.
pub fn is_safe_external_url(url: &str) -> bool {
    if url.is_empty()
        || url.len() > 4096
        || url
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7F || b == b'"' || b == b'<' || b == b'>')
    {
        return false;
    }
    let after_scheme = strip_ascii_prefix_ignore_case(url, "https://")
        .or_else(|| strip_ascii_prefix_ignore_case(url, "http://"));
    let Some(rest) = after_scheme else {
        return false;
    };
    !rest.is_empty() && !rest.starts_with('/') && !rest.starts_with('\\')
}

/// Return the remembered in-app dashboard URL if it is still a valid local `/web` path,
/// otherwise fall back to [`DASHBOARD_HOME_URL`].
pub fn remembered_dashboard_url(last_url: Option<&str>) -> String {
    match last_url {
        Some(url) if is_local_dashboard_url(url) && local_path_is_web(url) => url.to_owned(),
        _ => DASHBOARD_HOME_URL.to_owned(),
    }
}

fn local_path_is_web(url: &str) -> bool {
    let Some(rest) = strip_ascii_prefix_ignore_case(url, DASHBOARD_ORIGIN) else {
        return false;
    };
    rest == "/web"
        || rest.starts_with("/web/")
        || rest.starts_with("/web?")
        || rest.starts_with("/web#")
}

fn strip_ascii_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() < prefix.len() || !s.is_char_boundary(prefix.len()) {
        return None;
    }
    let (head, tail) = s.split_at(prefix.len());
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

/// Validate the first HTTP status line from loopback `GET /healthz`.
pub fn http_health_ok_response(status_line: &str) -> bool {
    let mut parts = status_line.trim().split_ascii_whitespace();
    let Some(proto) = parts.next() else {
        return false;
    };
    if !proto.starts_with("HTTP/1.") {
        return false;
    }
    parts
        .next()
        .and_then(|code| code.parse::<u16>().ok())
        .is_some_and(|code| (200..300).contains(&code))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayDot {
    Green,
    Amber,
    Red,
}

pub fn tray_dot_for(healthy: bool, draining: bool, pending: usize) -> TrayDot {
    if !healthy {
        TrayDot::Red
    } else if draining || pending > AMBER_PENDING_THRESHOLD {
        TrayDot::Amber
    } else {
        TrayDot::Green
    }
}

/// Format tray hover tooltip guaranteed to fit strictly under 64 UTF-16 code units
/// (compatible with all Windows shell versions and `NOTIFYICONDATAW`).
pub fn format_tray_tooltip(healthy: bool, draining: bool, pending: usize) -> String {
    let raw = if !healthy {
        "ai-memory: 已停止（双击打开或右键启动）".to_owned()
    } else if draining {
        format!("ai-memory: 正在回灌（剩余 {pending} 条）")
    } else if pending > 0 {
        format!("ai-memory: 运行中（待回灌 {pending} 条）")
    } else {
        "ai-memory: 运行中 (127.0.0.1:49374)".to_owned()
    };
    truncate_utf16(&raw, 60)
}

pub fn truncate_utf16(text: &str, max_units: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut units = 0usize;
    for ch in text.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        out.push(ch);
        units += len;
    }
    out
}

pub fn backup_filename(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
) -> String {
    format!("ai-memory-{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{second:02}.tar.gz")
}

pub fn autostart_command(exe_path: &Path) -> String {
    let plain = strip_verbatim_prefix(&exe_path.to_string_lossy());
    format!("\"{plain}\" --minimized")
}

pub fn strip_verbatim_prefix(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        path.to_owned()
    }
}

/// Circuit breaker for background auto-drain so poison/unreadable spool files
/// cannot spin CPU forever while healthy backlog still drains automatically.
#[derive(Debug, Default, Clone)]
pub struct DrainBackoff {
    stalled_cycles: u32,
    tripped_at_pending: Option<usize>,
    cooldown_until_secs: u64,
}

impl DrainBackoff {
    pub fn should_auto_drain(
        &mut self,
        healthy: bool,
        draining: bool,
        pending: usize,
        now_secs: u64,
    ) -> bool {
        if pending == 0 {
            self.stalled_cycles = 0;
            self.tripped_at_pending = None;
            return false;
        }
        if !healthy || draining {
            return false;
        }
        // New files arrived after a previous stall -> reopen the circuit breaker.
        if let Some(tripped) = self.tripped_at_pending {
            if pending > tripped {
                self.stalled_cycles = 0;
                self.tripped_at_pending = None;
            } else {
                return false;
            }
        }
        now_secs >= self.cooldown_until_secs
    }

    pub fn record_result(&mut self, before: usize, after: usize, now_secs: u64) {
        if after == 0 {
            self.stalled_cycles = 0;
            self.tripped_at_pending = None;
            self.cooldown_until_secs = now_secs;
            return;
        }
        if after < before {
            self.stalled_cycles = 0;
            self.tripped_at_pending = None;
            self.cooldown_until_secs = now_secs.saturating_add(5);
        } else {
            self.stalled_cycles = self.stalled_cycles.saturating_add(1);
            self.cooldown_until_secs = now_secs.saturating_add(AUTO_DRAIN_COOLDOWN_SECS);
            if self.stalled_cycles >= AUTO_DRAIN_MAX_STALLS {
                self.tripped_at_pending = Some(after);
            }
        }
    }

    pub fn reset_for_manual(&mut self) {
        self.stalled_cycles = 0;
        self.tripped_at_pending = None;
        self.cooldown_until_secs = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_dashboard_url_strict_origin_boundary() {
        for ok in [
            "http://127.0.0.1:49374",
            "http://127.0.0.1:49374/",
            "http://127.0.0.1:49374/web",
            "http://127.0.0.1:49374/web/docs/features?lang=zh-CN#token",
            "HTTP://127.0.0.1:49374/web",
            "http://127.0.0.1:49374?x=1",
            "http://127.0.0.1:49374#top",
        ] {
            assert!(is_local_dashboard_url(ok), "expected local: {ok}");
        }

        for bad in [
            "",
            "https://127.0.0.1:49374/web",
            "http://127.0.0.1:493740/web",
            "http://127.0.0.1:49374.evil.com/web",
            "http://127.0.0.1:49374@evil.com/web",
            "http://localhost:49374/web",
            "http://127.0.0.1:49375/web",
            "http://127.0.0.1:49374\\web",
            "http://127.0.0.1:49374/web\r\nX-Injected: 1",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
        ] {
            assert!(!is_local_dashboard_url(bad), "must reject: {bad}");
        }
    }

    #[test]
    fn safe_external_url_allows_only_clean_http_https() {
        for ok in [
            "https://github.com/Kiasma1/ai-memory",
            "http://example.com/docs?a=1#b",
            "HTTPS://aimemory.sh/",
        ] {
            assert!(is_safe_external_url(ok), "expected safe: {ok}");
        }
        for bad in [
            "",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ms-msdt:/id",
            "cmd://calc",
            "https:///leading-slash",
            "https://example.com/a\"b",
            "https://example.com/a b",
            "https://example.com/\n",
        ] {
            assert!(!is_safe_external_url(bad), "must reject: {bad}");
        }
    }

    #[test]
    fn remembered_url_keeps_only_local_web_paths() {
        assert_eq!(remembered_dashboard_url(None), DASHBOARD_HOME_URL);
        assert_eq!(
            remembered_dashboard_url(Some("http://127.0.0.1:49374/web/docs/features")),
            "http://127.0.0.1:49374/web/docs/features"
        );
        assert_eq!(
            remembered_dashboard_url(Some("http://127.0.0.1:49374/healthz")),
            DASHBOARD_HOME_URL
        );
        assert_eq!(
            remembered_dashboard_url(Some("https://evil.example/web")),
            DASHBOARD_HOME_URL
        );
    }

    #[test]
    fn tray_tooltip_always_under_64_utf16_units() {
        for (healthy, draining, pending) in [
            (false, false, 0),
            (true, false, 0),
            (true, false, 42),
            (true, false, usize::MAX),
            (true, true, 999_999),
        ] {
            let tip = format_tray_tooltip(healthy, draining, pending);
            assert!(!tip.is_empty());
            assert!(
                tip.encode_utf16().count() < 64,
                "tooltip too long: {tip}"
            );
        }
    }

    #[test]
    fn drain_backoff_trips_on_stall_and_reopens_on_new_backlog_or_manual() {
        let mut b = DrainBackoff::default();
        assert!(!b.should_auto_drain(false, false, 10, 0));
        assert!(!b.should_auto_drain(true, true, 10, 0));
        assert!(!b.should_auto_drain(true, false, 0, 0));

        // Healthy with backlog -> triggers immediately.
        assert!(b.should_auto_drain(true, false, 10, 100));
        // Partial progress -> resets stalls, brief 5s cooldown.
        b.record_result(10, 4, 100);
        assert!(!b.should_auto_drain(true, false, 4, 103));
        assert!(b.should_auto_drain(true, false, 4, 105));

        // Two zero-progress runs -> trips circuit breaker at pending = 4.
        b.record_result(4, 4, 105);
        assert!(!b.should_auto_drain(true, false, 4, 120));
        assert!(b.should_auto_drain(true, false, 4, 135));
        b.record_result(4, 4, 135);
        assert!(!b.should_auto_drain(true, false, 4, 500));

        // New backlog arrives (pending 4 -> 6) -> automatically reopens.
        assert!(b.should_auto_drain(true, false, 6, 500));

        // Trip again, then manual reset reopens immediately.
        b.record_result(6, 6, 500);
        b.record_result(6, 6, 535);
        assert!(!b.should_auto_drain(true, false, 6, 900));
        b.reset_for_manual();
        assert!(b.should_auto_drain(true, false, 6, 900));
    }

    #[test]
    fn health_status_line_and_helpers() {
        assert!(http_health_ok_response("HTTP/1.1 200 OK\r\n"));
        assert!(http_health_ok_response("HTTP/1.0 204 No Content"));
        assert!(!http_health_ok_response("HTTP/1.1 503 Service Unavailable"));
        assert!(!http_health_ok_response("NOT_HTTP"));
        assert_eq!(
            backup_filename(2026, 12, 14, 9, 5, 3),
            "ai-memory-2026-12-14-090503.tar.gz"
        );
        assert_eq!(
            autostart_command(Path::new(r"\\?\C:\Users\u\ai-memory-windows.exe")),
            r#""C:\Users\u\ai-memory-windows.exe" --minimized"#
        );
        assert_eq!(parse_cli_flags(["app.exe"]), LaunchMode::Normal);
        assert_eq!(parse_cli_flags(["app.exe", "--minimized"]), LaunchMode::Minimized);
        assert_eq!(
            parse_cli_flags(["app.exe", "--minimized", "--self-test"]),
            LaunchMode::SelfTest
        );
        assert_eq!(tray_dot_for(false, false, 0), TrayDot::Red);
        assert_eq!(tray_dot_for(true, false, 0), TrayDot::Green);
        assert_eq!(tray_dot_for(true, false, 50), TrayDot::Green);
        assert_eq!(tray_dot_for(true, false, 51), TrayDot::Amber);
        assert_eq!(tray_dot_for(true, true, 0), TrayDot::Amber);
    }
}
