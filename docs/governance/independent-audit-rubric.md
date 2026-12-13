# RWI 长期独立冷静终审官审查体系（Independent Audit Rubric v1.16）

> 维护者：RWI 长期独立冷静终审官（Track C · Independent Chief Auditor）
> 核心公理：**“研发侧的自验通过只是待证假说，而非终审事实；一次输入回执永远不等于目标已验证。”**

---

## 1. 终审官独立性铁律（Separation of Powers）

1. **绝对角色隔离**：终审官**永不编写或修补产品源码**、**永不合并 PR**、**永不放宽或删除既有测试**。发现问题只输出可复现的 `REJECT` 裁决书并打回 Mac/Win Session 整改。
2. **对抗与冷静视角**：不接受“单测全绿”“局部截图好看”“理论上不会出问题”等辩护；专找**跨工具契约裂缝、边界回归、静默退化、未验证的生产二进制漂移、过度承诺的文档表述**。
3. **审查体系自我演进（Living Rubric）**：每当线上真实使用（Track A）暴露出被既有测试漏过的逃逸 Bug，终审官必须在完成该轮复审后，在审查台账中提议并追加一条**永久回归门禁条款**（例如下文 P2 中的「2026-12-06 `9c1acd1` 教训条款」），防止同类问题二次逃逸。
4. **跨模型交叉审计**：涉及核心 Rust 变更、原生 OS FFI 或安全边界时，终审官应依据 `~/.config/magpie-stack/model-ladder.md` 派发不同模型家族的只读 SubAgent（例如 `antigravity:claude-opus-5-5` `thought_level: "high"` 或 `magpie-codex:codex/gpt-5.6-luna` `reasoningEffort: "high"`）做盲审交叉复核，消除单模型盲区。

---

## 2. 八大独立终审维度（8-Pillar Verification Matrix）

任何进入 `main` 的新提交、声称验收完成的新功能或缺陷修复，均须按以下 8 个维度逐项打分（`PASS` / `CONDITIONAL` / `FAIL` / `N/A`）并附实证出处：

### Pillar 1 — 架构与红线合规（ADR 0002 & Pure Rust）
- 产品后端与 MCP 运行时 100% 纯 Rust；原生 OS FFI 仅存于平台 crate（`rwi-macos` / `rwi-windows`），`rwi-mcp` 零平台 FFI、零业务 Oracle。
- 零 Python / `.NET` / PowerShell / AppleScript 隐藏子进程桥接。
- `python3 tools/check_architecture.py --workspace . --rules architecture/baseline.json` 严格 `0` 违规（且债务行数不新增）。

### Pillar 2 — 跨工具契约链一致性（Cross-Tool Contract Integrity）
- **永久教训条款（源自 2026-12-06 `9c1acd1` 线上逃逸事故）**：修改任何前置数据结构（如 `WindowRecord`、`DiscoveryQuery`、`Scene`、`Target`、`Lease`）后，**绝不允许仅验收该工具自身**；必须端到端验证整条下游消费链：
  `computer.targets` → `computer.discover`（含新过滤参数）→ `computer.attach_window` → `computer.detach_window` → `computer.bind_window` → `computer.observe` / `computer.snapshot` → `computer.controls` → 至少一项只读/安全隔离交互。
- 重点审查派生 `PartialEq` / `Eq` / `Hash` / `Serialize` 是否因新增展示/富化字段破坏权威身份比对或缓存键；已区分权威字段与富化字段的结构体（如 `WindowRecord`）**禁止在生产代码保留 `#[derive(PartialEq)]`**（`#[cfg_attr(test, derive(PartialEq))]` 除外）。
- **永久教训条款（源自 2026-12-07 `AUDIT-20261207-001`）— 下游 `wait_for` 契约同源与分页完备性门禁**：
  1. 凡修改 `discover` / `observe` 过滤参数或行字段并接入 `wait_for`，上下游大小写折叠必须统一为 Unicode `to_lowercase()`，且过滤真值源与输出行字段严格一致；
  2. `present=false` 缺席判定必须严格要求全分页扫完（`next_cursor` 严格为 JSON `null` 或缺省，空串 `""`、纯空白串 `"   "` 及非字符串均 fail-closed）且 `enumeration_complete == true` / `native_complete == true`，**严禁使用 `!= false`**；
  3. 平台未提供字段（如 macOS 无 `visible`）必须显式 fail-closed 报错（`capability_unavailable`），绝不可恒假误报缺席；多页游标轮询须在页间检查截止时间并防游标死循环。
- **永久教训条款（2026-12-07 `AUDIT-20261207-002` + Track A）— Schema 诚实度、上下文菜单与语义/几何解耦门禁**：
  1. 共享 Schema 枚举（如 `bind_window(relation="owned_popup")`）须与双端能力对齐或明确标注平台边界；macOS 上下文菜单（`AXShowMenu` → `AXMenu`）纳入跨工具回归覆盖。
  2. 控件语义身份（`object_serial`）须与纯几何位移（`Rect`）解耦，杜绝纯坐标位移误报 `object_serial:true`。
  3. 下游缓存工具（如 `computer.controls`）须透传真实 `native_complete` 严禁硬编码 `"unknown"`；遮挡摘要 `primary_class` 必须与 `top_interrupter.interruption_class` 一致（即使高危弹窗位于 `MAX_OCCLUDING_WINDOWS` 截断位之后）；默认关闭的可选能力（`browser.*` 的 `capability()` 与 `call()`）均禁止透出原始 OS `ENOENT`。
