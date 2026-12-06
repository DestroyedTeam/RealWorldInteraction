# RWI 自治演化、实战遥测、竞品雷达与独立终审治理体系（v1.0）

> 生效日期：2026-12-07 | 适用范围：Real World Interaction（`DestroyedTeam/RealWorldInteraction`，深耕 **macOS + Windows** 双端）
> 架构基线：严守 [AGENTS.md](../../AGENTS.md) 与 [ADR 0002](../adr/0002-headless-control-infrastructure-review.md)（纯 Rust + 原生 OS FFI、零隐藏脚本桥接、平台无关 `rwi-mcp`、身份/租约/不可重放与仅排除微信红线）。

---

## 1. 三权分立的 3-Track 定时治理架构

为避免单条定时任务上下文膨胀、配额浪费以及“自己写代码自己盖章”的盲区，RWI 的长期维护拆分为 **3 条职责与频率严格隔离的 T3 Scheduled Task**，并在 `work/governance/`（已列入 `.gitignore`，绝不污染 Git 工作区）持久化运行状态与增量水位：

| 轨道 | Scheduled Task 名称 | 周期与运行方式 | 核心职责 | 写权限边界 |
| --- | --- | --- | --- | --- |
| **Track A** | **RWI 实战遥测与 GitHub Issues 巡检官** | 每 **8 小时**（`everyMs: 28800000`）· 独立专用线程 + `freshSession` | 1) 巡检 GitHub Issues；2) 增量采集本机全部 AI Harness 真实 RWI 调用日志与会话反馈；3) 10 维量化诊断与逃逸归因；4) 去重后仅对真实 P0/P1/高频 P2 问题派单给 Mac/Win Session | 只读源码与日志；仅写 `work/governance/` 与派单通知；**不直接改产品代码** |
| **Track B** | **RWI TOP 10 电脑操控竞品情报与能力补齐官** | 每 **13 小时**（`everyMs: 46800000`，与 8h/12h 互质错峰）· 独立专用线程 + `freshSession` | 深耕 **macOS / Windows** 双端（不分散至移动端/Linux），追踪全球 Top 10 Computer Use 竞品与新晋黑马的优缺点与真实 Issue 坑点，执行「查漏补缺 + 取优融合」评估并按 ROI 派发工程提案 | 只读源码 + 联网调研；仅写 `work/governance/` 与高 ROI 提案派单；**不直接改产品代码** |
| **Track C** | **RWI 长期独立冷静终审官（Independent Chief Auditor）** | 每 **12 小时**（`everyMs: 43200000`，另支持交付后随时手动触发）· 独立专用线程 + `freshSession` | 保持严格对抗与怀疑姿态，独立构建并持续演进 [independent-audit-rubric.md](independent-audit-rubric.md) 审查体系；对 Mac/Win Session 的新合入 PR、生产部署与自验结论执行 8 维独立终审并给出 `APPROVE` / `APPROVE_WITH_CONDITIONS` / `REJECT` 裁决 | **严禁修改产品源码或放宽测试**；可演进审查标准文档（提 PR/交由人审或记录至审查台账）；不通过直接打回 Mac/Win Session |

---

## 2. Track A：多 Harness 实战遥测与 10 维诊断规范

### 2.1 本机已验证的数据源清单（全部只读 + 增量水位扫描）

1. **GitHub 仓库 Issues & PRs**：`DestroyedTeam/RealWorldInteraction`（`list_issues` + `gh issue list --state all`）。
2. **T3 Code & Antigravity**：
   - 跨项目线程列表 `t3_thread_list(allProjects=true)` 与 `t3_thread_read`（重点关注**非 RWI 开发线程**里的真实日常使用任务，例如卸载软件、办公自动化、调试其他项目等）。
   - Antigravity 会话日志：`~/.t3/userdata/providers/antigravity/*/antigravity-acp/brain/*/.system_generated/logs/transcript.jsonl`。
   - T3 运行日志：`~/.t3/userdata/logs/`（必要时只读查询 `~/.t3/userdata/statev2.sqlite`）。
3. **Claude Code / Claude Desktop**：`~/.claude/projects/*/*.jsonl`（及 `~/Library/Application Support/Claude/logs/` 如有）。
4. **Codex**：`~/.codex/sessions/`（及 `~/.codex/log/` 如有）。
5. **Nexus AI Harness（开发中）与跨 Harness 记忆系统**：
   - `~/Library/Application Support/dev.nexus.harness/`
   - `nms search "computer_"` / `nms sessions` / `~/.nexus-memory-system/canonical.sqlite`（已聚合 ChatGPT / Codex / Claude / T3 / Antigravity / Nexus 跨端会话）。
