# RWI AI 友好表示与通信格式补充研究报告（2025–2026 现代模型分层、27 工具跨生态全景、应用兼容性矩阵与三层渐进披露规范）

- **Document ID**: `RWI-RESEARCH-20261214-AI-FORMAT-SUPPLEMENT`
- **Date**: 2026-12-14
- **Companion Report**: `docs/research/2026-12-13-ai-friendly-rwi-wire-format-research.md` (`RWI-RESEARCH-20261213-AI-FORMAT`)
- **Scope & Safety Boundary**: 严格只读调研（未修改仓库内任何 Git 跟踪文件，未触碰实机 GUI / VM / 微信 / 其他 T3 线程）；所有结论均附一手出处（官方最新文档、arXiv/ICLR 论文、公开排行榜 JSON、仓库代码精确文件路径与行号）。
- **Codebase Baseline**: `DestroyedTeam/RealWorldInteraction` (`crates/rwi-core`, `crates/rwi-mcp`, `crates/rwi-macos`, `crates/rwi-windows`)

---

## 执行摘要（Executive Summary）

本补充报告在首份报告（`RWI-RESEARCH-20261213-AI-FORMAT`）实测“双通道 `structuredContent` 冗余 + 64 字符 SHA-256 句柄消耗 41.4% token”的基础上，依据治理决策层的四项深化要求完成系统补强：

1. **严格锚定 2025–2026 现代活跃模型分层，正式淘汰 2023–2024 过时小模型约束**：`StructEval`（ICLR 2026 Journal Track，2026-10-22 榜单）与 `Improving Agents` / `LDF 2026` 实证显示，2025–2026 轻量级模型（`Qwen3-4B/8B`、`GPT-5.4 nano`、`Gemini 2.5/3.1/3.8 Flash[-Lite]`、`GLM-5.3-Flash`、`DeepSeek-V4-Flash`、`Mistral Small 4`）的结构化理解与生成能力较 `Phi-3-mini` / `Llama-3-8B` / `GPT-3.5-turbo` 已跃升 **+15~40 pp**。RWI 格式设计**不应为已淘汰老旧模型支付工程税**；但对现代轻量至旗舰三档模型而言，**非均匀/嵌套 UI 场景下的语法自然度（零 prompt tax）与句柄极简度**仍是决定首轮命中率与总 token 消耗的核心杠杆。
2. **跨 4 大生态 27 款自动化工具横向全景调研**：覆盖 **Desktop OS（10 款）**、**Browser/CDP（7 款）**、**Android Mobile（5 款）**、**iOS Mobile 与视觉驱动（5 款）**（含 2026-11 微软官方 `winapp ui`、`Chrome DevTools MCP`、Callstack `agent-device`、`DroidRun/Mobilerun` 91.4% AndroidWorld、`cameroncooke/AXe`、`Maestro MCP`、`WebClaw`、`Midscene.js` 等），提炼出跨生态趋同的 **5 条黄金设计定律**。
3. **真实应用无障碍树兼容性 4 级分层矩阵 + RWI 代码库实证**：逐行核验 `rwi-core`、`rwi-mcp`、`rwi-macos`、`rwi-windows` 的真实实现，系统刻画从 **Tier 1 原生黄金层**、**Tier 2 懒加载+包装节点汤**、**Tier 3 半残/易失直绘层**（以微信 Windows `4.1.8.107` vs `4.1.13.12` `WM_GETOBJECT=0` 及 Flutter Desktop 为典型业界样本）到 **Tier 4 纯黑盒画布/游戏/RDP/UAC** 的表现差异与 RWI 现有防护边界。
4. **解决“信息密度 vs 极简主义”矛盾——vNext 三层渐进披露（L1/L2/L3）与防撞墙规范**：提出**稀疏状态标注（常态省略、异常/活跃态永不隐藏）**，剖析过度极简的 **4 大反模式**，给出 **L1 默认语义折叠树 → L2 失败自动诊断卡（含祖先可调用提示与遮挡归因）+ 4 通道按需下钻 → L3 诚实视觉坐标回退（为后续本地视觉感知/伪语义树预留隔离命名空间 `f1:vN`）** 的完整协议规范，并以**扁平短句柄输入**（`attach_window(window="dw2")`、`click(ref="f1:e14")`）彻底终结 226 字符高熵哈希反查灾难。

---

## 1. 现代活跃模型分层（2025–2026）与前沿格式基准实证

### 1.1 明确设计基线：为何排除 2023–2024 老旧小模型

在 RWI vNext 通信格式设计中，我们明确确立**现代基线原则**：**不为发布超过 1.5–2 年的老旧小模型（如 `GPT-3.5-turbo`、`Llama-3-8B` / `Llama-3.1-8B`、`Phi-3-mini-128K`、`Qwen2.5-7B`）妥协协议表达力或支付额外工程成本**。原因不仅来自产品生命周期判断，更直接得到 `StructEval` 2026-10-22 统一重评榜单（2,035 题 × 18 种结构化格式）的量化印证：

| 时代与分层 | 代表模型（一手实测条目） | 发布日期 | 参数规模 | `StructEval` Overall | `T · Gen`（文本生成） | `T · Conv`（格式转换） | 工程决策结论 |
|---|---|---|---:|---:|---:|---:|---|
| **已淘汰基线（2024）** | `Phi-3 mini 128K` | 2024-04-23 | 3.8B | `40.79%` | `47.39%` | `29.78%` | ❌ **排除出设计约束** |
| **已淘汰基线（2024）** | `Llama 3 8B Instruct` | 2024-04-18 | 8B | `51.59%` | `49.18%` | `53.65%` | ❌ **排除出设计约束** |
| **已淘汰基线（2024）** | `Qwen2.5 7B Instruct` | 2024-09-19 | 7.6B | `53.11%` | `63.76%` | `45.54%` | ❌ **排除出设计约束** |
| **已淘汰基线（2024）** | `Llama 3.1 8B Instruct` | 2024-07-23 | 8B | `61.77%` | `60.22%` | `71.26%` | ❌ **排除出设计约束** |
| **现代轻量/极速档（2025–2026）** | `Qwen3 4B` | 2025-04-29 | 4B | **`67.04%`** | `64.95%` | `81.13%` | ✅ **现代底线（开源端侧）** |
| **现代轻量/极速档（2025–2026）** | `Qwen3 8B` | 2025-04-29 | 8.2B | **`67.47%`** | `66.54%` | `75.79%` | ✅ 活跃轻量档 |
| **现代轻量/极速档（2025–2026）** | `GPT-5.4 nano` | 2026-03-17 | Closed | **`69.75%`** | `81.79%` | `77.28%` | ✅ 活跃轻量档 |
| **现代轻量/极速档（2025–2026）** | `Qwen3 30B-A3B Instruct` | 2025-07-30 | 30.5B (3.3B act) | **`71.63%`** | `73.14%` | `72.96%` | ✅ 活跃轻量 MoE |
| **现代轻量/极速档（2025–2026）** | `Gemini 2.5 Flash-Lite` | 2025-07-22 | Closed | **`72.00%`** | `81.60%` | `72.79%` | ✅ 活跃轻量档 |
| **现代轻量/极速档（2025–2026）** | `Mistral Small 4` | 2026-03-16 | 119B (6.5B act) | **`72.45%`** | `80.60%` | `78.44%` | ✅ 活跃轻量 MoE |
| **现代轻量/极速档（2025–2026）** | `Qwen3.5 9B` | 2026-03-02 | 9B | **`73.03%`** | `78.73%` | `81.03%` | ✅ 活跃开源端侧 |
| **现代轻量/极速档（2025–2026）** | `GPT-4.1 mini` | 2025-04-14 | Closed | **`76.06%`** | `93.43%` | `75.84%` | ✅ 活跃极速主力 |
| **现代轻量/极速档（2025–2026）** | `GLM 5.3 Flash` | 2026-08-25 | 320B (18B act) | **`76.18%`** | `93.76%` | `76.16%` | ✅ 活跃极速 MoE |
| **现代轻量/极速档（2025–2026）** | `DeepSeek V4 Flash` | 2026-04-24 | 284B (13B act) | **`78.30%`** | `91.94%` | `81.21%` | ✅ 活跃极速 MoE |
| **现代轻量/极速档（2025–2026）** | `MiMo V2.6 Flash` | 2026-09-22 | 309B (15B act) | **`79.64%`** | `92.30%` | `80.79%` | ✅ 活跃极速 MoE |
| **现代轻量/极速档（2025–2026）** | `Gemini 3.8 Flash` | 2026-09-02 | Closed | **`80.59%`** | `93.87%` | `78.23%` | ✅ 活跃极速主力 |
| **现代轻量/极速档（2025–2026）** | `Gemini 3.1 Flash-Lite` | 2026-03-03 | Closed | **`81.17%`** | `93.14%` | `77.39%` | ✅ 活跃极速主力 |
| **现代中高端档（2025–2026）** | `DeepSeek V3.2` / `Kimi K2.5` | 2025-12 / 2026-01 | 685B / 1000B (32B act) | `75.52%` / **`77.27%`** | `84.56%` / `91.89%` | `72.82%` / `72.39%` | ✅ 活跃中高端主力 |