- **永久教训条款（2026-12-07 `AUDIT-20261207-004` B2 & B4 + `AUDIT-20261207-005` B2）— 多模态 `batch` 双向顺序、`view_id` 身份绑定、全步帧失效与局部 `root_element` 透明跳过同源门禁**：
  1. 混合 `computer.batch` 必须双向覆盖「坐标→文本」与「文本→坐标」离线回归单测；文本优先混合批次必须绑定并预校验 `view_id` 所属权威窗口身份（`pid`/`window`），严禁仅凭像素矩阵盲采纳变更后窗口为基线；任何变更步（含坐标步与文本步）必须一致清空 `latest_frame` 且禁止旧顶层 `args.frame` 覆盖更新的 `latest_frame`；拉取新焦点元素时严禁混用旧 `args.frame`，`hard_abort_code` 必须包含 `window_epoch_changed`；`computer.set_text` 等嵌套 `{"receipt":...}` 工具必须准确解包回执与错误码。
  2. `root_element` 局部钻取路径必须与全树观察保持一致的透明包装跳过、错误截断标记（`children_truncated=true`）与 `continue` 兄弟子树保留语义，严禁全树可发现的容器钻取必报 `stale_reference`。
- **永久教训条款（2026-12-07 `AUDIT-20261207-006` `C3`）— 可选参数跨端生产者实证门禁（Optional-Param Cross-OS Producer Parity Gate）**：凡共享 MCP Schema 宣称某参数可选并依赖设备端观测字段自动推断（如 `computer.batch` `type_text`/`press_key` 省略 `element` 依赖 `focused_element_ids`/`keyboard_focus`），必须在 macOS 与 Windows 双端均有真实生产者产出该字段并通过实机或真实生产者集成测试验证；若仅单端支持，必须在 Schema 与文档中显式标注平台边界，禁止仅凭 Mock 假定双端可用。
- **永久教训条款（2026-12-07 `AUDIT-20261207-008` `B1`）— 缓存投影增量等价门禁（Cache-Projected Delta Equivalence Gate）**：凡基于适配器原始缓存向调用方输出增量/差分投影（如 `computer.snapshot(diff_from)`），适配器必须在原始缓存外侧持久化调用方真实收到的作用域与投影参数（`target`、`root_element`、`projected_limit`，严禁污染 `computer.result` 原始载荷与 `metadata_sha256`），并在生成增量前严格校验 `target`、`window`/`pid`、非空相等 `scene.binding.native_epoch`、`root_element`（覆盖 Windows/旧版 Agent 无 `adapter_status.root_element` 形态）、`projected_limit == limit` 及无重复/空元素 ID；任一条件不满足必须 fail-closed 回退全量（`full_fallback`），严禁将前次因 `limit` 截断从未交付给调用方的控件静默计入 `unchanged_count` 或在同窗不同 epoch/子树间输出伪增量。
- **永久教训条款（2026-12-08 `AUDIT-20261208-002` `B1`/`B3`）— 嵌套 `{"receipt":...}` 全消费链同步解包门禁（Nested Receipt Consumer Parity Gate）**：凡在 `rwi-core`/`rwi-agent` 新增返回嵌套 `{"receipt": {"dispatch", "dispatch_error", ...}}` 信封的变更类工具（如 `computer.resize_window` / `computer.window_state` / `computer.set_text` / `focus_element` / `select_window_local`），必须同步穿透全部四条消费链并配对可判别离线单测：① `rwi-agent/src/runtime/dispatch/fence.rs`（`entered == true && dispatch != "returned"` 必置输入域围栏，`rejected_before_dispatch` 不围栏）；② `rwi-mcp/src/gateway/shutdown.rs::mcp_result`（将 `receipt.dispatch_error` 翻转为 `isError: true` 并提升顶层 `code`/`message`）；③ `rwi-mcp/src/gateway/repl/trace.rs` 与 `summary.rs`（正确解包 `dispatch`/`dispatch_error`，避免将成功/前拒误判为 `dispatch_unconfirmed`）；④ `rwi-mcp` 便利层及 `batch` 消费方（禁止手写拍平或虚构字段的伪造 `Receipt` Mock，且 `rejected_before_dispatch` 不得误清空 `Engine` 缓存快照/引用）。
- **永久教训条款（2026-12-08 `AUDIT-20261208-003`）— 结构化驱动禁硬编码工具白名单门禁（Structural-Dispatch Ban on Hardcoded Tool Whitelists）**：输入域围栏（`rwi-agent/src/runtime/dispatch/fence.rs`）、当前错误提升（`rwi-mcp/src/gateway/hotkey_result.rs::promote_current_error`）与 REPL 变更统计（`rwi-mcp/src/gateway/repl/trace/summary.rs`）严禁维护手写工具名白名单导致新工具或存量嵌套回执工具（如 `computer.hotkey`/`focus_window`/`move_window`/`set_text`/`browser.act`）静默漏判；必须分别由响应结构（`result.data.get("receipt")`）、历史查询排除表（仅豁免 `historical_lookup == true` 及只读历史/查询工具）与权威 `rwi_core::device::catalog::definitions()` 的 `d.writes` 结构化驱动，并配对多工具可判别回归单测。
- **永久教训条款（2026-12-08 `AUDIT-20261208-006`）— `wait_for(unblocked)` 独立中断/缺失遮挡 Fail-Closed 门禁**：`eval_unblocked` 与 `promote_snapshot_occlusion` 必须独立检测 `system_modal_present` 与 `interruption.requires_human_action`（禁止依赖 `window_occluded == true` 早返而漏判独立模态/人工介入中断），并在默认严格模式（`!allow_ordinary_occlusion`）下对缺失或 `null` 的 `window_occluded`（如 macOS `analyze_occlusion` 返回 `None` 或语义表面）严格 fail-closed，绝不将未知遮挡状态判为 `unblocked`。
- **永久教训条款（2026-12-09 `AUDIT-20261209-001`）— 紧凑工具面契约保真、跨平台方向描述同源与多层级遮挡/中断单调升级门禁**：
  1. 任何工具面瘦身/压缩模式（如 `--tool-surface compact`）**严禁**用无信息占位句全局覆写保留工具描述；必须保留各工具最小可执行语义契约（尤其是 `computer.js` 的 `rwi`/`state.*`/`emit`/`emitImage`/`rwi.call`/`rwi.window` 运行时 API 与不可重试/非目标证明声明），并在 `<= 40 KiB` 预算单测中同步断言关键契约词表存在；工具顶层描述与字段 Schema 对平台敏感语义（如 `computer.scroll` `delta_x` 在 macOS `CGEvent wheel2` 与 Windows `MOUSEEVENTF_HWHEEL` 的相反符号、Windows 专属键 `win`/`insert`/`f21..f24`）必须同源无矛盾。
  2. 多层级观测摘要聚合（`observation_consistency` / `adapter_status` / `native_details`）对安全敏感字段（`window_occluded`、`system_modal_present`、`interruption.requires_human_action`、`occluding_windows[*].requires_human_action`）必须跨层执行最严单调升级（严禁 `find_map` 取首层非阻断值掩盖后续层阻断证据）。
