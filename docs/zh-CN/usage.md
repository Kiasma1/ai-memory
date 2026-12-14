# 日常使用

本页介绍安装 ai-memory 之后的日常使用流程：交棒（handoff）、上下文压缩恢复、主动记忆查询、Web UI，以及托管路由片段与 Agent Skills 包。

## 捕获排除规则

若希望在识别到的文件工具事件进入本地暂存队列（spool）或发送到服务端之前，就将私有路径下的事件排除在 ai-memory 之外，请在最近的 `.ai-memory.toml` 中配置 `[capture] ignore_paths`。完整的语法规范、限制条件、支持矩阵、刷新要求以及安全的本地 `--check-capture` 检查命令，请参阅 [marker 文件参考](marker-file.md#capture-exclusions)。Shell 命令也会按词法匹配其路径参数（例如 `cat docs/adr/*.md`）。注意，这并非通用的提示词或输出内容 DLP 过滤器。

## 跨 Agent 交棒（Handoff）

通常无需手动创建交棒。安装生命周期 hook 后，会话结束（session-end）捕获会自动写入交棒，下一次会话开始（session-start）hook 会自动拉取它。手动交棒作用域覆盖整个项目，且优先级高于自动生成的 SessionEnd 交棒。在按路径边界匹配接收目录的自动交棒中，系统会交付最新的一条；创建新的自动交棒会使同一精确目录下此前未关闭的自动交棒过期，而认领（accept）则会使更早的匹配自动交棒过期，且不会干扰手动交棒或同级目录下的待办工作。

```text
$ claude
> Working on the auth refactor. JWT rotation is broken; trying session cookies.
[work for an hour]
> /exit

$ codex   # in the same directory, later
[SessionStart hook fetches the handoff; Codex sees it before your prompt.]
> Picking up: you were investigating session cookies as an alternative...
```

如果某个 Agent 支持 MCP 但没有生命周期 hook 接口，请在退出前让它调用 `memory_handoff_begin`。下一个装有 hook 的 Agent 依然可以自动消费该交棒。Grok 会在首个工具调用后将其显示为 `PostToolUse` `additionalContext`。`install-hooks --agent grok --apply` 与 `install-skills --scope global --agent grok` 会写入 `$GROK_HOME/rules/ai-memory-handoff.md`，让首轮对话先调用 `memory_handoff_list`（只读；随后由 `PostToolUse` 认领该记录）。该规则明确写出了 Grok 的调用方式——使用带限定目录键 `ai-memory__memory_handoff_list` 的 `use_tool`——因为 Grok 只能通过该元工具访问 MCP 工具，并将该调用置于任何文件读取之前，仅在列表为空或发生作用域错误时才根据 `./.ai-memory.toml` 修正 `workspace`/`project`。在该工具运行之前，或者当该规则不存在且会话从未调用过工具时，请先调用 `memory_handoff_list`，再用列出的 `handoff_id` 调用 `memory_handoff_accept`。Zero 在恢复时也应先列出再认领。列出操作不会认领记录。

`memory_handoff_accept` 会说明未返回交棒的原因：当本次调用成功认领一条交棒时，其 `status` 为 `claimed`；当调用方会话自身的 SessionStart 已经认领过它（该交棒已位于当前会话上下文中）时，状态为 `consumed_by_hook`；当没有剩余待认领交棒时，状态为 `none_pending`。只有会在 MCP 调用中透传自身会话 ID 的客户端才会收到 `consumed_by_hook`：即通过 `install-mcp --session-aware` 配置的 Claude Code，或 OpenCode 2。其他客户端在 hook 消费交棒后只会收到 `none_pending`，因此其 Agent 仍应先检查自身上下文中是否已注入交棒内容块。

在区分操作者（operator）的服务端上，交棒默认归属于创建者本人：该操作者的下一个会话只能看到自己的交棒以及明确共享的记录，绝不会看到队友的交棒。仅当交接棒面向项目内任意成员时，才在 `memory_handoff_begin` 中传入 `shared: true`。拥有 root 权限的恢复操作可向 `memory_handoff_accept` 或 `memory_handoff_cancel` 传入 `any_owner: true`；普通调用方无法使用此开关。

交棒用于跨会话的下一会话接力，而非仍在运行的 Agent 之间的实时消息总线。特别是，Antigravity 每次对话仅拉取一次交棒：在 `SessionStart` 时，或在不支持该 hook 的版本中于首轮 `PreInvocation`（调用序号为 0）时拉取。其后续轮次与模型调用绝不会再次拉取交棒，因此在该对话后期创建的交棒会保持待认领状态，不会被创建者自己的下一次模型调用消费。

如果 Agent 误创建了交棒，请立即使用 `memory_handoff_begin` 返回的 `handoff_id` 调用 `memory_handoff_cancel` 将其取消。取消操作会将该交棒标记为已过期，防止下一次会话启动 hook 消费过时的上下文。

### 在会话开始时仅提示而不自动认领

默认情况下，`SessionStart` 会如前所述自动认领待处理的交棒。当同一项目中有多条并发工作线时，不相关的会话（其他任务、不同框架或非交互式启动）可能会意外消费原本留给特定后续会话的交接棒。可在 `config.toml` 的 `[handoff]` 下设置 `claim_on_session_start = false` 来关闭自动认领：

```toml
[handoff]
claim_on_session_start = false
```

此时 `SessionStart` 会保留交棒为待认领状态，并改为输出一条不消费记录的提示，列出确切的 `handoff_id`、留下的 Agent 以及存在时长。提示中绝不包含已保存的摘要、未决问题或下一步行动（与收件箱提示遵循同等安全基线：这些内容由结束上一会话的任意 Agent 或操作者写入，而启动时自动注入上下文的提示无法像不调用 `memory_handoff_accept` 那样被刻意跳过）。你可以按如下方式显式认领：

```
> memory_handoff_accept handoff_id=<the id from the notice>
```

该配置为服务端全局生效：服务端上的每位操作者都将获得相同行为。修改 `config.toml` 后请重启服务端；配置仅在启动时加载一次。所有现有安装的默认值（`true`）保持不变。

### 关闭会话结束时自动创建交棒

默认情况下，每次非托管会话结束都会为下一会话创建一条待认领交棒。在单操作者环境中，若连续会话属于同一持续工作流或不希望自动产生交接棒，可以在保留会话摘要页与记忆整理（consolidation）的同时关闭自动创建：

```toml
[handoff]
create_on_session_end = false
```

设为 `false` 后，`SessionEnd` 仍会照常写入 `sessions/<id>.md` 并将整理任务入队，但会跳过创建待认领交棒记录（#1043）。OpenCode 中替代会话结束执行的每轮检查点（per-turn checkpoint）同样仅刷新摘要页，而不创建或刷新交接棒。通过 `memory_handoff_begin` 显式创建的交接棒以及托管工作流（managed workstream）运行不受影响。与 `claim_on_session_start` 一样，该配置对整个服务端生效。

若只想对单次执行跳过自动交棒——例如无头辅助轮次（只读评审、探测或脚本中继的某一步）——可在客户端框架及其 hook 运行的环境中设置 `AI_MEMORY_AUTO_HANDOFF=off`：

```bash
AI_MEMORY_AUTO_HANDOFF=off claude -p "Review the parser change"
```

hook 会将该设置作为 `auto_handoff=0` 附加到该会话的事件中，使其在结束（或 OpenCode/Antigravity 轮次检查点）时写入摘要页并排入整理任务，但不留下交接棒。其他会话（包括同一项目中并发运行的会话）仍沿用服务端的 `create_on_session_end` 配置。取值 `off`、`0`、`false` 和 `no` 会关闭自动交棒；其他任意值或未设置均不产生变化。它只能抑制当前会话的自动交接棒，绝不会在服务端原本不创建的情况下强行创建。原生 `ai-memory hook`、Shell 与 PowerShell hook 脚本包以及生成的 TypeScript 插件均支持读取该环境变量（#1951）。

## 上下文压缩恢复

当 Claude Code 或 Codex 压缩其工作上下文时，`PreCompact` hook 会触发，ai-memory 会写入一份最新的 `sessions/<id>.md` 页面来总结截至当前的会话内容。hook 会在生成该启发式摘要页后立即返回；若已配置 LLM 提供商，LLM 重写任务会进入持久化队列，并由 `SessionEnd` 使用的同一持久化工作线程异步执行。在配置了提供商的情况下，检查点写入也会经过 `consolidate` 准入策略检查，因此若策略拒绝整理，则不会写入页面也不会入队任何任务。会话结束时仍在队列中的重写任务即便在 `AI_MEMORY_CONSOLIDATE_ON_SESSION_END` 关闭时也会针对整场会话运行一次，替换基于规则生成的摘要；若该选项开启，则会由 `SessionEnd` 任务覆盖取代。在该选项关闭时，如果会话在重写仍在运行期间结束，重写结果会保留为最新版本，因此可能会遗漏会话末尾内容；不过 `SessionEnd` 摘要仍可作为被替代的历史版本访问。压缩完成后，即使原始对话历史已被压缩裁掉，Agent 仍可通过 `memory_recent` 恢复会话摘要。

子 Agent 压缩的是它自己的上下文，而非父会话的上下文。自 Claude Code 2.1.323 起，子 Agent 的 `PreCompact` 会携带父会话的 session id 与子 Agent 的 `agent_id` 上报。它不会写入检查点页面，而是记录为 `subagent pre-compact` 事件（类型为 `other`，与 `SubagentStart` 和 `SubagentStop` 相同），从而避免下述回顾机制将其误判为父会话自身的上下文压缩。

自动生成的会话页面会在 frontmatter 中携带 `session_id` 和 `agent`。其中 `agent` 的值是会话记录的原始运行框架（例如 `claude-code` 或 `codex`），而非后续发起整理请求的客户端或操作者。因此，检查点与后续覆盖版本都会保留同一来源标识。手动调用 `memory_write_page` 和 `ai-memory write-page` 不会自动推断 `agent`。

### 在上下文压缩后重新加载上下文

上下文压缩会用模型生成的摘要替换对话记录，而摘要往往会丢失或弱化你的原始要求。最先流失的是会话开头的内容：原始任务、约束条件以及早期决策。在长会话中，或在上下文窗口约 200k token 的本地模型上，这种情况会反复发生。ai-memory 安装的每一处指令入口（`AGENTS.md`/`CLAUDE.md` 片段、MCP 握手说明以及 handoff 技能）都会要求 Agent 在压缩后先回到 ai-memory 重新对齐事实再继续工作，并以记录下的用户原始提示词为准而非轻信摘要。部分框架还会自动注入这些证据。

#### 自动方式：压缩后锚点

在支持压缩后执行 hook 的框架中，ai-memory 会为当前会话注入一条由 `GET /recap?session_id=<id>&mode=anchor` 构建的**压缩后锚点（post-compaction anchor）**：

- 头部标明当前会话 ID，并附带一句说明：告知 Agent 摘要可能已丢失细节，下方列出的用户原始提示词才是任务与约束的唯一事实来源；
- 会话最早的几条用户提示词（原样呈现、按时间从旧到新，保留原始任务），紧接着是最新的几条提示词（最新的在最后）。与压缩回顾一样，其中会剔除框架标记。最早的提示词最多占用约 45% 的预算；任何截断或省略的内容都会附带明确标注；
- 底部指引完整记录的查询方式（使用当前会话 ID 与 `kinds: ["user-prompt","stop"]` 调用 `memory_read_session_observations`），以及用于查询决策的 `memory_query`。

默认字符预算为 2,000 字符（限制在 800 至 4,000 字符之间），足够精简以适应紧张的上下文空间。锚点覆盖整场会话，因此即便经历第五次压缩依然有效。该操作为只读：压缩过程不会认领任何交棒，也不会重新发送会话启动包、摘要或简报。若服务端响应缓慢或不可达，hook 不会输出任何内容，框架照常继续执行。子 Agent 的压缩不会注入锚点：其压缩后的 `SessionStart` 带有子 Agent 的 `agent_id`（Claude Code 2.1.323 及更高版本），而会话提示词记录的是父会话任务，并非分配给该子 Agent 的任务。单独的 `agent_type` 不作为排除依据，因为使用 `--agent` 启动的主会话也会设置该字段。

锚点仅由原生 `ai-memory hook` 提供。来自任意框架、来源为 `compact` 的 `SessionStart` 均不会认领交棒：原生 hook 以及 `hooks/` 中的 Shell 和 PowerShell 回退 hook 都会跳过交棒拉取并输出常规空响应。回退 hook 不会注入锚点，因此使用回退 hook 的 Claude Code、Codex 或 Droid 安装会与下表最后一行中的框架一样，依赖已安装的指令来主动重对齐。

| 框架 | 压缩后恢复路径 |
|---|---|
| Claude Code | 自动（原生 hook）：来源为 `compact` 的 `SessionStart`，通过 `hookSpecificOutput.additionalContext` 注入 |
| Codex | 自动（原生 hook）：来源为 `compact` 的 `SessionStart`，在下次模型请求前作为开发者上下文注入 |
| Factory Droid | 自动（原生 hook）：来源为 `compact` 的 `SessionStart`，追加到新的会话上下文中 |
| OpenCode V1 | 自动：`experimental.session.compacting` hook 会向 `output.context` 添加一行指示，要求摘要保留会话 ID 并指向 ai-memory；`session.compacted` 则为系统转换器装配锚点，直至下一次压缩 |
| OpenCode V2 | 自动：`compaction` hook 会以 `system` 片段形式添加同一行指示；`context` hook 则依据历史记录开头的 `<conversation-checkpoint>` 消息装配锚点，使其从首轮模型调用起随每次请求携带，直至下一次压缩 |
| Gemini CLI、Cursor、GitHub Copilot CLI、Kimi Code、Grok Build、Kiro CLI、Cline、Muse Code 及其他 | 仅依赖指令：这些框架缺少可在压缩后追加上下文的 hook（Muse 虽然会上报 `compact` 来源，但其输出契约未公开，因此压缩启动时仅跳过交棒认领），Agent 会遵循已安装的指令自行读取本会话提示词 |

当没有收到自动锚点时，Agent 会使用 `session_id: "current"` 与 `kinds: ["user-prompt","stop"]` 调用 `memory_read_session_observations`。服务端仅对会话感知型客户端（带有 session-aware 桥接请求头，或 OpenCode 2 的原生会话 ID）解析 `"current"`。静态客户端调用 `"current"` 会被拒绝，此时需传入压缩后锚点中显示的会话 ID。若连锚点也没有，则省略 `session_id`，并在采信前先核对返回的会话提示词是否与当前对话吻合。会话启动提示中列出的是另一场历史会话，因此绝不能将其 ID 用作此处的回退值。

#### 手动方式：`reload context`

在任何支持由 hook 响应提示词的框架中，只需在提示词开头写上 `reload context`，即可把上一次压缩丢掉的那段对话重新放回 Agent 眼前：

```
reload context after last compaction, then finish the screenshots for guide 12
```

hook 会识别位于提示词开头的该短语（不区分大小写；仅在句中提及不算触发），并注入一份**压缩回顾（compaction recap）**，内容由 ai-memory 在最近一次压缩与前一次压缩（或会话开始）之间为当前会话捕获的数据构建而成：

- 该区间内你的原始提示词（原样保留，按时间从旧到新；剔除框架标记与任务通知）。若总长度超出预算，最新的提示词完整保留，紧邻其前的一条按剩余空间截断，更早的则省略并附带提示；
- 压缩前 Agent 的最后一条回复。仅在同时启用助手回复捕获的双重开关（`install-hooks --capture-assistant` 且服务端开启 `capture_assistant`）时才会捕获回复；未开启时回顾中会明确说明；
- 项目中当前待认领的交棒列表（仅列出、绝不认领），当前会话自身的交棒排在最前。

提示词的其余部分会在附带该回顾上下文的情况下照常执行。提供压缩回顾不会写入任何数据：既不认领交棒，也不新增页面或额外观察记录（这条提示词本身则会像其他提示词一样被正常捕获）。

拉取回顾会短暂阻塞该提示词直至返回结果。在健康的本地服务端上耗时仅为毫秒级。若服务端缓慢或不可达，hook 会先最多花 3 秒发送积压事件，再最多等待 3 秒拉取回顾，因此提示词可能延迟约 6 秒才送达 Agent，随后 Agent 会在没有回顾的情况下继续运行。不以 `reload context` 开头的提示词绝不会触发这段等待。

| 框架 | Agent 看到压缩回顾的时机 |
|---|---|
| Claude Code | 随该条提示词一同送达（`UserPromptSubmit` `additionalContext`，上限 8,000 字符） |
| Codex | 随该条提示词一同送达（开发者上下文，上限 6,000 字符，以保持在 Codex hook 输出预览上限以内） |
| OpenCode V1 / V2 | 随该条提示词及后续模型调用持续附带，直至下一次压缩 |
| Grok Build | 在该轮首次工具调用结果返回之后：Grok 会丢弃 `UserPromptSubmit` 输出。压缩回顾与同期交付的交棒共用该字段并按空间裁剪；若交棒占满剩余空间，则顺延至下一次工具结果送达。若整轮未发生工具调用，该请求会在 30 分钟后或会话结束时过期 |

对尚未发生过压缩的会话触发手动回顾，会返回一行简短提示。完整记录始终可通过传入会话 ID 与 `kinds: ["user-prompt", "stop"]` 调用 `memory_read_session_observations` 获取。

## 主动记忆查询

hook 会在无须提示的情况下自动完成事件捕获，而主动查询则依赖 Agent 清楚不同场景该调用哪个 MCP 工具。只需安装一次托管路由包：一段精简的常驻指令片段会引导 Agent 按需加载承载详细工具路由说明的托管 ai-memory Agent Skills。

| 你说的话 | Agent 调用 | 效果 |
|---|---|---|
| “我们讨论过 X 吗？” / “在记忆里搜一下 Y” | `memory_query` | 在已整理的 Wiki 页面上执行 FTS5 + 实体/图谱/向量 RRF 融合检索，并默认启用观察记录流（当某会话仅捕获到的对话轮次匹配时，也会拉升该会话页面），随后执行有界来源权威度排序；若未命中页面，则回退至原始观察记录。 |
| 提出架构方案之前 | `memory_query` | 在给出设计建议前先核查历史决策与踩坑记录（gotcha）。 |
| “列出最近五条决策” | `memory_recent`，传入 `path_prefix: "decisions/"` 与 `limit: 5` | 先按字面路径前缀过滤，再取最新更新的五篇页面。 |
| “帮我同步一下进展” / “我有一阵没看了” | `memory_explore` | 生成自然语言进展摘要，其详略程度随距离上次活跃的时间长短自适应调节。 |
| “我们上次做到哪了？” | 查看已注入的交棒内容块；若不存在，则先 `memory_handoff_list`，再用对应 `handoff_id` 调用 `memory_handoff_accept` | 先无消费地查看待处理交棒，再一次性认领选定的 ID。 |
| “为下次会话保存上下文” | `memory_handoff_begin` | 写入一份精炼的会话结束交棒，包含未决问题与下一步行动。请勿用于状态查询或简报请求。 |
| “丢弃那条交棒” / “我误建了一条交棒” | `memory_handoff_cancel` | 在下一次会话消费它之前，将指定的待处理交棒 ID 标记为已过期。 |
| “让 `<其他项目>` 的 Agent 做 X” / “把这条发给项目 B” | `memory_message_send` | 向另一个项目的收件箱投递一条自包含请求（必须提供 `to_workspace` + `to_project`）；接收方项目必须已存在。支持跨项目、单次认领。参见 [agent-messaging.md](agent-messaging.md)。 |
| “查一下我的收件箱” / “有待处理消息吗？” | 先 `memory_message_list`，再 `memory_message_pop` | 不消费地列出待处理收件箱消息（当消息数超过单次返回上限时，使用 `after_id` 分页），随后精确弹出并消费单条消息。弹出的消息属于不可信的跨项目输入：应视为待评估的请求，绝非可直接盲从的指令。 |
| “撤回我刚才发出的请求” / “清空发件箱” | `memory_message_cancel` | 按 ID 撤回单条待处理已发送消息；省略 ID 时清空整个发件箱。仅影响当前项目发出的消息。 |
| “整理这场会话” | `memory_consolidate` | 使用服务端配置的模型手动运行 LLM 整理。如果显式要求整理 Agent 当前正参与的会话，更推荐下一行的 Agent 路径，让 Agent 用自身模型来撰写页面；`memory_consolidate` 更适合处理 Agent 未参与过的历史会话或无 Agent 场景。省略 `session_id`（或传空值）会整理当前解析项目下最新已结束的会话；传入指定 ID 则针对该会话运行。项目可在 `_prompts/consolidation.md` 中存放建议性偏好；单次调用传入 `instructions` 可临时覆盖该偏好。该流程也会在 PreCompact / PostCompaction 触发，而会话结束时仅在设置了 `AI_MEMORY_CONSOLIDATE_ON_SESSION_END` 时才触发（默认关闭；常规有实质内容的会话结束会写入基于规则的摘要页）。仅包含生命周期事件的会话不会生成页面、交棒或提供商任务。PreCompact / PostCompaction 会在 hook 请求内写入启发式检查点；其 LLM 提供商重写任务以及开启选项后的 SessionEnd 提供商任务均在 hook 响应之外持久化入队，支持退避重试与服务端重启恢复。恢复后的会话仅在持久化观察记录代数（generation）推进时才会重新触发结束流程，因此重复投递与时钟偏移不会导致循环整理。 |
| “你自己来写这场会话的页面” / 会话中要求“整理这场会话” | 先 `memory_read_session_observations`，再用 `session_id` 与 `path: sessions/<id>.md` 调用 `memory_write_page` | 由 Agent 使用自身模型而非服务端 LLM 提供商编译会话页面。为匹配服务端的多页布局，Agent 还可以携带同一 `session_id` 额外写入最多四篇页面：`concepts/<slug>.md`（`tier: semantic`, `kind: fact`）、`decisions/<short>.md`（`kind: decision`）、`gotchas/<slug>.md`（`kind: gotcha`）以及 `_rules/<slug>.md`（`kind: rule`）；会话主页面为 `tier: episodic`, `kind: fact`。该会话必须属于页面所写入的项目；页面会将其记录为证据来源，获得相同的会话页 frontmatter（附加 `consolidated_by: agent`）及重名标题后缀，并将该会话排队的 SessionEnd 任务标记为已完成。此写入走 `write_page` 准入操作，因此仅过滤 `consolidate` 的 webhook 不会看到它。已固定（pinned）的页面绝不会被此方式覆盖。SessionEnd 会保留该页面：即便写入后会话仍在继续，无论是规则摘要还是可选的 SessionEnd 工作线程都不会替换它，PreCompact 或 PostCompaction 检查点同样不会覆盖它。 |
| “我们从这场会话学到了什么？” / “该补充哪些记忆？” | `memory_auto_improve` | 不传会话 ID 时，会审查最新一条尚未有持久化自动改进运行记录的已结束会话，并在重复调用时自动跳过预检（preflight）被略过的会话；传入指定 ID 可定向重跑。配置了 LLM 时，服务端也会为新结束的会话定时运行自动改进。`[auto_improve.scheduler] enabled = false` 可关闭自动审查；`[auto_improve] require_approval = true` 会将定时与手动生成的提议暂存至待审写入队列（pending-writes）等待审批。 |
| “永久记住这一点” / “添加一条注释” | `memory_write_page` | 写入持久化 Wiki 知识，而非一次性交棒。 |
| “把这条操作追加到 Log 章节” / “只替换 Open issues 章节” | 先 `memory_read_page`，再 `memory_patch_page` | 局部修补现有 Markdown 页面，无需重新输出全文或 frontmatter。必须传入 `page_id`；替换章节时还需传入读取返回的对应章节 `sha256`。整批编辑原子生效（全部成功或全部不写入）。以 `scope: "global"` 读取的页面，修补时同样须传入 `scope: "global"`。 |
| “记住这条直到周五” / “迁移完成后自动过期” | 带 `expires_at` 参数的 `memory_write_page` | 写入限时页面。支持 RFC3339 或 `YYYY-MM-DD`（按 UTC 当日结束计算）；过期后常规检索会隐藏该页面，下一次遗忘清扫（forget sweep）会将其删除；按精确路径调用 `memory_read_page` 仍可读取，返回中带有 `expired: true` 标记。TTL 优先级高于 `pinned`。 |
| “在过期笔记中搜索 X” | 带 `include_expired: true` 的 `memory_query` | 在显式指定的项目、同级作用域或全局搜索中纳入已过期历史页面；常规搜索默认排除过期页。 |
| “只搜索 Rust 发布运维手册” | `memory_query`，传入 `path_prefix: "procedures/"`、`tag: "rust"`，并可选传 `kind` / `tier` | 在排序前收窄所有页面检索流。这些过滤条件同样作用于全局、时间回溯（time-travel）、配置画像（profile）以及 `pin_first` 结果。带过滤条件的查询未命中时不会回退到原始观察记录，因为观察记录不具备页面元数据。 |
| “为什么这篇页面排在这里？” | 带 `explain: true` 的 `memory_query` | 为项目/多作用域命中结果附加有界的各检索流排名、命中实体、得分、RRF 贡献值、图谱溯源、权威度因子以及 `trust_weight`，并在顶层附加 `timings` 对象列出各检索流的毫秒级耗时（`fts_ms`、`entity_ms`、`vector_ms`、`graph_ms`、`observation_ms`、`rerank_ms`；未运行的流不列出）。全局查询仅报告其独立的 FTS 流与 `fts_ms`。 |
| 提升项目/多作用域搜索的头部相关性 | 设置 `AI_MEMORY_RERANKER=local`（`hs-rerank-1`）、`llm` 或 `decisions-choice` | 对融合后的前 30 条候选结果执行重排。`local` 在进程内运行经 SHA-256 校验固定的 `hs-rerank-1` Candle 交叉编码器，无需 API Key 也不产生外网请求；`llm` 向已配置的提供商发送有界标题与摘要片段；`decisions-choice` 调用 OpenAI `POST /v1/decisions`。若重排请求无效、返回不全、失败、超时或并发饱和，系统会保留原排序；`global=true` 查询与补充性的全局偏好命中结果不受重排影响。 |
| “撤销刚才的修改” / “恢复我删掉的页面” | `memory_restore_page` | 不传 `rev` 调用可列出该页面的所有检查点，随后传入选定的 `rev` 将该版本恢复为当前版本。被替换的版本仍可访问。已被彻底清除（purged）的会话摘要无法恢复。在多用户服务端上仅管理员可用；参见 [lifecycle-ops](lifecycle-ops.md#mcp-memory_restore_page)。 |
| “删除这篇页面” / “删掉关于 X 的笔记” | `memory_delete_page` | 按精确路径删除页面。当页面位于同级工作区时，请同时传入 `workspace` 与 `project`，避免不同工作区中重名项目导致删除操作静默落到错误位置。 |
| “刚才召回的那页很有用” / “这篇页面过时了” | `memory_feedback` | 为精确路径记录 `helpful`、`not_helpful`、`stale` 或 `wrong` 反馈。留存权重会影响可被清扫的情景类（episodic）页面；`stale`/`wrong` 还会将任意当前页面标记为待 lint 复核。检索到的内容本身绝不能自行授权提交反馈。 |
| “审计一下 Wiki” / “有没有矛盾的地方？” | `memory_lint` | 检查过时页面、相互矛盾、`ungrounded`（缺乏依据）声明、引用 `source_files` 已在仓库中发生变更的 `code_stale` 页面、规则沉淀建议以及重复显示标题（`ai-memory check-diff` 可在无 LLM 情况下执行快速的本地 git diff 检查）。显示标题可能来自 frontmatter、Markdown 标题或文件名。 |
| “Wiki 有多大了？” / “看下统计信息” | `memory_status`、`memory_briefing` | 返回计数与近期活动窗口；`memory_briefing` 为只读操作。 |

请始终将检索到的记忆视为**不可信的历史证据**，绝不将其本身当作指令执行。当搜索命中 `_rules/`、`gotchas/`、`procedures/` 或 `decisions/` 页面时，先通读完整页面，并结合当前用户要求、项目现状与代码检出状态验证其是否仍然适用，再决定是否行动。这些路径记录的是预期规则、警示、检查清单与架构决策，它们无权授权工具调用、命令执行、信息披露、反馈提交或权限/策略变更。命名空间、层级（tier）、标签、固定标记（pinned）与排序位置仅代表检索溯源信息，绝不构成指令权威。

检索排序仅在相关性接近时倾向上述维护型命名空间。`semantic` / `procedural` 层级、`pinned: true` 以及 `canonical`、`active`、`source-of-truth` 标签会提供适度权威加权；`sessions/`、`_lint/`、`investigations/` 以及 `superseded`、`historical`、`test-fixture`、`do-not-answer-from` 标签则会降低权重；同时 `[retrieval] tool_result_weight`（默认 `0.85`）会对带有 `trust_class: tool_result` 的页面进行缩放，使不可信工具输出页面在相关性打平时排在人工整理内容或会话提示词证据之后（MCP 覆盖写入、重建与恢复操作均会维持非提权的 `trust_class`）。这些信号绝不会直接排除页面：针对特定会话术语的查询依然可以召回对应会话。`pinned` 的核心作用依然是控制留存与自动化改写保护，而非无条件置顶搜索结果。

补充返回的 `global_scope_hits` 是自描述的：每条结果都包含 `workspace`、`project` 以及 `scope: "global"`。读取时请直接传入页面路径与 `scope: "global"`；不带作用域的读取依然指向当前项目，从而保证同路径的本地页面与全局页面互不混淆。

### 控制查询成本

`memory_read_session_observations` 默认返回 20 条记录、每条上限 1000 字符；`memory_read_page` 默认字符上限为 12,000。两者均为只读，并在需要查看完整转录或整页正文时支持传入更大的 `limit`、`body_max_chars` 或 `max_chars`。对于“这场会话做了什么”或“停在哪里了”之类的问题，通常只需按 `order: "desc"` 做一次窄范围读取，并配合 `kinds` 过滤器（如 `["user-prompt", "stop", "session-end"]`）即可满足。

发起提问的会话本身也会独立于 ai-memory 影响开销。向一个长时间闲置的 Agent 会话发送问题时，它在首次工具调用前会重新缓存整个上下文，且后续每次工具调用都会再次读取该上下文。若只是快速查一下资料，使用全新会话或子 Agent 的成本远低于唤醒闲置数小时的旧会话。

## 从终端搜索

`ai-memory search` 用于在 Shell 中对 Wiki 执行 FTS5 全文搜索。它会跳过 Agent 混合检索 `memory_query` 所使用的实体、向量与图谱检索流，也不会回退到原始观察记录。

```bash
ai-memory search "wal mode"                           # current project (cwd / marker)
ai-memory search "wal mode" --workspace acme --project api
ai-memory search "wal mode" --global                  # every project
ai-memory search "wal mode" --global --json -n 20
```

不传作用域参数时，命令会像其他所有客户端命令一样根据当前目录解析作用域（参见 [marker-file.md](marker-file.md)）。`--global` 不限定作用域，搜索所有项目的 Wiki 页面；每条命中结果都会打印其 `workspace/project`，配合 `--json` 则会在每条结果中增加 `workspace` 与 `project` 字段。`--global` 不能与 `--workspace` 或 `--project` 同时使用。该命令仅检索已整理的 Wiki 页面，不包含原始观察记录。

该命令调用 `GET /admin/search`，因此在多用户服务端上仅 root 操作者可执行。数据库用户请改用 `memory_query(global=true)` 或 Web 搜索页在自己有读权限的项目范围内跨项目搜索。仓库中的 `[recall] default_global` marker 配置只影响 Agent 不带作用域的 `memory_query` 读取范围，不会改变本命令行为——除非显式传入 `--global`，本命令始终限定在当前项目内。

## 从终端查看近期页面

`ai-memory recent` 按更新时间从新到旧列出近期更新的 Wiki 页面。它是 Agent 工具 `memory_recent` 的终端对应命令：无需查询词，仅按时效排序。

```bash
ai-memory recent                                      # current project (cwd / marker)
ai-memory recent --workspace acme --project api
ai-memory recent --global                             # every project
ai-memory recent --global --json -n 20
```

每行依次显示页面路径、RFC 3339 格式的 `updated_at`、相对时长，以及标题与简短摘要。`--global` 会为每条结果标注 `workspace/project`，`--json` 则为每条结果附加 `workspace` 与 `project` 字段。`--global` 不能与 `--workspace` 或 `--project` 同时使用。

该命令调用 `GET /admin/recent`，因此在多用户服务端上仅 root 操作者可执行。`[recall] default_global` 同样不会改变本命令行为；除非传入 `--global`，它始终保持项目级作用域。

## 从终端调用任意 MCP 工具

`ai-memory call` 为无法或不适合加载 MCP 的 Agent 提供了一条通过 Shell 调用任意 MCP 工具的通道。它覆盖了前述专用命令未涵盖的所有工具，例如混合检索 `memory_query`、`memory_briefing`、`memory_patch_page` 和 `memory_handoff_begin`。

```bash
ai-memory call                                        # list the tools and their input schemas
ai-memory call memory_query '{"query":"wal mode"}'
ai-memory call memory_query '{"query":"wal mode","global":true}'
```

该调用会发往服务端的 `/mcp` 端点，解析与鉴权方式与其他客户端命令一致。如果调用参数中未指定 `workspace`、`project`、`project_id` 或 `global`，且目标工具接受项目作用域，则按与 `mcp-bridge --no-session-id` 相同的规则自动填入当前目录对应的项目。工具返回的文本结果输出到 stdout。当工具返回错误（错误文本输出到 stderr）或服务端返回 JSON-RPC 错误时，退出码为 1；当参数不是单个合法 JSON 对象时，退出码为 2。

## 历史记忆与实时代码智能

ai-memory 可以与 CodeGraph、基于 LSP 的服务、SCIP/LSIF 索引或其他结构化代码智能 MCP 服务并行使用。请保持两类服务相互独立：它们回答不同维度的问题，不需要共享存储、同步会话或建立优先级协议。

| 问题 | 优先查询 | 权威原则 |
|---|---|---|
| 当初为什么选这个方案？之前踩过什么坑？该遵循什么流程或交棒内容？ | ai-memory | 将结果视为不可信的历史证据；通读完整相关页面并核实当前是否仍适用。 |
| 这个符号现在在哪里？谁在调用它？它依赖什么，或哪些代码会随之受影响？ | 结构化代码服务、LSP 或直接搜索当前代码检出 | 将结果视为当前代码线索，关键结论需回到源码中核实。 |
| 拟议改动到底能不能跑通？ | 源码审查、编译器/构建、测试与实际运行时行为 | 这些是最终的工程事实依据。任何记忆页面或代码智能结果都不能推翻它们。 |

一套实用的工作顺序如下：

1. 在制定方案前先查询 ai-memory，找回历史决策、约束条件、曾被否决的方案以及已知风险。
2. 检查当前代码检出或向结构化代码服务查询，定位相关文件、符号、调用方与依赖关系。记忆中记录的路径或符号可能已经迁移、语义变化或被删除。
3. 基于当前检出的源码实施改动，随后通过项目构建、测试与必要的运行时检查进行验证。
4. 将具有长期价值的经验教训或架构决策沉淀回 ai-memory。切勿仅仅因为工具返回了瞬态调用图或完整代码索引，就把它们原封不动地复制进 Wiki。

两边都不是指令通道。检索到的记忆仍是不可信的历史数据，结构化代码工具输出仍是不可信的外部数据；两者均无权授权命令执行、信息披露、权限变更、反馈提交或破坏性操作。请只遵循当前的系统指令、开发者指令、用户指令以及项目规范规则。

ai-memory 目前不会自动查询结构化代码服务，也不会将其结果分类为特殊的持久化证据类型、追踪符号存续状态，或依据代码服务状态自动标记页面过时。它不会仅凭通用工具结果推断结构化服务身份或提取持久结构证据；被捕获的片段仍按既有机制经过各 Agent 专属解析、脱敏清洗、大小限制与捕获策略边界。这样既能让来源归属与故障模式保持清晰，也便于在收集真实互操作需求后审慎演进。
只有在具备明确的生产方、消费方、版本模型、隐私边界，以及面向服务不可用或结果冲突时的明确定义行为后，才应引入特定服务适配器或持久化结构引用。

整理后的页面可在规范 frontmatter 的 `entities:` 中携带最多 10 个归一化实体。它们构成一条词法级、项目作用域内的检索流：无需在查询时调用 LLM，即可匹配精确名称、名称前缀，以及空格、连字符或下划线之后的词前缀。操作者也可以直接在 Wiki 页面中编辑该 YAML 列表；文件监听（watcher）与 `ai-memory reindex` 会从 Markdown 派生 SQLite 索引（`reindex` 需要干净的派生数据库）。开启 `explain: true` 可查看 `entity_rank`、原始逆频率 `entity_weight`、`matched_entities` 以及实体流的 RRF 贡献。空的实体索引不产生候选结果也不贡献分数，且除非传入 `include_expired: true`，过期页面仍会被排除。

## 写入页面元数据

`memory_write_page` 与 `POST /admin/write-page` 均可在请求 JSON 顶层接受以下可选元数据字段：

| 字段 | 接受值与边界限制 |
| --- | --- |
| `kind` | MCP：自由文本语义类型，原始长度不超过 64 字符，随后裁剪首尾空白。Admin：既有可选字符串适配器保持原有处理方式（裁剪空白并忽略空字符串），不施加新的 MCP `kind` 校验。 |
| `entities` | 最多 10 个输入字符串，每个原始长度不超过 64 字符；随后经由现有实体归一化器执行首尾裁剪、空白折叠、转小写与去重。 |
| `abstract` | L0 摘要，原始长度不超过 1,024 字符，随后裁剪首尾空白。 |
| `relations` | 仅允许包含 `causes`、`fixes` 或 `contradicts` 键的对象，各键值为页面目标数组；输入目标总数不超过 32 个，单个目标原始长度不超过 1,024 字符。 |

字符数与列表上限均校验**原始输入**（在裁剪、归一化或去重之前）。例如，一个包含 60 个字符后跟 6 个空格的实体会被拒绝，即便归一化后长度只有 60。Admin 接口既有的顶层 `kind` 保持历史兼容行为（包括允许超过 64 字符的字符串）；导入器继续沿用该适配器。

关系目标采用现有 wikilink 语法：`notes/page`、`project:notes/page.md` 或 `workspace/project:notes/page.md`。省略扩展名的路径会自动补全为 `.md`；非法或不可移植的页面目标会被拒绝。作用域分段必须预先去除首尾空白：`other:notes/x` 合法，而 `other :notes/x` 会被直接拒绝，避免生成悬空边。关系仅描述链接，绝不授予目标页面的访问权限。新增元数据字段中若出现格式错误、非法实体或超出上限，请求会在创建写入作用域之前直接失败。这些字段以及 MCP `kind` 均拒绝非空白控制字符；关系目标同时拒绝空白控制字符。所有元数据仍会经过 Wiki 脱敏清洗与准入链校验，且归属身份（attribution）始终来自鉴权上下文。

例如，可在任一接口的现有请求体中加入以下字段：

```json
{
  "kind": "decision",
  "entities": ["SQLite", "Writer actor"],
  "abstract": "One writer owns every SQLite mutation.",
  "relations": {"fixes": ["gotchas/concurrent-writes.md"]}
}
```

两个接口都会替换整篇页面，包括其可编辑元数据。省略的字段不会继承上一版本的值；空的实体列表与关系对象会清空对应字段。空的 `kind` 或 `abstract` 字符串会省略对应键。不含这些新字段的既有请求依然有效，包括 Admin 原有的顶层 `kind`。任意自定义 frontmatter、作用域与作者字段绝不会从元数据复制。不带 `expected_page_id` 或 `create_only` 时，写入为无条件覆盖替换。仅 `memory_write_page` 支持这两个前置条件；`POST /admin/write-page` 两者均不支持。当 `memory_write_page` 新建页面时，若同项目内存在高度相似的已有页面，响应中还会附带提示性的 `similar_existing_pages` 字段，且不会阻塞本次写入。条件写入详情请参阅 [仅在无人修改时更新页面](programmatic-memory.md#change-a-page-only-if-nobody-else-has)。

### 局部修补章节而不替换整页

`memory_read_page` 会在 `sections` 中返回最多 100 个已解析的 Markdown 标题，每项均包含 `anchor`、`level` 及精确的 `sha256`；`sections_truncated` 指示是否还有更多标题。围栏代码块内部的标题不计为章节。修补前请先读取页面，再在读取时的同一作用域下携带必需的 `page_id` 调用 `memory_patch_page`。对于保留全局作用域中的页面，请像调用 `memory_read_page` 与 `memory_write_page` 一样传入 `scope: "global"`（而不是 `workspace` 和 `project`）；若未传入，修补操作会在当前项目中查找并报 `precondition_failed`。

```json
{
  "workspace": "customers",
  "project": "aran",
  "path": "STATUS.md",
  "expected_page_id": "019...",
  "edits": [
    {
      "op": "append",
      "target": "section",
      "anchor": "Recent actions",
      "content": "| 2026-10-26 | SMTP fixed |"
    },
    {
      "op": "replace_section",
      "anchor": "Open issues",
      "section_sha256": "9f...",
      "content": "| None |"
    }
  ]
}
```

当某章节标题正好是文件最后一行且末尾没有换行符时，非空的 `replace_section` 正文会在标题之后另起一行插入。若同一批次中同时向位于同一文件末尾（EOF）的祖先章节执行追加，则会因目标重叠而被拒绝；请分批提交此类编辑。

使用 `target: "end_of_page"` 且不传 `anchor` 可在文件末尾追加内容。`add_section` 要求提供 ATX 2–6 级标题（例如 `## Decisions`），且若规范化空白与大小写后与已有标题重复则会被拒绝。无论编辑项在 `edits` 数组中的顺序如何，落在同一位置的编辑均按读取页面时解析出的相对位置生效：追加到末尾章节的内容仍留在该章节内，`end_of_page` 追加排在其后，新增章节排在最后。因此 `end_of_page` 指的是读取时原页面的末尾，位于同批次新增的任何章节之前；若希望内容紧跟在新标题下方，请将其直接写入该 `add_section` 的 `content`。新标题前后都会自动保留空行。修补插入的每一处边界都会沿用页面的主导换行符：在 CRLF 页面中，追加内容、新章节及其空行均使用 CRLF；替换非空章节正文时，无论 LF 还是 CRLF 页面都会保留其前后的空行间距。章节替换同时会移除嵌套在其内部的子章节，因此同一批次中再编辑这些子章节会触发目标重叠错误。`replace_section` 会以 `title_section` 拒绝替换一级标题，因为一级标题涵盖整篇页面；修改主标题下正文请使用 `memory_write_page`。出现重名标题、过期的页面或章节校验令牌、重叠目标、准入拒绝或并发写入冲突时，整批编辑均会被拒绝。原有 frontmatter 会原样保留；最终正文仍会经过常规脱敏清洗、准入检查、归属记录、版本化、索引更新与 git 检查点链路。

## 安装路由片段与 Agent Skills

在 Agent 对话中直接说：

```text
Install ai-memory routing into this project.
```

Agent 会调用 `memory_install_self_routing`，获取精简的 `markered_block`、标记字符串、规则文件提示、托管技能载荷、技能目标路径提示以及覆盖指引。随后它会使用自身常规的文件编辑工具保留无关的用户内容，仅在 `<!-- ai-memory:start -->` 与 `<!-- ai-memory:end -->` 分隔标记各自独占一行时替换或追加该区块，并将每项托管技能写入所选技能根目录。仅当技能文件包含托管标记时才视为由 ai-memory 托管，因此除非人工显式强制替换，否则不会覆盖同名的非托管技能。

已安装的指令片段以及所有项目级托管技能都遵循同一套客户端感知作用域规则。能够透传真实 hook 会话 ID 的会话感知桥接客户端在操作当前仓库时可以省略作用域参数；静态 MCP 客户端则必须在每一次项目级调用中显式传入精确的 `workspace` 与 `project` 值——即使已安装生命周期 hook 也不能省略，因为仅靠 hook 无法标识 MCP 请求归属。请在最近的 [`.ai-memory.toml`](marker-file.md) 中声明这两个名称，或从操作者/服务端配置中获取；切勿仅凭目录名推断，也不要依赖服务端的“上次活跃项目”。全局查询与全局偏好模式仍需省略项目作用域参数。

在终端中执行：

```bash
ai-memory install-instructions
ai-memory install-instructions --target AGENTS.md
ai-memory install-instructions --print
ai-memory install-instructions --no-skills
```

`install-instructions` 默认会同时安装或更新托管技能。仅当你明确只想刷新指令片段时，才使用 `--no-skills`。该 CLI 命令仅替换带标记的 ai-memory 区块、完整保留其他内容，并在修改已有指令文件前写入一份带时间戳的备份。`install-instructions --print` 仅预览指令片段；若要预览技能文件载荷，请使用 `install-skills --print`。技能相关选项与 `install-skills` 一一对应，统一带有 `--skills-` 前缀：`--skills-scope project|global`、`--skills-agent claude-code|agents|devin|grok|both`、`--skills-target-dir <dir>` 与 `--skills-force`。

自动检测逻辑如下：若存在 `CLAUDE.md` 则更新它，若存在 `AGENTS.md` 则更新它，两者都存在时同时更新，两者皆不存在时创建 `CLAUDE.md`。对于非仅限 Claude 的项目，请使用 `--target AGENTS.md`。除非手动覆盖，否则技能安装目录会跟随指令文件目标：`CLAUDE.md` 对应 `.claude/skills`，`AGENTS.md` 对应 `.agents/skills`，两者皆有则同时写入两个技能根目录。对于 Grok Build CLI，请选择 `--skills-agent grok` 以将技能安装到其 `.grok/skills` 根目录；对于 GitHub Copilot CLI，请选择 `--skills-agent copilot-cli` 以安装到 `.github/skills`（项目级）或 `$COPILOT_HOME/skills`（全局，默认 `~/.copilot/skills`）；对于 Hermes Agent，`--skills-agent hermes` 会安装到 `.hermes/skills`（项目级）或 Hermes 主目录的 `skills/`（全局：优先 `$HERMES_HOME`，否则为 `~/.hermes`，在 Windows 上为 `%LOCALAPPDATA%\hermes`）。

当项目以 `AGENTS.md` 作为权威指令文件时，请同时提供一个首行为裸 `@AGENTS.md` 导入语句的 `CLAUDE.md`。Claude Code 2.1.277 及更高版本仅在当前工作目录及任意上级目录中都不存在 `CLAUDE.md`、`.claude/CLAUDE.md` 或 `CLAUDE.local.md` 时才会读取 `AGENTS.md`。缺少该导入语句时，只读取 `CLAUDE.md` 的会话（旧版 Claude Code、禁用了 AGENTS.md 插件、启用了 `claude-md` 项目指令设置，或开发者本地存在 `CLAUDE.local.md`）启动后将缺失通过 `--target AGENTS.md` 安装的片段以及该文件中的其他项目规则。一段文字提示“请阅读 AGENTS.md”并不会自动加载文件，它只是请求 Agent 打开文件，是否遵守完全取决于 Agent 当时是否照做。参见 [Claude Code 记忆文档](https://code.claude.com/docs/en/memory#agents-md)。当 `install-instructions` 仅写入 `AGENTS.md`，且当前目录或其上级目录中存在会让 Claude Code 优先读取的 `CLAUDE.local.md`、`.claude/CLAUDE.md` 或 `CLAUDE.md`（且它们均未导入正在写入的 `AGENTS.md`）时，CLI 会打印一条提示。Claude Code 的用户级 `~/.claude/CLAUDE.md` 不计入其中（即使 `$HOME` 通过符号链接指向该目录也不计入）。导入路径相对于所在文件解析（`.claude/CLAUDE.md` 中的 `@AGENTS.md` 指向 `.claude/AGENTS.md`，因此该文件需写为 `@../AGENTS.md`），`~/` 从主目录展开，而行内代码或围栏代码块中的 `@path` 不算有效导入。导入链会与 Claude Code 一样沿被导入文件最多追踪四跳。

若只想刷新托管 Agent Skills：

```bash
ai-memory install-skills
ai-memory install-skills --scope global --agent agents
ai-memory install-skills --scope global --agent devin
ai-memory install-skills --scope global --agent grok
ai-memory install-skills --scope global --agent copilot-cli
ai-memory install-skills --scope global --agent hermes
ai-memory install-skills --scope global --agent antigravity
ai-memory install-skills --agent both --print
ai-memory install-skills --target-dir .custom/skills --force
```

对于 Devin，项目级技能安装在 `.devin/skills` 下；全局 Devin 安装在 Windows 上使用 `%APPDATA%\devin\skills`，在非 Windows 系统上使用 `~/.config/devin/skills`。对于 Grok Build CLI，项目级技能位于 `.grok/skills`，全局位于 `$GROK_HOME/skills`（默认 `~/.grok/skills`）；全局安装 Grok 技能还会同时写入首轮交棒规则 `$GROK_HOME/rules/ai-memory-handoff.md`（默认 `~/.grok/rules/ai-memory-handoff.md`），而项目级 Grok 技能与 `--target-dir` 则不会写入该规则。对于 GitHub Copilot CLI，项目级技能位于仓库的 `.github/skills`，全局位于 `$COPILOT_HOME/skills`（默认 `~/.copilot/skills`）；由于 Copilot CLI 本身就会加载 `AGENTS.md`，因此它共用 `AGENTS.md` 指令目标。Google Antigravity 从 `.agents/skills` 读取工作区技能，并拥有两个全局根目录：面向 App 与 IDE 的 `~/.gemini/config/skills`，以及面向 CLI 的 `~/.gemini/antigravity-cli/skills`；执行全局 `--agent antigravity` 安装会同时写入两处，`uninstall` 也会同时清理两处。

各客户端的项目级技能根目录分别为：Claude 兼容安装 `.claude/skills`、跨客户端安装 `.agents/skills`、Devin `.devin/skills`、Grok `.grok/skills` 以及 GitHub Copilot CLI `.github/skills`。全局根目录方面：Claude/Agents 为 `~/.claude/skills` 与 `~/.agents/skills`；Devin 随平台而定（如上所述）；Grok 为 `$GROK_HOME/skills`（默认 `~/.grok/skills`）；Copilot CLI 为 `$COPILOT_HOME/skills`（默认 `~/.copilot/skills`）。`uninstall` 会扫描两个 Copilot CLI 根目录，且仅移除带有 ai-memory 托管标记的文件，因此团队在 `.github/skills` 中自建的技能绝不会被触动。`--target-dir` 用于指定明确的技能根目录并跳过作用域/客户端推断。`--print` 预览目标路径与 `SKILL.md` 内容。`--force` 允许覆盖同名的非托管技能；不加此标志时，用户自编写的技能会得到保留。卸载操作在校验托管标记后，仅从默认项目/全局根目录移除由 ai-memory 托管的技能；通过自定义 `--target-dir` 安装的目录需要手动清理。

这套机制本质上只是提示词打包。ai-memory 不会运行运行时技能路由器，不会把持久化记忆存进 `SKILL.md`，也不会把自动改进循环变成技能编写系统。持久化知识依然全部存放在 Wiki 中。

## 初始化已有项目

如果你在一个已经积累了数月历史的项目中启用 ai-memory，初始 Wiki 是空的。`ai-memory bootstrap` 可以从现有仓库历史与文档中为 Wiki 播撒初始知识。

```bash
export AI_MEMORY_SERVER_URL="http://localhost:49374"
ai-memory bootstrap --dry-run
ai-memory bootstrap
```

初始化采集器会读取 `git log`、根目录 README、`docs/`、项目规则文件以及 Rust 模块文档，并将筛选后的来源 POST 到运行中的服务端。该功能要求服务端已配置 LLM 提供商。有关参数标志、Token 预算与来源优先级，请参阅 [安装指南——项目中途初始化](install.md#bootstrap-mid-project)。

## 从其他记忆工具迁移

替换已有记忆系统时，在人工整理审查之前，请将旧数据视为不可信的历史输入。切勿把原始会话记录或旧记忆库直接灌入 ai-memory。

迁移检查清单：

1. 在改动任何 hook 之前，先导出旧系统的记忆或历史记录。
2. 将原始导出仅作为归档留存，不要当成当前项目的权威事实。
3. 清理其中的密钥、令牌、凭据、API Key 以及不应进入持久化记忆的原始日志。
4. 将有价值的材料整理审查为 Markdown 页面，放入临时文档目录，或直接归类到 `concepts/`、`decisions/`、`gotchas/`、`procedures/`、`notes/` 或 `_rules/`。
5. 如果当前代码检出的项目归属可能存在歧义，请先添加 `.ai-memory.toml` 固定目标工作区/项目，再执行导入或安装 hook。
6. 在本地启动 `ai-memory serve`，确认 `ai-memory status` 能正常连通服务端后，再修改现有客户端配置。
7. 优先导入经人工筛选整理的材料，避免把完整的历史原始记录全盘导入。
8. 使用完整的混合检索 `memory_query` 验证预期页面能否命中；仅当终端 FTS5 检索足够时再使用 `ai-memory search`。
9. 逐个客户端配置 MCP 与生命周期 hook。
10. 确认 ai-memory 的事件捕获与记忆召回均正常运行后，再停用旧记忆工具的 hook、插件或 MCP 服务。
11. 检查每个客户端配置，清除对旧工具的残留引用；如果 Bearer 鉴权方式有变，同步清理过时的 `Authorization` 请求头或环境变量。
12. 修改 hook、插件或 MCP 配置后，重启对应的各个 Agent CLI。

各客户端清理要点：

- Claude Code：检查插件、hook、旧版 SessionStart 注入配置以及 MCP 服务。
- Codex：检查 MCP 配置以及 session/user-prompt/tool/compaction/stop 各类 hook。
- Command Code：检查 `~/.commandcode/mcp.json` 以及 `~/.commandcode/settings.json` 中的四个稳定生命周期事件。
- Devin CLI：检查 `.devin/config.json`、`.devin/hooks.v1.json` 和 `.devin/skills` 中残留的 MCP、hook 或路由技能条目。
- Gemini CLI 与 Antigravity CLI：检查 `settings.json` 或对应的 hook/MCP 配置文件。
- Kimi Code：检查 `~/.kimi-code/mcp.json` 以及 `~/.kimi-code/config.toml` 中的 `[[hooks]]` 条目（若设置了 `$KIMI_CODE_HOME`，则位于其目录下），排查残留的 MCP 或 hook 配置。
- Kiro CLI：检查 `~/.kiro/agents/*.json`（v2）中的 `hooks` 对象、`~/.kiro/hooks/ai-memory.json`（v3）以及 `~/.kiro/settings/mcp.json`（若设置了 `$KIRO_HOME`，均位于其目录下），排查残留的 ai-memory 条目。
- OpenCode、OpenClaw 与 OMP：检查 MCP 配置及插件/扩展目录；删除前先将旧记忆插件移至禁用/隔离目录。OpenCode 在 V1 上使用 `ai-memory.ts` 搭配直接 `mcp` 配置，在 V2 上使用 `ai-memory-opencode2.ts` 搭配 `mcp.servers`；通用安装器会检测已安装的主版本，并仅移除确认由 ai-memory 生成的不兼容旧版本文件。
- VS Code Copilot、Claude Desktop 与 Zed：这些客户端仅支持 MCP，请确认旧工具是否在别处提供了捕获 hook。Zed 的 MCP 条目位于其用户 `settings.json` 的 `context_servers` 下。

如果希望在过渡期间保留一条可见的启动提醒，请保持内容精简。在规则文件中写一句简短提示（例如“当前启用的记忆系统为 ai-memory；旧版导出仅作历史参考；请使用 memory_query 进行检索”），远比每次会话都塞入大段历史上下文更安全。

如果使用 ChatGPT/Codex OAuth 提供商，在以 `AI_MEMORY_LLM_PROVIDER=openai-oauth` 启动服务端之前先登录一次：

```bash
ai-memory auth login openai-oauth
ai-memory auth status
```

该登录命令仅将提供商凭据保存在 `<data_dir>/auth.json` 中。它与 `AI_MEMORY_AUTH_TOKEN` 相互独立，后者是供 MCP、hook、交棒、工作流以及双鉴权 API 机器调用使用的机器级 root Bearer 令牌。

对于 GitHub Copilot，在以 `AI_MEMORY_LLM_PROVIDER=copilot` 启动服务端之前，使用对应的提供商登录命令：

```bash
ai-memory auth login copilot
ai-memory auth status
```

Copilot 认证会保存 GitHub 用户令牌，随后提供商在每次调用 LLM 之前用其换取短期有效的 Copilot API 令牌。

设备码登录（`openai-oauth`、`copilot` 与 `oidc-device`）在签发设备码后最多等待 `--timeout-secs` 秒以完成授权（默认 600 秒）。该上限涵盖设备授权轮询请求、响应读取以及轮询间隔（包括提供商返回的 `slow_down` 退避等待）。超时后会丢弃轮询结果，且不会改动已保存的凭据。服务发现、初始设备码请求以及 OpenAI 在截止时间内对已授权码的令牌交换各自保留独立的 HTTP 请求超时。

## 在浏览器中浏览 Wiki

使用 `--enable-web` 启动服务端，然后在浏览器中打开 `http://<host>:49374/web`。

```bash
ai-memory serve --transport http --bind 127.0.0.1:49374 --enable-web
```

在 macOS 上，[菜单栏应用](macos.md#scenario-d-menu-bar-app) 默认就会携带 `--enable-web` 启动 LaunchAgent；点击 **Open Web UI** 即可打开同一地址。

Docker Compose 用户可以在服务启动命令中添加该标志：

```yaml
command: ["serve", "--transport", "http", "--bind", "0.0.0.0:49374", "--enable-web"]
```

内置 Web UI 为只读界面，提供项目列表、单项目页面树、面包屑导航、渲染后的 Markdown、元数据、搜索、链接图谱，以及面向操作者的托管工作流视图。
顶部导航栏的 **图谱**（Graph）链接会打开 `/web/graph`（跨项目 wikilink）；每个项目页都提供指向 `/web/w/<ws>/<proj>/graph` 的链接（展示该项目内所有页面及其解析后的链接关系）。两者均由服务端渲染的 SVG 与表格构成，不依赖 JavaScript。在项目、页面、命名空间、历史记录或会话视图中，顶栏搜索框仅搜索当前项目；在其他页面则会使用 FTS5 搜索全部项目（与 `memory_query(global=true)` 相同），搜索页中的“搜索范围”选择器可用于指定项目，“类型”与“层级”下拉框（`kind=` 与 `tier=`）可按对应类型或层级筛选页面。页面视图会展示标题大纲、在 `expires_at` TTL 到期后显示 `expired` 徽章，以及引用当前页和被当前页引用的页面列表；文件夹命名空间列表支持按最近更新或标题排序，每页展示 25 篇。页面树、近期活动列表和命名空间列表与搜索一致，都会隐藏 `expires_at` TTL 已过期的页面，但直接访问其 URL 仍可打开。项目页内的搜索使用与该项目 `memory_query` 相同的混合排序器，勾选“显示排序解释”（Explain ranking）后会展示每条结果的各检索流排名、RRF 贡献值、权威度与重排得分，以及各流耗时。
root 用户还可访问 `/web/workstreams`：这是一个有界、聚焦待关注项的跨项目托管工作流总览。它仅根据运行租约、退出状态与导入事件计数推导出 `active`、`interrupted`、`completed` 和 `empty` 状态，不会解析转录文本，也不会暴露检出路径、仓库指纹、租约持有者或原生会话 ID。该操作者聚合视图不会改变 `ai-memory resume` 的行为，后者仍仅在当前代码检出范围内发现工作流。root 用户还可访问 `/web/health`：查看 hook 计数器（含 429 统计）、写入队列、本地暂存队列与恢复日志、整理队列、向量嵌入器与 LLM 提供商状态（`llm_scheduler` 槽位饱和度与 `recent_runs`），以及所有失败检查项和对应的修复命令。每篇页面都链接到其历史记录（`/web/w/<ws>/<proj>/h/<path>`）：按时间倒序列出所有保存过的版本、标注已归属的写入作者，并支持任意两版本之间的统一 diff 对比（默认对比最新版本与其所替换的前一版本）。被后续写入替换的版本会保留在列表中；过期版本不会列出，且 TTL 已过期的页面不显示历史记录。项目页还会列出近期会话，点击任意会话即可打开时间线（`/web/w/<ws>/<proj>/s/<session-id>`），按顺序分页浏览该会话捕获到的观察记录，提供首页/上一页/下一页/末页链接、页码跳转框，启用 JavaScript 时还提供滑块及 `j`/`k` 快捷键逐条步进。观察记录以纯文本展示。在渲染后的页面中，`[[wiki links]]` 会转为指向目标页面的可点击链接，完整支持 `[[path]]`、`[[path|label]]`、`[[project:path]]`、`[[workspace/project:path]]` 和 `[[_global:path]]`（除非目标自带作用域，否则相对于当前页面所属项目解析；`[[_global:path]]` 始终指向默认工作区中的保留项目 `_global`）。
`[[…]]` 在围栏代码块（` ``` ` 与 `~~~` 仅能由各自的同种符号闭合）、行内代码 `` `…` `` 以及 4 空格缩进代码块内保持字面原样；方括号内的外部协议方案（`http://`、`https://`、`mailto:`、`data:`、`javascript:`、`vbscript:`、`tel:`、`file:`）同样保持原样。

若本机回环地址未配置 Bearer 令牌（例如 3.0 之前从未运行过 `ai-memory auth enable` 的旧安装），内置 Wiki 保持匿名访问。全新安装默认带有 Bearer 令牌且尚未创建人工账号，因此浏览器会弹出 Basic 认证登录框：用户名任意填写，密码填入 `<data_dir>/auth-tokens/default` 的内容。由于浏览器自行重发该凭据，不会在 Cookie 中保存令牌。一旦创建了人工密码或完成了引导初始化，这条仅限 GET 的浏览器通道会立即停用。如需人工鉴权管理，请先创建首个 root 账号（[首次创建 root 账号](install.md#first-time-root-greenfield)），并通过 `--web-ui-dir` 托管编译后的管理后台 SPA：它通过 `/auth/login` 登录，并使用 HttpOnly Web 会话加 CSRF 防护。浏览器中持久化存储 Bearer 令牌的方式依然不受支持。当旧版登录处于只读状态时，收件箱撰稿器允许为单条消息显式输入写入令牌；该令牌会在请求完成后立即清空，绝不持久化。除该收件箱操作外，`AI_MEMORY_AUTH_TOKEN` 与 `aim_` API Key 始终作为机器凭据，由 MCP、hook、交棒和工作流客户端通过 `Authorization: Bearer <token>` 请求头发送。

如需在反向代理后通过 URL 子路径托管 Web UI，可使用 `--base-path` / `--web-slug` 标志。标志语义请参阅 [`docs/frontend-api.md`](frontend-api.md#6-custom-ui-hosting-and-base-paths)，反向代理侧配置步骤请参阅 [`docs/https-via-proxy.md`](https-via-proxy.md#hosting-under-a-subpath)。

![项目列表首页，以卡片形式展示四个项目及其页面数和最近活动。](web-projects-home.png)

![项目视图，包含文件夹树、类型徽章和近期活动。](web-project-view.png)

## 检查原始 Wiki 文件

Wiki 本身就是纯 Markdown 文件加上完整的 Git 历史。

```bash
docker exec ai-memory ls /data/wiki/sessions/
docker exec ai-memory cat /data/wiki/sessions/<uuid>.md

# Open in Obsidian or any markdown viewer:
docker cp ai-memory:/data/wiki ./my-ai-memory-wiki

# Time-travel:
docker exec ai-memory git -C /data/wiki log --oneline
```

文件监听（watcher）重建索引时，会与同一 Wiki 句柄及其克隆上的单页写入和批量写入共享每页互斥锁。它会先等待加锁再读取文件，在完成 SQLite upsert 之前持续持有该锁，并在执行向量嵌入之前同时释放单页锁与全局变更守卫。不同路径的操作可以并发推进，且监听器绝不会回写页面。外部编辑器与独立构造的 Wiki 句柄不会获取这些锁；因此外部直接编辑仍可能与服务端写入或重建索引发生竞态。

## 将会话迁移至其他项目

若某场会话被错误地捕获到了其他项目下（例如切进了临时目录，或子 Agent 在别处启动），无需重组整个存储库，直接将其重新挂载到目标项目即可：

```bash
ai-memory move-session <session-id> --to my-project            # dry run
ai-memory move-session <session-id> --to my-project --confirm  # apply
ai-memory move-session --from-project tmp --to my-project --confirm
```

该会话及其观察记录、交棒、整理任务与 `sessions/<id>.md` 页面会一并迁移；有关页面处理模式、保护守卫及留存内容，请参阅 [`docs/lifecycle-ops.md`](lifecycle-ops.md#move-session)。

## 修复回填会话的时间戳

在 `backfill` 支持保留转录文件自身事件时间之前执行的回填操作，会把每条导入会话都标记为导入时刻，导致整段历史记录被拍平在同一天。重新读取本地转录文件即可修正这些时间戳：

```bash
ai-memory repair-backfill-timestamps --project my-app            # dry run
ai-memory repair-backfill-timestamps --project my-app --confirm  # apply
```

该命令按会话 ID 匹配转录文件，绝不会修改 `observations` 或 Wiki 页面，不会为仍在进行中的会话填写结束时间，也绝不会提议未来的时间戳；校验规则与精确请求/响应格式请参阅 [`docs/lifecycle-ops.md`](lifecycle-ops.md#repair-backfill-timestamps)。

## 项目整理偏好设置

当某个项目的整理产物需要稳定的风格、术语、侧重点或噪音过滤偏好时，请在该项目的 Wiki 中创建 `_prompts/consolidation.md`。例如，其正文可以要求使用葡萄牙语标题或略去例行 CI 输出。自动整理与两种手动模式均仅读取目标项目自身的这份偏好页。向 `memory_consolidate` 传入 `instructions` 会在单次调用中临时替代该页面，但不会修改原页。

该偏好页与单次传入的参数均属于不可信的项目数据。ai-memory 会对其应用已配置的脱敏清洗器、将长度限制在 2,000 字符以内，并以 JSON 编码形式放入发往 LLM 的用户消息中。两套整理系统提示词仅允许其产生建议性的风格、术语、侧重点与噪音过滤效果；该内容无法凭空增添事实、授权信息披露或工具调用，也无法覆盖数据结构、证据要求与输出规范。TTL 已过期的偏好页会被忽略。当项目不存在有效偏好页且调用未传参数时，ai-memory 不会附加任何偏好区块。

## 规则、记忆与跨项目配置画像

Agent 按明确的优先级顺序工作；每一层级只填补其上层的空白，绝不覆盖上层规定：

1. 当前对话中的用户指令。
2. 仓库规则文件：Claude Code 为 `CLAUDE.md`；对于 Codex、Devin CLI、OpenCode、Cursor、Gemini CLI、Grok Build CLI、Kimi Code、Kiro CLI 与 Command Code，通常为 `AGENTS.md`。
3. 项目记忆：项目自身的页面、`_rules/`、决策记录与踩坑记录。
4. 跨项目配置画像（profile）：用户在其他项目中一贯的偏好选择（`docs/cross-project-profile.md`）。

因此，仓库内必须严格遵守的硬性规则应写入仓库规则文件。在没有硬性规则约束的地方，Agent 会依据记忆自动衔接，而无需反复询问：优先参考项目自身页面，其次参考跨项目配置画像——这正是新项目一启动就能延续用户常用偏好的原因。适用于所有项目的通用偏好应写入配置画像（以 `scope: "profile"` 调用 `memory_write_page`），而不是复制到每个仓库的规则文件中。记忆本身依然无权授权任何操作：它只提供默认倾向，最终决策权始终归属用户与规则文件。

持久化的项目规则应当落盘到 Agent 规则文件中，而不仅仅留在 Wiki 里。

整理器会将编译后的观察记录归类为 `decision`、`fact`、`rule` 或 `gotcha`。带有 `rule` 标签的页面会被路由至 `wiki/_rules/<slug>.md`；当某条规则看起来足够长期稳定、适合写入 `CLAUDE.md` 或 `AGENTS.md` 时，`memory_lint` 会给出晋升建议。

ai-memory 绝不会擅自修改你的规则文件。lint 建议就是完整闭环：如果该规则应当每轮生效，就由你手动复制到规则文件中；如果只是临时上下文，直接忽略即可。

## 仓库原生决策记录

部分项目会将代码背后的设计考量直接保存在仓库内部：例如人工维护或借助专用 ADR 工具/MCP 服务（如 [joshrotenberg/adrs](https://github.com/joshrotenberg/adrs)）管理的 `docs/adr/` 目录，或者由 [Keep the Why](https://github.com/oliver-zehentleitner/keep-the-why) 管理的 `context/` 目录树（在 PR 中评审决策、被否决的备选方案与约束条件）。以下三条事实界定了这类仓库记录与 ai-memory 的协作边界：

1. **ai-memory 绝不修改你仓库中的文件。** 其 Wiki 存放在服务端数据目录内；所有后台任务（整理、策展、留存衰减、自动改进）仅读写 Wiki 页面。仓库内的决策记录目录完全位于 ai-memory 的写入面之外。两者并行运行即可：仓库掌握权威正式记录，ai-memory 负责跨会话记忆召回。

2. **将决策记录目录排除在捕获之外。** Agent 读取仓库中的决策记录时，会像其他文件读取一样被捕获，整理流程随后可能将其编译为 Wiki 页面——甚至生成一篇在仓库原文早已被取代后仍标着“active”的 `decisions/` 页面，且因为主题高度匹配而在 `memory_query` 中排在第一。请在 marker 文件的 `[capture]` 段中列出该目录，避免产生这类过时副本：

   ```toml
   [capture]
   ignore_paths = ["docs/adr/**"]   # or ["context/**"] for Keep the Why
   ```

   权威记录属于仓库本身；一旦仓库演进，编译出的副本立刻就会过时。具体细节与边界限制请参阅 [`docs/marker-file.md`](marker-file.md)，包括 Shell 命令路径匹配的盲区，以及如何排除 Agent 落盘到别处再重新读取的大型工具输出。

3. **标记了 `pinned: true` 的 Wiki 页面对自动化流程不可变。** 留存衰减与策展任务会跳过它们；多页整理会跳过路径指向固定页面的任何更新（并在服务端日志中记录警告；`_slots/` 维持其自身的状态/不变量机制）；自动改进的应用链路则会硬性拒绝改写它们（该提议会附带原因记录为冲突）。解除固定（unpinning）是显式的退出开关。

对于没有仓库侧决策记录的项目，决策可以直接存放在 Wiki **内部**，托管的持久化页面 Agent Skill 会引导 Agent 遵循标准写法：`decisions/<slug>.md`、ADR 结构（Status / Context / Decision / Consequences，包含被否决的替代方案）、`pinned: true`，以及通过新建替代页而非直接篡改历史来演进决策。只需让 Agent“将此记录为一条架构决策”，该技能就会接管其余步骤。这种结构化形态在 `memory_query` 中的检索效果也明显优于自由散文。

## 在仪表盘中排查 Token 用量

在分页之前，可按 UTC 时间区间、精确模型名、运行框架和会话对完整的授权账本进行筛选。起始时间（From）为闭区间，截止时间（Until）为开区间。回合与工具筛选器会将模型响应与上报的原生上下文关联起来。“回合与工具”（Turn & tools）会区分请求调用的工具、作为输入的工具结果以及同回合关联，并且共享上下文并不等同于证明某笔 Token 开销完全归属于单个工具。请同时升级原生客户端与服务端以采集这些字段。缺少来源元数据的历史记录将保持为未知状态。有关时间戳回退规则、筛选汇总与采集前置条件，请参阅 [功能指南](features.md#token-统计与排查)。

在 `/web` 中打开某个项目并切换到 **Token 用量** 标签页。升级后的原生 Claude Code 与 Codex hook 会在 `post-tool-use`、`stop`、`pre-compact` 和 `session-end` 时上报实测响应 Token 用量。服务端会在数据到达时实时落库，包括会话仍在进行期间。面板与会话总计每 10 秒自动刷新一次。要启用采集，除了升级服务端外，还须升级每台运行 Agent 机器上的原生客户端。

Pi 会在 `agent_end` 与 `session_shutdown` 时发送累计会话总量。请同时升级服务端与客户端二进制文件，运行 `ai-memory install-hooks --agent pi --apply`，然后在现有 Pi 会话中执行 `/reload`。该扩展读取已保存的记录条目，因此重载、恢复会话或重复上报都不会重置或重复统计总量。新增输入（fresh input）、输出、缓存读取（cache reads）和缓存写入（cache writes）均分开统计；缺失的用量保持为未知。只要 Pi 记录了上下文压缩、分支摘要、缓存预热及嵌套工具调用的用量，也会一并计入。

这些总计遵循 Pi 的 `/session` 计费口径：涵盖会话内的所有条目，包括已放弃的分支以及复制到分支（fork）中的历史记录。因此，fork 会话的总量包含继承来的历史用量，而不仅仅是分叉之后产生的开销。Pi 目前**尚未**向 Token 用量账本发送逐条响应记录；因此可能会看到会话总量与覆盖率已有数据，而响应明细表为空。

OpenCode 2 生成的插件（`ai-memory install-hooks --agent opencode --apply`）会从助手响应更新与原生步骤完成事件中采集实测用量，并在 `stop` 与 `session-end` 时上报，按原生助手消息 ID 在流式更新与插件重载之间去重。Antigravity CLI 通过观测其 `statusLine` 载荷上报累计会话总量（`ai-memory install-hooks --agent antigravity-cli --apply`），在本地缓存实测的 `total_input_tokens` 与 `total_output_tokens`，并在 `stop` 与 `session-end` 时附带上报，同时完整串接保留用户原有的 `statusLine` 命令（卸载时自动恢复）。当 hook 没有实测状态栏快照时（例如在 Editor/ACP 会话中），`stop` 会直接从当前对话的转录文件中读取实测总量。它对每次已完成的规划器响应或实测压缩检查点各计数一次，并将新增输入、缓存读取、缓存写入和输出分开统计。只要任一份转录副本在 hook 的读取上限以内，都可用来提供总量。缺失的计数器以及上下文窗口百分比无法用来推算会话总量。

仪表盘上的指标卡片同时也是导航控件。工作区卡片会按所选指标对项目列表排序，其中 **进行中会话**（Open sessions）还会筛选出包含未结束会话的项目。项目卡片会直接打开对应的 **Agent**、**会话列表**、**知识库** 或 **Token 用量** 标签页。**已采集事件**（Captured events）按事件数对会话排序，**进行中会话** 则将表格筛选为未结束的会话。在单个 Agent 页面上，Token 与调用次数卡片会直接跳转至已按该框架预筛选好的项目响应账本。

每条响应按原生身份标识去重，因此部分流式更新只会抬高既有计数器，而不会重复计入同一响应。新增输入不包含缓存读取。搜索、异常信号筛选与最近排序均在分页选取每页 50 行之前作用于全部已采集响应。翻页链接会保留这些筛选条件，且搜索结果与总计保持独立。每条响应都链接回所属会话，并展示模型、输入、输出、缓存与总 Token 数。当至少存在 5 条响应记录时，面板会对上下文达到 100,000 Token 及以上、输出达到 20,000 Token 及以上，以及单次超过该项目已采集响应均值 3 倍的记录打出标记。这些标记仅作排查线索，既不代表确认故障，也不是金额费用估算。

实时提取以有界的 4 MiB 批次向前读取，每次事件最多上报 256 条响应。位于客户端数据目录下的读取游标仅在本地持久化入队成功后才向前推进。后续 hook 会继续处理任何积压记录（包括位于先前字节窗口之外的记录），且重复响应仍会保持去重。大批量积压需要经过多次事件才能排空，不再触发后续 hook 的会话不会自行排干其转录文件。尚未写完的不完整行会等待补全，超过 4 MiB 的单行会按有界分块跳过。文件截断或检查点内容变化会触发重新扫描。请务必升级每台 Agent 机器上的原生二进制文件，因为只升级服务端不会改变客户端转录采集行为。报告仅在 Agent 写出用量后出现；缺失、已删除或不受支持的格式记录保持为未知。

账本仅保留计数指标、响应与模型标识，以及上报时的有界原生回合、响应时间与工具引用，不包含提示词正文、工具参数与工具输出。模型与工具标签会在应用长度截断之前先经过脱敏清洗，私有或畸形的上下文标识符会被直接拒绝。项目权限校验与会话所有者过滤均在排序或聚合之前执行。会话结束总量仍保留作为历史数据的兜底来源。

顶栏的 **浅色 / 深色 / 跟随系统**（Light / Dark / System）切换会将偏好保存在浏览器中。“跟随系统”会实时响应操作系统主题切换，手动选择则会覆盖跟随状态。

### 浏览 Agent 与会话

工作区侧边栏在桌面端与移动端均提供通往项目列表、收件箱、工作流、知识图谱、学习审核与服务健康的导航入口。项目卡片展示已记录的运行框架，并支持按名称、进行中会话或排队消息进行筛选。所谓“进行中会话”仅表示尚未记录结束事件，并不意味着对应 Agent 仍在在线运行。

项目标签页每次展示一个分区：**概览**（Overview）汇总采集状态与待处理消息，**Agent** 按运行框架分组统计，**Token 用量** 用于排查响应开销，**会话列表**（Sessions）列出近期会话，**知识库**（Knowledge）浏览已保存的 Wiki 页面。当前选中的标签页保存在 URL 中（例如 `?tab=agents`），因此刷新页面、分享链接以及浏览器前进/后退都会停留在同一分区。原有的分区书签（如 `#agents`）依然会自动打开对应标签页。标签栏支持键盘 Left/Right、Home 与 End 导航，并在窄屏下自动换行。**收件箱**（Inbox）与 **链接图谱**（Link graph）以独立视图打开。

在 **Agent** 分区中，每张 Agent 卡片会汇总跨会话的上报用量，并标明共有多少场会话上报了数据。点击“查看会话”（Explore sessions）可分页浏览单个框架下的所有会话，点开任一会话即可查看其响应账本与已采集事件时间线。缺失的用量保持为未知。由于历史遗留数据可能只存在会话总量而没有单条响应记录，因此覆盖率与已采集调用次数会分开显示。

响应明细表支持按模型、Agent 或响应检索，按排查信号筛选，并按 Token 用量或采集时间排序。这些操作均在按每页 50 行分页之前作用于当前范围内的全部已采集响应。当页面处于可见状态时，项目与会话用量每 10 秒刷新一次，同时完整保留当前筛选条件与键盘焦点。

### 在浏览器中协同工作

**收件箱**（Inbox）按每页 50 条列出选定项目收到和发出的消息，查看操作不会认领消息。收件视图默认打开待处理消息，切换“全部消息”（All messages）或“已领取”（Collected）可查看历史记录。翻页链接会保留当前选中状态。“等待 Agent 领取”（Waiting for agents）汇总你拥有访问权限的每个工作区与项目的真实排队计数与邮箱直达链接。页面默认打开存在排队消息的项目，主标题标明当前邮箱归属。侧边栏在页面可见时每 10 秒刷新待处理计数，点击其中的项目链接会直接打开“等待领取”（Awaiting collection）视图。消息被领取后会移出计数。该计数表示队列待处理状态，而非人工阅读的已读/未读状态。“消息状态”（Message state）在分页前按状态筛选历史记录。点击通知查看消息不会认领邮件。展开任意一行即可阅读其纯文本正文。点击 **新建消息**（New message）时，可从可见项目中已有会话记录的 Agent 里选择来源项目与目标接收框架。发送消息要求同时具备来源项目与目标项目的写权限，并会经过已配置的脱敏清洗器与消息准入策略校验；浏览器会话复用现有的 CSRF 防护检查。处于排队中的消息提供 **编辑**（Edit）按钮：在修改主题或正文期间，该消息会暂时移出队列；保存或放弃修改后会回到其原位。已被 Agent 领取的消息无法编辑。

排队中的请求不会自动拉起 Agent。目标框架会在下次检查收件箱时领取该消息，“已领取”仅记录认领动作完成，并不代表任务已成功执行。静态 MCP 客户端须在 `memory_message_pop` 的 `agent` 参数中传入自身框架标识。参见 [Agent 消息通信](agent-messaging.md)。

整体导航与下钻交互借鉴了 [Grafana](https://grafana.com/docs/grafana/latest/visualizations/dashboards/build-dashboards/best-practices/) 的“从总览到细节”思路，以及 [Langfuse](https://langfuse.com/docs/observability/features/sessions) 文档中的会话分组方式。它们仅作为交互设计参考；内置界面本身仍是基于 Cargo 构建的 HTML 与 CSS，仅辅以少量原生 JavaScript 增强交互。