6. **RWI 生产运行日志**：
   - macOS Agent：`~/Library/Application Support/RealWorldInteraction/agent-mac-v1/rwi-agent.log`、`rwi-agent.stderr.log`。
   - 只读健康探针（不抢焦、不截图、不动微信）：可选 `computer_targets` 核对双端在线状态与 macOS 4/4 TCC。

### 2.2 强制 10 维分析矩阵

每次巡检必须对增量时间窗内的真实 RWI 调用统计并分析以下 **10 个维度**：

1. **成功率（Success Rate）**：按工具（`discover` / `attach_window` / `bind_window` / `snapshot` / `controls` / `click` / `type_text` / `set_text` / `batch` / `live` 等）与平台（macOS / Windows）分列的 `isError` 比例。
2. **首跳命中率（First-Try Grounding Rate）**：首次 `discover` / `attach_window` / `controls` 即命中目标窗口/控件的比例与平均重试次数。
3. **错误码分布与根因聚类（Fault Taxonomy）**：统计高频错误码（如 `window_epoch_changed`、`stale_reference`、`ax_hit_not_stable`、`occluded`、`window_not_discovered`、`invalid_arguments`）并聚类到具体源码路径。
4. **弃用/降级逃逸率（Fallback / Escape Rate — 最高信号指标）**：识别 Agent 在调用 RWI 失败或耗时过高后被迫降级到 `osascript` / `AppleScript` / `cliclick` / `PowerShell` / 原生 Shell 绕过的案例（此类案例自动标为 **P0/P1**）。
5. **端到端耗时与延迟分位（Latency P50 / P95 / Max）**：单步墙钟时间与 `device_call_wall.elapsed_us` 退化趋势。
6. **效率与 Token/步数开销（Step & Payload Efficiency）**：完成一个真实桌面子任务的平均调用次数、分页遍历浪费、响应体积膨胀情况。
7. **前后台兼容性与防打扰（Background vs Foreground Parity）**：后台执行成功率、被迫升前台比例、是否发生抢焦/误弹 Live 面板/残留进程。
8. **稳定性、权限与生命周期健康（Stability & Session/TCC Health）**：Agent 崩溃/重启、Socket 断连、macOS 4/4 TCC 漂移、Win11 Session 1 断线。
9. **跨应用框架摩擦热力图（Framework Friction Map）**：按应用类型归类痛点（AppKit / SwiftUI / Catalyst / Electron / Chromium / Qt / Flutter / Java / Win32 / WinUI3 / WPF / UWP / 系统弹窗与菜单栏）。
10. **易用性与 Schema 契约摩擦（Ergonomics & Contract Friction）**：模型反复传错参数、对错误提示无法自愈、工具描述诱导错误调用等。

---

## 3. Track B：全球 TOP 10 电脑操控竞品雷达（深耕 macOS & Windows）

### 3.1 追踪范围与边界

- **平台聚焦**：**仅深耕 macOS 与 Windows** 桌面操控，明确忽略纯移动端（iOS/Android）或纯 Linux 专属方案，避免稀释工程焦点。
- **核心对标池（全球 Top 10 + 动态黑马席位）**：
  1. **Anthropic Claude Computer Use / Claude Desktop Cowork**
  2. **OpenAI ChatGPT Computer Use / Operator / Codex CUA**
  3. **TryCua (`trycua/cua` — Computer SDK / Lumier / Lume)**
  4. **Microsoft UFO² / OmniParser / Windows Agent Arena**
  5. **ByteDance UI-TARS / UI-TARS-Desktop**
  6. **Mediar Terminator / Screenpipe (`mediar-ai/terminator`)**
  7. **Simular Agent S / Agent S2 (`simular-ai/Agent-S`)**
  8. **Peekaboo / macOS Native MCP & OS-Copilot / OpenInterpreter**
  9. **Google Project Mariner / Gemini Computer Use**
  10. **动态新晋黑马席位**（GitHub Trending / HN / ArXiv / OSWorld 榜单新进 Top 10 的 macOS/Windows 电脑操控开源项目或商业更新）

### 3.2 双向情报漏斗（「查漏补缺 + 取优融合」）