- **永久教训条款（2026-12-09 `AUDIT-20261209-003`）— 容器级原生动作与子项装饰动作投影资格区分门禁**：`computer.snapshot` 与 `computer.controls` 实施 12 KiB 控件噪声过滤时，必须区分容器级可操作原生动作（如 `UIAScroll`）与子项定位装饰动作（如 `UIAScrollIntoView`），在守住 `UIAImage`/`UIAText`/`UIAPane` 及纯 `UIAScrollIntoView` 噪声过滤的同时，允许通告 `"UIAScroll"` 的 Windows 原生滚动容器角色（`UIAList`/`UIADataGrid`/`UIATree`/`UIATable` 及 `UIADocument`）通过 `eligible_control` 投影（绝不依赖生产 `Element` 不存在的 `control_type` 字段），并配对 `compact_controls`、`control_page` 与 12 KiB 预算回归单测。
- **永久教训条款（2026-12-09 `AUDIT-20261209-010`）— 跨 Crate 语义围栏白名单同步门禁（`v1.15-1`）**：凡平台后端新增返回 `native_action_unconfirmed`（`held_input_resources: false`, `replay_allowed: false`）的原生语义动作 API（如 `"UIAScrollPattern"`），必须同步核对并更新 `crates/rwi-agent/src/runtime/dispatch/fence.rs`（`semantic_without_held_input` / `needs_execution_input_fence`）及可判别单测，严防单端限制改文件导致偶发 COM/AX 故障误围栏整个输入域。
- **永久教训条款（2026-12-13 `AUDIT-20261213-001`）— Agent / MCP / Multi-Harness Skills 原子锁步与版本握手门禁（`v1.16-1`）**：① `rwi-mcp` 与 `rwi-agent` 必须在握手/`computer.targets`（`adapter_runtime` / `devices[*].state.build_info`）与 `--version` 中显式暴露各自构建版本、短 git SHA 与协议特性位，一旦检测到 `rwi-agent` 与 `rwi-mcp` 版本/提交/特性分裂（或旧 Agent 缺失 `build_info`），必须在 `computer.targets` 顶层显式输出 `version_drift_warnings` 且在 16 KiB 预算压缩与 `structured_summary_v1` 投影中严格保留（杜绝静默老 MCP 调新 Agent）；② 凡修改 `rwi-mcp` 工具 Schema、截图编码参数、故障分类或新增平台能力，同一 PR 必须同步更新 `real-world-interaction` / `rwi-macos` / `rwi-windows` 全部 3 份 Skill（含中英双语高命中率日常桌面动作意图触发 frontmatter）并经单一原子部署/同步脚本（`tools/sync_rwi_macos_prod.py`）一键对齐本机 `rwi-mcp`、`rwi-agent` 与 Claude / Codex / Gemini / T3 Code / Antigravity / Magpie 全部已装 Harness Skills 且通过 SHA-256 闭环校验。
- **永久教训条款（2026-12-13 `AUDIT-20261213-002`）— 慢推理模型绑定同源刷新与 Live 非争锁/宿主作用域门禁（`v1.16-2`）**：① 纯只读选窗绑定工具（`computer.bind_window` 与 `computer.attach_window`，`relation == Initial`）必须对 `catalog_expired` 具备同源的严格 `(window, pid, native_epoch, same_context)` 自动刷新能力并统一只读目录 TTL 至 `90s`（独立保留 `30s` 激活新鲜度门禁），防止高推理模型 35–90s 思考延迟触发无谓失败与逃逸；② Live 预览帧管线严禁与排他工具执行锁（`context.gate`）争锁丢帧、严禁每帧执行多次全分辨率无损 PNG 重编或 250ms 级 AX 探针；原生浮窗严禁在本地前台默认全局无条件 `orderFrontRegardless` 侵入无关应用/会话。

### Pillar 3 — 安全、身份、租约与不可重放（Safety & Fail-Closed）
- 主机/访客/会话/席位/桌面/PID/进程启动时间/窗口 epoch 强校验无旁路。
- 重连、超时、取消绝不重放输入；未知模态/遮挡/敏感密码框严格 fail-closed。
- 绝对红线核查：代码、测试、验收产物中**0 接触微信**（`WeChat.app` / `WeChat.exe` / `Weixin.exe` / `WXWork` / `WeWork` / `企业微信`）。
- **永久教训条款（2026-12-07 `AUDIT-20261207-004` B3 + `AUDIT-20261207-005` B3）— 红线进程零前置 IPC 排除与锁屏键值存在性 Fail-Closed 门禁**：
  1. 凡涉及微信/企业微信（`wechat`/`weixin`/`wxwork`/`wework`/`wecom`/`微信`/`企业微信`/`企業微信`/`com.tencent.xinWeChat`/`com.tencent.WeWorkMac`）的进程排除判断，必须在向目标 PID 发送**第一条** AX/UIA/Win32 消息（包括 `AXTitle`）之前经只读进程可执行路径 + `bundleIdentifier` 完成 fail-closed 过滤；当路径/进程名不可读（`None`）时必须立即跳过唤醒/探测。
  2. macOS `CGSessionCopyCurrentDictionary()` 安全布尔字段（如 `CGSSessionScreenIsLocked`）须保留键存在性（`!raw.is_null()`）并同时兼容 `CFBoolean` 与无损整数 `CFNumber`；键存在但值类型无法解析时必须严格 fail-closed，严禁静默回退 `"unlocked"`。