*数据来源：[StructEval Official Leaderboard JSON](https://tiger-ai-lab.github.io/StructEval/static/data/leaderboard.json)（2026-10-22 更新，完整 2,035 样本；论文 Yang et al., [arXiv:2505.20139](https://arxiv.org/abs/2505.20139), ICLR 2026 Journal Track）。*

**三档现代目标画像（RWI vNext 唯一服务对象）**：
- **Tier A — 现代轻量/极速档（Fast/Lite Executors）**：`GPT-5 Nano` / `GPT-5.4 nano`、`GPT-4.1-mini`、`Gemini 2.5/3.1/3.8 Flash[-Lite]`、`Qwen3-4B/8B/30B-A3B`、`Qwen3.5-9B`、`Qwen4-35B-A3B`、`GLM-5.3-Flash`、`DeepSeek-V4-Flash`、`MiMo-V2.6-Flash`、`Mistral Small 4`。特点：高吞吐低成本，但对**非预训练生僻格式（TOON/TRON）**、**宽表位置偏移（CSV）**、**超长高熵哈希拷贝**及**嵌套结构噪声**仍然高度敏感。
- **Tier B — 现代中高端主力档（Daily Coding & GUI Agents）**：`Claude Sonnet`、`GPT-6.1/6.3`、`Gemini 4 Hydrogen/Carbon`、`Kimi K2.5/K3`、`MiniMax M3/M4`、`DeepSeek-V3.2`。特点：语法容错极强，核心瓶颈变为**多轮长上下文膨胀（Context Rot）**、**复杂应用树噪声**与**工具参数摩擦（Schema Friction）**。
- **Tier C — 现代旗舰档（Orchestrators & Hardest Reasoning）**：`Claude Opus`、`GPT-6.3 Astra`、`Gemini 4 Neon`。特点：单步推理几乎不受常规格式扰动，但每 1K 无效 wire token 均直接转化为高昂 API 成本、首字延迟（TTFT）和跨多步长程规划中的注意力稀释。

### 1.2 六大 2025–2026 权威基准实证综合

| 研究 / 基准（一手来源） | 测试对象与规模 | 核心量化发现 | 对 RWI 通信格式的直接裁决 |
|---|---|---|---|
| **1. Improving Agents — Nested & Tabular & TOON Re-eval**（2025-09/10，[Nested](https://www.improvingagents.com/blog/best-nested-data-format/) / [Tabular](https://www.improvingagents.com/blog/best-input-data-format-for-llms/) / [TOON](https://www.improvingagents.com/blog/toon-benchmarks)） | `GPT-5 Nano`、`Gemini 2.5 Flash-Lite`、`GPT-4.1-nano`；各 1,000 题（6–7 层嵌套 / 1,000 行表格） | • **嵌套数据**：`GPT-5 Nano` 上 **YAML `62.1%`（42.5K tok）> Markdown `54.3%`（38.4K tok）> JSON `50.3%`（57.9K tok）> XML `44.4%` > TOON `43.1%` 垫底**；`Gemini 2.5 Flash-Lite` 同样 **YAML `51.9%` > Markdown `48.2%` > JSON `43.1%`**。<br>• **表格数据**（`GPT-4.1-nano`）：**Markdown-KV `60.7%` > XML `56.0%` > INI `55.7%` > YAML `54.7%` > JSON `52.3%` > MD-Table `51.9%` > TOON `47.5%` > JSONL `45.0%` > CSV `44.3%`**。 | 桌面 UI 是典型的**嵌套 + 稀疏属性结构**。缩进文本/YAML-Markdown 路线在现代轻量模型上同时实现**更高准确率（+8.8~11.8 pp）与更低 token（-27~38%）**；纯位置分隔的 CSV 与 TOON 在嵌套/稀疏场景中显著退化。 |
| **2. LDF 2026 Research Notes**（2026-10-17，[ldflabs.org/docs/research/](https://ldflabs.org/docs/research/)）及所引 2026 arXiv 论文 | 12 类真实数据集实测（`o200k_base`）+ 文献综述：`McMillan (arXiv:2602.05447)`、`Matveev (arXiv:2603.03306)`、`Notation Matters (arXiv:2605.29676)` | • **TOON 对紧凑 JSON 的 `o200k` token 比**：均匀平表 `0.65×`，但在**嵌套订单 `1.08×`、稀疏事件 `1.22×`、混合类型 `1.33×`、深层嵌套 `1.82×`**——TOON 在不规则结构上反而比紧凑 JSON 更贵！<br>• **字节 ≠ Token**：同数据 `bytes/token` 差异高达 40%（JSON `2.98` vs TOON `2.14`）；`Claude Opus 4.7+/5.x` 新分词器比旧版多 ~30% token，`tiktoken` 会低估 Claude JSON token 约 15–27%。<br>• **Prompt Tax 与多轮崩塌**：`Matveev (2026)` 证实输出端 JSON 一击命中最高，TOON 存在说明税；`Kutschka & Geiger (arXiv:2605.29676)` 在 BFCL/MCPToolBenchPP 证实 TOON 使多轮工具调用准确率降 **`-9 pp`** 且破坏并行工具调用；`McMillan (arXiv:2602.05447)` 9,649 次运行证实生僻紧凑格式诱发额外检索重试，**总 token 反而上升**。 | **一锤定音驳回 TOON/TRON 作为 RWI 输出格式**；同时确立**读写不对称定律**：<br>• **工具输入（LLM → RWI）**：保持 JSON Schema（预训练 + 受限解码最强）；<br>• **工具输出（RWI → LLM）**：必须采用**零 prompt tax、预训练高频的缩进语义大纲**，且所有压缩收益必须按多模型分词器（`o200k` + Claude 估算）双校验。 |
| **3. TOON Official Benchmark v4.4**（[github.com/toon-format/toon](https://github.com/toon-format/toon)） | 244 检索题 × 4 款现代模型（`claude-haiku-4-5`、`gemini-3.6-flash`、`gpt-5.4-nano`、`grok-4.5`） | 混合赛道：TOON `72.2% ± 2.8%`（2,474 tok）vs Compact JSON `69.0% ± 2.9%`（2,892 tok）vs Pretty JSON `71.4% ± 2.8%`（4,308 tok）；作者在 README 明确承认 95% CI 重叠，且在“When Not to Use TOON”中明言**深层嵌套与半均匀数据不适用 TOON**。 | 即使是 TOON 作者自己的数据，也仅在 100% 均匀平表上成立；RWI 控件树 90% 节点缺失 `value`/`disabled`/`expanded`/`occluded`，属于最典型的**稀疏异构树**。 |
| **4. StructEval**（ICLR 2026，[arXiv:2505.20139](https://arxiv.org/abs/2505.20139)，2026-10-22 榜单） | 2,035 任务 × 18 格式 × 30+ 现代模型 | 现代 Flash/Mini 模型在文本结构生成（`T·Gen`）普遍达 **`80–94%`**，但在跨格式心智转换（`T·Conv`）普遍低 **`10–20 pp`**（如 `GPT-4.1 mini` `93.43% → 75.84%`，`GLM 5.3 Flash` `93.76% → 76.16%`，`Kimi K2.5` `91.89% → 72.39%`）。 | **绝不要让模型在工具返回与工具入参之间做复杂结构改写**（如从 `discover` 展示行手工剔除 `title`/`bounds` 拼装 `deny_unknown_fields` 的 4 字段 `WindowSelection`）——直接返回可直接复用的短句柄 `dw2` / `f1:e14` 才能消除转换误差。 |
| **5. AgentOccam**（ICLR 2025，[arXiv:2410.13825](https://arxiv.org/abs/2410.13825)，Amazon Science） | WebArena 端到端基准，不换模型、不改 Agent 框架，仅精炼观察空间与动作空间 | 提出 *Observation Space: Less Redundant Yet As Informative*（剪除无语义容器噪声、折叠冗余属性、精简动作原语），在 WebArena 上取得 **`+26.6 pp`** 的纯表示层收益。 | 证明**信息精炼（减冗余、保语义）**对 GUI Agent 成功率的边际收益甚至超过更换底座模型，为 RWI 折叠透明容器与省略默认态提供直接学术背书。 |
| **6. Anthropic Engineering**（[Writing effective tools for agents](https://www.anthropic.com/engineering/writing-tools-for-agents) & [Code execution with MCP](https://www.anthropic.com/engineering/code-execution-with-mcp)） | Claude 代理生产实践与内部工具消融 | 明确指出：① **用语义化或短递增索引替代随机 UUID/哈希可显著降低检索幻觉**；② 提供 `response_format`（`concise` vs `detailed`）双模式可削减 **`-65%` token**（206 → 72 tok）；③ 庞大的前置 schema 与原始中间 JSON 倾倒直接诱发模型规避 MCP 转而偷跑 shell 脚本。 | 直接对应 RWI 现有痛点（126 字符 `target` + 64 字符 SHA-256 + `97 KiB` Full schema），支撑“默认精简文本 + `format="json"` / `detail="verbose"` 按需展开”设计。 |

---

## 2. 跨 4 大生态 27 款自动化工具全景横向调研

为避免视野局限于桌面或浏览器单一生态，本节将调研范围扩展至 **Desktop OS（10 款）**、**Browser/CDP（7 款）**、**Android Mobile（5 款）** 与 **iOS Mobile / 跨平台视觉（5 款）** 共 **27 款代表性工具与基准**，全部基于一手代码、官方文档或论文核验。

### 2.1 生态 A：Desktop OS 自动化（10 款）

| # | 工具 / 项目（一手来源） | 核心输出格式 | 句柄 / 定位机制 | 折叠、状态与诊断亮点 | 对 RWI 的核心启示 |
|---:|---|---|---|---|---|
| 1 | **Microsoft `winapp ui`**（[Microsoft Learn 2026-11-09](https://learn.microsoft.com/en-us/windows/apps/dev-tools/winapp-cli/ui-automation), [`microsoft/WinAppCli`](https://github.com/microsoft/winappcli)） | **2-space 缩进文本树**（默认 `--depth 3`）+ `--interactive` 扁平可交互列表（自动深 8 层）；`--json` 可选 | 唯一 `AutomationId` 优先，否则生成**语义短 slug**：`prefix-name-4hex`（如 `btn-close-d1a0`，4 位 hex 校验 RuntimeId 过期） | • 稀疏状态标签：`[on]/[off]/[indeterminate]`、`[collapsed]/[expanded]`、`[scroll:v\|h\|vh]`、`[offscreen]`、`[disabled]`、`value="..."`<br>• **失败/搜索自动上浮最近可调用祖先**：`^ invoke via: btn-save-c3d4 "Save"`<br>• `get-property` 按需下钻单元素全部属性<br>• 显式物理桌面轮转仲裁（`WINAPP_UI_WORKFLOW_ID` + `yield`）与 `target_moved` / `no_interactive_desktop` / `foreground_not_target` 守卫 | **Windows 侧最直接对标参考**！其 2-space 树、稀疏状态集、`^ invoke via:` 祖先提示、以及“框架支持表”诚实披露机制，应直接吸收进 RWI L1/L2 规范（而 RWI 的会话隔离租约与零重放账本比其 4 秒 grace 轮转更安全）。 |
| 2 | **Vercel `agent-desktop`**（[`vercel-labs/agent-desktop`](https://github.com/vercel-labs/agent-desktop)，Rust） | 紧凑树（支持 `--skeleton` 骨架 + `--root` 子树下钻） | **强快照限定句柄**：`@<snapshot_id>:<element_id>`（如 `@s8f3k2p9:e8`），拒绝裸 `@e8`（`INVALID_ARGS`） | 多窗口并发防串台；`STALE_REF` / `AMBIGUOUS_TARGET` 显式报错 | 验证了 RWI 采用 **`f1:e14` 代际限定短句柄**（而非裸 `e14`）在多窗口桌面生态中的必要性。 |
| 3 | **`Windows-MCP`**（[`CursorTouch/Windows-MCP`](https://github.com/CursorTouch/Windows-MCP) v0.9.1，`views.py`） | 纯 ASCII 框线树按窗口分组（无 JSON、无 `structuredContent`）：`├── (412,215) edit "Text Editor" [action: fill] [focused]` | 裸屏幕中心点 `(x,y)`（无 epoch 绑定） | 极高可读性与极低 token；但 `views.py:114` 未转义 `name`/`value` 存在换行/引号注入风险 | 正面借鉴其紧凑单行结构与稀疏 `[focused]` 标签；反面警示 RWI 必须保留 `escape_ui_text` 转义与原生句柄绑定。 |
| 4 | **`mediar-ai/terminator`**（[`mediar-ai/terminator`](https://github.com/mediar-ai/terminator)，Rust） | Windows UIA + Chrome 扩展，Playwright 风格选择器（`name:Seven`, `role:Button`, `window:Calculator`） | 语义选择器 + 确定性 YAML 工作流录制 | 主打“后台不抢鼠标”+“确定性代码执行，仅在异常时调用 AI 恢复” | 印证后台语义操作优先、异常时切换诊断与恢复的分层思想（但仅支持 Windows）。 |
| 5 | **Microsoft `UFO²`**（[`microsoft/UFO`](https://github.com/microsoft/UFO/blob/main/documents/docs/ufo2/app_agent/strategy.md)） | UIA 控件 + OmniParser-v2 视觉检测经 IoU 去重融合为连续编号 `[1]..[N]` 列表 + 标注截图 | 数字标签 `ControlLabel` | 双通道融合弥补了无 UIA 图标控件的盲区 | 为 RWI L3 及后续本地视觉感知（Pseudo-Tree）提供 IoU 去重融合范式。 |
| 6 | **`Peekaboo`**（[`openclaw/Peekaboo`](https://github.com/openclaw/Peekaboo)，Swift 6.2） | 文本优先 CLI（`--json` 隔离重结构） | 生产者绑定快照 ID `ps1_<32hex>` + 整数 `--window-id` + 语义标签回退 | 窗口 ID 保持简洁整数，避免 126 字符复合 target | 印证“文本默认 + `--json` 隔离”与短窗口标识符的人机/机机工效优势。 |
| 7 | **`trycua/cua`**（[`trycua/cua`](https://github.com/trycua/cua)，`@trycua/cua-driver`） | 跨 OS Rust 驱动 + 沙箱，支持纯视觉与文本双适配器（`cua-s1`） | 沙箱坐标 / 驱动 API | 强调跨 OS 统一抽象与基准测试可复现 | 说明跨平台底层应由平台中立适配层统一协议，原生细节留在端侧驱动。 |
| 8 | **`OSWorld` / `WindowsAgentArena`**（[OSWorld](https://github.com/H20Zhang/Agent-Benchmark-Radar/blob/main/benchmarks/osworld.en.md), [WAA arXiv:2409.08264](https://arxiv.org/pdf/2409.08264)） | 4 条标准观察赛道：`A11y tree`、`Screenshot`、`Screenshot + A11y tree`、`SoM`（线性化 XML/UIA 树 + 坐标） | 坐标（PyAutoGUI）或 SoM 编号 | 跨桌面任务实证：**`Screenshot + A11y tree` 显著优于纯截图或纯 A11y** | 确立 RWI “默认精简 AX 文本树 + 可选低成本预览图（`include_image`）”的黄金双模态组合。 |
| 9 | **`pywinauto`**（经典 Windows Python 自动化） | `print_control_identifiers()` 管道缩进树 | 多别名属性匹配（`Dialog - 'Find'`） | 层级直观，但每节点倾倒 4–6 个 Python 别名，对 LLM token 极其浪费 | 反面教材：不要把调试器式的冗余属性字典直接喂给 LLM。 |
| 10 | **Anthropic Computer Use / OpenAI CUA**（[Anthropic Docs](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool), [OpenAI CUA Docs](https://developers.openai.com/api/docs/guides/tools-computer-use)） | 极简状态字符串 + 截图（零大段 JSON 元数据） | 纯视觉像素坐标 `(x, y)` | 零文本 schema 摩擦；但全靠视觉定位导致步数多、视觉 token 贵、无法后台静默操作且无原生身份/防重放保证 | 佐证“工具响应文本应极简”原则，同时凸显 RWI 语义树+后台精准操作+安全租约的不可替代性。 |

### 2.2 生态 B：Browser / CDP 自动化（7 款）

| # | 工具 / 项目（一手来源） | 核心输出格式 | 句柄 / 定位机制 | 折叠、状态与诊断亮点 | 对 RWI 的核心启示 |
|---:|---|---|---|---|---|
| 11 | **Playwright MCP**（[`microsoft/playwright-mcp`](https://github.com/microsoft/playwright-mcp), [ARIA Snapshots](https://playwright.dev/docs/aria-snapshots)） | 单一 Markdown `TextContent`（**无 `structuredContent`**）：`### Page` + `### Modal state` + fenced YAML ARIA 树 | 行内 `[ref=eN]` 与跨 iframe `[ref=f1eN]` | 层级清晰、零 JSON 噪音、模态框状态单列置顶 | **RWI `rwi-text-v1` 的核心语法母版**（叠加 RWI 的安全转义围栏与 `[rwi]` 尾栏）。 |
| 12 | **Chrome DevTools MCP**（[`snapshot.ts`](https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/src/tools/snapshot.ts), [`screenshot.ts`](https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/src/tools/screenshot.ts), [#3307](https://github.com/ChromeDevTools/chrome-devtools-mcp/issues/3307)） | 缩进纯文本 AX 树（**无 `structuredContent`**）：`uid=1_6 button "Main menu" haspopup="menu"` | **快照代际前缀 `uid=<gen>_<idx>`**（仅 3–5 字符） | • `take_snapshot(selector?, verbose?: bool, filePath?)` 原生渐进披露<br>• `take_screenshot(uid)` 支持按元素 `uid` 精准局部截屏！<br>• Issue #3307 暴露：仅靠递增 `gen` 不做导航/epoch 校验仍会误点过期节点 | 直接启迪 RWI 的 `f1:e6` 代际短句柄、`detail="verbose"`、以及未来的局部 ROI 元素截屏能力，同时印证 RWI 服务端 `native_epoch` 强校验不可削弱。 |
| 13 | **Vercel `agent-browser`**（[`vercel-labs/agent-browser`](https://github.com/vercel-labs/agent-browser/blob/main/skill-data/core/references/snapshot-refs.md)） | 紧凑缩进树（`-i` 仅交互、`-c` 紧凑、`--delta` 行级结构 diff） | `@eN` | 将 `3,000–5,000` token 的 DOM 压至 `200–400` token | 印证“交互过滤 + 结构化 diff”是把高频操作压到百级 token 的关键。 |
| 14 | **`Browser-Use`**（[`browser-use/browser-use`](https://github.com/browser-use/browser-use/blob/main/browser_use/browser/profile.py)） | 按绘制顺序（paint-order）过滤遮挡节点后的精简 DOM 行 `[1]<button>Submit</button>` + SoM 框图 | 整数索引 `[N]` | 几何遮挡裁剪大幅减少不可见噪音 | 对应 RWI 的命中/遮挡校验（`visible`/`occluded`），但 RWI 对被遮挡控件保留显式 `[occluded]` 标签而非静默消失，防止模型困惑。 |
| 15 | **`Stagehand`**（[docs.stagehand.dev](https://docs.stagehand.dev)） | 缩进 a11y 行：`[0-8] button: Submit Form` | 帧前缀短 ID `[frame-idx]`，服务端维护 `xpathMap` | 彻底对模型隐藏原始 XPath/CSS 路径 | 印证“复杂定位凭证留在服务端映射表、模型只碰短句柄”架构。 |
| 16 | **`BrowserGym` / `AgentOccam`**（[arXiv:2412.05467](https://arxiv.org/html/2412.05467v4), [ICLR 2025](https://arxiv.org/abs/2410.13825)） | 紧凑 AXTree 行 `[41] link 'Skip to main content', clickable` | 唯一注入 `bid` | `AgentOccam` 仅靠观察与动作空间去冗对齐即实现 WebArena `+26.6 pp` | 学术界最强实证：去除冗余包装节点与默认属性直接提升任务完成率。 |
| 17 | **`Skyvern` / `WebClaw`**（[`Skyvern-AI/skyvern`](https://www.skyvern.com/blog/skyvern-2-0-webvoyager-benchmark-results/), [`kuroko1t/webclaw`](https://github.com/kuroko1t/webclaw), [Dev.to token 实测](https://dev.to/kuroko1t/how-accessibility-tree-formatting-affects-token-cost-in-browser-mcps-n2a)） | Skyvern：视觉+DOM 混合；WebClaw：`[@e3 searchbox "Search Wikipedia"]` 仅给可交互元素分配 `@ref`，纯容器不发 ref | `@eN` + `snapshotId` | WebClaw 在 GitHub 文件表场景下仅标注 245 个交互节点（对比 Playwright MCP 的 789 个含 `row`/`cell`/`generic` 节点），**单快照再省 `51%–79%` token**！ | **极其关键的精细化启发**：RWI 树缩进展示容器语境时，**仅对可操作节点或带 `[more]` 需下钻的容器分配 `f1:eN` 句柄**，纯结构分组行省略 ref 可进一步节省 token 并降低误选！ |

### 2.3 生态 C：Android 移动端自动化（5 款）

| # | 工具 / 项目（一手来源） | 核心输出格式 | 句柄 / 定位机制 | 折叠、状态与诊断亮点 | 对 RWI 的核心启示 |
|---:|---|---|---|---|---|
| 18 | **`DroidRun` / `Mobilerun`**（[Mobilerun Blog 2026-05](https://mobilerun.ai/blog/posts/achieving-914-on-android-world-a-new-approach-to-mobile-ui-automation), [Benchmark Method](https://mobilerun.ai/benchmark/method/)） | 伴生 APK 抓取 Android Accessibility Tree + 截图；**差量状态追踪**（上一帧树 + 当前帧树） | 简洁整数 `index`（`click(index)`, `type(text, index)`） | • **AndroidWorld `91.4%` SOTA**（GPT-5）：Manager→Executor 单步紧闭环<br>• 专门的**纯文本编辑子代理**（只吃 AX 树不吃截图，原子清空替换）<br>• 每次动作后 0.5s 稳定检测 | 证明“高信噪比 AX 树 + 差量状态对比 + 文本任务去截图化”能把端到端成功率推至 90%+，且显著降低视觉 token 消耗。 |
| 19 | **`@mobilenext/mobile-mcp`**（[`mobile-next/mobile-mcp`](https://github.com/mobile-next/mobile-mcp)） | 明确主张 *Accessibility-first — fast and cheap*：`mobile_list_elements_on_screen` 输出结构化元素及坐标 | 元素 `ref` 或 `(x,y)` 坐标 | 支持 `mobile_batch_commands` 并在批量末尾自动附带最新屏幕元素列表 | 印证“无障碍树为主、截图坐标兜底”是移动端与桌面端共通的最优成本-精度曲线。 |
| 20 | **Callstack `agent-device`**（[`callstack/agent-device`](https://github.com/callstack/agent-device)） | 继承 `agent-browser` 风格：`@e2 [button] "Add"`；**动作后 `--settle` 直接返回统一行级 Diff**：`- @e7`, `+ @e14`, `= @e15` | `@eN`（强制仅限最新输出/Diff 有效） | 跨 iOS/Android/HarmonyOS/macOS/Linux；支持按 git worktree 隔离设备租约（`device status` / `release --stale`） | **极具参考价值的动作后差量模式**：动作成功后内联极简变更摘要或引导 `diff_from="last"`，减少模型盲目重拉全量快照的轮次。 |
| 21 | **`Android-MCP`**（[`CursorTouch/Android-MCP`](https://github.com/CursorTouch/Android-MCP)） | 零端侧依赖纯 ADB（`uiautomator dump`），`Snapshot` 返回可交互标签 + 坐标（可选 `use_vision` 标注图） | 坐标或 `ClickBySelector`（`text`/`resourceId`） | **诚实降级范例**：当动画/计时器导致 `uiautomator dump` 无法 idle 失败时，`Snapshot(use_vision=true)` 明确告知无树并返回纯截图 | 印证 L3 诚实视觉回退原则：无障碍树不可用时必须明示降级，绝不返回空壳误导模型。 |
| 22 | **`AndroidWorld`**（[`google-research/android_world`](https://github.com/google-research/android_world), [arXiv:2405.14573](https://arxiv.org/pdf/2405.14573)） | 叶子节点提取为编号 `UIElement`：`UIelement0: UIElement(text="VLC", class_name="EditText", ...)` + 可选 SoM | 整数索引 | 学术基准确认 AX 树 + 视觉（M3A）远超纯视觉基线 | 说明在标准控件丰富的移动端，语义树提取是核心基石。 |

### 2.4 生态 D：iOS 移动端与跨平台纯视觉驱动（5 款）

| # | 工具 / 项目（一手来源） | 核心输出格式 | 句柄 / 定位机制 | 折叠、状态与诊断亮点 | 对 RWI 的核心启示 |
|---:|---|---|---|---|---|
| 23 | **`Appium` / `WebDriverAgent (16.x)`**（[`appium-xcuitest-driver`](https://github.com/appium/appium-xcuitest-driver), [WDA 16.13.x 实测 2026-09](https://www.blolabel.ai/blog/wda-16-13-faster-finds-not-faster-source/)） | 原始 XCTest `/source` XML（可选 `useJSONSource`） | Accessibility ID / Predicate / XPath | 2026-09 `16.13.5` 将 XML 序列化提速 `5.41×`，但 1,029 节点全屏 `/source` 仅提速 **`3.31%`（2.88s → 2.79s）** | **底层性能铁律**：原生 OS 跨进程 AX/UIA IPC 遍历才是延迟大头，而非字符串序列化——验证了 RWI `ax_walk.rs` / `uia_walk.rs` 坚持有限节点预算 + 虚拟行剪枝 + `root_element` 子树下钻的架构前瞻性！ |
| 24 | **Meta `facebook/idb`**（[`facebook/idb#767`](https://github.com/facebook/idb/issues/767)） | `idb ui describe-all` 倾倒完整嵌套 JSON 无障碍树 | 坐标 / 标签 | 巨量 JSON token（动辄数万 token）且存在嵌套子节点遗漏问题 | 反面案例：把原始底层 AX JSON 直接丢给 LLM 是最差工效形态。 |
| 25 | **`cameroncooke/AXe`**（[`cameroncooke/AXe`](https://github.com/cameroncooke/AXe), [simulator-use.dev 基准](https://simulator-use.dev/benchmarks)） | 原始 `describe-ui` JSON（实测 **`55,077` tok**）vs **`--agent` 模式**：紧凑管道行 `e9\|tap\|button\|AXe Playground\|` 与三档视图 `--view navigation\|reading\|full` | `snapshotID` + `eN`（WKWebView 为 `wN`） | • 动作前命中校验，被导航栏/弹窗遮挡时返 `elementNotHittable` 并**点名遮挡物是谁**<br>• 类型化拒绝码（`screenChanged`, `targetCovered`, `keyboardCovered`）自动附带最新屏状态 | **`AXe` 自身 55K → 紧凑 `--agent` 模式的演进史，正是 RWI 当下从原始 JSON 迈向 `rwi-text-v1` 的镜像！** 其“点名遮挡物”与“三档视图”值得 RWI L2 诊断卡直接吸收。 |
| 26 | **`Maestro` / `Maestro MCP` & `iOSWorld`**（[`mobile-dev-inc/Maestro`](https://github.com/mobile-dev-inc/Maestro), [simulator-use.dev](https://simulator-use.dev/benchmarks), [iOSWorld arXiv:2606.09764](https://arxiv.org/html/2606.09764v1)） | `Maestro MCP 2.12.1` 返回精简视图层次（仅 **`1,116` tok / `0.16s`**，比 `AXe` 原始 JSON 省 **`49.4×`**）；输出可复现 YAML 流 | 语义文本 / ID | 极简 MCP 定义（10 工具 / `3,063` schema tokens）+ 高速低 token 视图树 | 再次印证：**`tools/list` schema 体积与单次快照 token 共同决定 Agent 响应速度与稳定性**。 |
| 27 | **ByteDance `Midscene.js`**（[`web-infra-dev/midscene`](https://github.com/web-infra-dev/midscene)） | **纯视觉驱动（零 DOM/AX 依赖）**，直接输入 `1280×720` 截图由现代轻量 VLM 定位并验证 | 自然语言视觉锚定（`aiTap`/`aiAct`/`aiAssert`） | 2026 年轻量视觉模型成本断崖下降：`deepseek-v4.1-flash` 约 **`20,164` 步/$1**，`qwen3.8-flash` 约 `4,141` 步/$1；跨 Web/移动/桌面/RDP 通吃 | 揭示了 **Tier 4 黑盒应用与视觉兜底的成本红线已彻底打穿**：RWI 无需为了照顾纯画布/游戏去硬造脆弱的 OS 钩子，通过 L3 视觉通道+本地轻量感知即可经济、诚实地补齐最后 10–15% 场景。 |

### 2.5 跨 4 大生态趋同的 5 条核心设计定律

综合以上 27 款跨桌面、浏览器、Android、iOS 工具的演进轨迹，行业已收敛出 **5 条不可逆的设计定律**：

1. **定律 1 — 语义树优先，视觉按需补充（Semantic-First, Visual-On-Demand）**：从 `Playwright MCP`、`winapp ui`、`mobile-mcp`、`DroidRun` 到 `OSWorld`，凡追求高可靠性与低延迟的现代系统，均以原生无障碍树为首要感知骨架，仅在视觉验证、纯画布或树退化时引入截图（`Midscene.js` / `Android-MCP`）。
2. **定律 2 — 短作用域句柄 + 服务端代际强校验（Short Scoped Refs + Server-Side Epoch Pinning）**：所有头部工具全部抛弃了长路径/XPath/SHA-256 暴露给模型，收敛至 2–8 字符短句柄（`e7`、`1_6`、`@s8f3k2p9:e8`、`btn-close-d1a0`），并将过期检测、代际校验、实体映射留在服务端执行。
3. **定律 3 — 交互优先折叠 + 渐进式披露（Interactive-First Folding + Progressive Disclosure）**：面对现代应用动辄数千节点的复杂树，`winapp ui`（`--interactive` / `--depth` / `get-property`）、`Chrome DevTools MCP`（`verbose` / `selector`）、`agent-desktop`（`--skeleton` / `--root`）、`AXe`（`--view navigation|reading|full`）与 `WebClaw`（仅交互节点发 ref）全部采用“默认高信噪比核心子集 + 显式按需下钻”。
4. **定律 4 — 稀疏状态标注与结构差量（Sparse State Tagging & Structural Diffs）**：正常默认态（可用、可见、未遮挡、未聚焦）一律静默省略；异常与活跃态（`[disabled]`、`[offscreen]`、`[collapsed]`、`[focused]`、`[selected]`）显式标注；连续操作通过 Diff（`agent-browser --delta`、`agent-device --settle`、`DroidRun` 双帧对比、RWI `diff_from="last"`）消除重复上下文。
5. **定律 5 — 文本单通道默认 + 可选 JSON 逃生舱（Text-First Default Wire + Opt-In JSON Escape Hatch）**：除历史包袱工具（`idb`、旧版 `AXe`）与 RWI 现状外，新一代 AI 原生工具（`Playwright MCP`、`Chrome DevTools MCP`、`Windows-MCP`、`winapp ui`、`agent-device`、`WebClaw`）均以紧凑文本为默认 LLM 通道，把完整 JSON 隔离在 `--json` / `format="json"` 背后，彻底规避 MCP `structuredContent` 双写膨胀与客户端丢弃 bug。

---

## 3. 真实世界应用无障碍树兼容性（4 级分层矩阵）与 RWI 代码库实证

任何无障碍树表示格式都必须面对一个残酷现实：**桌面操作系统的 UI 生态远比 Web DOM 碎片化**。要设计“不盲撞墙”的格式，必须同时看清（1）RWI 底层已经做到了什么（代码库 Ground Truth）以及（2）真实世界 4 类应用的无障碍树到底长什么样。

### 3.1 RWI 代码库 Ground Truth 逐行核验

经直接读取仓库源码核验，RWI 底层在跨平台无障碍树治理上已具备业界领先的防护，但**核心数据模型与展示层之间存在明确断层**：

| 源码位置（精确路径与行号） | 已实现的真实能力 / 关键常量 | 对 vNext 格式与兼容性的直接含义 |
|---|---|---|
| **`crates/rwi-core/src/lib.rs:156-206`** (`Element`) | 共 16 个字段：`id`, `name`, `role`, `actions`, `enabled`, `selected`, `description`, `value`, `value_truncated`, `expanded`, `focused`, `children_truncated`, `point`, `visible`, `occluded`, `state_revision`。 | **关键缺口确认**：`Element` 目前**不含 `depth` 或 `parent_id`**（仅 Windows 在 debug `details` 中记录了 `"depth"`，见 `observation.rs:363`）。Phase 2 需增补可选 `depth: Option<u16>` 才能双端输出真缩进树。 |
| **`crates/rwi-core/src/lib.rs:214-223`** (`action_revision`) | 保留所有语义属性（含 `expanded`）；剥离仅与遍历相关的 `children_truncated` 与瞬态 `focused`；对显式原生动作额外剥离指针命中提示 `visible`/`occluded`。 | 增补 `depth: Option<u16>` 时必须效仿 `children_truncated`/`focused`，在 `action_revision()` 中置 `None`，确保绝不破坏 `act_checked` 稳定性！ |
| **`crates/rwi-core/src/lib.rs:510-517`** (`WindowSelection`) | `#[serde(deny_unknown_fields)]` 严格 4 字段 `{window, pid, native_epoch, relation}`。 | 解释了为何 Track A Run 12 模型首次绑定成功率仅 **`60.0%`**（复制 `discover` 行多带了 `title`/`bounds` 即被拒）——短句柄 `window="dw2"` 可将其推向 ~100%。 |
| **`crates/rwi-mcp/src/gateway/convenience/controls.rs:63-145, 219-269, 310-358`** | • `eligible_control()`（L63-71）+ `ax_interactive_role()`（L78-94）+ `uia_interactive_role()`（L96-115）+ `uia_scrollable_container()`（L122-131，要求 `UIAScroll`）+ `qualifying_action()`（L140-142，过滤仅含 `UIAScrollIntoView` 的被动装饰节点）。<br>• `low_priority_unnamed_container()`（L242-269）：当存在有效控件时折叠无名且不可见的 `AXRow`/`AXGroup`/`UIAPane`/`UIACustom`，但全容器树不清空（L236-238）。<br>• **已实现默认态省略（L335-344）**：自动剥离 `enabled=true`、`visible=true`、`occluded=false` 及非 `true` 的 `children_truncated`/`focused`；256 字符截断（L310-316）；12 KiB 预算（L353）。 | RWI 适配器层**已经写好了极佳的交互过滤、无名容器折叠与稀疏默认态省略逻辑**！问题不在“过滤没做”，而在过滤完后仍把结果套进 **64 字符 SHA-256 + 双通道 JSON 壳**里发给模型。 |
| **`crates/rwi-macos/src/native.rs:56-61, 95-112, 592-604, 633`** | `AX_TREE_MAX_NODES=512`、`AX_TREE_MAX_QUEUE=1024`、`AX_TREE_MAX_DEPTH=40`；`TextClass::classify()` 严格隔离 `AXSecureTextField` 与未知文本框（L95-112）；标准窗口红绿灯补全名称（L592-604）；元素 ID 为 SHA-256（L633）。 | 安全隔离极其严谨；短句柄翻译只在 `rwi-mcp` 映射层做，绝不触碰 `TextClass` 与 `native.rs` 底层哈希权威。 |
| **`crates/rwi-macos/src/native/ax_walk.rs:10-38, 125-288`** + `table_rows.rs` + `passive_text.rs` | `AX_TREE_RAW_MAX_DEPTH=96`（L10）、`AX_TREE_MAX_TRANSPARENT_WRAPPERS=1024`（L13）、3,000ms 时间预算（L129）；`is_transparent_web_wrapper()` 跳过匿名 `AXGroup`/`AXGenericElement` 包装层不消耗逻辑深度（L19-38）；`AXVisibleRows` 虚拟表/大纲可见行剪枝（`table_rows.rs:38-169`）；`AX_WEB_MAX_PASSIVE_TEXT_NODES=64`（`passive_text.rs:13`）；任何截断均在父节点标 `children_truncated=true`（`ax_walk.rs:143-145, 234-236, 284-288`）。 | **`children_truncated` 信号已完整存在**，只需在 `rwi-text-v1` 中渲染为 `[more]` 标签即可直接引导模型调用 `root_element` 下钻！ |
| **`crates/rwi-macos/src/native/metadata/chromium_ax.rs:17-181, 285-301, 325-498`** | 自动识别 `ChromiumBrowser`、`ElectronApp`、`FlutterApp`（含 `FlutterMacOS.framework` / `Electron Framework.framework` 检测，L92-181）；**零 AX IPC 微信/企业微信前置排除**（L41-89, 399-410）；容忍 Chromium 的 `kAXErrorNotImplemented (-25208)`（L17, 192-194）；按需激活 `AXManualAccessibility` + `AXEnhancedUserInterface`（L436-470）；轮询 `window_children_materialized` 避开仅 3 个红绿灯假完成（L325-343, 最长 1200ms）；**冷激活后 2,300ms 动作就绪守卫**（L25, 285-301）防止静默丢弃 `AXUIElementPerformAction`。 | 攻克了 macOS Tier 2/3（Chromium/Electron/Flutter）绝大多数隐蔽坑；需在 L1/L2 呈现层忠实暴露其剩余边界（如冷激活后的 partial tree）。 |
| **`crates/rwi-windows/src/uia_semantics.rs:20-114, 217-286`** & **`uia/wake_host.rs:25-166`** & **`uia_walk/wake.rs:19-130`** | 预算：`UIA_TREE_MAX_NODES=512`、`UIA_TREE_MAX_DEPTH=32`、`RAW_MAX_DEPTH=96`、`TRANSPARENT_WRAPPERS=1024`、`OFFSCREEN_ROWS_SCANNED=2048`、`DURATION_MS=2500`；`is_xaml_island_host_class()` 与 `resolve_same_window_occlusion()` 消除 WinUI 3 XAML Island 穿透误遮挡及 JavaFX/Avalonia 父容器命中误报（`uia_semantics.rs:217-286`）；`wake_host.rs` 先钉死内核进程句柄 + 0-WeChat 排除（`wake.rs:97-102`），再对主窗及最多 4 个 `Chrome_RenderWidgetHostHWND` 发送 `SendMessageTimeoutW(WM_GETOBJECT, OBJID_CLIENT(-4) & UiaRootObjectId(-25))`（`wake_host.rs:70-102`），并以 `should_adopt_wake_retry()`（`wake.rs:31-67`）防止树重建空帧覆盖初始结果。 | RWI Windows 端已具备行业顶尖的 Chromium/WebView2 唤醒与 WinUI 3/JavaFX 遮挡消歧能力；`uia/observation.rs:363` 已保存 `depth`，接入 `Element.depth` 成本极低。 |

### 3.2 真实世界应用无障碍树兼容性 4 级分层矩阵

| 兼容性层级 | 代表框架与真实应用 | 原生无障碍树特征与常见陷阱 | RWI 现有覆盖与格式层应对策略 |
|---|---|---|---|
| **Tier 1：原生黄金层（Native Gold）** | • **macOS**: AppKit / SwiftUI（`Finder`, `TextEdit`, `System Settings`, `Calculator`, 标准 Open/Save Sheet）<br>• **Windows**: Win32 / WinForms / WPF / WinUI 3（`Notepad`, `Explorer`, `Windows Terminal`, `Calculator`, `#32770` 系统文件对话框） | • 完整语义角色、名称、状态与动作，零唤醒延迟。<br>• **隐蔽陷阱**：① 大型表格/列表（Finder/Mail/Explorer）含数千离屏行；② WinUI 3 `RichEditBox` / WPF `RichTextBox` 按微软设计仅暴露只读 `TextPattern`（不支持 `ValuePattern` 写入，见 `winapp ui` 2026-11 文档）；③ WinUI 3 XAML Island 子 HWND 在 `ElementFromPoint` 下会穿透至底层 `RichEditD2DPT`。 | • RWI 已通过 `table_rows.rs`（`AXVisibleRows`）、`is_prunable_offscreen_row` 与 `is_xaml_island_host_class` 解决主要陷阱。<br>• **格式层**：L1 默认输出紧凑 2-space 树（20–60 行），命中率最高；对不支持 `ValuePattern` 的文档框通过精确 `[actions]` 提示改走 `type_text`/快捷键。 |
| **Tier 2：懒加载 + 包装节点汤（Lazy + Wrapper Soup）** | • **浏览器**：Chrome / Edge / Arc / Brave / Vivaldi<br>• **Electron / CEF / WebView2**：`VS Code`, `Cursor`, `Slack`, `Discord`, `Notion`, `Obsidian`, `T3 Code`, `Linear`<br>• **跨平台原生桥**：JavaFX (`GlassWndClass`), Avalonia | • **默认空树**：未激活前只返回窗口壳或 3 个红绿灯，必须主动唤醒（macOS `AXManualAccessibility`/`AXEnhancedUserInterface`，Windows `WM_GETOBJECT(-4/-25)`）。<br>• **深度与噪声爆炸**：DOM 嵌套产生 30–80 层无名 `AXGroup`/`UIAGroup`/`UIACustom` 与大量重复 `AXStaticText`。<br>• **上游副作用**：Chromium 一旦开启 UIA 会持续维护十万级节点拖慢浏览器且 Windows 无关闭 API（[`Windows-MCP#660`](https://github.com/CursorTouch/Windows-MCP/issues/660) / `crbug.com/591163856`）；macOS 冷激活存在 ~2.2s 动作静默丢弃窗口。 | • RWI 已在 `chromium_ax.rs` + `wake_host.rs` 实现单窗按需唤醒、透明包装层跳过（96 层 raw depth）与被动文本裁剪（64 节点上限），绝不全局扫描。<br>• **格式层**：L1 必须折叠无名容器并仅为交互节点/截断容器发 ref；`native_complete=false` 与 `[more]` 必须显式标出，引导模型用 `root_element` 或 `computer.controls(query=...)` 定向查找，绝不硬塞全树。 |
| **Tier 3：半残 / 易失 / 自绘 DirectUI 层（Partial / Volatile / Custom Engine）** | • **Qt/DirectUI 自绘门控典型案例 — 微信 Windows 4.x**（*仅作业界技术标本；RWI 生产红线严格 0 接触微信*）<br>• **Flutter Desktop**（macOS `FlutterMacOS.framework` / Windows Win32+Skia/Impeller）<br>• **混合画布专业软件**：`Figma`, `Krita`, `Photoshop`, `Blender`, 旧版 Qt/MFC 自绘客户端 | • **版本级开关突变实证**：据 [掘金实测分析](https://juejin.cn/post/7700850888099676214) 与 [`wechatauto-replica`](https://github.com/fanyuantaier/wechatauto-replica) 变更日志，微信 Windows **`4.1.8.107`** 与 **`4.1.13.12`** 主窗类名完全相同（均为 `Qt51514QWindowIcon`），但 `4.1.8.107` 响应 `WM_GETOBJECT(OBJID_CLIENT)` 返回 `49275` 并暴露完整 `QWidget → mmui::MainView` UIA 树；升级至 **`4.1.13.12`** 后 `WM_GETOBJECT` 直接返回 **`0`**，UIA 退化为仅有 2 个壳节点的空树（`WindowControl → PaneControl`，零子控件），因内部 Qt 无障碍门控字节默认置 0！<br>• **Flutter Desktop 实证**：微软 `winapp ui` 官方框架支持表（2026-11）将 Flutter 标为 `inspect: ⚠️ Basic`, `invoke: ❌ Minimal`, `set-value: ❌`（依赖应用主动调用 `SemanticsBinding.instance.ensureSemantics()`）；macOS 端虽可通过 `AXEnhancedUserInterface` 唤醒，但 Flutter 3.44.x/3.47.x 存在 AppKit AX 查询触发崩溃的上游 bug（[`flutter/flutter#196872`](https://github.com/flutter/flutter/issues/196872)）。<br>• **混合画布软件**：外围工具栏/菜单有 AX/UIA，中央画布仅为一个空白 `AXGroup`/`UIAPane`。 | • **格式层必须诚实识别“半残/空壳”状态**：当顶层窗口仅暴露 ≤3 个壳控件或仅有外围工具栏、主视口为无子节点的巨大 `Pane`/`Group` 时，L1 头部明确标注 `surface=partial_tree`（而非假装树已完整），保留外围可用语义 ref，同时鼓励对主视口切换 L3 视觉+坐标通道。<br>• 坚持 RWI 安全底线：**绝不通过内存热补丁/进程注入去强改宿主内部门控字节**（如 `wechatauto` 的 RVA 写内存做法违背 RWI 无侵入/受控架构）。 |
| **Tier 4：纯黑盒 / 受保护 / 图形层（Pure Black-Box / Protected）** | • **2D/3D 游戏与图形引擎**：Metal / DirectX / Vulkan / Unity / Unreal / Wine 游戏<br>• **远程串流与虚拟机视口**：RDP / VNC / Parsec / Moonlight / UTM 内部画面<br>• **受保护与系统安全界面**：UAC 安全桌面（Secure Desktop）、锁屏（`desktop_locked`）、DRM 防截屏窗口（`capture_protected`）、无 AX 支持的 macOS 特殊窗口（`visual_only=true`） | • 零可用语义控件树（或操作系统刻意阻断 UIPI / 桌面隔离 / 帧捕获）。<br>• `winapp ui` 文档同样明确：在锁屏/UAC 安全桌面上输入注入必败（`no_interactive_desktop`），RDP/VM 下的合成触控/手写笔可能返回 `exit 0` 却未送达应用。 | • **强制诚实上报，零假阳性**：对 `desktop_locked` / `uipi_blocked` / `capture_protected` / `modal_blocker` 严格 fail-closed 并输出 L2 诊断卡请求人工介入；对合法可截屏的黑盒画布（游戏/自定义渲染）明确标示 `surface=visual_only`，直接交付 L3 视觉通道（`view=v1` + 局部 ROI + 未来本地视觉伪树 `f1:vN`）。 |

---

## 4. “信息密度 vs 极简主义”的工程解：vNext 三层渐进披露与防撞墙规范

前文调研揭示了一个核心张力：**原始 JSON 信息过载（浪费 66%–95% token 并淹没语义信号），但盲目极简又会让模型“失明撞墙”（反复点击无效/遮挡/不存在的控件，最终耗费更多轮次和 token）**。真正的工程最优解不是在“全量倾倒”与“极致删减”之间取折中平均值，而是引入**稀疏状态标注 + 三层渐进披露（L1/L2/L3）+ 扁平短句柄输入**。

### 4.1 稀疏状态标注铁律（Sparse State Tagging）

延续并升格 `crates/rwi-mcp/src/gateway/convenience/controls.rs:335-344` 与微软 `winapp ui` 的实践，确立 **“常态全省略，异常/活跃态永不隐藏”** 铁律：

| 状态维度（对应 `rwi_core::Element` 字段） | 常态默认值（**省略，0 token**） | 异常 / 活跃态（**永不隐藏，强制行内标注**） | 防止的典型撞墙行为 |
|---|---|---|---|
| 可用性 (`enabled`) | `Some(true)` / `None` | `Some(false)` → **`[disabled]`** | 防止模型连点灰色“提交/保存”按钮 3 轮 |
| 可见性 (`visible`) | `Some(true)` / `None` | `Some(false)` → **`[hidden]`** | 防止模型对屏幕外/折叠区节点盲发点击 |
| 遮挡性 (`occluded`) | `Some(false)` / `None` | `Some(true)` → **`[occluded]`** | 立即提示模型存在上层浮层/对话框，需先清理遮挡或改用原生语义动作 |
| 焦点态 (`focused`) | `None` / `Some(false)` | `Some(true)` → **`[focused]`** | 让模型一眼确认键盘焦点是否已落入目标输入框，免去多余 `click` |
| 选中/开关态 (`selected`) | `None` / `Some(false)` | `Some(true)` → **`[selected]`**（开关可用 `[on]`/`[off]`） | 防止模型把已开启的 Checkbox 再次切换为关闭 |
| 展开态 (`expanded`) | `None`（非可展开控件） | `Some(true)` → **`[expanded]`**；`Some(false)` → **`[collapsed]`** | 明确告知树节点/下拉框/手风琴当前开合状态 |
| 截断下钻 (`children_truncated`) | `false` | `true` → **`[more]`** | 明确告知该容器仍有未展开子孙，提示 `snapshot(root_element="f1:eN")` 下钻 |
| 可用原生动作 (`actions`) | 无动作或仅 `AXScrollToVisible`/`UIAScrollIntoView` 省略 | 精简动词短列表：**`[press]`**, **`[invoke]`**, **`[toggle]`**, **`[expand]`**, **`[select]`**, **`[scroll]`**, **`[menu]`** | 防止模型对只读文本或无 `InvokePattern` 节点盲调原生动作 |
| 文本值 (`value` + `value_truncated`) | `None` 或与 `name` 完全相同 | `value="..."`（超 64 字符加 `...` 外缀） | 避免为读输入值额外多发一次 `get-value` / `controls` |

### 4.2 过度极简主义的 4 大反模式（4 Anti-Patterns of Over-Minimalism）

任何为了追求纸面最低字节数而触碰以下四条红线的格式设计，在真实长程 GUI 任务中都会导致**净 token 上升与成功率下降**：

1. **反模式 1 — 状态盲区诱发“盲撞墙循环”（State Blindness → Wall-Banging Loops）**
   - *错误做法*：像某些纯坐标列表工具一样只输出 `Role "Name" @(x,y)`，省略 `[disabled]`、`[occluded]`、`[collapsed]`、`[focused]`。
   - *真实后果*：模型看不到“确定”按钮处于 `[disabled]`（因为上面某个必填项未填或 Checkbox 未勾），连续 3–4 轮重复 `click → snapshot → 发现没反应 → 再 click`，一次撞墙多烧 `3,000+` tokens，而一个 `[disabled]` 标签仅消耗 `2` tokens！
2. **反模式 2 — 剥离层级与动作能力诱发“同名歧义与错配动词”（Hierarchy & Action Stripping）**
   - *错误做法*：把整棵树拍扁成无缩进清单且隐藏动作能力列表。
   - *真实后果*：面对 3 个 `"Close"` 或 5 个 `"Edit"` 按钮（分别在标签栏、侧边栏和弹窗里），模型只能猜坐标；或对内部静态文本 `StaticText "Save"` 发起 `invoke` 而不知真正可点的是父容器 `Button`。
3. **反模式 3 — 静默截断伪装完整诱发“幻觉性放弃”（Silent Truncation → False-Negative Give-Up）**
   - *错误做法*：受限于 512 节点或 12 KiB 预算截断后，不输出 `native_complete=false`、`omitted_controls` 和父容器 `[more]`。
   - *真实后果*：模型看到渲染出的 28 个控件里没有目标按钮，便错误向用户汇报“该界面不存在此功能”，而不是调用 `computer.controls(query=...)` 或 `snapshot(root_element=...)` 下钻。
4. **反模式 4 — 错误响应极简化诱发“盲目重放与安全失明”（Minimal Error Replies）**
   - *错误做法*：失败时仅返回 `Error: click failed` 或裸错误码，不附带实时状态、遮挡来源、是否已发输入（`input_sent` / `replay_allowed`）。
   - *真实后果*：模型无法区分“按钮已变灰”、“被 macOS TCC 权限弹窗挡住”还是“已下发输入但窗口卡死”，极易违背 `ADR 0003` 盲目重试引发重复提交或陷入死循环。

### 4.3 vNext 三层渐进披露架构（L1 / L2 / L3）

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ L1：默认语义折叠树（rwi-text-v1，覆盖 ~85% 常规步骤）                          │
│  · 1–2 行上下文头 + 顶置 ALERT:（仅在弹窗/围栏/visual_only 时出现）            │
│  · Fenced ```ax-tree (untrusted-ui-data)```：2-space 缩进 + 短句柄 f1:eN      │
│  · 稀疏异常/活跃态标签 + 容器 [more] + diff_from="last" 增量折叠               │
│  · 不可伪造 [rwi] 安全尾栏（含 details=rXXXX）                                 │
└───────────────────────────────┬───────────────────────────────┬──────────────┘
                                │ 动作失败/被拒（自动触发）        │ Tier 3/4 无树或
                                ▼                               │ 视觉画布（诚实切换）
┌─────────────────────────────────────────────┐                 ▼
│ L2：失败自动诊断卡 + 4 通道按需下钻            │  ┌──────────────────────────────┐
│  [自动内联 3–5 行，零额外轮次]                │  │ L3：诚实视觉 + 坐标回退        │
│   1. 元素实时健康态 (enabled/visible/occluded)│  │  · 显式 surface=visual_only  │
│   2. 祖先可调用提示 (^ invoke via: f1:e9)     │  │  · 交付 view=v1 预览图/ROI   │
│   3. 遮挡/弹窗归因 (owner, pid, human_action) │  │  · 允许受控 pixel/marker 锚定 │
│   4. 精确 Next: 单行纠偏指令                  │  │  · 预留本地视觉伪树接口：     │
│  [主动按需下钻，4 条逃生通道]                 │  │    f1:vN [visual-inferred]   │
│   · detail="verbose"  · format="json"        │  │    严格隔离于 native f1:eN   │
│   · root_element="f1:e3"                     │  └──────────────────────────────┘
│   · computer.result(result_ref="r988d", ptr) │
└─────────────────────────────────────────────┘
```

#### L1 — 默认语义折叠树（`rwi-text-v1` 示例）

````text
Window w1 ("Preferences - Code") · mac-host · cgwindow:46728 · pid=50648
Snapshot f1 (view=v1, 1280x800, ttl=120s) · 24/41 controls shown (17 omitted; use computer.controls(snapshot="f1")) · native_complete=false
```ax-tree (untrusted-ui-data)
- Toolbar "Window"
  - Button "Close window" [ref=f1:e1] @(24,20) [press]
  - Button "Back" [ref=f1:e2] @(72,20) [disabled] [press]
- Group "Sidebar" [ref=f1:e3] [more]
  - TreeItem "Editor" [ref=f1:e4] @(110,120) [expanded] [select]
    - TreeItem "Font" [ref=f1:e5] @(126,148) [selected] [select]
  - TreeItem "Extensions" [ref=f1:e6] @(110,176) [collapsed] [select]
- Group "Main"
  - TextField "Search settings" [ref=f1:e7] @(480,84) value="tabSize" [focused] [press]
  - CheckBox "Format On Save" [ref=f1:e8] @(360,210) value="1" [selected] [press]
  - Button "Save" [ref=f1:e9] @(920,740) [occluded] [press]
```
[rwi] ready=true fenced=false blocked=false modals=none input_sent=false replay=n/a details=r988d
````

*设计要点*：纯结构容器（如 `Toolbar "Window"`、`Group "Main"`）仅提供缩进语境、**不分配 `ref`**（借鉴 `WebClaw` 降噪 `-51%~79%` 经验）；仅当容器带 `[more]`（`children_truncated=true`，如 `Group "Sidebar" [ref=f1:e3] [more]`）时才分配句柄，方便直接下钻 `computer.snapshot(target="w1", root_element="f1:e3")`；所有 OS 文本经单行转义 `escape_ui_text` 防注入（详见主报告 Section 4.5）。

#### L2 — 失败自动诊断卡（Failure Auto-Diagnostics Card）与 4 通道按需下钻

当任意动作因控件状态、遮挡或类型不匹配被拒时，**无需模型再发额外查询，适配器在错误回复中自动内联 3–5 行结构化诊断卡**：

- **场景 A：误点不可调用子文本节点（吸收 `winapp ui` `^ invoke via:` 设计）**
  ```text
  ERROR [element_not_actionable] on w1 · ref=f1:e19 (StaticText "Save changes")
  Element exposes no invoke/press action (actions=[]).
  ^ invoke via: Button "Save" [ref=f1:e9] @(920,740) [press]
  Next: Call computer.click(ref="f1:e9") to activate the enclosing button.
  [rwi] input_sent=false replay_allowed=false recoverable=true details=r4a12
  ```
- **场景 B：目标控件被跨进程模态框或同窗浮层遮挡（吸收 `AXe` `elementNotHittable` + RWI `desktop_system_modals`）**
  ```text
  ERROR [element_occluded] on w1 · ref=f1:e9 (Button "Save")
  Element health: enabled=true visible=true occluded=true bounds=[880,724 80x32]
  Blocked by: "UserNotificationCenter" (cgwindow:7414, pid=612, requires_human_action=true)
  Next: Ask the human to dismiss the macOS system dialog, then call computer.snapshot(target="w1").
  [rwi] input_sent=false replay_allowed=false recoverable=true modal_alert="UserNotificationCenter" details=r4d91
  ```
- **场景 C：4 条主动按需下钻通道（零冗余膨胀）**
  1. `computer.snapshot(target="w1", root_element="f1:e3")` — 针对 `[more]` 截断容器的定向子树扩展（已有底层支持：`snapshot_encoding.rs:69-70`、`ax_walk.rs:79`）。
  2. `computer.controls(snapshot="f1", query="Save", offset=0)` — 在已保留的完整观测上零设备 RPC 搜索/翻页（已有底层支持：`controls.rs:158-197`）。
  3. `detail="verbose"` 或 `format="json"` — 单次调用展开被折叠容器/完整属性，或为脚本/断言返回完整 JSON 契约。
  4. `computer.result(result_ref="r988d", pointer="/mapping")` — 通过 JSON Pointer 按需从 300 秒 `Presentation` 缓存提取仿射矩阵、能力详情或阶段耗时（已有底层支持：`presentation.rs:230`）。

#### L3 — 诚实视觉 + 坐标回退（衔接未来 Local Visual Perception / Pseudo-Tree 研究）

当面对 Tier 3 混合画布主视口或 Tier 4 纯黑盒应用时：
1. **诚实声明表面等级**：L1 头部明确标注 `surface=visual_only`（对应现有 `snapshot_encoding.rs:145` 中的 `visual_only` 判定）或 `surface=partial_tree (shell_controls=3)`，绝不假称语义树完整。
2. **交付受控视觉锚点**：自动随附 `view=v1`（默认 1280px JPEG q70，支持 `save_path` 或局部区域裁剪），引导模型走 `pixel` / `red_marker_cluster` 显式坐标定位，且依然保留窗口绑定、内容哈希/锚点重校验与租约守卫（`crates/rwi-core/src/lib.rs:388-455`）。
3. **面向 Local Visual Perception / Pseudo-Tree（本地视觉感知/伪语义树）的隔离接口预留**：
   - 在下一阶段引入本地轻量视觉检测/OCR（如 OmniParser / 本地 VLM 标注器）为 Tier 3/4 画布生成“视觉伪语义树”时，**必须与原生 OS 语义树实行硬命名空间隔离**：
     - 原生 AX/UIA 节点：前缀 **`f1:eN`**，`assurance=native-attested`，进入原生对象保留表与 `action_revision()` 强校验；
     - 本地视觉推断伪节点：前缀 **`f1:vN`**，行内强制显式标注 **`[visual-inferred, conf=0.92]`**（或归入独立围栏 ```` ```visual-pseudo-tree (inferred-not-os-attested) ````），底层走受控局部图像锚点（`pixel_anchor`）重校验，**绝不允许伪节点冒充原生 AX/UIA 身份或绕过安全文本框/模态框红线**。
   - 如此一来，未来的本地视觉感知能力即可**零语法断裂**地无缝接入同一套 L1/L2/L3 渐进披露文本格式。

### 4.4 扁平短句柄输入规范（彻底终结 226 字符哈希反查灾难）

对比 RWI 现状与 vNext 扁平短句柄入参（完整保留传统规范长 ID 100% 向后兼容）：

| 高频操作 | 当前入参摩擦（实测问题） | vNext 扁平短句柄入参 | 服务端自动还原与不变式保障（`rwi-mcp` → `rwi-agent`） |
|---|---|---|---|
| **绑定/附着窗口** | 须手拼 `target` (82 chars) + 严格 4 字段 `selection: {window, pid, native_epoch(64 chars), relation}`（`deny_unknown_fields` 致 Run 12 首次成功率仅 **`60.0%`**） | `computer.attach_window(window="dw2")` | `HandleTable` 还原完整 `{desktop_target, WindowSelection{window, pid, native_epoch, relation:"initial"}}` 发送至 `rwi-agent` 做实时 epoch 校验；过期 90s 严格 fail-closed。 |
| **捕获快照 / 下钻 / 增量 Diff** | 须拷贝 126 字符 `target` + 64 字符 `root_element` + 32 字符 `observation_ref`（总计 **222 chars**） | `computer.snapshot(target="w1", root_element="f1:e3", diff_from="last")` | `w1` 映射到钉死的 126 字符 window target；`f1:e3` 还原为 64 字符 SHA-256；仍校验同窗同根不串台。 |
| **语义点击 / 文本输入** | 须同时拷贝 `target` (126) + `frame` (36) + `element` (64) = **226 chars**；且 Wave 1A 曾发生误填回执 `frame` 致 `ambiguous_target` | `computer.click(ref="f1:e14")`<br>`computer.type_text(ref="f1:e18", text="hello")` | **单参数 `ref="f1:e14"` 原子编码 `(target=w1, frame=f1_uuid, element=sha256)`**！动作回执不再分配 `fN`，彻底杜绝 `receipt.frame` 误抄；裸 `e14` 拒绝（`invalid_handle_format`）；跨帧永不静默重映射。 |
| **控件分页检索** | 须区分 `observation_ref` 与 `details_ref`（均为 32 位 hex，`schema.rs:53` 专门写注释警告勿混用） | `computer.controls(snapshot="f1", query="Save")` | `f1` 内部直接关联对应 `observation_ref` 与 `frame`，消灭双 32-hex 混淆。 |
| **原始详情下钻** | 须拷贝 32 位 `details_ref` + 手猜 JSON 路径 | `computer.result(result_ref="r988d", pointer="/mapping")` | 短前缀 `rXXXX` 唯一指向 `Presentation` 缓存；L1 尾栏固定给出 `details=rXXXX`。 |

---

## 5. 一手参考文献与代码索引（Primary Source Index）

### 5.1 仓库源码实证（Read-Only Verified）
- `crates/rwi-core/src/lib.rs:156-224`（`Element` 16 字段定义与 `action_revision()` 语义保留/瞬态字段剥离逻辑）
- `crates/rwi-core/src/lib.rs:362-455`（`grounding_matches` / `evaluate_grounding` 语义与局部像素锚点重校验）
- `crates/rwi-core/src/lib.rs:510-517`（`WindowSelection` `#[serde(deny_unknown_fields)]`）
- `crates/rwi-mcp/src/gateway/convenience/controls.rs:63-145, 219-269, 310-358`（交互控件筛选、无名容器折叠、默认态 `enabled=true`/`visible=true`/`occluded=false` 省略、256 字符截断与 12 KiB 预算）
- `crates/rwi-mcp/src/gateway/convenience/schema.rs:3-65`、`snapshot_encoding.rs:10-165`、`snapshot_diff.rs:47-115`、`presentation.rs:230`（`root_element`、`diff_from`、`visual_only` 与 `computer.result` 300s 缓存）
- `crates/rwi-macos/src/native.rs:56-61, 95-112, 592-604, 633`（AX 预算、`TextClass` 安全隔离、窗口控制补名、SHA-256 ID）
- `crates/rwi-macos/src/native/ax_walk.rs:10-38, 125-288`、`ax_walk/table_rows.rs:12-169`、`ax_walk/passive_text.rs:13, 132-161`（透明包装跳过、`AXVisibleRows` 剪枝、被动文本 64 上限、`children_truncated` 父节点标记）
- `crates/rwi-macos/src/native/metadata/chromium_ax.rs:17-181, 285-301, 325-498`（Chromium/Electron/Flutter 分类、0-WeChat 零 IPC 排除、`-25208` 容忍、1200ms 实体化轮询与 2300ms 冷动作就绪守卫）
- `crates/rwi-windows/src/uia_semantics.rs:20-114, 217-286`（UIA 预算、透明包装、离屏行剪枝、WinUI 3 XAML Island 与 JavaFX/Avalonia 遮挡消歧）
- `crates/rwi-windows/src/uia/wake_host.rs:25-166`、`uia_walk/wake.rs:19-130`、`uia/observation.rs:344-363`（内核句柄钉死 + 0-WeChat 排除 + `WM_GETOBJECT(-4/-25)` 唤醒、`should_adopt_wake_retry`、debug `depth` 字段）
- 伴生主报告：`docs/research/2026-12-13-ai-friendly-rwi-wire-format-research.md`

### 5.2 外部一手基准、论文、官方文档与开源实现
- **StructEval (ICLR 2026 Journal Track) & 2026-10-22 Leaderboard JSON**: https://arxiv.org/abs/2505.20139 , https://tiger-ai-lab.github.io/StructEval/ , https://tiger-ai-lab.github.io/StructEval/static/data/leaderboard.json
- **Improving Agents Benchmarks (2025-09/10)**: https://www.improvingagents.com/blog/best-nested-data-format/ , https://www.improvingagents.com/blog/best-input-data-format-for-llms/ , https://www.improvingagents.com/blog/toon-benchmarks
- **LDF 2026 Research Notes (2026-10-17) & Cited 2026 Papers**: https://ldflabs.org/docs/research/ , McMillan (`arXiv:2602.05447`), Matveev (`arXiv:2603.03306`), Kutschka & Geiger *Notation Matters* (`arXiv:2605.29676`), Anthropic Token Counting Docs (https://platform.claude.com/docs/en/docs/build-with-claude/token-counting)
- **TOON Official Spec & Benchmark v4.4**: https://github.com/toon-format/toon
- **AgentOccam (ICLR 2025)**: https://arxiv.org/abs/2410.13825 , https://github.com/amazon-science/AgentOccam
- **Anthropic Engineering**: https://www.anthropic.com/engineering/writing-tools-for-agents , https://www.anthropic.com/engineering/code-execution-with-mcp
- **Desktop OS Tools (10)**:
  - Microsoft `winapp ui` (2026-11-09): https://learn.microsoft.com/en-us/windows/apps/dev-tools/winapp-cli/ui-automation , https://github.com/microsoft/winappcli
  - Vercel `agent-desktop`: https://github.com/vercel-labs/agent-desktop
  - `Windows-MCP`: https://github.com/CursorTouch/Windows-MCP , Issue #660 (https://github.com/CursorTouch/Windows-MCP/issues/660)
  - `mediar-ai/terminator`: https://github.com/mediar-ai/terminator
  - Microsoft `UFO²`: https://github.com/microsoft/UFO/blob/main/documents/docs/ufo2/app_agent/strategy.md
  - `Peekaboo`: https://github.com/openclaw/Peekaboo
  - `trycua/cua`: https://github.com/trycua/cua
  - `OSWorld` / `WindowsAgentArena`: https://arxiv.org/pdf/2409.08264
  - Anthropic Computer Use / OpenAI CUA: https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool , https://developers.openai.com/api/docs/guides/tools-computer-use
- **Browser / CDP Tools (7)**:
  - Playwright MCP: https://github.com/microsoft/playwright-mcp , https://playwright.dev/docs/aria-snapshots
  - Chrome DevTools MCP: https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/src/tools/snapshot.ts , https://github.com/ChromeDevTools/chrome-devtools-mcp/blob/main/src/tools/screenshot.ts , Issue #3307 (https://github.com/ChromeDevTools/chrome-devtools-mcp/issues/3307)
  - Vercel `agent-browser`: https://github.com/vercel-labs/agent-browser
  - `Browser-Use` & `Stagehand`: https://github.com/browser-use/browser-use , https://docs.stagehand.dev
  - `BrowserGym`: https://arxiv.org/html/2412.05467v4
  - `Skyvern` & `WebClaw`: https://www.skyvern.com/blog/skyvern-2-0-webvoyager-benchmark-results/ , https://github.com/kuroko1t/webclaw , https://dev.to/kuroko1t/how-accessibility-tree-formatting-affects-token-cost-in-browser-mcps-n2a
- **Android Mobile Tools (5)**:
  - `DroidRun` / `Mobilerun` (91.4% AndroidWorld): https://mobilerun.ai/blog/posts/achieving-914-on-android-world-a-new-approach-to-mobile-ui-automation , https://mobilerun.ai/benchmark/method/
  - `@mobilenext/mobile-mcp`: https://github.com/mobile-next/mobile-mcp
  - Callstack `agent-device`: https://github.com/callstack/agent-device
  - `Android-MCP`: https://github.com/CursorTouch/Android-MCP
  - `AndroidWorld`: https://github.com/google-research/android_world , https://arxiv.org/pdf/2405.14573
- **iOS Mobile & Cross-Platform Visual Tools (5)**:
  - Appium / `WebDriverAgent` 16.x: https://github.com/appium/appium-xcuitest-driver , https://www.blolabel.ai/blog/wda-16-13-faster-finds-not-faster-source/
  - Meta `facebook/idb`: https://github.com/facebook/idb/issues/767
  - `cameroncooke/AXe`: https://github.com/cameroncooke/AXe , https://simulator-use.dev/benchmarks
  - `Maestro` / `Maestro MCP` & `iOSWorld`: https://github.com/mobile-dev-inc/Maestro , https://arxiv.org/html/2606.09764v1
  - ByteDance `Midscene.js`: https://github.com/web-infra-dev/midscene
- **Real-World App Accessibility Evidence (Tier 3)**:
  - WeChat Windows `4.1.8.107` vs `4.1.13.12` `WM_GETOBJECT=0` (`Qt51514QWindowIcon`): https://juejin.cn/post/7700850888099676214 , https://github.com/fanyuantaier/wechatauto-replica
  - Flutter Desktop Accessibility (`ensureSemantics` & macOS AppKit AX crash): https://docs.flutter.dev/ui/accessibility/web-accessibility , https://github.com/flutter/flutter/issues/196872

---

## 5. 下个大版本（vNext+）联席前瞻调研总览与用户架构拍板（2026-12-14）

为便于下个大版本直接开工，本次同期完成的三大部分专项调研已统一归档至 `work/governance/research/`，并已按用户 `2026-12-14` 正式拍板确定了纯软件优先路线（**明确关闭硬件 KVM-over-IP 路线**）：

| 板块 | 归档文档 | 目标版本 | 已拍板核心方案与开工要点 |
|---|---|---|---|
| **第一块 · AI 友好格式与跨端树规范** | **本报告**（[2026-12-14-ai-friendly-rwi-format-supplement.md](./2026-12-14-ai-friendly-rwi-format-supplement.md)）+ 首报告（[2026-12-13-ai-friendly-rwi-wire-format-research.md](./2026-12-13-ai-friendly-rwi-wire-format-research.md)） | **vNext** | 仅面向 **2025–2026 现代活跃模型三档**（放弃 1.5–2 年前老旧小模型兼容税）；落地 **`rwi-text-v1` 语义折叠浅树 + 稀疏异常态必显 + 失败自动诊断卡（含 `^ invoke via:` 父节点提示）+ 按需 `verbose`/`json` 展开 + 扁平短句柄输入**；为视觉伪树预留 `fN:vM` 隔离命名空间。 |
| **第二块 · 本地轻量视觉感知、空间伪树与动态流量化** | [2026-12-14-local-visual-perception-pseudo-tree-research.md](./2026-12-14-local-visual-perception-pseudo-tree-research.md) | **vNext+**（与游戏流/视频流并行） | 面向 Tier 4 纯黑盒（远控客户端、Canvas、游戏、空 UIA 树 DirectUI）：**检测+OCR 与重型 Captioning（Florence-2）彻底解耦**，热路径控制在 `<100–140 ms`；构造 **2–3 层确定性空间包含伪树（`fN:vM`）+ 轻标注 SoM 压缩图**，有部分 AX/UIA 时做 **UFO² 式 IoU 去重融合**；视觉状态仅标 `inferred` 并用 **Hover 探针 + 动作后 ROI `DSSIM`/OCR 差分**闭环；动态流采用 `SCStream`/`DXGI` 脏矩形 → `dHash`/`DSSIM` → 纯 Rust `ByteTrack`（`<1 ms`）→ 语义事件增量流。按 **Stage 0（零模型 OS OCR+CV）→ Stage 1（ONNX `icon_detect_v3`/`ScreenParser` + `zoom_roi`）→ Stage 2（可选本地小 VLM Sidecar + 动态流）** 分步演进。 |
| **第三块 · 高权限弹窗拦截与嵌套 VM「套娃」纯软件通解** | [2026-12-14-privileged-input-hid-nested-vm-research.md](./2026-12-14-privileged-input-hid-nested-vm-research.md) | **vNext+** | **已正式关闭硬件 `KVM-over-IP` / 外置 HID 路线**，坚持 **100% 纯软件通解**：<br>1. **宿主机直管嵌套 VM（如 Mac → RWI Agent → Win 里的 VMware Workstation）**：绕过 `MKSEmbedded` (`System IL`) UIPI 拦截，新增纯软件 **`hypervisor_console` Provider**，直接对接 **VMware 内置 VNC/RFB + 客体可选 RDP / `vmrun`**（及 QEMU QMP、Hyper-V WMI、VirtualBox、`scrcpy`），**免每层安装 Guest Agent**；<br>2. **Windows 内远控其他黑盒虚拟机/远端机**：采用 **第二块「本地视觉伪树（`fN:vM`）」+ 宿主机软件输入保真增强（`KEYEVENTF_SCANCODE` 含完整 `0xE0` 扩展键 + 相对鼠标位移）**，必要且显式授权时再评估纯软件提权通道，严守 ADR 0002 安全失败闭环与身份诚实原则。 |

