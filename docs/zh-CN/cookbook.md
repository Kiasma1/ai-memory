# ai-memory 实战手册

这是一份面向任务的速查手册：“我想做 X” → 具体做法。完整参考请参阅 [`ARCHITECTURE.md`](ARCHITECTURE.md)；安装方式请参阅 [`install.md`](install.md)（包括 [macOS 菜单栏应用](install.md#macos-menu-bar-app)）；工具路由表请参阅 [`usage.md`](usage.md)。

## 一段话了解 ai-memory

ai-memory 为你的 AI 编程 Agent 提供长期的跨会话记忆。它以单个服务器的形式运行；你的 Agent 通过 MCP（如 `memory_query`、`memory_write_page` 等工具）以及自动捕获你操作过程的生命周期 Hook 与之通信。记忆以 **Git 中的 Markdown Wiki** 形式存储（作为唯一真源，支持手动编辑），并辅以派生的 SQLite 索引用于检索。所有内容均**按项目隔离**，作用域为 `(workspace, project)`，优先根据标记文件或主目录路由规则解析，默认则依据规范化后的仓库路径解析（依次取 `upstream`、`origin`；仅在没有有效 remote 时回退为文件夹名）。它完全无需 LLM 即可运行（支持捕获 + 全文搜索 + 基于规则的摘要）；配置模型提供商后，即可启用整合（consolidation）与自动改进（auto-improvement）。

## 实践：将 ai-memory 用作工具的记忆后端

直接调用现有的 MCP 工具即可保存页面、检索知识，并在多次执行之间传递交棒（handoff）。原生 Hook 为可选项。[程序化记忆指南](programmatic-memory.md)包含完整的 HTTP 请求示例、作用域规则与机器鉴权说明。如果你的工具本身也托管了一个 harness，请遵循[外部生命周期契约](external-lifecycle.md)。

## 日常任务（通过 Agent 经由 MCP 完成）

大多数时候你只需要直接和 Agent 对话，它会自动调用合适的工具。常见场景如下：

| 你想做什么 | 对你的 Agent 说 | 它会调用的工具 |
|---|---|---|
| 回顾此前的工作 | “我们之前讨论过 X 吗？” / “关于 Y 我们当时怎么决定的？” | `memory_query` |
| 隔了一段时间后接续进度 | “我们上次做到哪儿了？” / “帮我同步一下进展” | 交棒块（handoff block） / `memory_explore` |
| 记住一条长期有效的事实 | “记住，这个项目始终使用 pnpm” | `memory_write_page` |
| 记住一条带截止日期的信息 | “记住这件事，直到这次迁移上线为止” | `memory_write_page` + `expires_at` |
| 适用于*所有*项目的通用规则 | “始终遵守：禁止 force-push” | `memory_write_page`（带 `scope: "global"`） |
| 完整阅读某篇已保存的页面 | “读取 `_rules/deploy` 页面” | `memory_read_page` |
| 为下次会话保存上下文 | “先收个尾——把上下文存下来留给下次” | `memory_handoff_begin` |
| 查看项目记忆统计 | “我们现在存了多少记忆？” | `memory_status` / `memory_briefing` |

你很少需要手动编写页面：生命周期 Hook 会自动捕获提示词与工具调用，并且在配置了 LLM 的情况下，整合流程会自动将其整理编译为 Wiki 页面。

## 实践：保存项目必须遵守的规则

> “记住：动支付相关代码前，先阅读 PCI 合规说明。”

你的 Agent 会调用 `memory_write_page`，将其落盘为一篇持久化 Wiki 页面（属于规则类内容时会自动路由到 `_rules/` 目录下）。下次会话中，`memory_query` 会将其召回；如果项目的 `.ai-memory.toml` 启用了启动简报（on-start brief），这些规则还会自动注入到 Agent 上下文的开头：先放入每条规则的摘要，在预算允许的范围内展示完整正文，其余部分再通过 `memory_read_page` 按需读取。将规则置顶（pin）后，它会在其他规则之前以全文形式展示。如果想让某条规则适用于你的**所有**项目，可以明确要求将其存为通用偏好。它会写入你的跨项目画像（见下一节实践），或者通过 `scope: "global"` 写入共享的 `_global` 作用域。在多用户服务器上，写入全局规则需要 root 身份或对 `_global` 拥有 `write` 权限。在其他项目的页面中，可以用 `[[_global:path]]` 链接到这条全局页面，该语法始终指向默认工作区中的保留项目 `_global`。链接同工作区的其他项目使用 `[[project:path]]`；跨工作区链接使用 `[[workspace/project:path]]`。不带前缀的 `[[name]]` 则仅指向当前项目内部。

## 实践：防止 Agent 重复你已经否决的做法

> “不要在这个集成测试里 mock 数据库。上个月就是 mock 掩盖了一个有问题的数据库迁移；请使用共享的测试 Postgres。”

只要配置了 LLM 提供商，你无需专门叮嘱它“记住这条”。会话结束后，自动改进审核器（auto-improvement reviewer）会识别带有原因说明的纠错反馈，无论你使用哪种语言书写。它会提议新建一篇 `_rules/` 页面，或者为同一主题的已有页面打补丁，写明应避免什么、原因是什么、替代方案是什么，并引用你的原话作为依据。该提议会走你的 `[auto_improve]` 审批策略。单纯的一句“不行”或一次性重命名不会转化为规则。详细机制与限制见 [`auto-improvement-loop.md`](auto-improvement-loop.md#user-corrections)。如果规则到位后 Agent 仍反复犯同一个错，请将这条规则固化为 Hook 或自动化测试。

## 实践：在页面关联的代码变更时获得提醒

> “记住这个部署坑点，它和 `bin/deploy.sh` 有关。”

你的 Agent 可以在调用 `memory_write_page` 时传入 `source_files`：即该页面所描述的仓库文件列表，每项附带核对时的 commit（如 `[{"path": "bin/deploy.sh", "commit": "3f2a9c1"}]`，最多 16 个）。在提交 PR 之前或完成重构之后，可在本地 Git 检出目录中运行以下命令。服务器需要通过 `serve --enable-api` 或 `serve --enable-web` 暴露[源文件 API](programmatic-memory.md#read-source-file-links)。服务器可以部署在远端，因为 CLI 是在本地检查 Git 历史的。

```bash
ai-memory check-diff --base origin/main...HEAD
ai-memory lint
```

`check-diff` 会列出所有关联到当前分支自 `origin/main` 分叉以来变更过的文件的页面，其中位于 `_rules/`、`decisions/` 和 `gotchas/` 的匹配项排在最前。当关联文件已被删除或自记录的 commit 以来发生变更时，`lint` 会报告 `code_stale`。

如需在本地检出目录中手动核对，将页面记录的 commit 和源文件路径代入以下命令即可：

```bash
git --literal-pathspecs diff --quiet 3f2a9c1 -- bin/deploy.sh
```

一旦关联文件发生变化，请更新该页面（及对应的 commit），或者调用 `memory_feedback` 记录 `signal: "stale"` 并附上原因（如 `source-changed: bin/deploy.sh since 3f2a9c1`）。被标记的页面在检索排序中会降权，并在 `memory_lint` 中列于 `feedback_flagged`（或 `code_stale`）下；用新 commit 重新写入页面后，这两项标记都会清除。

## 实践：不再在每个新项目里重复说明个人习惯

> “在我所有项目里都统一：使用 pnpm，集成测试放在 tests/suite。”

你的 Agent 会把每条偏好写入跨项目画像（调用 `memory_write_page` 并传入 `scope: "profile"`）。此后，无论你在哪个 harness 中打开哪个项目，会话启动时都会附带一小段“你的常用偏好”（your usual choices）；只要仓库规则文件和你当下没有另行规定，Agent 就会默认按这些习惯执行。对于全新仓库，会话启动时会载入完整基线，并提示可通过 `ai-memory profile apply` 将其写入该仓库的规则文件。

- 无需刻意叮嘱：你在提示词中表达的习惯（“始终……”、“优先用 X 而不是 Y”、“从现在起……”）只要以通用规则的形式提出，或在达到 `[profile] min_projects`（默认 `2`）个项目以及 `[profile] min_sessions`（默认 `2`）个独立会话（或精选来源）中重复出现，就会自动沉淀。运行 `ai-memory profile review` 可以查看已学到的条目、提取自你的哪些原话，以及还有哪些候选条目正在等待更多会话或项目确认。
- 查看当前画像内容：`ai-memory profile list`；移除某一条：`ai-memory profile forget tools/pnpm.md`（在你再次提及之前不会重新收录）。如需在跨项目采集时永久屏蔽某个主题，可在 `config.toml` 中配置 `[profile] do_not_record = [...]`，或在对应作用域下维护 `profile/_do_not_record.md`。
- 让客户项目不参与画像采集：在该仓库的 `.ai-memory.toml` 中设置 `[profile] contribute = false`；不向某个仓库注入画像摘要：设置 `consume = false`。
- 将某条习惯限定到特定技术栈：调用 `memory_write_page` 时指定 `applies_to: ["rust"]`（在 `write-page` CLI 中使用 `--applies-to rust`）；或将其标记为 `enforced_by`，使其不出现在摘要中。
- 单用户模式下默认开启（所有工作区共用一份画像）。在多人共享服务器上默认关闭，需由运维人员设置 `[profile] enabled = true` 后启用，启用后每位用户各有一份私有画像。

详情见 [`cross-project-profile.md`](cross-project-profile.md)。

## 实践：让项目在实现前先阅读指定文档

取决于文档当前存放的位置，有两种做法：

1. **文档已经是 Wiki 页面**（由你保存，或按下一节方式导入）：直接告诉 Agent“实现之前先读取 `norms/gdpr-retention` 页面”，它会以该路径调用 `memory_read_page`，并基于完整正文开展工作。
2. **文档是外部文件**（磁盘上的规范或设计文档）：先将其保存为 Wiki 页面（“把这份规范记为 `norms/gdpr-retention`”，粘贴内容或指明文件路径），再按方式（1）引用。篇幅较大的参考资料建议按文档拆分为独立页面，以便检索时精准拉取所需部分。

## 实践：导入已有知识库（如 OKF 规范/法规/设计文档）

ai-memory 的 Wiki **本身就是** OKF 格式（兼容 Obsidian 的 Markdown + frontmatter）。将已有文档集合导入为项目记忆的方式如下：

- **少量文档**：通过 Agent（`memory_write_page`）或 CLI（`ai-memory write-page`）逐篇保存为持久化页面，一份文档对应一个页面，统一放在稳定的前缀下（如 `norms/…`）。之后任意项目都能在实现前完整读取其中指定的一篇（见上一节实践）。
- **整个 OKF/Obsidian 库、本地文档，或从其他工具导出的数据**：使用配套导入工具（见 [`companion-crates.md`](companion-crates.md)）。它支持将 OMC Wiki、外部对话 JSON、`agentmemory` 库与导出包、`claude-mem` SQLite 数据库以及单个本地文档（`document`：PDF、DOCX、PPTX、XLSX、Markdown、VTT/SRT）导入存储库。`ai-memory export-okf` 则是反向操作（将你的 Wiki 导出为 OKF v0.3 包），便于查看文档在磁盘上应具备的精确结构。
- Wiki 存放在 `<data_dir>/wiki/<workspace>/<project>/…`，本身就是 Git 中的纯 Markdown 文件，因此你也可以直接将文件放入目录，等待文件监听器（file watcher）和重建索引自动接管。建议统一归类在清晰的前缀目录下并提交到 Git。

资料存入正确作用域的页面后，任何项目都可以对其进行检索（`memory_query`），并在编码实现前完整阅读指定文档（`memory_read_page`）。

## 实践：批量初始化多个仓库

`ai-memory bootstrap` 可以根据仓库的 Git 日志、README 和文档为项目生成初始记忆。你可以在多个终端窗口中并行运行（或用循环搭配 `&`）来批量初始化多个仓库；服务器会通过 `bootstrap_max_concurrent`（默认 `1`）控制同时调用 LLM 的任务数。同一项目的多次运行始终排队串行执行，单次运行内部的分块（chunk）也按顺序处理，因此最大的单个仓库决定了总耗时下限。

- **本地 GPU（vLLM、llama.cpp server）：** 推理服务会对并发请求做批处理，单个任务会让 GPU 大部分时间闲置。可以逐步调高并发上限，直到引擎开始排队（观察 vLLM 的 `num_requests_waiting` 指标）或 KV cache 趋满；每张 GPU 设 4–8 是比较合理的起点。
- **托管 API（DeepSeek、OpenAI 等）：** 每次调用受限于网络延迟，在触及账号速率限制或并发配额前，提速接近线性。将并发上限控制在配额以下即可。
- **带回退（fallback）的托管 API：** 添加 `[[llm_fallbacks]]` 配置项。当主提供商返回 `429` 时，其熔断器会按响应中的 `Retry-After` 时长打开，其余初始化任务会自动路由到下一个候选提供商，而不会直接失败。

```toml
llm_provider = "openai-compat"
llm_model = "deepseek-chat"
llm_base_url = "https://api.deepseek.com/v1"   # key from the LLM_API_KEY env var
bootstrap_max_concurrent = 8

# Takes the overflow while the primary is rate-limited.
[[llm_fallbacks]]
provider = "openai-compat"
model = "<another-model>"
base_url = "<another OpenAI-compatible endpoint>/v1"
api_key_env = "FALLBACK_API_KEY"
```

## 从 agentmemory 迁移

数据迁移通过配套导入器（[`ai-memory-importer`](../../companions/ai-memory-importer)，职责边界见 [`companion-crates.md`](companion-crates.md)）完成。主要工作量在于重新接好各个 harness。请按以下顺序操作：

1. **趁 agentmemory 仍在运行时先导出数据。** 它的导出命令会生成一个 `ExportData` JSON 文件；Obsidian 导出会生成一个库目录。JSON 是完整迁移路径（保留记忆版本、TTL、会话、摘要、经验教训和洞察）。导入器只读取该文件，不会连接 agentmemory。
2. **停止 agentmemory 并解除它的全部接入。** 移除它的 MCP 服务器条目、它为各 harness 安装的插件与技能，以及它的 `connect` 命令写入规则文件（`AGENTS.md`、`GEMINI.md`、`.cursor/rules/`、`.kiro/steering/` 等）的记忆指引块。如果不清理该指引块，Agent 会持续调用已经不存在的工具，而且其中一个工具 `memory_consolidate` 与 ai-memory 同名但参数不同。运行 `ai-memory doctor` 可列出它能检测到的全部残留项，给出文件路径、行号与修复方法，且不会修改任何文件：

   ```text
   ⚠ agentmemory configuration is still present (2 place(s)). ...
     - MCP server entry in /home/me/.cursor/mcp.json (mcpServers.agentmemory)
         fix: remove the `mcpServers.agentmemory` entry from /home/me/.cursor/mcp.json; ...
     - guideline block in /home/me/work/api/AGENTS.md (lines 5-10)
         fix: delete the agentmemory guideline block (lines 5-10) from ...
   ```

   保存在文件之外的规则（例如 Warp 中的规则）需要手动检查清理。
3. **将 ai-memory 接入各个 harness：** 依次运行 `ai-memory install-hooks --agent <name> --apply`、`ai-memory install-mcp --client <name> --apply` 和 `ai-memory install-skills --agent <name>`。
4. **映射项目、先做演练（dry-run），再执行导入。** agentmemory 按目录名命名项目，因此导入器需要一份映射文件将其对应到 ai-memory 的 `workspace`/`project`（按目录名映射，或在两个仓库同名时按精确的会话 `cwd` 映射）。演练模式会列出所有未映射的项目，以及被跳过记录类型的数量统计；只要还存在未映射项，`--apply` 就会拒绝执行：

   ```bash
   cargo run --manifest-path companions/ai-memory-importer/Cargo.toml -- \
     agentmemory-export --file agentmemory-export.json --mapping mapping.json
   cargo run --manifest-path companions/ai-memory-importer/Cargo.toml -- \
     agentmemory-export --file agentmemory-export.json --mapping mapping.json \
     --apply --manifest-out agentmemory-manifest.json
   ```

   导入后的页面落在对应项目的 `imported/agentmemory/` 目录下。同一条记忆的多个版本会合并为一篇带替代历史（supersession history）的页面，`forgetAfter` 会转换为 `expires_at`，观察记录默认跳过（除非传入 `--replay-observations`）。重复执行是安全的：已导入的页面会自动跳过。如果导入的是 Obsidian 库，请改用 `agentmemory-vault --dir <vault> --workspace W --project P`。
5. **验收检查。** 向 Agent 提一个旧记忆原本能回答的问题，或在各个项目中调用 `memory_query` 搜索已知标题，并再次运行 `ai-memory doctor` 直到不再报告任何残留配置。

在 ai-memory 中没有对应概念的数据（图节点与边、动作、信号、例程、哨兵、草图、检查点）会统计在清单文件的 `dropped` 字段中且不予导入。ai-memory 会根据导入后的页面自行派生实体图谱。

## 实践：将团队 Wiki 镜像同步到代码仓库（团队 Wiki 同步）

如需让团队的共享记忆与所记录的代码放在一起便于评审，可使用配套工具 [`ai-memory-wikisync`](../../companions/ai-memory-wikisync)（职责边界见 [`companion-crates.md`](companion-crates.md)）。它会从服务器的只读 `/api/v1` 接口中，将明确列入白名单的页面族导出到你仓库中的指定目录。默认以演练模式（dry-run）运行：

```bash
ai-memory-wikisync plan   --server http://127.0.0.1:49374 \
    --workspace demo --project app --dest ./wiki \
    --include _rules --include decisions     # lists create/update/unchanged; never writes
ai-memory-wikisync export ...same args... --apply   # writes; prints the git commands to run
```

所有行为均为显式启用且默认安全失败（fail-safe）：页面族白名单必须显式列出（拒绝 `*`）；自上次导出后在本地被修改过的文件会给出 diff 摘要并在未传 `--force` 时拒绝覆盖；不会伪造任何 frontmatter；工具本身从不自动执行 git 命令。`sync` 会将评审通过的仓库编辑通过 MCP 回传到服务器（每次写入都以前一次规划时的版本为前提条件，需要 ai-memory 3.0+），且仅在指定 `--propagate-deletes` 时才会传播删除操作。

### 在合并后和 CI 中保持同步

`install-hook` 会写入一个 Git `post-merge` hook，在每次 merge 或 pull 后自动运行 `sync`：默认只输出演练报告，传入 `--on-merge apply` 则实际写入。它从不落盘 Token（hook 运行时从环境变量 `AI_MEMORY_AUTH_TOKEN` 读取），也从不传递 `--prefer`，因此冲突仍会留给人工处理：

```bash
ai-memory-wikisync install-hook --workspace demo --project app \
    --dest docs/wiki --include _rules --include decisions
ai-memory-wikisync uninstall-hook --dest docs/wiki   # removes only its block
```

在 CI 中，`sync --check` 不写入任何文件：双方一致时退出码为 `0`，仓库与服务器存在差异时退出 `3`，发生冲突或拒绝时退出 `4`。CI 检出环境没有本地同步状态文件，因此会直接把仓库内容与服务器对比。如果贡献者或运行环境启用了 `core.autocrlf`，请先在首次提交导出前配置 Git 以[保留 Wiki 的行尾格式](../../companions/ai-memory-wikisync/README.md#preserve-page-line-endings-in-git)。下面是一个用于在 Wiki 相关 PR 上检测漂移的 GitHub Actions 任务示例：

```yaml
name: team-wiki
on:
  pull_request:
    paths: ["docs/wiki/**"]
jobs:
  wiki-drift:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo install --locked --git https://github.com/akitaonrails/ai-memory ai-memory-wikisync
      - name: Compare docs/wiki with the team's ai-memory server
        env:
          AI_MEMORY_SERVER_URL: ${{ secrets.AI_MEMORY_SERVER_URL }}
          AI_MEMORY_AUTH_TOKEN: ${{ secrets.AI_MEMORY_AUTH_TOKEN }}
        run: |
          ai-memory-wikisync sync --check \
            --workspace demo --project app --dest docs/wiki \
            --include _rules --include decisions
```

CI 运行器必须能访问到服务器（开启 `serve --enable-api` 并配置 Token 鉴权）。如果希望容忍漂移、仅在发生拒绝或冲突时让任务失败，可在命令末尾加上 `|| [ $? -eq 3 ]`。

## 实践：控制记忆的保留、衰减与整合

默认情况下你完全不必操心：记忆沿一条平缓的曲线自然衰减，升级到 2.4 也不会改变任何评分或淘汰任何内容。当你*确实*需要调整老化策略时，所有开关均为按需启用且可逆。任何被压缩或合并的内容，其原始版本都保留在 Git 与替代链（supersession chain）中，可随时通过 `ai-memory restore-page` 恢复。

- **永久保留某条内容：** 将其置顶（pin）。置顶页面不论所属层级或存续时间，均免于遗忘清理（forget-sweep）。语义层（semantic）与过程层（procedural）页面本身也不会衰减，只有工作层（working）和情景层（episodic）记忆会随时间衰减。
- **为笔记设定过期时间：** 让 Agent 记住“直到 `<date>`”（即设置 `expires_at`）；时间一到，无论该页面被阅读过多少次，遗忘清理都会将其删除。TTL 优先级高于置顶。
- **调节各记忆层级的留存时长：** 在项目的 `.ai-memory.toml` 中按层级配置半衰期 `[decay.half_life_days]`（例如让情景历史保留更久、让工作层临时草稿更快过期）。省略该项则沿用默认单一曲线。
- **压缩而非直接淘汰，以及自动去重：** `[decay] compact_cold_episodic` 会保留冷门页面的持久化事实（路径、错误码、决策）并删减冗长叙述；`[decay] dedup_cold_clusters` 会将近似重复的冷门页面合并为一篇保留页。两者均无需 LLM、默认关闭，且采用替代（supersede）而非直接删除。
- **常用记忆自动延长留存：** 无需任何配置。凡是你打开、搜索或通过关联页面浏览触达的页面，都会自动获得强化并抵抗衰减。
- **按计划排查矛盾：** 设置 `[maintenance] lint_llm_interval_secs = 604800`，即可每周跨所有项目执行一次 LLM 矛盾检查，使用 `lint` 提供商（`[llm.lint]` 或默认提供商）。此后 `memory_briefing` 会汇报每个项目 `_lint/report.md` 中的告警数量，在存在告警的项目中启动会话时也会附带一行指向该报告的提示。重复标题发现项按规范化标题排序，每组内部按页面路径排序。零 LLM 的 `memory_lint` / `ai-memory lint` 还会标出 `ungrounded` 编译页面（其引用的 `page_sources` 观察记录已全部被裁剪或清除）以及 `code_stale` 页面（其 `source_files` 已在 Git 中发生变动）。
- **复核相似知识：** 运行 `memory_lint`（通过 Agent 或 CLI）；配置了嵌入模型（embeddings）后，它会针对同主题页面对输出仅供参考的 `similarity_candidate` 发现项。相似度衡量共享词汇的程度并不亚于衡量分歧，因此应将每个候选项当作待复核的页面对，而非直接视为矛盾或替代指令。显式的 `contradicts` 边仍保留为 `contradiction` 发现项。如果此类噪声过高，可提高 `contradiction_band_min`（`config.toml` 或 `AI_MEMORY_CONTRADICTION_BAND_MIN`，默认 `0.4`）。在这类知识库中，该区间更多反映领域相近而非冲突，调高下限即可裁掉同领域但互不相关的页面对。
- **让 LLM 在空闲时自动整合（“dream”）：** 在同时配置了 LLM 提供商*与*嵌入模型时，启用 `[dream] enabled` 会开启后台任务，在你空闲时将成簇的冷门笔记改写为连贯的单一页面，一旦你回来操作便立即取消。它默认关闭，从不删除任何源页面，且只有通过内部召回评测门禁后才可能成为默认行为。

## 实践：在小上下文窗口下处理长会话

上下文窗口约 200k Token 的本地模型，或任何超长周期的会话，都会反复触发上下文压缩（compaction）。每次压缩都只保留有损摘要，而最先丢失的往往是会话开头的内容：你交代的目标、约束条件以及早期决策。ai-memory 完整保存了你实际输入过的提示词，让 Agent 能够重新锚定上下文。

- 在 Claude Code、Codex、Factory Droid 以及 OpenCode V1/V2 上，每次压缩之后 Hook 会注入一段简短的压缩后锚点（post-compaction anchor，默认约 2,000 字符），包含本会话的首条提示词与最近几条提示词；已安装的指令会告诉 Agent 优先采信该锚点而非压缩摘要。
- 在 Gemini CLI、Cursor、Copilot CLI、Kimi Code、Grok、Kiro、Cline、Muse 等其他 harness 上，不会自动注入该锚点：路由指引块与交棒技能（handoff skill）会提示 Agent 在压缩后调用 `memory_read_session_observations` 读取当前会话的原始提示词。请安装托管路由（运行 `ai-memory install-instructions`，或直接对 Agent 说“安装 ai-memory 路由”），以确保每个会话都带上这条规则。
- 在所有由 Hook 响应提示词的环境中，你都可以用 `reload context` 作为提示词开头来取回上一次压缩丢弃的上下文片段，例如 `reload context, then finish the migration`。

Codex 的 `compact_prompt` 配置会替换 Codex 整套压缩提示词，且仅对本地提供商生效，因此无法像 OpenCode Hook 那样只追加一行。只有在你确实打算重写 Codex 摘要方式时才去修改它。各 harness 的具体细节见 [`usage.md`](usage.md#在上下文压缩后重新加载上下文)。

## 实践：多 Agent / 多仓库协同工作

- **同一项目中跨 Agent 接续进度**（退出 Claude Code，在同一仓库打开 Codex）：全自动完成。会话结束时会自动捕获交棒（handoff），下一次会话的启动 Hook 会将其前置注入上下文。直接问“我们上次做到哪儿了？”即可。
- **请另一个项目中的 Agent 协助完成某件事**，而无需在当前会话加载那个项目的上下文：使用跨项目消息机制。在当前项目说“给 project-b 发一条请求，让它新增导出接口”（`memory_message_send`），在对方项目里说“检查我的收件箱”（`memory_message_pop`）。详见 [`agent-messaging.md`](agent-messaging.md)。

## 实践：请运维人员介入决策

当编排器（orchestrator）必须停下来等待人工拍板时，发送一条普通的跨项目消息并轮询普通回复即可。主题行（subject）是双方约定的协议；使用的工具为 `memory_message_send` 和 `memory_message_list`。

1. 向运维人员监控的项目发送消息。`subject` 为 `decision: <short question>`。正文写明待决策的问题、每个选项的 `id` 与标签，以及 `reply_project: <your workspace>/<your project>`。保存返回的 `message_id`。你需要对该收件箱项目具备写入权限，且该项目必须已经存在。
2. 运维人员（或配套工具）通过 `memory_message_send` 向 `reply_project` 发回回复。`subject` 为 `decision-reply: <message_id>`，正文包含 `option: <id>`。发送回复需要对你的项目具备写入权限。
3. 在你的收件箱上轮询 `memory_message_list`，直到出现一条待处理消息的 `subject` 精确匹配上述 `decision-reply:` 行。最早的一条匹配即为答复。采用该答复时将其弹出（pop），随后对原问题调用 `memory_message_cancel`。

在执行带有 `requires_root: true` 的决策前，请将回复上的 `from_owner_user` 与你配置的 root 身份进行比对。该字段表示归属人而非角色，在匿名服务器与单运维人员服务器上为空，因此遇到空值必须按“非 root”处理。服务器本身不会校验是谁作出的答复。`/web` 界面可以查看收件箱内容，且不会改变消息的待处理状态。

消息列表按时间从早到晚排序，默认返回 50 条、上限 200 条，因此请保持所轮询的收件箱及时清空。配套程序可以监听 `message_send` 观察者 Webhook 被唤醒后再列举消息；Webhook 会携带作用域和执行者信息，但编排器侧仍需自行轮询。

完整格式与限制见 [`agent-messaging.md`](agent-messaging.md#通过主题与正文处理操作员决策)。

## 实践：多账号配置与外部启动器

为每个账号或提供商分配独立的配置主目录，并通过 `--env` 传入，这样 harness、它的 Hook 与 MCP，以及对话记录导入都会统一使用这一个配置目录：

```bash
ai-memory run --env CLAUDE_CONFIG_DIR="$HOME/.claude-work" claude
ai-memory run --env CODEX_HOME="$HOME/.codex-work" codex   # the dir must exist
```

- `--env` 和 `--env-file` 属于 `ai-memory run` 的参数，因此必须写在 harness 名称之前。
- 如果启动器或编排器需要自带一套环境变量（如提供商密钥、某个账号的配置目录）来拉起 harness，可将这些变量写入文件并通过 `--env-file <path>` 传入，每行一个 `KEY=VALUE`。文件中的值按字面量读取，因此请使用绝对路径。
- 如果不想每次重复写 `--env`，可以在 `config.toml` 中定义一个配置档案（profile），并在 harness 名称前用 `--profile` 选择：

  ```toml
  [run.profiles.work.env]
  CLAUDE_CONFIG_DIR = "/home/me/.claude-work"
  ```

  然后运行 `ai-memory run --profile work claude`。请使用绝对路径：profile 中的值不会做路径展开。`--env-file` 和 `--env` 依然可以覆盖 profile 中的条目；若指定了未知的 profile 名称，命令会在执行任何接线或启动前直接报错。位于 harness 名称之后的 `--profile` 归该 harness 自身解析（OMP 和 Codex 各自都有自己的 `--profile` 参数）。
- 自动接线（auto-wire）按每个配置主目录运行一次，因此第二个账号在首次启动时会自动装好各自的 Hook 与 MCP。如需手动接线，只需在运行安装器时导出该环境变量：`CLAUDE_CONFIG_DIR="$HOME/.claude-work" ai-memory install-hooks --agent claude-code --apply`，然后用同样方式执行 `install-mcp --client claude-code --apply`。

详见 [`managed-workstreams.md`](managed-workstreams.md)。

## 实践：安全运行无人值守 Agent（`--yolo` + ai-jail）

`--yolo` 会映射到各 harness 的危险模式开关（例如在 Claude Code 中对应 `--dangerously-skip-permissions`，并附加 `--settings` 强制启用 `bypassPermissions`），无需确认即执行每一次工具调用。`ai-memory run --yolo` 在此基础上增加了一套安全护栏，且完全仅在真实的交互式终端（stdin 和 stderr 均为 TTY）中触发，因此脚本、Hook 和 CI 永远不会被弹窗阻塞：

```bash
ai-memory run --yolo claude
```

- **安全警告。** 在 Agent 启动前会要求你二次确认：按 `Enter` / 输入 `y` / `yes` 继续（默认行为）；输入 `n` / `no` 则在任何进程启动前中止。
- **ai-jail 沙箱提议。** 如果 [ai-jail](https://github.com/akitaonrails/ai-jail) 在本机可用（在 Linux/macOS 上已安装到 `PATH` 或 `~/.local/bin/ai-jail`，且具备对应的沙箱后端：Linux 为 `bwrap`，macOS 为 `sandbox-exec`），并且当前尚未处在沙箱内，第二个提问会询问是否要在沙箱内重新运行本次会话。当 ai-jail 不可用（或在 Windows 上）时不会出现第二个提问，直接继续启动。若本机 ai-jail 版本低于 3.0.1，接受后会通过 `ai-jail --network --agent-state --env <NAME>... --` 重新执行原命令，仅转发当前已设置的凭证/配置环境变量（服务器/Hook URL、`CLAUDE_CONFIG_DIR`、提供商 API 密钥等）。`--network` 可确保本机回环地址上的 ai-memory 服务器仍可访问，同时继续隔离文件系统。拒绝则会以非沙箱方式运行（由你自行决定，且此前已给出警告）。
- **选择沙箱可访问的资源。** 接受提议后，界面会列出本机可挂载的资源清单，并预先勾选好合理默认值，直接按 `Enter` 即可走友好默认配置：本机已存在的各项凭证（`~/.config/gh`、`~/.aws`、`~/.kube`、`~/.config/gcloud`、`~/.docker/config.json`）、当 `origin` 为 SSH 远端时的 SSH 密钥与代理，以及链接式 worktree 中的 worktree 元数据。Docker socket（等同于宿主机 root 权限）、GPU、显示器、Pictures 目录和 Tailscale 默认不勾选。输入行号即可切换选中状态（如 `2 4`），也可输入 `all` 或 `none`。挂载进沙箱的凭证可被无人值守的 Agent 直接使用，请取消勾选不希望它接触的项目。所见即所得：未勾选的项会以 `--no-X` 形式传出，即便你的全局 `~/.ai-jail` 开启了它们，在本次运行中也会保持关闭。
- **下次会自动记住你的选择。** 清单会按本地检出目录记住你上次的勾选结果，下次启动时直接沿用，按 `Enter` 即可。每个预勾选项都会说明推荐原因（如 `found on this machine`、`origin pushes over SSH`），顶部标题还会显示上次保存的时间以及此后发生的变化（`new: …`、`no longer offered: …`）。输入 `reset` 可恢复默认推荐勾选。这些选择保存在 ai-memory 的数据目录中，绝不会写入你的代码仓库。
- **允许 Agent 读取相邻项目。** 在清单界面按 `f` 可选择额外的目录。选择器默认从当前检出目录的上一级目录打开：直接键入筛选，按空格（Space）选为只读，按 Ctrl+W 将选中项切换为读写，按 Tab 或 → 进入目录，按 ← 返回上级，按 Enter 完成选择。在命令行中，可使用 `ai-memory run --jail --jail-map ../ai-jail claude` 挂载只读目录，用 `--jail-rw-map DIR` 挂载读写目录，两者均可多次指定。你的主目录、`/`、凭证目录（`~/.ssh`、`~/.aws`、`~/.config/gh` 等）以及 ai-memory 自身的数据目录都会被拒绝挂载，并提示具体原因。Agent 在读写权限的相邻目录中所做的修改会归入当前项目记录，因为捕获是跟随会话进行的。该功能需要 ai-jail 2.15。
- **下次复用相同选项。** 沙箱会话结束后，ai-memory 会打印一行完整的 `ai-memory run …` 命令，涵盖你本次的选择、`--jail=…` 开关列表、挂载目录与 harness。直接复制运行或保存为别名即可跳过所有交互提问。在结束菜单中切换 harness 时，也会保留相同的沙箱配置与选项。
- **跳过交互询问。** `ai-memory run --jail claude` 会直接进入 ai-jail 启动，开启上述预勾选默认项，其余交由你的 ai-jail 配置决定。无论是否搭配 `--yolo` 都可使用，也适用于脚本；若 ai-jail 不可用，它会直接失败而不会降级为非沙箱运行。`--jail=github,ssh,no-mise` 则是精确模式：仅按所列开关生效（`no-X` 强制关闭对应项），清单中的其他所有项均强制关闭；`all` 开启全部，`none` 关闭全部。`--no-jail` 永远不进沙箱并跳过沙箱提议（`--yolo` 的警告仍会保留）。这里刻意不提供裸的 `--github` 类参数，以免与 harness 自身的参数冲突（例如 Claude Code 本身就有 `--worktree`）。凭证挂载需要 ai-jail 2.5.0；已安装版本不支持的开关会被隐藏，显式指定则会报错。
- **连回 ai-memory 服务器。** 沙箱内的进程会自动收到解析好的服务器 URL 和 URL 基础路径（包括 `config.toml` 中配置的远端服务器）。从 `config.toml` 或 `bearer_token_file` 读取的根 Bearer Token（root bearer）**不会**暴露给托管 harness，启动会直接中止。对于开启鉴权的服务器，请通过 `AI_MEMORY_AUTH_TOKEN=... ai-memory run --jail ...` 为本次启动提供一个最小权限 API Token，或者不使用沙箱运行。通过环境变量显式传入的 Token 原本就属于子进程边界，因此会被正常转发。
- **项目级 `.ai-jail` 优先。** 如果启动目录本身包含 `.ai-jail` 文件，ai-jail 会原样加载它：不再弹出清单，裸的 `--jail` 也不会追加任何开关；但 `--jail=…` 仍会在其基础上叠加指定开关。项目级文件无法启用凭证挂载（ai-jail 将其视为不可信来源），因此若需在此类项目中自动挂载凭证，请在全局 `~/.ai-jail` 中开启，或通过 `--jail=github,…` 传入。ai-memory 始终会传递 `--no-save-config`，确保沙箱运行绝不会将自身参数写回仓库的 `.ai-jail`。
- **搭配 ai-jail 3.0.1 及以上版本。** ai-jail 会自行完成按项目一次性的权限审查，因此 ai-memory 的交互界面只保留额外目录选择（`f`）。ai-memory 会向 ai-jail 声明当前 harness 名称，并将本会话所需的资源以明文授权的形式传入，不再增加额外提示：包括该 harness 的登录状态、`AI_MEMORY_*` 环境变量，以及仅限该 harness 自身的 API 密钥（Claude 沙箱绝不会拿到你的 OpenAI 密钥）。本机运行的记忆服务器通过单个转发端口访问，因此除非你在 ai-jail 的审查界面主动放开，否则网络仍保持受限；如果服务器部署在另一台机器上，则会保留完整网络访问权限，并在 ai-jail 中标注为 `OPEN`。对于 ai-jail 尚未内置预设的 Copilot 和 Command Code，仍沿用上文的清单流程。
- **已在 ai-jail 内运行。** 两个提示都会跳过并直接启动，因此执行 `ai-jail ai-memory run … --yolo` 不会产生额外阻力。检测逻辑在 Linux 上依赖主机名 `ai-sandbox`，在 macOS 上依赖以 `(jail) ` 开头的 `PS1`；当无法检测时会按保守方式显示警告，绝不会静默跳过。
- **Claude 自身的权限设置。** 对于 Claude，`--yolo` 还会强制用 `bypassPermissions` 覆盖设置中的任意 `defaultMode`，防止默认的 `auto` 或 `acceptEdits` 收紧权限。在 3.4.2 及之前版本中这需要单独使用 `--true-yolo`；如今它已成为 `--yolo` 的隐藏别名（使用时输出一行提示），而 `config.toml` 中的 `claude_true_yolo` 已被忽略（请删除）。**它无法移除你自己配置的 `ask` 规则**：Claude Code 在任何模式下都会遵守显式的 `permissions.ask` 规则（以及内置的命令安全检查），因此 `~/.claude/settings.json` 中类似 `Bash(docker run *)` 的规则依然会暂停运行。若要实现全程无停顿的沙箱执行，请移除这些 `ask` 条目；`deny` 规则会直接拦截而不暂停，可以保留。最推荐的做法是配合 ai-jail 使用。
- **传递额外环境变量（例如 GitHub Token）。** 运行 `ai-memory run claude --yolo --env GH_TOKEN="$(gh auth token)"` 可将该变量转发进沙箱内的 Agent（接受沙箱提议时需要 ai-jail 2.4.2 及以上版本）。这相当于把你的 Token 交给沙箱中的 Agent，仅在你完全信任本次任务时才这样做；出于安全考虑，它绝不会被自动转发。

### 在单人服务器上为 `--jail` 签发最小权限 Token

在通过 `[auth].bearer_token_file` 启用鉴权的单人服务器上，`ai-memory run --jail` 会在环境变量未设置 `AI_MEMORY_AUTH_TOKEN` 时中止启动。签发一个原生 `aim_` API 密钥（需要由 `ai-memory init` 生成的 `[auth].token_pepper`，详见 [`users.md`](users.md)）即可满足校验，同时避免将根 Bearer Token 暴露给沙箱：

```bash
ai-memory user add-human --username <you> --role root
ai-memory api-key add --username <you> --label ai-jail
```

将输出的 `aim_` Token 保存在仅限本人可读的文件中（例如 `chmod 600 ~/.config/ai-memory/jail.token`）。

创建数据库用户会启用人工认证与多用户模式，在单人服务器上会带来以下三点影响：

- **保留可恢复的 root 账号。** `user add-human` 默认使用 `--role user`，而一旦有任意用户设置了密码，`ai-memory serve` 就会拒绝重启，除非存在至少一个可恢复的 root 用户，或配置了 `[auth].recovery_token`（`AI_MEMORY_AUTH__RECOVERY_TOKEN`）。使用 `--role root` 创建 `<you>` 可以直接满足启动检查，且服务器会禁止停用最后一个带密码的启用中 root 用户。如果你不希望 `<you>` 支持 Web 登录，可以先用 `--role user` 创建，再运行 `ai-memory user disable <you>`（`aim_` 密钥仍然有效），并设置 `AI_MEMORY_AUTH__RECOVERY_TOKEN` 让 `ai-memory serve` 正常启动。
- **对齐归属并保留跨项目画像。** 添加数据库用户后，服务器会切换到多用户模式：此时 `[profile]` 默认关闭，且 `share = "auto"` 会转为按用户隔离的私有画像（`_profile.<user_id>`），根 Bearer 会话无法读取该画像（且 `ai-memory profile` 需要传入 `--user <you>`）。在开启 `enabled = true` 的同时设置 `share = "global"`，可以将画像统一保留在 `default/_global/profile/`，让根会话与 `aim_` 启动会话都能读取（写入需要 root 权限或 `_global` 写入授权，详见 [`cross-project-profile.md`](cross-project-profile.md)）。将 `[auth].root_username` 设为 `<you>` 后，非沙箱下的 root 写入与交棒都会归属于 `user:<you>`，从而使交棒可以在 root 会话与沙箱会话之间顺畅衔接。编辑 `config.toml` 后请重启 `ai-memory serve`：

  ```toml
  [profile]
  enabled = true
  share = "global"

  [auth]
  root_username = "<you>"
  ```

- **不要在 Shell 中全局导出 `aim_` 密钥。** 原生 `aim_` 密钥始终以 `AuthLevel::User` 身份鉴权（即便属于 `root` 用户也是如此），访问仅限 root 的 `/admin/*` 接口时会收到 `403 Forbidden`。如果在 Shell 中全局导出 `AI_MEMORY_AUTH_TOKEN`，所有 CLI 命令都会改用它而非 `bearer_token_file` 进行认证，导致仅限 root 的子命令（`api-key`、`profile`、`user`、`move-session`）失效。超出单次命令生命周期的持久化凭证（`run` 自动接线与 `upgrade` 刷新 Hook）仍会从 `bearer_token_file` 读取，除非同时导出了 `AI_MEMORY_SERVER_URL`——此时环境变量中的 URL 和 Token 会被成对保留。建议用一小段 bash 函数，仅在带 `--jail` 或 `--yolo`（且未传 `--no-jail`）的 `run` 启动时注入该密钥：

  ```bash
  ai-memory() {
      local want_jail=0 no_jail=0 has_no_autowire=0 arg
      if [ "${1:-}" = "run" ] && [ -z "${AI_MEMORY_AUTH_TOKEN:-}" ] && [ -r "$HOME/.config/ai-memory/jail.token" ]; then
          for arg in "${@:2}"; do
              case "$arg" in
                  --) break ;;
                  --no-jail) no_jail=1 ;;
                  --no-autowire) has_no_autowire=1 ;;
                  --jail|--jail=*|--yolo) want_jail=1 ;;
              esac
          done
      fi
      if [ "$want_jail" -eq 1 ] && [ "$no_jail" -eq 0 ]; then
          if [ "$has_no_autowire" -eq 1 ]; then
              AI_MEMORY_AUTH_TOKEN="$(<"$HOME/.config/ai-memory/jail.token")" command ai-memory "$@"
          else
              AI_MEMORY_AUTH_TOKEN="$(<"$HOME/.config/ai-memory/jail.token")" command ai-memory run --no-autowire "${@:2}"
          fi
      else
          command ai-memory "$@"
      fi
  }
  ```

  带有 `--jail` 或 `--yolo`（且不带 `--no-jail`）的启动只会收到 `aim_` 密钥与 `--no-autowire`，而管理命令和普通启动仍继续使用 `bearer_token_file`。传入 `--no-autowire` 可以防止在 `ai-jail` 的私有主目录（其中 `<data_dir>/autowire-state` 不可见）中重新执行时，每次沙箱启动都重复触发 MCP 自动接线。自动接线默认持久化的是 `bearer_token_file` 中的 Token 而非注入的密钥，但如果同时导出了 `AI_MEMORY_SERVER_URL`，它会成对保留环境变量并可能把内联的 `aim_` 密钥覆写到静态 HTTP MCP 条目中。请在 `--jail` 之外为每个 harness 完成一次接线（或运行 `ai-memory install-mcp --client <harness> --apply`），从而让非沙箱运行保持 root 访问权限，而沙箱运行使用 `AI_MEMORY_AUTH_TOKEN`。

完整契约见 [`design-yolo-safety-ai-jail.md`](design-yolo-safety-ai-jail.md)。

## 实践：仅对部分仓库启用捕获

`install-hooks --agent claude-code --apply` 会在用户级（`~/.claude/settings.json`）安装 Hook，因此所有 Claude Code 会话都会被捕获，你可以通过 `.ai-memory.toml` 中的 `[capture] ignore_paths` 排除特定路径。如果改为按仓库单独启用，请在目标仓库检出目录内运行：

```bash
ai-memory install-hooks --agent claude-code --scope project --apply
```

该命令会写入仓库中被 Git 忽略的 `.claude/settings.local.json`（即 Claude Code 读取的位置：Git 根目录；在 Windows 上或当仓库根目录就是你的主目录时，为当前目录），而不会改动用户级配置文件。更新文件前的备份存放在数据目录中，而非仓库检出目录内。每台机器请只选一种作用域：Claude Code 会合并项目级和用户级 Hook。如果该文件未被 `.gitignore` 忽略，安装器会给出警告；在仓库内运行 `ai-memory uninstall --only hooks --apply` 即可再次移除这些条目。该选项仅适用于 Claude Code；其他 harness 仍使用各自的用户级 Hook 文件。

## 实践：在自动化运行中跳过 Hook 捕获

当脚本或编排器在批处理任务或临时 worktree 中调用 `claude`、`codex` 或其他已接线的 harness 时，只需在启动器的子进程环境中将 `AI_MEMORY_CAPTURE_OWNER` 设为任意非空白标签：

```bash
AI_MEMORY_CAPTURE_OWNER=automation claude -p "Summarize the failing test"
AI_MEMORY_CAPTURE_OWNER=automation codex exec "Verify the schema diff"
```

全部四类 Hook 入口（原生 `ai-memory hook`、POSIX shell 脚本、PowerShell 脚本，以及生成的 OpenCode、OpenCode 2、OMP、Pi 和 OpenClaw 插件）都会在运行时检查该环境变量。由于不会往 `~/.claude/settings.json` 或 `~/.codex/hooks.json` 里写入自定义 shell 前缀，该设置可安全跨越 `ai-memory install-hooks --apply`、`ai-memory setup` 和版本升级。

自动化子进程不会记录任何会话、观察记录、暂存队列（spool）文件或整合任务。MCP 召回仍保持可用，且启动时的交棒请求会自动附带 `claim=0`，绝不会消费留给下一次交互会话的待处理交棒。请仅对自动化子进程导出该变量，以保持正常交互终端的自动捕获。完整契约见 [`external-lifecycle.md`](external-lifecycle.md#skip-hook-capture-on-automated-runs)。

## 实践：将不同仓库路由到不同服务器

一台机器同时服务多个组织，每个组织各自运行一台 ai-memory 服务器。只需以名称注册每台服务器及其允许服务的根目录，再由各仓库的标记文件指定选用哪一个：

```bash
ai-memory server add team-a --url https://memory-a.example.com --root ~/work/team-a --auth-token-stdin
ai-memory server add team-b --url https://memory-b.example.com --root ~/work/team-b --auth-token-stdin
```

```toml
# ~/work/team-b/.ai-memory.toml
workspace = "team-b"
server = "team-b"
```

未设置 `server` 键的仓库继续使用 `install-hooks` 配置的默认服务器。标记文件只负责指定服务器配置名；如果配置名无法解析，事件会直接丢弃而不会发往其他地方。你在该仓库内运行的 CLI 命令（`run`、`workstreams`、`doctor`、`search` 等）也会沿用同一服务器配置。详细规则、安全失败（fail-closed）策略及支持的集成列表见 [`marker-file.md`](marker-file.md#routing-capture-to-another-server-server)。

## 实践：在 Mac 上运行服务器

如果你希望通过一个 `.app` 应用来启动服务器，并一键打开现有工具（Web UI、`ai-memory status`、配置和日志），请使用菜单栏应用。它不会用另一套控制台去取代这些既有工具。

```bash
./companions/ai-memory-macos/build.sh
open "companions/ai-memory-macos/dist/AI Memory.app"
```

将 **AI Memory.app** 拖入 `/Applications`，然后从菜单栏图标中选择 **Install & Start Server**。使用应用内嵌的二进制文件接入 Agent：

```bash
BIN="/Applications/AI Memory.app/Contents/Resources/runtime/ai-memory"
"$BIN" install-mcp --client claude-code --apply
"$BIN" install-hooks --agent claude-code --apply
```

记忆数据保存在 `~/Library/Application Support/ai-memory`，替换 `.app` 不会改写数据。完整部署路径（tarball、源码编译、Docker、launchd）见 [`macos.md`](macos.md)。

## 从终端使用（CLI）

下面大多数命令平时会由你的 Agent 代为执行；而 `run` 和 `continue` 则是你启动它的主要入口：

```bash
ai-memory run <harness>              # launch a harness, hooks + MCP auto-wired
ai-memory continue                   # resume the newest managed checkout
ai-memory resume --search auth       # pick a matching workstream in this checkout only
ai-memory resume --all               # pick from every linked checkout on this machine
ai-memory workstreams                # list this checkout's managed workstreams
ai-memory status                     # counts, paths, health
ai-memory recover                    # replay outage spool/transcripts safely
ai-memory list-projects              # every workspace/project the server knows about
ai-memory project init               # pin this checkout's scope in a .ai-memory.toml
ai-memory doctor                     # is every harness that ran here captured?
ai-memory backfill                   # import prior local history into an empty store
ai-memory search "wal mode"          # FTS5 lookup in this project
ai-memory recent                     # newest wiki pages in this project
ai-memory write-page …               # save a durable page
ai-memory check-diff                 # match changed git files against linked source_files pages
ai-memory lint                       # zero-LLM stale/duplicate/ungrounded/code_stale (+ optional LLM) lint
ai-memory handoffs                   # list open handoffs for the project
ai-memory message list               # cross-project inbox
ai-memory server list                # server profiles a marker can route to
ai-memory export-okf …               # export the wiki as an OKF v0.3 bundle
ai-memory healthcheck                # lightweight /healthz liveness probe
ai-memory serve                      # run the server
```

在交互式终端上，`status` 和 `doctor` 会对输出进行分组和折行以便阅读。重定向输出、JSON、`NO_COLOR` 以及 `TERM=dumb` 仍保持纯文本格式；具体契约见[诊断报告呈现规范](diagnostics.md)。

## 当行为不符合预期时

- **服务器/家庭实验室宕机**：`ai-memory run` 启动 harness 并不依赖服务器在线。服务器不可达时，它会打印一条醒目的警告并照常启动。Hook 会继续向本地暂存队列（spool）捕获事件（服务器恢复后自动回放排空），已注册的 MCP 在本次会话中会降级为无召回模式，并返回子进程的退出码。本次离线运行中会缺失的是工作流（workstream）租约与上下文、即时对话记录导入以及交棒投递；由于没有租约就无法实现互斥，会话只能通过显式的原生选择器来恢复。显式恢复会记录启动前精确的原生游标（cursor），后续恢复时只导入新增的增量部分；无法证实的游标需要人工修复。全新启动仅在能够精确关联到唯一一个新原生会话时才会写入日志；存在歧义时会提示手动回填操作。服务器恢复后，运行 `ai-memory recover`：对于支持对话记录导出的 harness，它会隔离已关联的暂存队列条目、排空无关事件，并通过经过净化的 `/hook/batch` 接口重放有界的精确对话记录；Antigravity 没有受支持的对话记录导出器，因此其降级运行仅按 spool-only 记账，只有在关联的 Hook 证据获得持久化投递确认后才会清除，恢复流程绝不会调用其导出器。空的或此前出现过关联丢失的暂存状态会保留在日志中等待人工修复。经归属者授权的恢复仅在原始托管运行过期且未被取代时才会将其结束。日志已满时会拒绝写入新条目而不会淘汰旧记录；若存在被丢弃的暂存事件，恢复命令会报错退出并保留所有日志条目，等待后续干净重试。重复执行该命令是安全的。详见[离线降级启动](managed-workstreams.md#degraded-offline-launches)。如果你希望在服务器不可达时直接失败而非降级启动，请传入 `--require-server`（或配置 `run.require_server = true` / `AI_MEMORY_RUN_REQUIRE_SERVER=true`）。若是计划内停机，可考虑设置 `AI_MEMORY_HOOK_SPOOL_MAX_ATTEMPTS=0`，确保暂存事件不会因重试次数用尽而被丢弃。
- **没有任何内容被记住**：可能是尚未安装 Hook。`ai-memory run <harness>` 会在每个 harness、每个 ai-memory 版本和每个配置主目录首次启动时（以及执行 `ai-memory uninstall` 之后）自动安装其 Hook 与 MCP。如果该 harness 曾通过 `run` 启动过，但其 Hook 因其他原因丢失（如被手动删除或首次接线失败），请手动安装：`ai-memory install-hooks --agent <your-agent> --apply` 和 `ai-memory install-mcp --client <client> --apply`，然后运行 `ai-memory status` / `ai-memory doctor` 检查。
- **当前本地检出目录解析到了意料之外的项目**：运行 `ai-memory doctor`。它的项目坐标块会展示生效中的本地标记文件、去除凭证后的仓库身份来源与格式、规范候选名与旧版候选名、服务器返回的精确/兼容/缺失/歧义结果，以及授权写入是否可就地升级现有名称。该检查为只读操作：遇到未知坐标仅报告而不创建。若服务器坐标存在歧义，返回的 UUID/当前名称仅作为辅助参考的优先身份候选，不代表唯一解析结果或重命名权限。本地 harness 列表仍会完整展示，其已捕获计数将显示为不可用而非零。
- **只有*部分* Agent 的记忆被记录**：运行 `ai-memory doctor`。它会列出在本项目中拥有本地会话的所有 harness，以及服务器是否已对其进行捕获。如果你中途切入了一个未安装 Hook 的 harness（一种静默缺口：它自己保留本地历史却不向服务器捕获任何内容），诊断结果会给出警告并附上可直接修复的精确 `install-hooks` 命令。对于 Claude Code，它还会报告检测到的默认 auto-memory 目录以及仓库的捕获排除规则是否覆盖了该目录。自定义的 `autoMemoryDirectory` 无法从 Claude 的会话记录中发现，因此不会报告。`excluded` 判定仅对原生/生成的 Hook 生效；shell 与 PowerShell 兼容 Hook 不会执行捕获策略排除规则。
- **完全没有任何新内容被记住**：运行 `ai-memory doctor`。它即使在服务器宕机时也能工作并明确告知状态；它会报告本地 Hook 暂存队列情况（等待发往服务器的事件数，以及队列写满后新捕获事件正在被丢弃的告警）；当检测到已安装 ai-memory 的 Codex Hook 时，它还会向 Codex 核实是否会执行这些 Hook。Codex 会静默跳过你尚未信任的 Hook，并在其命令发生变化后再次静默跳过：请打开 Codex，运行 `/hooks` 并信任它们。
- **Agent 不断调用 `memory_recall`、`memory_save` 或其他 ai-memory 不存在的工具**：说明 agentmemory 的 MCP 条目或其规则文件指引块仍有残留。运行 `ai-memory doctor` 可逐一列出位置与修复方式（见[从 agentmemory 迁移](#从-agentmemory-迁移)）。
- **刚在一个已经开发了一段时间的项目里安装好 Hook**：安装后首次打开该项目时，ai-memory 会自动将现有的本地会话历史一次性导入（有界、在服务端净化，且仅在存储库为空时执行），避免从零开始。该过程在后台自动运行；你也可以通过 `ai-memory backfill` 手动触发或预览（传入 `--dry-run` 查看将导入的内容），或设置 `AI_MEMORY_BACKFILL_ON_START=false` 将其关闭。单条超过 1 MiB 的对话记录（通常是工具返回结果里的截图）会被跳过并在 stderr 中计入统计，该会话的其余部分仍会正常导入。
- **搜索不到你明明保存过的内容**：请确认作用域。记忆按项目隔离；保存在项目 A 中的页面不会出现在项目 B 的检索结果里，除非它写入了全局作用域，或者你在查询时显式指定了作用域。
- **需要 LLM 相关能力（整合、摘要简报）**：配置一个模型提供商（`AI_MEMORY_LLM_PROVIDER=…`）；不配置时，捕获和检索依然可以正常工作。