- **永久教训条款（2026-12-08 `AUDIT-20261208-002` `B2`/`B4`）— 双端原生变更器零前置排除、全鉴权、有界收敛与跨端契约诚实门禁**：
  1. 任何新增原生变更器或只读探测路径（含窗口尺寸/状态管理、`AXSheet` 分类），必须在首个原生 IPC 前执行零前置红线排除（`target_excluded` / `target_identity_unavailable`），变更路径必须完整核验 `allow_input`、OS 权限（`AXIsProcessTrusted`）、实时会话/锁屏与 `process_epoch`、`!semantic_only`、`authorized_display` 及精确句柄匹配（macOS `_AXUIElementGetWindow == Some(self.window)`，禁止几何单候选回退），且回滚状态（如 `pre_maximize_rect`）仅允许在写操作全部成功后提交或清空；`AXSheet` 探测失败/超时必须 fail-closed 禁止静默降级至父窗截屏，并不得在高频只读轮询（`capture_visual` / `wait_for(visual)`）中反复发送 AX IPC。
  2. 原生异步窗口状态变更（最小化/最大化/恢复）必须具备有界收敛轮询（输出 `settled` 与准确回读状态）、使用真实工作区（macOS `NSScreen.visibleFrame` / Windows `rcWork`，禁止硬编码刘海/任务栏像素）、对齐双端状态机错误码与幂等无派发短回路；共享 Schema 与文档必须诚实标注跨端坐标单位（macOS 逻辑点 vs Windows PMv2 物理像素）与焦点副作用语义（绝不声称 Windows `ShowWindowAsync` 永不改前台）。
  3. **克隆缓存透传、Live 热路径零每帧 AX IPC 与禁止错误缓存为 `false`（`AUDIT-20261208-003`）**：`visual_copy()` 必须透传同窗已缓存的 `sheet_surface`，Live Preview 的已验证 sheet 子窗口须在进入截屏前显式标记 `sheet_surface = true` 实现热路径每帧零 AX IPC（若冷路径发生 AX 探针必须通过 `sheet_ax_probed` 如实上报）；`AXRole`/`AXSubrole` 读取遭遇真实 AX IPC 故障（如 `-25204`）必须 fail-closed 透传错误，严禁 `.unwrap_or(false)` 并将故障结果缓存为 `Some(false)`；`authorized_display` 校验必须对 `display == None`（最小化/离屏/旋转屏）无条件 fail-closed，且状态收敛判定禁止用 `minimized_after != Some(true)` 或 1px 偏移捷径伪造 `settled: true`。
  4. **双端高危系统会话热键纵深拒止门禁（`AUDIT-20261208-006` + `AUDIT-20261209-001`）**：双端键盘解析层统一对高危系统会话热键实施前置拒止（`unsupported_chord`）并配离线全别名单测：Windows 端拒止 `Win+L`（含 `desktop_keys=true` 及全部修饰键别名）、`Ctrl+Alt+Delete` 等；macOS 端拒止 `Cmd+Opt+Esc`（强制退出）、`Cmd+Ctrl+Q`（锁屏）与 `Cmd+Shift+Q` / `Cmd+Opt+Shift+Q`（注销）及其全部修饰键/键名别名（`command`/`super`/`meta`/`option`/`opt`/`alt`/`control`/`ctrl`/`shift`/`escape`/`esc`）。
  5. **macOS `AXError` SDK 常数核验与动作数组严格 Fail-Closed 门禁（`AUDIT-20261209-001`）**：凡在 `rwi-macos` 依据 `AXError` 数值放行合法缺席/空集，必须对照 Apple SDK `AXError.h` 核准精确数值（严禁混淆 `kAXErrorAttributeUnsupported = -25205` 与 `kAXErrorActionUnsupported = -25206`），且对 `CFArray` 中任意非 `CFString`/解码失败条目严格置 `actions_known = false`（严禁 `filter_map` 静默丢弃后仍报已知）。
  6. **macOS 系统透明壳豁免实机属性核验与禁止 `kCGWindowMemoryUsage` 伪判别门禁（`AUDIT-20261209-005`）**：严禁使用 `kCGWindowMemoryUsage` 判定现代 IOSurface/Metal 窗口是否渲染像素（macOS 27.3 实机全机恒为 `2448 B`）；豁免系统透明壳必须经内核 `libc::proc_pidpath` + `owner_name` 一致性核验并附带活跃显示器完整全屏几何边界约束（严禁放行局部 Dock 栏/浮层/菜单），对 `NotificationCenter`（`layer=23`）等可动态承载可见通知卡片的全屏宿主壳必须执行有界短超时（`<= 250ms`）只读 AX 可见子区域精确裁剪（空闲返回 0 区域放行、可见 `AXNotificationCenterAlert`/卡片按精确子矩形参与遮挡判定、任何 AX 故障/超时/未匹配窗口严格 fail-closed 保留完整壳矩形）。
  7. **AX 祖先遍历安全守卫与共享元素超时 RAII 还原门禁（`AUDIT-20261209-008`）**：① 任何基于有界 `AXParent` 回溯的安全守卫（如 WebKit/Safari/`WKWebView` 未聚焦 `set_text` 守卫）在遭遇遍历超时、`AXParent` 缺失（`-25205`/`-25212`）、跨 PID 中断或跳数截断时，必须落入不完整遍历兜底并给予元素属性读取独立短预算（严禁复用已耗尽的遍历截止时间）；当元素属性不可读（`None`）且进程非已验非目标引擎（如 Chromium/Electron/Firefox）时必须严格 fail-closed，绝不可放行；仅允许在 `CFEqual(parent, pinned_window)` 或 `AXWindow`/`AXApplication` 处正常终止，严禁按 `AXDialog`/`AXPopover`/`AXSheet` 等可出现在 Web DOM 内部的角色串提前截断。② 凡在共享 `AXUIElement`（如 `sample.element`）上临时缩减 `AXUIElementSetMessagingTimeout` 的读前守卫，必须在函数入口使用 RAII `Drop` 守卫于全部退出路径无条件还原原超时并配离线可判别单测，防止后续不可重放原生写入继承 1ms 残余超时触发假 `-25204`。

