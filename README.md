<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.png">
    <img alt="ai-memory" src="docs/logo-light.png" width="480">
  </picture>
</p>

<p align="center">
  <strong>面向 AI 编程代理的跨会话长期记忆服务端（简体中文增强 &amp; Antigravity 深度优化 &amp; Windows 原生桌面端）</strong>
</p>

<p align="center">
  <a href="https://github.com/akitaonrails/ai-memory"><img alt="Upstream" src="https://img.shields.io/badge/upstream-akitaonrails%2Fai--memory%20v3.7.5-blue"></a>
  <a href="rust-toolchain.toml"><img alt="Rust" src="https://img.shields.io/badge/rust-1.95+-orange"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-green"></a>
</p>

> 本仓库 Fork 自 [`akitaonrails/ai-memory`](https://github.com/akitaonrails/ai-memory)（当前基线 `v3.7.5`），在保留上游全部能力与安全边界的基础上，补充了**原生简体中文 Web 控制台与核心文档**、面向 **Antigravity** 的**无黑洞跨会话交棒**与**子会话/Swarm 隔离**，以及轻量级 **Windows 原生 Win32 + WebView2 桌面控制台与托盘伴侣程序**。

---

## 本 Fork 的核心增强

### 1. 原生简体中文 Web 控制台与内置文档（`zh-CN`）
- 基于上游内置 Fluent（`.ftl`）国际化框架新增完整简体中文资源（`crates/ai-memory-core/locales/zh-CN/common.ftl` 与 `web.ftl`），覆盖项目总览、收件箱、工作流、全局检索、知识图谱、学习回顾、服务健康页与管理后台。
- 全量汉化 4 篇核心内置文档（`docs/zh-CN/{features,usage,cookbook,agent-messaging}.md`），并经属性测试穷举校验：与英文标题层级 1:1 对齐、真实 Markdown HTML 渲染锚点 0 断链、相对路径不泄漏译文目录。
- 支持顶部下拉菜单一键切换 **简体中文 / English / Português (BR)**，并支持 `Accept-Language: zh-CN` 自动识别。

### 2. Antigravity 10 分钟交棒静音黑洞修复（原生 Rust）
- **背景问题**：Antigravity 无原生 `SessionEnd` 事件，依赖每轮 `Stop` 写入 `turn_checkpoint`。上游为防止并行会话互抢上下文设置了 10 分钟静音期（`LIVE_BATON_QUIET_PERIOD`），导致关闭旧对话后立刻开新对话时出现 10 分钟“零提示黑洞”。
- **本 Fork 修复**：
  - 完整保留 10 分钟 `busy_since` 自动认领保护，并行会话绝不互抢或误消费对方接力棒。
  - 通过单趟 SQLite 查询 `startup_handoff_candidates` 在同一扫描中返回 `(deliverable, latest_open)`；当项目内存在优先度更高的活跃 checkpoint（含同微秒更精确 `cwd` 场景，且不属于当前接收会话，亦未被同源会话的新未覆盖工作取代）时，`GET /handoff` 立即返回一条**非消费、仅元数据**的 `📬` 提示（绝不泄露未信任摘要正文）。
  - 统一对 `query.session_id` 做 `trim + SessionId::from_native` 规范化，保证自会话豁免与连续性提示完全一致。

### 3. Antigravity 子会话与 Swarm 节点隔离
- 新增 `antigravity_is_subagent`：当 `rootConversationId` 与 `conversationId` 均非空且 `SessionId::from_native` 规范化结果不同时判定为子会话或 Swarm Worker；顶层对话（缺省、相等或仅 UUID 大小写不同）不受影响。
- **客户端防误领**：子会话触发 `SessionStart` 或首轮 `PreInvocation` 时直接跳过 `GET /handoff` 返回 `{}`；`Stop` 跳过助手回复抽取，合成的 `user-prompt` 保留 `rootConversationId`。
- **服务端防污染**：接入 `body_is_subagent` 与 `child_session` 判定，子会话不会生成或覆写主对话接力棒。

### 4. Windows 原生桌面控制台与系统托盘（`companions/ai-memory-windows`）
- **纯 Rust Win32 GUI（~508 KB，零黑窗）**：与同目录 `ai-memory.exe` 双文件协作，不依赖 Node.js / Electron / .NET，完全替代 `.ps1`/`.vbs`/`.cmd` 脚本。
- **懒加载 WebView2 + 关窗释放**：开机 `--minimized` 静默进托盘仅占约 **5 MB** 内存；点击窗口关闭（`X`）记住当前 `/web/...` 路径并销毁 WebView2 缩回托盘；重复双击快捷方式单实例唤醒主窗口。
- **本机限定免密认证**：仅对严格匹配 `http://127.0.0.1:49374` 的请求在内存中响应 `BasicAuthenticationRequested`（直读 `auth-tokens\default`，不写 Cookie、不污染剪贴板）；一切外部链接按 `http(s)://` 白名单交给默认浏览器打开。
- **托盘运维闭环**：三色状态灯（🟢 正常 / 🟡 积压或回灌中 / 🔴 已停止）、后台自动回灌积压 spool（连续两次无进展自动熔断）、手动回灌、一键热备份到 `D:\ai-memory-backups\`、`service-host.stop` 优雅停服、托盘勾选开机自启，以及「退出托盘（保活后台）」与「停止服务并退出」双入口。

---

## 分支结构与上游同步

本 Fork 将每条能力拆为独立干净分支，仅在 `main` 整合发布并维护 Fork 文档与 Windows 发布工作流：

| 分支 | 定位 | 说明 |
| :--- | :--- | :--- |
| `main` | 个人完整发布分支 | 基于上游 `v3.7.5`，整合以下 3 个功能分支、本 README 与 Windows Release 工作流 |
| `feat/web-zh-cn` | 独立 PR 分支 | 简体中文 Web UI、4 篇核心中文文档与本地化/锚点属性测试 |
| `fix/antigravity-handoff-blackout` | 独立 PR 分支 | Antigravity 静音窗口非消费通知、子会话隔离、反例修复与 384+ 随机 SQLite 属性测试 |
| `feat/windows-desktop-app` | 独立功能分支 | `companions/ai-memory-windows/` 纯 Rust Win32 + WebView2 原生桌面壳（含重入回归测试） |

---

## 核心架构速览

`ai-memory` 是一个单二进制 Rust 服务，支持 Claude Code、Antigravity、Codex、Cursor、Gemini CLI、OpenCode、Grok、Kimi、Kiro、Cline 等 20+ 编程代理共享同一份持久化记忆：

```text
capture ──▶ consolidate ──▶ recall ──▶ handoff
 hooks        会话摘要        混合检索     跨工具/跨会话
 静默采集      写入 Wiki       + 开场简报   精确接力
```

- **Markdown + Git 为唯一真源**：所有沉淀页面均为标准 `.md` 文件，可直接用 Obsidian 打开或 `grep` 检索；SQLite / FTS5 / 本地多语言向量（如 `intfloat/multilingual-e5-small` + `hs-rerank-1`）均为可随时重建的派生索引。
- **默认零 LLM 调用即可完整运行**：采集、脱敏、规则摘要、全文与本地向量检索、跨会话交棒均无需配置外部大模型 API Key；LLM 摘要与睡眠整理为可选增强项。

---

## Windows 获取、构建与部署指南

> 完整跨平台安装方式（Linux / macOS / WSL2 / Docker / Homebrew / AUR / Scoop）请参阅上游文档 [`docs/install.md`](docs/install.md) 与 [`docs/windows.md`](docs/windows.md)。

### 方式 A：通过 GitHub Actions 自动打包 Release（换机即用）
本仓库内置 [`.github/workflows/windows-fork-release.yml`](.github/workflows/windows-fork-release.yml)，支持两种触发方式（与上游 `v*.*.*` 发布流零冲突）：
- **推送标签自动发版**：`git tag win-v3.7.5-1 && git push origin win-v3.7.5-1`，自动在 GitHub Releases 产出 `ai-memory-windows-x86_64-win-v3.7.5-1.zip`（含 `ai-memory.exe` + `ai-memory-windows.exe`）与 `SHA256SUMS.txt`。
- **网页端手动触发**：在仓库 **Actions → `windows-fork-release` → Run workflow** 点击运行；留空 `release_tag` 仅产出构建产物，填入标签名同步发布 Release。

### 方式 B：本地源码构建（低内存占用推荐参数）

```powershell
git clone https://github.com/Kiasma1/ai-memory.git
cd ai-memory

$env:CARGO_TARGET_DIR = "D:\temp\ai-memory-target"
$env:CARGO_PROFILE_RELEASE_LTO = "off"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"

# 1. 编译核心服务端 CLI
cargo +stable build --release --locked -j 2 -p ai-memory-cli --bin ai-memory

# 2. 编译 ~508 KB 原生桌面端与托盘
cargo +stable build --release --locked --manifest-path companions/ai-memory-windows/Cargo.toml
```

### 部署与初始化

```powershell
$progDir = "$env:LOCALAPPDATA\Programs\ai-memory"
New-Item -ItemType Directory -Force -Path $progDir | Out-Null

# 已有安装升级前先停旧服务（或右键托盘点「停止服务并退出」）
Copy-Item "D:\temp\ai-memory-target\release\ai-memory.exe" "$progDir\ai-memory.exe" -Force
Copy-Item "D:\temp\ai-memory-target\release\ai-memory-windows.exe" "$progDir\ai-memory-windows.exe" -Force

# 首次安装初始化数据目录与各 Agent Hook
& "$progDir\ai-memory.exe" setup

# 验证原生桌面端自检（不弹窗）
& "$progDir\ai-memory-windows.exe" --self-test
```

部署完成后直接双击 `ai-memory-windows.exe`（可发送到桌面快捷方式），右键托盘勾选「开机自启」即可常驻。

### 推荐运行配置（代理环境 + 零 LLM 本地检索 + 并行友好交棒）
- **本地回环免代理**：若开启全局代理，请为系统或客户端注入 `NO_PROXY=localhost,127.0.0.1,::1`（桌面壳已自动注入）。
- **推荐 `%LOCALAPPDATA%\ai-memory\config.toml` 关键项**：

```toml
embedding_provider = "local"
embedding_model = "intfloat/multilingual-e5-small"
reranker = "local"

[handoff]
claim_on_session_start = false

[decay]
compact_cold_episodic = true
dedup_cold_clusters = true
```

### 运行全部属性测试与回归测试

```powershell
$env:NO_PROXY = "localhost,127.0.0.1,::1"
cargo +stable test --locked -j 2 -p ai-memory-core -- i18n::
cargo +stable test --locked -j 2 -p ai-memory-web -- documentation::tests
cargo +stable test --locked -j 2 -p ai-memory-store -- prop_startup_handoff_candidates
cargo +stable test --locked -j 2 -p ai-memory-hooks -- prop_antigravity_is_subagent prop_body_is_subagent_antigravity prop_handoff_notices_never_leak prop_recent_checkpoint_arbitration
cargo +stable test --locked -j 2 -p ai-memory-cli -- prop_antigravity_subagent_isolation
cargo +stable test --locked --manifest-path companions/ai-memory-windows/Cargo.toml
```

---

## 常用文档索引

| 文档 | 说明 |
| :--- | :--- |
| [`docs/zh-CN/features.md`](docs/zh-CN/features.md) | 功能总览、前置条件、启用与核验（简体中文） |
| [`docs/zh-CN/usage.md`](docs/zh-CN/usage.md) | 日常使用：交棒协议、MCP 工具、Web 控制台与规则优先级（简体中文） |
| [`docs/zh-CN/cookbook.md`](docs/zh-CN/cookbook.md) | 场景速查表：导入已有知识库、多 Agent 协作与运维排障（简体中文） |
| [`docs/zh-CN/agent-messaging.md`](docs/zh-CN/agent-messaging.md) | 跨项目 Agent 消息收件箱与安全边界（简体中文） |
| [`companions/ai-memory-windows/README.md`](companions/ai-memory-windows/README.md) | Windows 原生 WebView2 桌面控制台与托盘说明 |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | 系统数据流、Crate 分层、安全不变量与 `config.toml` 完整参考 |

内置 Web 控制台（`http://127.0.0.1:49374/web`）也直接集成 `/web/docs` 在线中文文档与更新日志。

---

## 许可证与致谢

- **许可证**：[MIT License](LICENSE)（Copyright (c) 2026 Fabio Akita）。
- **致谢**：本项目源自 [`akitaonrails/ai-memory`](https://github.com/akitaonrails/ai-memory)，所有核心架构、协议设计与测试基座均归功于上游作者及社区贡献者。
