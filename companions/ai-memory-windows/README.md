# ai-memory Windows 桌面端（`ai-memory-windows.exe`）

轻量级原生 Win32 + WebView2 桌面控制台与系统托盘伴侣程序，独立 Cargo 工作区，不依赖 Node.js 或 .NET SDK，与同目录 `ai-memory.exe` 协作运行。

## 核心能力

- **零黑窗原生 GUI 子系统**：内置官方应用图标，单实例互斥，重复双击直接唤醒现有窗口。
- **懒加载 WebView2 + 关窗即释放**：开机 `--minimized` 静默进托盘（零 WebView2，约 5 MB 内存）；点击关闭（`X`）记住当前 `/web/...` 路径并销毁 WebView2 缩回托盘。
- **本机限定免密认证**：仅当 URL 严格匹配 `http://127.0.0.1:49374` 时，在内存中读取 `%LOCALAPPDATA%\ai-memory\auth-tokens\default` 响应 `BasicAuthenticationRequested`（不写 Cookie、不污染剪贴板）；非本机外链按 `http(s)://` 白名单交给默认浏览器打开。
- **完整托盘运维**：三色状态灯（🟢/🟡/🔴）、后台自动回灌积压 spool（连续两次无进展自动熔断）、一键热备份到 `D:\ai-memory-backups\`、配合 `service-host.stop` 优雅停服、托盘内勾选开机自启、双退出入口（保活后台 / 停止服务并退出）。

## 构建与自检

```powershell
cargo +stable test --manifest-path companions/ai-memory-windows/Cargo.toml
cargo +stable build --release --manifest-path companions/ai-memory-windows/Cargo.toml
.\target\release\ai-memory-windows.exe --self-test
```