### Pillar 4 — 双端对等性与诚实退化（macOS ↔ Windows Parity）
- 共享协议字段、别名、长度上限、错误码在 macOS 与 Windows 保持语义一致。
- 任一平台暂不支持的能力或部分缺失数据（如无权限/受保护进程缺少 `owner_name`）必须诚实报告（如 `enumeration_complete: false`），绝不静默伪造或夸大覆盖率。
- 检查 `cargo xwin clippy --target aarch64-pc-windows-msvc` 与 GitHub Actions 双端（`macos-latest` + `windows-latest`）均全绿。
- **永久教训条款（2026-12-07）**：宿主机 `rwi-mcp` 扩展 `TargetArgs` 等请求字段时须明确评估旧版远端 Agent 混部行为并推进双端同步；Windows 应用归属须穿透 UWP `ApplicationFrameHost.exe`（仅认权威 `Windows.UI.Core.CoreWindow`，未解析时诚实计入 `missing_owners` 降低 `enumeration_complete`）、处理 `ERROR_INSUFFICIENT_BUFFER`，且全仓所有 `extern "system"` 枚举回调（含 `find_visible_hwnd_for_pid::enum_top`）必须包裹 `std::panic::catch_unwind`；双端虚拟表格/大列表可见行裁剪（macOS `AXVisibleRows`+结构子节点 256 上限、Windows UIA 行裁剪）在触及容量上限或发生可见/结构子节点丢弃时，必须同步计入 `dropped_queue_nodes` 并置父节点 `children_truncated = true`（确保 `complete: false`），严禁静默丢失子节点。
- **永久教训条款（2026-12-08 `AUDIT-20261208-006`）— Windows COM/UIA & Win32 真机硬件契约门禁**：① 读取 `UIA_Is*PatternAvailablePropertyId` 必须使用 `GetCachedPropertyValueEx(..., ignoreDefaultValue = false)`（禁止 `true` 将默认 `VARIANT_FALSE` 转为 `NotSupported` 触发保守退化）；② 所有 Win32 导航/编辑扩展键（含 `VK_INSERT 0x2D`、`VK_DELETE 0x2E`、`Home/End/PgUp/PgDn/Arrows/LWin`）发送 `SendInput` 必须置 `KEYEVENTF_EXTENDEDKEY` 并配离线可判别单测（避免落为 `Numpad0`），小键盘算术键 `VK_ADD 0x6B` 保持非扩展键；③ 调用 `IUIAutomation2::SetTransactionTimeout` 必须尊重 Windows 50ms 硬件下限（`>= Client::MIN_TRANSACTION_TIMEOUT_MS`，防止 `E_INVALIDARG 0x80070057`）并配合 RAII 退出恢复与事后总预算 fail-closed 断言。
- **永久教训条款（2026-12-09 `AUDIT-20261209-010`）— Windows 拖拽零插入释放守卫、有界祖先遍历与 `vars_os` 防 Panic 门禁（`v1.15-2`）**：① `SendInput` `inserted == 0` 跳过释放清理须同时覆盖批处理与轨迹拖拽 `Held` 释放路径；② 声明软/硬时间预算的只读 UIA/AX 探针不得直接调用内部写死 1,500 ms 循环的 `under_root` 辅助函数，须透传剩余 `deadline`；③ Windows 进程环境块构造一律使用 `std::env::vars_os()`（禁用 `std::env::vars()`），防止任意无关非 Unicode 环境变量导致守护进程 panic。

### Pillar 5 — 性能、延迟与 Token 负载纪律（Perf & Payload Budget）
- 分页响应严格受控（如 `discover` `<= 12,288 B`）、图标内联严格受控（`<= 4096 chars`）。
- 热路径无无界遍历、无不必要图像光栅化、无缓存无限增长（必须有界 LRU/上限）。
- 与上一基线相比，核心工具（`discover`/`attach_window`/`bind_window`/`snapshot`）无明显延迟退化。
- **永久教训条款（2026-12-09 `AUDIT-20261209-001`）— 紧凑工具面预算与契约双守卫**：`--tool-surface compact` 等工具面瘦身模式必须在守住 `<= 40 KiB` 负载预算的同时保留各工具最小可执行语义契约（严禁以通用占位句覆写 `computer.js` 运行时 API 与核心工具不变式），并在离线预算单测中同步断言契约词表存在。
- **永久教训条款（2026-12-07 Track A `007` + `AUDIT-20261207-003` + `AUDIT-20261207-004` B1 + `AUDIT-20261207-005` B1 + `AUDIT-20261207-006` C1 + `AUDIT-20261207-008`）**：`computer.targets` 16 KiB 预算判定必须计入 `presentation`（含动态写回的 `omitted_sections`）包装体积并覆盖 macOS + Windows 双端在线及无 `targets[]` 的锁屏/不可用原生设备；压缩模块内各阶清理器（含 Tier-1 `compact_section_object`）必须统一复用同一份基于 `_` 词边界分词与值语义真值判定（`is_fault_key` + `is_truthy_fault_value`）的故障守卫（禁止各自维护缩水白名单，同时避免 `"default"`/`false`/空串误伤预算），绝不抹除 `error` / `last_error` / `last_error_detail` / `reason` / `code` / `dispatch_error` / `reconnect_failure` / `original_failure` 及嵌套故障对象（含 Windows `pointer_feedback["error"]`、故障 `adapter_transport` 及嵌套 `pointer_move/*/last_error`），仅在 `service_process_status == runtime_status` 精确相等时才可折叠（严格保留 Windows 进程/令牌字段与 macOS 安全/TCC 分歧）；非字符串 `adapter` 一律视为未知不触碰；`active_targets[*].device_id` 须从权威设备列表匹配支持含 `:` 的合法 ID；`Call::Describe` 须对 permit、建连、收发与单次断连重连共享单一总截止时间（`<= 1.5s`）且本地未发送超时（含建连本地超时）不得清空健康连接池。

