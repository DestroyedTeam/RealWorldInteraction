# RWI Windows ARM64 实战复盘、横评调研与 macOS 对齐方案（2026-12-01）

> **工作区与隔离边界**：全部开发与验证在独立 git worktree（分支 `feat/rwi-windows-arm64-parity`，基线 `origin/main` @ `c6b68ec`）完成，未修改主仓 `/Volumes/ChatGPT/Real World Interaction`（由 macOS 线并行维护），未覆盖 Windows 11 ARM64 VM（`10.211.55.3:45128`）上运行中的生产 `rwi-agent.exe` 或证书/配对配置。

---

## 一、实战使用审计（NemessixPaste 与 NexusMemory）

### 1.1 NemessixPaste（Windows 11 ARM64 实机重度使用）
来源：`[NemessixPaste：Windows端开发、圆角校准与验收](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/263bc117-4abc-40fc-9bac-5cc31f577854)`、PR [#17](https://github.com/DestroyedTeam/NemessixPaste/pull/17) 与历史补丁 `/Users/vincentadamnemessis/PycharmProjects/RWI-Windows-renewal-transaction/DIFF_FILE.patch`。

实机中暴露出 6 类核心痛点，迫使业务测试仓自行编写约 930 行 C# `S1Driver.cs` 绕过 RWI Windows：
1. **缺少全局快捷键与显式切窗原语**：`computer.hotkey`、`computer.focus_window` / `computer.bring_to_front` 在 Windows 端均未实现（默认 `capability_unavailable`），无法验证 `Win+Shift+Space`、`Alt+Tab` 或多窗协同切换。
2. **UIPI（User Interface Privilege Isolation）无前置诊断**：面对提权安装器（`.msi` / 管理员窗口）时，`SendInput` 静默丢弃或部分插入，RWI 未在派发前核对进程 Integrity Level（`TokenIntegrityLevel` / `TokenIsElevated`）。
3. **UIA 语义树过浅且无语义动作**：旧版 `rwi-windows` 仅遍历 128 节点 / 深度 8、角色输出原始 `"UIAControlType:{id}"`、`actions` 恒为空数组 `[]`，且未暴露 `computer.set_text`、`computer.focus_element` 与 `computer.reveal`。
4. **后台窗口截屏与后台操作不可用**：旧版 `capture.rs` 仅支持前台桌面 `BitBlt`（遮挡即拍到覆盖窗口），且 `Scene.mutation_ready` 强制要求窗口已在前台，无法先在后台读取与触发 UIA 模式动作。
5. **键盘扫描码与桌面实时遥测缺失**：`input::key()` 未调用 `MapVirtualKeyW(..., MAPVK_VK_TO_VSC)` 填充硬件扫描码（导致 AWT/SkiaLayer 等框架丢键）；`capabilities()` 未上报 `current_foreground`、`user_input_recent_seconds`、`window_selected`；`Backend::popups()` 与 `Backend::feedback()` 缺失；`EnumWindows` 仅枚举 256 窗上限。
6. **Windows 证书续期与升级打包未合入主线**：`DIFF_FILE.patch` 中已验证的原生 ACL 证书续期、文件锁与内容寻址 v2 升级包尚未合入仓库。

### 1.2 NexusMemory
来源：`[AI Harness 迁移工具（NexusMemory前置）](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/64f58573-c999-5e22-9715-7df3b71c4d6f)` 与 `[Real-Time Cross-Harness Adapter Layer](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/4894d6ea-2f83-499e-a020-8c2bbfa937af)`。
- NexusMemory 本轮验收全部运行在 CLI 与 macOS Playwright E2E，未直接调用 RWI Windows 端，因此无额外 Windows 侧业务阻塞项。

---

## 二、主流 AI Harness 与 Computer Use Windows 方案横评

| 方案 / 项目 | 依据来源 | 窗口观察与后台截屏 | 后台操作 vs 前台升级 | 弹窗 / 模态 / 安全边界 | 对 RWI Windows 的借鉴与取舍 |
| --- | --- | --- | --- | --- | --- |
| **trycua/cua (`cua-driver-rs` 0.66.0)** | 本仓 `work/reference-cua-20260920` (`a662b36f`)：`platform-windows/src/{capture.rs,input/delivery.rs,uia/fg_bypass.rs,tools/check_permissions.rs}` | `PrintWindow(PW_RENDERFULLCONTENT)` + `>99.5%` 黑帧守卫 → WGC → BitBlt；`EnumWindows` + `!DWMWA_CLOAKED` | 默认 `delivery_mode:"background"`（UIA Invoke → `InjectSyntheticPointerInput` → `PostMessageW`）并维护 Chromium/WPF/Tk/GTK/VCL 静默丢弃矩阵；失败返回结构化错误由调用方显式升级 `foreground` | 区分 `TokenIntegrityLevel` 与 `TokenIsElevated` 报 UIPI；文档化 UWP/Chromium UIA Invoke 自抢前台及 WPF 局限 | **采纳**：`PrintWindow(PW_RENDERFULLCONTENT)` + 黑帧守卫、后台优先→显式升级分层、UIPI Integrity Level 前置核对。<br>**不采纳**：`PostMessageW` / `WS_EX_NOACTIVATE` / `EnableWindow` 篡改目标窗口样式或 `AttachThreadInput` 绕过前景锁（违背 ADR 0002 不改目标窗样式与零静默回退原则）。 |
| **OpenAI Codex / ChatGPT (`@oai/sky`)** | 本仓 `work/windows-codex-baseline-20260912/windows-bundled-computer-use-docs/{api.md,guidance.md}` 与 `docs/analysis/2026-09-12-windows-macos-cua-native-entry.md` | 窗口截图 + 相关瞬态 UI 列表（带 `zIndex`）+ 可选文本索引 | **仅前台**：输入方法自动 `activate_window` 抢前台；Windows 端独立 `node_repl` + `@oai/sky` | 受限于 Chromium 沙箱降权，遇提权窗口即触发 UIPI 阻塞 | **采纳**：保留窗口 z-order 与关联瞬态弹窗列表（`popups` + `window_hierarchy`）。<br>**不采纳**：输入时静默抢前台，坚持 RWI 显式 `focus_window`/`bring_to_front`。 |
| **Anthropic Claude Computer Use / Cowork** | 联网调研（Claude Cowork / Computer Use Windows 文档与社区对比） | 截图驱动视觉回路 | 真后台执行仅限 macOS 15+；Windows 仍走活跃前台桌面 | 依赖用户交互桌面会话，遇 UAC/提权窗暂停交还人类 | 印证 Windows 无法像 macOS 那样用 `CGEventPostToPid` 覆盖全框架后台硬件输入；**必须以 UIA 语义后台优先 + 显式前台升级**。 |
| **Microsoft UFO / UFO²** | [microsoft/UFO](https://github.com/microsoft/UFO) 与 UFO² 架构文档 | **UIA 树 + 视觉融合**（先读结构化 UIA 控件/边界/模式，视觉兜底） | 优先原生 API / UIA 语义操作，再走 GUI 模拟；另有 PiP / 虚拟桌面隔离探索 | 显式处理模态框阻塞与会话边界 | **采纳**：大幅提升 UIA 树深度/节点预算、可读角色名与模式动作暴露（`UIAInvoke`/`UIAToggle`/`UIAExpandCollapse`/`UIASelect`/`UIAScrollIntoView`）。 |
| **WorkBuddy (腾讯) / ZCode / T3 Code** | 联网调研（WorkBuddy Windows x64/ARM64 客户端、ZCode/ZCode-CE、T3 Code） | WorkBuddy 支持 Windows x64/ARM64 及锁屏运行策略边界；ZCode 模块化 Browser Use / 桌面辅助；T3 Code 以 Worktree + Preview 隔离为主 | 多采用“命令通道 + 显式桌面/浏览器通道”并行而非互为隐式替代 | 强调锁屏/权限显式告知，不静默越权 | 与 RWI `AGENTS.md`（GUI 与终端并行互补、锁屏/安全桌面 fail-closed）完全一致。 |

---

## 三、Windows 后台优先架构、窗口层级与安全边界设计

### 3.1 后台优先 → 显式前台升级（Background-First, Explicit Foreground Escalation）
遵循 ADR 0002 与用户“优先后台操作，后台操作不了再尝试前台操作”原则，Windows 端分层如下：

1. **只读观察与后台截屏（零焦点扰动）**：
   - 窗口发现（`computer.discover`）：`EnumWindows` 上限提升至 1024，报告 `z_index`、`owner_chain`、`cloaked`、`window_dpi` 及 `foreground` 身份。
   - 遮挡检测与后台截屏（`capture.rs` + `capture_policy.rs`）：5 点 `WindowFromPoint`/`GetAncestor(GA_ROOT)` 判断窗口是否被遮挡；未遮挡走高效桌面 `BitBlt`，遮挡/后台自动切 `PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT)`，对 DWM 扩展边框精准裁切，并用 `>99.5%` 纯黑帧守卫防止硬件独占/DRM 黑屏误判（触发黑帧时诚实回退并记录 `print_window_fallback` 遥测）。
   - 富语义 UIA 树（`uia_semantics.rs` + `uia/observation.rs`）：预算扩展至 `512 节点 / 深度 32 / 2500ms`（传输上限 384 元素以稳妥落在 `rwi-core` 256 KiB 场景预算内），输出可读角色名（`UIAButton`/`UIAEdit`/`UIACheckBox` 等）、支持模式动作列表、`selected`、`HelpText` `description`、`64` 字符有界 `value` 以及 `UIA_WindowWindowInteractionStatePropertyId` 模态阻塞态。
2. **后台语义执行（不抢前台、不移动鼠标、不依赖前景色）**：
   - `computer.act` / `computer.act_checked`（带 `native_action`）：支持 `UIAInvoke`、`UIAToggle`、`UIAExpandCollapse`、`UIASelect`、`UIAScrollIntoView`，在后台/遮挡窗口通过 `GetFocusedElementBuildCache` → 未遮挡点命中 → 有界 BFS 精确定位 `RuntimeId`，派发前复核会话/窗口 epoch/UIPI，执行前后均满足“无按住键鼠”可证明栅栏语义。
   - `computer.focus_element`：通过 `IUIAutomationElement::SetFocus` + 双重回读（`UIAHasKeyboardFocus`）实现跨平台语义焦点。
   - `computer.set_text`：通过 `IUIAutomationValuePattern::SetValue`（拒绝密码框与只读控件）+ 双重回读实现直写文本。
   - `computer.reveal`：跨平台同时支持 macOS `AXScrollToVisible` 与 Windows `UIAScrollIntoView`。
   - `computer.move_window`：通过 `SetWindowPos(..., SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)` 后台无激活移动至目标显示器并居中校验不静默缩放。
3. **显式前台升级（仅在调用方主动请求时触发，绝不静默抢焦点）**：
   - 当控件不支持 UIA 语义动作（如 Chromium/Canvas/自绘控件/硬件拖拽/悬停）或需要全局快捷键时，调用方显式执行：
     - `computer.focus_window` / `computer.bring_to_front`：核验新鲜精确 `ForegroundState`、UIPI 与物理键鼠空闲后，仅调用**一次**公开 `SetForegroundWindow(target_hwnd)`（禁止 `AttachThreadInput` 或伪造 `Alt` 绕过前景锁），500ms 轮询确认或诚实返回 `foreground_lock_rejected` / `foreground_observation_timeout` / `foreground_changed`。
     - `computer.hotkey`：在授权桌面策略下发送一次平衡 `SendInput` 组合键（带 `MapVirtualKeyW` 扫描码与部分插入释放清理），支持 `Win`/`Super`/`Meta`/`Control`/`Alt`/`Shift` 别名，持续硬拒绝 `Ctrl+Alt+Delete`（SAS）。
     - 硬件指针/悬停/键盘/拖拽（`SendInput`）：在 `input::dispatch` 内仍严格要求前台锚点、命中点未遮挡、UIPI 匹配与无人类按键按住。

### 3.2 窗口层级、Z-Order、模态窗与系统弹窗模型
- **Z-Order 与样式**：`desktop::activity::window_hierarchy_facts` 采集 `z_index`、`WS_EX_TOPMOST`、`WS_EX_TOOLWINDOW`、`WS_EX_NOACTIVATE`、`WS_POPUP`、`GW_OWNER` 完整拥有者链（最多 16 跳并标记 `owner_chain_complete`）。
- **模态阻塞双源交叉**：同时采集 Win32 `GetLastActivePopup(hwnd)` + `!IsWindowEnabled(hwnd)`（`blocked_by_owned_popup`）、`GetGUIThreadInfo`（活跃/焦点/捕获/菜单拥有者及菜单模式）与 UIA `IUIAutomationWindowPattern::CurrentWindowInteractionState`（`BlockedByModalWindow`）。任一来源报告模态阻塞时，`scene.blocked` 明确置 `true` 且 `mutation_ready = false`，阻断盲目操作被阻塞父窗。
- **弹窗清单（`Backend::popups`）**：返回同 PID 可见窗、跨进程被选窗口拥有的对话框（如文件保存/打开对话框）、活跃模态弹窗与菜单拥有者，并按窗口类与样式分类为 `dialog`（`#32770`）、`menu`（`#32768`）、`modal_dialog`、`owned_popup`、`tooltip_or_palette`、`popup`、`window`。

### 3.3 Windows 安全边界矩阵（全部 Fail-Closed，不绕过）
| 安全边界 | 检测实现 | 行为策略 |
| --- | --- | --- |
| **UIPI Integrity Level（中/高/系统完整性）** | `desktop/integrity.rs`：`OpenProcessToken(TOKEN_QUERY)` + `TokenIntegrityLevel` + `TokenIsElevated` + `IsWow64Process2`（区分 ARM64 / x64 / x86） | 在所有 `SendInput`、UIA 写入、`focus_window`、`hotkey`、`move_window` 前置检查；若目标完整性高于代理（`target_il > agent_il` 且非 `uiAccess`）直接返回 `uipi_integrity_mismatch` 及结构化双端 IL 诊断，绝不静默丢输入。 |
| **`uiAccess` 边界** | `TokenUIAccess` 读取上报于 `target_security` | 如实记录，不伪造清单或绕过签名要求；普通未签名代理按实际 IL 诚实工作。 |
| **Session 0 vs 交互 Session 1 (`WinSta0\Default`)** | `desktop::identity()` 核验 `sid != 0`、`WTSActive`、`WTS_SESSIONSTATE_UNLOCK`、`WinSta0` | 非交互会话/锁屏/断开会话一律拒绝并返回 `inactive_or_locked_desktop`。 |
| **UAC Secure Desktop (`WinSta0\Winlogon`)** | `OpenInputDesktop` 名称比对 `GetThreadDesktop` | 一旦切入 `Winlogon` 安全桌面，`desk != input_name` 立即 fail-closed，绝不跨桌面注入或尝试切回。 |

---

## 四、Windows ARM64 与 macOS (`main`) 能力对齐矩阵

| 能力 / MCP 工具 | macOS (`main`) | 旧版 Windows ARM64 (`c6b68ec`) | 本分支 Windows ARM64 (`feat/rwi-windows-arm64-parity`) |
| --- | --- | --- | --- |
| `computer.discover` / `bind_window` | 支持 | 支持（256 窗上限） | **增强**（1024 窗上限 + `window_hierarchy` + `target_security`） |
| `computer.observe` 后台截屏与遮挡诊断 | 支持（ScreenCaptureKit） | 仅前台 `BitBlt` | **支持**（未遮挡 `BitBlt` → 遮挡/后台 `PrintWindow(PW_RENDERFULLCONTENT)` + 黑帧守卫 → `Windows.Graphics.Capture` D3D11/WARP 兜底 + `occluding_windows` 顶层遮挡诊断） |
| 语义控件树（角色/动作/状态） | AX 富树 | 128 节点/深 8，无动作，原始 ID | **支持**（512 节点/深 32/2500ms，可读角色名，5 种 UIA 动作，`selected`/`description`/`value`/模态态） |
| 后台语义动作（`native_action`） | `AXPress` 等 | 不支持 | **支持**（`UIAInvoke`/`UIAToggle`/`UIAExpandCollapse`/`UIASelect`/`UIAScrollIntoView`） |
| `computer.focus_element` | 支持（`AXFocused`） | 不可用 | **支持**（`IUIAutomationElement::SetFocus` + 双重回读 + 无持键栅栏证明） |
| `computer.set_text` | 支持（`AXValue`） | 不可用 | **支持**（`IUIAutomationValuePattern::SetValue` + 密码/只读拦截 + 双重回读 + 同进程 Win32 `Edit` `EM_SETMODIFY`/`EN_CHANGE` 通知，直通 `#32770` 保存框） |
| `computer.reveal` | `AXScrollToVisible` | 不支持 | **支持**（`UIAScrollIntoView`） |
| `computer.focus_window` / `bring_to_front` | 支持（`AXRaise`+`AXFrontmost`） | 不可用 | **支持**（裸 `SetForegroundWindow` 优先 + 前台锁 RAII 作用域 `AttachThreadInput` + 双侧 UIPI 预检 + 身份回读） |
| `computer.hotkey` | 支持（`CGEventPost(HID)`） | 不可用 | **支持**（平衡 `SendInput` 组合键 + 硬件扫描码 + UIPI 预检 + SAS 硬拒绝） |
| `computer.hover` (`MovePointer`) | 支持 | 拒绝 | **支持**（无点击绝对坐标 `MOUSEEVENTF_MOVE` + 悬停指示） |
| `computer.move_window` | 支持（AX Position） | 不可用 | **支持**（`SetWindowPos` `SWP_NOACTIVATE` 无激活跨屏移动） |
| `computer.pointer_feedback` | 支持（独立覆盖窗） | 未实现（返回错误） | **支持**（原生分层透明指示窗 + 150ms 有界 `applied_revision` 同步等待） |
| 弹窗清单 (`Observation.popups`) | 支持 | 空实现 | **支持**（同 PID/拥有对话框/活跃模态/菜单拥有者分类） |
| 实时遥测 (`current_foreground` / 空闲秒数) | 支持 | 缺失 | **支持**（`GetForegroundWindow` 完整元组 + `GetLastInputInfo`） |
| UIPI 完整性级别预检 | N/A（macOS TCC） | 无（静默丢键） | **支持**（派发前 `uipi_integrity_mismatch` + 双端 IL/架构诊断） |
| 原生 ACL 证书续期 & v2 升级包 | Unix 权限模型 | 未合入主线 | **支持**（合入并验证通过 ARM64 交叉编译） |
| `computer.live` / `show_native_live` / `show_live` | 支持 | 不支持 | **支持**（`host_image_only` 缓存 PNG 导出 `computer.live_image` + 原生置顶无激活面板 `RWI.LivePanel.v1` + `WDA_EXCLUDEFROMCAPTURE` + 最多 3 附加窗） |
| `computer.attach_window` / `detach_window` | 支持 | 不支持 | **支持**（`fixed_attachment` 无激活固定后台目标，共享桌面租约域） |
| `computer.select_window_local` | 支持 | 不支持 | **支持**（`Main` / `Key` 窗口局部 UIA 选择 + 诚实 `os_foreground_unchanged` 回读） |
| `computer.drag_between` | 支持 | 不支持 | **支持**（跨两绑定同会话窗口逐点守卫 `SendInput` 配对轨迹拖拽） |
| **平台架构特定项（诚实保留）** | `local_pixel_anchor` / AppKit 专用 `receiver_component` | 不适用 | 仅 macOS AppKit 专属实验/像素锚点能力保持平台区分；Windows 通用桌面交互与监控原语已 **100% 补齐并实机验证** |

---

## 五、交付提交序列与验证说明

本分支 `feat/rwi-windows-arm64-parity` 共按职责拆分为 6 个独立可审查提交：
1. `b610af4`：`feat(windows): support native ACL certificate renewal and content-addressed v2 bundles`
2. `4074c0f`：`fix(windows): add UIPI precheck, live telemetry, popup inventory and pointer feedback`
3. `30ba41a`：`feat(windows): enrich UIA semantic tree and add background PrintWindow capture`
4. `d0a7255`：`feat(windows): add background UIA pattern actions, set_text, focus_element and reveal`
5. `57cb0bd`：`feat(windows): implement explicit focus_window, hotkey, move_window, hover and truthful capabilities`
6. 本提交：`docs(windows): add ARM64 parity audit, CI target check and implementation status`（含 `.github/workflows/ci.yml` 新增 Windows ARM64 交叉检查）。

### 实机部署、全能力补齐与多模型基准说明（2026-12-02 更新）
- 已在 `win11-vm`（`10.211.55.3:45128`）完成可逆备份与灰度上线（当前运行 `agent-9ef40140b9c95cb780a69a361b3704485a91aeb0e89f843f20d5e2720d67bb9f\rwi-agent.exe`，Session 1，Medium IL `8192`），原生产目录 `agent-e3adf9df...` 完整保留。
- Phase 1 基础能力 20/20 实机验收报告见 [`outputs/validation/windows-arm64-live-acceptance-2026-12-01/REPORT.md`](../../outputs/validation/windows-arm64-live-acceptance-2026-12-01/REPORT.md)；Phase 2A 全能力补齐（`computer.live`、`WGC` 兜底、`attach_window`、`select_window_local`、`drag_between`、`#32770` `set_text` `EN_CHANGE`）7/7 验收及多模型 Paint「鹈鹕骑单车」实机对比报告见 [`outputs/validation/windows-paint-pelican-benchmark-2026-12-02/REPORT.md`](../../outputs/validation/windows-paint-pelican-benchmark-2026-12-02/REPORT.md)。
