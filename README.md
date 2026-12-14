<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.png">
    <img alt="ai-memory" src="docs/logo-light.png" width="480">
  </picture>
</p>

<p align="center">
  <strong>面向 AI 编程代理的跨会话长期记忆服务端（简体中文增强 &amp; Antigravity 深度优化版）</strong>
</p>

<p align="center">
  <a href="https://github.com/akitaonrails/ai-memory"><img alt="Upstream" src="https://img.shields.io/badge/upstream-akitaonrails%2Fai--memory%20v3.7.5-blue"></a>
  <a href="rust-toolchain.toml"><img alt="Rust" src="https://img.shields.io/badge/rust-1.95+-orange"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-green"></a>
</p>

> 本仓库 Fork 自 [`akitaonrails/ai-memory`](https://github.com/akitaonrails/ai-memory)（当前基线 `v3.7.5`），在保留上游全部能力与安全边界的基础上，补充了**原生简体中文 Web 控制台**以及面向 **Antigravity** 的**无黑洞跨会话交棒**与**子会话/Swarm 隔离**修复。

---

## 本 Fork 的核心增强

### 1. 原生简体中文 Web 控制台（`zh-CN`）
- 基于上游内置 Fluent（`.ftl`）国际化框架新增完整简体中文资源（`crates/ai-memory-core/locales/zh-CN/common.ftl` 与 `web.ftl`），覆盖项目总览、收件箱、工作流、全局检索、知识图谱、学习回顾、服务健康页与管理后台。
- 支持页面顶部下拉菜单一键切换 **简体中文 / English / Português (BR)**，并支持浏览器 `Accept-Language: zh-CN` 自动识别，无需第三方翻译脚本。

### 2. Antigravity 10 分钟交棒静音黑洞修复（原生 Rust）
- **背景问题**：Antigravity 没有原生 `SessionEnd` 事件，依赖每轮结束的 `Stop` 写入 `turn_checkpoint` 接力棒。上游为防止并行会话互抢上下文，在 `GET /handoff` 中设置了 10 分钟静音期（`LIVE_BATON_QUIET_PERIOD`）；而 `render_continuity_notice` 又会跳过已写入 checkpoint 的会话，导致用户**关掉旧对话后立刻开新对话**时出现长达 10 分钟的“零提示黑洞”。
- **本 Fork 修复**：
  - 完整保留 10 分钟 `busy_since` 自动认领保护，并行会话绝不互抢或误消费对方接力棒。
  - 当项目内存在更新的活跃 checkpoint 接力棒（且不属于当前接收会话）时，`GET /handoff` 立即返回一条**非消费、仅元数据**的 `📬` 提示（仅包含 `handoff_id`、来源 agent、更新耗时以及服务端 `workspace`/`project` 名称，遵循与上游一致的防 Prompt 注入安全边界，绝不提前泄露未信任摘要正文）。
  - 新对话中用户表示“继续”时，代理可立即携带精确 `handoff_id` 调用 `memory_handoff_accept` 实现零等待接续，同时不影响同项目其他并行会话的接力棒；若为无关新任务则直接忽略。

### 3. Antigravity 子会话与 Swarm 节点隔离
- 基于 Antigravity 实际 hook 载荷语义新增 `antigravity_is_subagent`：当 `rootConversationId` 非空且不等于 `conversationId` 时识别为子会话或 Swarm Worker；顶层对话（缺省或二者相等）不受影响。
- **客户端防误领**：子会话触发 `SessionStart` 时直接跳过 `GET /handoff` 并返回 `{}`，不会误领或接收父工作区的交棒上下文。
- **服务端防污染**：子会话接入 `body_is_subagent` 与 `child_session` 判定，其 `Stop`/`SessionEnd` 不会生成 checkpoint 页面或覆写主对话接力棒。

---

## 分支结构与上游同步

本 Fork 将上游可提交改动拆分为独立干净分支，仅在 `main` 整合发布并维护本中文 `README.md`：

| 分支 | 定位 | 说明 |
| :--- | :--- | :--- |
| `main` | 个人完整发布分支 | 基于上游 `v3.7.5`，合并了以下 2 个功能分支与本 Fork README |
| `feat/web-zh-cn` | 独立 PR 分支 | 纯净的简体中文 Web UI 本地化（无 Fork 文档污染，可直接向上游提 PR） |
| `fix/antigravity-handoff-blackout` | 独立 PR 分支 | 纯净的 Antigravity 静音窗口提示 + 子会话隔离原生修复及完整单测 |

---

## 核心架构速览

`ai-memory` 是一个单二进制 Rust 服务，支持 Claude Code、Antigravity、Codex、Cursor、Gemini CLI、OpenCode、Grok、Kimi、Kiro、Cline 等 20+ 编程代理共享同一份持久化记忆：

```text
capture ──▶ consolidate ──▶ recall ──▶ handoff
 hooks        会话摘要        混合检索     跨工具/跨会话
 静默采集      写入 Wiki       + 开场简报   精确接力
```

- **Markdown + Git 为唯一真源**：所有沉淀页面均为标准 `.md` 文件，可直接用 Obsidian 打开或 `grep` 检索；SQLite / FTS5 / 本地向量（如 `all-MiniLM-L6-v2`）均为可随时重建的派生索引。
- **默认零 LLM 调用即可完整运行**：采集、脱敏、规则摘要、全文与本地向量检索、跨会话交棒均无需配置外部大模型 API Key；LLM 摘要与睡眠整理为可选增强项。
- **典型数据目录布局**：

```text
<data_dir>/
├── wiki/    # Git 版本化的 Markdown 知识库（唯一真源）
├── raw/     # 脱敏后的托管工作流片段
├── db/      # SQLite 索引（FTS5、实体图谱、向量嵌入）
├── models/  # 本地嵌入模型与重排模型缓存
└── logs/    # 滚动运行日志
```

---

## Windows 源码构建与部署指南

> 完整跨平台安装方式（Linux / macOS / WSL2 / Docker / Homebrew / AUR / Scoop）请参阅上游文档 [`docs/install.md`](docs/install.md) 与 [`docs/windows.md`](docs/windows.md)。

### 1. 环境准备
- Rust `stable` 工具链（1.95+，Windows MSVC）与 Git。

### 2. 低内存占用的 Release 编译（推荐）
默认高并发 + LTO 编译在 Windows 笔记本上容易触发内存或系统盘空间不足，建议使用以下参数将构建缓存放到独立磁盘分区：

```powershell
git clone https://github.com/Kiasma1/ai-memory.git
cd ai-memory

$env:CARGO_TARGET_DIR = "D:\temp\ai-memory-target"
$env:CARGO_PROFILE_RELEASE_LTO = "off"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"

cargo +stable build --release --locked -j 2 -p ai-memory-cli --bin ai-memory
```

编译产物位于 `D:\temp\ai-memory-target\release\ai-memory.exe`。

### 3. 覆盖安装与初始化
```powershell
# 首次安装：初始化数据目录、自签本地令牌与后台服务
ai-memory setup

# 已有安装升级：先停止旧的 service-host / serve，再替换二进制
Copy-Item "D:\temp\ai-memory-target\release\ai-memory.exe" "$env:LOCALAPPDATA\Programs\ai-memory\ai-memory.exe" -Force
```

### 4. 代理环境与 Antigravity 推荐配置
- **本地回环免代理**：若系统启用了全局 HTTP 代理，请确保为 `ai-memory` 进程注入 `NO_PROXY=localhost,127.0.0.1,::1`，避免本地 `127.0.0.1:49374` Hook 与 MCP 通信被代理拦截。
- **并行会话友好交棒**：在 `%LOCALAPPDATA%\ai-memory\config.toml` 中可配置非自动消费模式，由新会话按需显式认领接力棒：

```toml
[handoff]
claim_on_session_start = false
```

- **可选：运行本地测试验证改动**：

```powershell
$env:NO_PROXY = "localhost,127.0.0.1,::1"
cargo +stable test --release --locked -j 2 -p ai-memory-core i18n
cargo +stable test --release --locked -j 2 -p ai-memory-web localization
cargo +stable test --release --locked -j 2 -p ai-memory-hooks --lib -- antigravity recent_checkpoint offer_mode body_is_subagent
cargo +stable test --release --locked -j 2 -p ai-memory-cli --lib -- antigravity
```

---

## 常用文档索引

| 文档 | 说明 |
| :--- | :--- |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | 系统数据流、Crate 分层、安全不变量与 `config.toml` 完整配置参考 |
| [`docs/cookbook.md`](docs/cookbook.md) | 场景速查表：检索记忆、固化项目规则、导入历史资料、跨项目协作 |
| [`docs/usage.md`](docs/usage.md) | 日常使用：交棒协议、MCP 工具、Web 控制台与规则优先级 |
| [`docs/windows.md`](docs/windows.md) | Windows 原生 / WSL2 / Docker 部署指南与已知注意事项 |
| [`docs/security.md`](docs/security.md) & [`DATA_HANDLING.md`](DATA_HANDLING.md) | 隐私脱敏边界、多用户鉴权与数据流说明 |
| [`docs/llm-providers.md`](docs/llm-providers.md) & [`docs/support-matrix.md`](docs/support-matrix.md) | 可选 LLM / 本地嵌入模型配置与 20+ 代理支持矩阵 |

内置 Web 控制台（默认 `http://127.0.0.1:49374/web`）也自带 `/web/docs` 在线文档与更新日志。

---

## 许可证与致谢

- **许可证**：[MIT License](LICENSE)（Copyright (c) 2026 Fabio Akita）。
- **致谢**：本项目源自 [`akitaonrails/ai-memory`](https://github.com/akitaonrails/ai-memory)，所有核心架构、协议设计与测试基座均归功于上游作者及社区贡献者。