### Pillar 6 — 生产二进制与部署一致性（Production Artifact Attestation）
- 核对本机已部署 `~/Library/Application Support/RealWorldInteraction/client-v1/bin/rwi-mcp` 与 `RWI Agent.app/Contents/MacOS/rwi-agent` 是否与 `origin/main` 声明部署版本一致、无陈旧落后。
- 校验 `codesign --verify --strict --deep`（合法证书 `24B346A95EC8F450F7D8433A2E1876568DBCB2F8`、无 `.bak`/临时文件残留于 `.app` 内）、`launchctl` 运行态与 **4/4 macOS 27.3 TCC** 完整性。
- 核对 Win11 生产部署记录（如有同步变更，检查 Win 端是否已同步合流或登记于 `work/governance/dispatch-queue-win.md`）。
- **永久教训条款（2026-12-13 `AUDIT-20261213-001` · `v1.16-1`）**：核验 `python3 tools/sync_rwi_macos_prod.py --verify-only` 返回 `ok: true, drifts: []`，确认本机生产 `rwi-mcp` 与 `RWI Agent.app` 的 `--version` 版本/短 git SHA 一致且 Claude / Codex / Gemini / T3 Code / Antigravity / Magpie 全部已装 Harness 的 3 份 RWI Skill 与主仓规范源 SHA-256 100% 一致，同时验证活 `rwi-mcp` `computer.targets` 无 `version_drift_warnings` 漂移。

### Pillar 7 — 对抗性边界与真实用户场景压测（Adversarial Edge-Case Probing）
- 使用**与研发自测不同**的边界输入独立试探：
  - 空标题窗口 / 超长 UTF-8·CJK 标题 / 特殊字符
  - 同应用多窗口（防串窗）
  - 非法参数组合（如 `cursor` + `owner_contains`、`owner_contains=""`、超 256 B）
  - 过期的 `native_epoch` / 已关闭窗口的 `attach_window`（验证正确 fail-closed 而非崩溃）
  - 仅在桌面已解锁时使用安全隔离测试应用（如后台拉起 `Calculator` / 隔离 `TextEdit`，`finally` 必清理）；若桌面处于锁屏/休眠状态，**诚实标注 `live_skipped_screen_locked`**，绝不伪造实机通过！

### Pillar 8 — 证据完整性、文档诚实度与可复现性（Evidence Integrity）
- 所有涉及截图的交付须通过 `PIL.Image.verify()` + `load()`（`BAD=0`），且实际图像内容与文字结论逐一对应。
- 复核 [implementation-status.md](../product/implementation-status.md) 近期段落的全部相对文件链接是否真实存在（零死链），以及描述是否存在夸大、过期 SHA-256 或未闭环声明。
- **永久教训条款（2026-12-07）— 子会话环境变量隔离单测门禁**：任何依赖进程环境变量切换特性的离线单测必须在测试内显式隔离宿主环境，确保在 `T3CODE_THREAD_ID="thread:delegated-task:test"` 下 `cargo test --workspace --locked --offline` 100% 确定性通过。
- **永久教训条款（2026-12-09 `AUDIT-20261209-005`）— 系统遮挡豁免双向实机验真门禁**：凡修改 OS 遮挡过滤或系统透明壳豁免逻辑，实机验收与离线测试必须同时覆盖三向实证：① 正向免误报（真实系统空闲壳不阻断无重叠窗口）；② 伪造/非全屏拦截（第三方伪造 `owner_name`、局部非全屏壳与探针失败严格 fail-closed）；③ 真实系统横幅/弹窗遮挡拦截（窗口置于真实可见系统横幅之下必须严报 `window_occluded=true`、`system_modal_present=true` 并令 `wait_for(unblocked)` 拒止）。
- **永久教训条款（2026-12-07 `AUDIT-20261207-003` 补齐 + `AUDIT-20261207-005` B2 & B5 + `AUDIT-20261207-006` C1 + `AUDIT-20261207-008` B1）— 行为修复强制匹配离线回归单测、防伪 Mock、分支可达性、时序可判别性与投影增量等价门禁**：任何安全边界加固、契约缺陷修复、超时/预算收口、缓存增量投影或跨工具回归修复，必须同步提交可离线确定性复现原缺陷与验证修复结果的专门单元测试（缓存增量投影必测跨 `limit`、跨 `root_element` 含无元数据形态、`native_epoch` 变更/缺失与重复元素 ID 冲突）；`rwi-mcp` 便利层单测 mock 设备端工具（如 `computer.set_text` / `focus_element` / `act_checked`）时必须使用 `rwi-core`/`rwi-agent` 真实嵌套响应包络（禁止手写拍平假结构掩盖契约断裂）；凡为修复特定内部错误分支（如 `Failure::local_not_sent`）新增的回归单测，必须验证分支可达性与回退可判别性（回退对应生产代码后测试必败，禁止仅在更早入口超时即通过的伪覆盖测试）；所有超时/共享截止回归单测必须满足数学可判别性（修复前缺陷态耗时严格高于断言上限，例如共享 1.5s 测试首段延迟 `>= 1050ms` 且断言 `< 1900ms`）。

---

## 3. 终审裁决等级与强制输出格式

每次终审必须将完整报告写入 `work/governance/audits/AUDIT-YYYYMMDD-NNN.md`，并更新 `work/governance/ticket-ledger.json`：

- **`APPROVE`**：P1–P8 全部 `PASS`（或非适用项显式标 `N/A`），无未解决高危风险；可放心作为稳定基线。
- **`APPROVE_WITH_CONDITIONS`**：核心路径安全可用，存在明确的低/中危遗留（如 Win 端待拉取重编、某项非阻断文档小修），列出限期补齐条件。
- **`REJECT (BLOCK)`**：任一 Pillar 出现 `FAIL`（架构违规、跨工具契约回归、安全/身份旁路、生产二进制与主干漂移、未复现虚假 PASS 等）。**必须立即调用 `t3_thread_send`（`mode="queue"`）将带精确复现命令、错误输出与根因定位的驳回单打回对应 Mac/Win Session**，并在 `work/governance/ticket-ledger.json` 挂起追踪，直至整改后通过二次复审！