1. **查漏补缺（Competitor Failure Audit）**：检索 Top 10 竞品近期高赞 GitHub Issues、讨论区投诉与复盘（如 Electron AX 失灵、多屏高 DPI 偏移、后台键鼠被吞、模态弹窗卡死、Token 爆炸、延迟过高、权限失效），逐一核对 RWI 当前代码与 [implementation-status.md](../product/implementation-status.md)，检查 RWI 是否存在同类隐患。
2. **取优融合（Strengths & Primitives Harvest）**：提炼竞品真正领先的设计/原语/交互体验/基准突破，按三道硬门槛打分（1–5 分）：
   - **macOS/Windows 实战收益（Impact）**
   - **与 ADR 0002 / 纯 Rust 安全契约的兼容性（Architecture Fit）**（凡依赖 Python/PowerShell/AppleScript 隐藏桥接或绕过身份/租约校验的方案必须重写为纯 Rust 原生实现，或直接拒绝）
   - **相对 RWI 现状的增量新意（Delta）**
3. **派单门槛**：仅当综合评定为 `ADOPT` 或 `GAP_FIX` 且评分 **>= 4/5**、且未在 `work/governance/ticket-ledger.json` 重复登记时，才派发 `RWI-PROP-YYYYMMDD-NNN` 给 Mac/Win Session；所有结论必须附**一手出处 URL 与 RWI 本地源码路径对比**，严禁凭记忆编造。

---

## 4. 派单路由、防刷屏与熔断规则

### 4.1 目标 Session 路由表

| 角色 | T3 Thread ID | 说明 |
| --- | --- | --- |
| **Mac 端研发与主控 Session** | `c1f46ab0-b458-5dd9-b2f0-8186801355c3` | 负责 `rwi-core` / `rwi-mcp` / `rwi-agent` / `rwi-macos`、跨端协议对齐、PR 合入与 Mac 生产部署 |
| **Win 端研发与验证 Session** | `85a42517-fc56-5723-bfde-0fa4ece29a67` | 负责 `rwi-windows`、Win11 ARM64 构建部署与真机验收 |
| **独立冷静终审官（Track C）** | 由 Track C 首次运行自动绑定独立持久线程 | 负责交付后独立复审、对抗测试与审查体系演进 |

### 4.2 韧性派单回退（容错 `thread_not_sendable`）

- 派单时调用 `t3_thread_send(threadId=..., mode="queue", message=...)`（用 `queue` 避免粗暴打断正在进行的开发回合）。
- 若向 Win 端 Session（`85a42517-fc56-5723-bfde-0fa4ece29a67`）发送返回 `thread_not_sendable`（如工作区嵌套目录冲突），**绝不静默丢单**：立即将完整 Win 端待办工单追加写入 `work/governance/dispatch-queue-win.md`，并在派发给 Mac 端 Session 的消息中显式标注 `[WIN_DELIVERY_QUEUED]`，确保双端消息零丢失。

### 4.3 防刷屏、去重与隐私红线

1. **零事件零打扰**：若本次巡检无新 `P0`/`P1`/复发 `P2` 问题、无新 GitHub Issue、无 `>=4/5` 竞品提案，仅更新 `work/governance/` 报告与水位，**不向 Mac/Win Session 发消息**。
2. **工单去重与 24h 冷却**：所有问题/提案登记唯一 ID（`RWI-TICKET-YYYYMMDD-NNN` / `RWI-PROP-YYYYMMDD-NNN`）与根因指纹（`fingerprint`）；相同未关闭指纹 24 小时内不重复派单（除非严重度升级为 `P0`）。
3. **隐私脱敏**：遥测报告严禁摘抄用户聊天隐私正文、API Key、密码、Cookie、私有路径中的敏感内容，仅保留工具名、错误码、耗时、应用类别与脱敏复现条件。
4. **绝对红线（仅排除微信）**：任何巡检、复现与独立终审均**绝对禁止启动、附加、截图或点击 `WeChat.app` / `WeChat.exe` / `Weixin.exe` / `企业微信`**。
5. **模型路由遵守天梯**：任何定时任务若需派发 SubAgent（如深度代码审计、大批量日志扫描），必须先读 `~/.config/magpie-stack/model-ladder.md`，显式指定 `providerInstanceId` / `model` / `target.options`（重度审查优先订阅制主力 `antigravity:claude-opus-5-5` 或 `magpie-codex:codex/gpt-5.6-luna`，大批量日志摘要优先 `antigravity:gemini-4-hydrogen` 或低成本池，绝不留空默认）。