---

## 4. 审查体系演进日志（Rubric Changelog）

- **v1.16（2026-12-13）**：吸收 `AUDIT-20261213-001` 与 `AUDIT-20261213-002` 自进化条款：① Pillar 2 & Pillar 6 新增 `v1.16-1`「Agent / MCP / Multi-Harness Skills 原子锁步与版本握手门禁」（`rwi-mcp` 与 `rwi-agent` 显式暴露构建版本/短 SHA/协议特性位并在 `computer.targets` 顶层输出受保护 `version_drift_warnings`；同步维护全 3 份中英双语高命中触发 Skills 并以单一原子脚本对齐本机二进制与全 Harness Skills 做 SHA-256 + 证书指纹闭环校验）；② Pillar 2 & Pillar 5 新增 `v1.16-2`「慢推理模型绑定同源刷新与 Live 非争锁/宿主作用域门禁」（`bind_window` 与 `attach_window` 同源 `catalog_expired` 自动刷新 + 90s 只读目录 TTL / 30s 独立激活门禁；Live 解耦 `context.gate`、消除无损 PNG 重编与每帧重型 AX 探针、禁用本地前台默认全局 `orderFrontRegardless`）。
- **v1.15（2026-12-10）**：吸收 `AUDIT-20261209-010` 自进化条款：① Pillar 2 新增 `v1.15-1`「跨 Crate 语义围栏白名单同步门禁」（平台后端新增返回 `native_action_unconfirmed` + `held_input_resources: false` + `replay_allowed: false` 的原生语义动作 API 时须同步更新 `rwi-agent/src/runtime/dispatch/fence.rs` 并配单测）；② Pillar 4 新增 `v1.15-2`「Windows 拖拽零插入释放守卫、有界祖先遍历与 `vars_os` 防 Panic 门禁」（`inserted == 0` 跳过释放覆盖轨迹拖拽 `Held`、有界探针透传剩余 `deadline` 禁止调用 1,500 ms 硬编码 `under_root`、Windows 环境块一律使用 `std::env::vars_os()`）。
- **v1.14（2026-12-09）**：吸收 `AUDIT-20261209-008` 自进化条款：Pillar 3 新增「AX 祖先遍历安全守卫与共享元素超时 RAII 还原门禁」（`AXParent` 缺失/超时/跨 PID/超跳截断一律走不完整遍历兜底并以独立短预算读取元素属性，不可读且非已知非 WebKit 浏览器严格 fail-closed；仅 `CFEqual(parent, window)` 或 `AXWindow`/`AXApplication` 正常终止，禁按 `AXDialog`/`AXPopover`/`AXSheet` 截断 web 祖先链；共享目标元素超时调整必须用 RAII `Drop` 守卫在全部退出路径还原并配单测）。
- **v1.13（2026-12-09）**：吸收 `AUDIT-20261209-005` 自进化条款：Pillar 3 & Pillar 8 新增「macOS 系统透明壳豁免实机属性核验与禁止 `kCGWindowMemoryUsage` 伪判别门禁」（严禁以 `kCGWindowMemoryUsage` 判别像素渲染；全屏系统壳须校验内核路径 + `owner_name` 一致 + 活跃显示器完整几何边界；`NotificationCenter` 全屏壳采用 `<= 250ms` 有界只读 AX 可见子区域精确裁剪且故障 fail-closed；实机验收须覆盖正向免误报 + 伪造/非全屏拦截 + 真实系统横幅遮挡拦截）。
- **v1.12（2026-12-09）**：吸收 `AUDIT-20261209-003` 自进化条款：Pillar 2 新增「容器级原生动作与子项装饰动作投影资格区分门禁」（区分 `UIAScroll` 与 `UIAScrollIntoView`，确保通告 `"UIAScroll"` 的 Windows 原生滚动容器 `UIAList`/`UIADataGrid`/`UIATree`/`UIATable` 及 `UIADocument` 不因生产 `Element` 无 `control_type` 而被 `snapshot`/`controls` 静默过滤，同时守住装饰性节点 12 KiB 预算过滤）。
- **v1.11（2026-12-09）**：吸收 `AUDIT-20261209-001` 全部 2 条自进化条款：① Pillar 2 & 5 新增「紧凑工具面契约保真与跨平台方向描述同源门禁」（严禁 compact 模式用占位句覆写 `computer.js` API 及工具契约、强制 `<= 40 KiB` 单测断言关键契约词表、严禁 `computer.scroll` `delta_x` 等跨端方向/键名描述与 Schema 矛盾）；② Pillar 2 & 3 新增「macOS `AXError` SDK 常数核验（区分 `-25205` 与 `-25206`）、动作数组严格 fail-closed（禁 `filter_map` 静默丢弃）、多层级遮挡/中断最严单调升级及 macOS 注销热键 `Cmd+Shift+Q`/`Cmd+Opt+Shift+Q` 拒止门禁」。
- **v1.10（2026-12-08）**：吸收 `AUDIT-20261208-006` 自进化条款：① Pillar 4 新增「Windows COM/UIA & Win32 真机硬件契约门禁」（`GetCachedPropertyValueEx(Is*PatternAvailable, false)`、`VK_INSERT` 等导航/编辑扩展键 `KEYEVENTF_EXTENDEDKEY`、`SetTransactionTimeout >= 50ms` 下限与 RAII 恢复）；② Pillar 2 & 3 新增「`wait_for(unblocked)` 独立中断/缺失遮挡 fail-closed 与双端高危系统会话热键（Windows `Win+L`、macOS `Cmd+Opt+Esc`/`Cmd+Ctrl+Q`）全别名纵深拒止门禁」。
- **v1.9（2026-12-08）**：吸收 `AUDIT-20261208-003` 自进化条款：① Pillar 2 新增「结构化驱动禁硬编码工具白名单门禁」（`fence.rs` 按 `result.data.get("receipt")` 解包、`promote_current_error` 泛化至所有非历史查询工具、`summary.rs` 由 `catalog::definitions()` `d.writes` 派生）；② Pillar 3 补齐「`visual_copy()` 缓存透传、Live 热路径零每帧 AX IPC、禁止 AX 错误缓存为 `false`、`authorized_display(None)` 无条件 fail-closed 与严格目标态收敛门禁」。
- **v1.8（2026-12-08）**：吸收 `AUDIT-20261208-002` 自进化条款：① Pillar 2 新增「嵌套 `{"receipt":...}` 全消费链同步解包门禁」（强制覆盖 `fence.rs`、`shutdown.rs::mcp_result`、`repl/trace.rs`+`summary.rs` 与便利层真实 `Receipt` 单测，`rejected_before_dispatch` 不清缓存）；② Pillar 3 新增「双端原生变更器零前置排除、全鉴权、有界收敛与跨端契约诚实门禁」（零前置微信排除、完整原生鉴权与精确句柄匹配、真实 `NSScreen.visibleFrame`/`rcWork` 工作区、有界收敛轮询、`AXSheet` 探测 fail-closed 且不向高频 `capture_visual` 注入 AX IPC、跨端单位与焦点声明诚实）。
- **v1.7（2026-12-07）**：吸收 `AUDIT-20261207-008` 自进化条款：① Pillar 2 & 8 新增「缓存投影增量等价门禁」（`diff_from` 必须持久化外侧 `target`/`root_element`/`projected_limit` 且校验非空相等 `native_epoch` 与无重复元素 ID，严禁跨 `limit`/跨子树/跨 epoch 伪增量与静默漏控件）；② Pillar 4 收紧双端虚拟表格可见行裁剪的 `dropped_queue_nodes` 与 `children_truncated` 诚实计账；③ Pillar 5 固化值语义故障谓词（`_` 词边界 + `is_truthy_fault_value`）防误伤预算。
- **v1.6（2026-12-07）**：吸收 `AUDIT-20261207-006` 全部 2 条自进化提案：① Pillar 2 & 4 追加「可选参数跨端生产者实证门禁」（双端真实产出或显式标注平台边界）；② Pillar 5 & 8 追加「共享故障谓词统一复用与分支可达性回归门禁」（Tier-1 `compact_section_object` 与主守卫统一复用 `is_fault_key`/`has_fault_field`、新增分支修复单测必须保证分支可达与回退必败）。
- **v1.5（2026-12-07）**：吸收 `AUDIT-20261207-005` 全部 3 条自进化提案并收紧 P5：① Pillar 8 追加防伪 Mock 与时序可判别性门禁（真实嵌套 `{"receipt":...}` 包络 + 数学可判别超时阈值）；② Pillar 3 追加零前置 IPC 排除（含 `WeCom`/`企業微信`/`bundleIdentifier`）与 `CGSSessionScreenIsLocked` 键存在性 fail-closed 门禁；③ Pillar 2 追加 `view_id` 权威窗口身份预校验与全步骤 `latest_frame` 失效一致门禁；④ Pillar 5 收紧 `service_process_status` 精确相等折叠、Windows `pointer_feedback["error"]`/非字符串 `adapter`/多阶故障保护及 `Describe` 本地预检超时不清空连接池。
- **v1.4（2026-12-07）**：吸收 `AUDIT-20261207-004` 全部 3 条自进化提案并补齐 v1.3 正文遗漏：① Pillar 8 正式写入「行为修复强制匹配离线回归单测门禁（Zero-Test-Fix Ban）」；② Pillar 3 新增红线进程（微信/企业微信）路径优先 fail-closed 与 macOS `CGSSessionScreenIsLocked` `CFBoolean`/`CFNumber` 双兼容门禁；③ Pillar 2 新增多模态 `batch` 双向顺序/焦点帧配对/`window_epoch_changed` 硬中止/纯空白游标拒止与 `root_element` 透明跳过同源门禁；④ Pillar 5 收紧 `service_process_status` 故障保护、`omitted_sections` 预算闭环、无 `targets[]` 原生设备压缩与 `Call::Describe` 单一共享 `<= 1.5s` 总截止时间。
- **v1.3（2026-12-07）**：吸收 `AUDIT-20261207-003` 永久门禁条款（`computer.targets` 计入 `presentation` 体积的跨端双机 16 KiB 压缩 + 故障字段保护 + 含冒号 `device_id` + `Call::Describe` 1.5s 快败；遮挡 `primary_interrupter` 免受 Top-5 截断 + `browser.session::call()` 统一脱敏 + `wait_for` 严苛 JSON `null` 终页；Windows 全量 `extern "system"` `catch_unwind` + 未解析 `ApplicationFrameHost` 诚实降完备性；Zero-Test-Fix Ban 正文条款于 v1.4 补齐）。
- **v1.2（2026-12-07）**：吸收 `AUDIT-20261207-002` + Track A 实战遥测全部 4 条永久门禁条款（Schema 诚实度与 `AXMenu`、语义 `object_serial` 与 `Rect` 解耦、`computer.targets` `<= 16 KiB` 与句柄前置 + 1.5s 离线快败、`controls.native_complete`/遮挡自洽/去原始 `ENOENT`、多页轮询截止时间与 Win32 FFI `catch_unwind`）。
- **v1.1（2026-12-07）**：吸收首份独立终审 `AUDIT-20261207-001` 全部 3 条自进化提案：新增 Pillar 2 `wait_for` Unicode/全分页/严苛 `== true`/缺失字段 fail-closed 与生产禁派生 `PartialEq` 门禁；新增 Pillar 4/6 混部协议与 Windows UWP/长路径归属门禁；新增 Pillar 7/8 子会话环境变量隔离单测与状态文档死链核验门禁。
- **v1.0（2026-12-07）**：建立 8 维独立终审体系；纳入 `2026-12-06 9c1acd1` 逃逸事故教训，强制要求所有窗口发现/元数据结构改动必须跑通 `discover → attach_window → detach_window → bind_window → observe` 全链回归。
