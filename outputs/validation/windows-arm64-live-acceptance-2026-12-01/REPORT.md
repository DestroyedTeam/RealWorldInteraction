# RWI Windows 11 ARM64 实机端到端验收报告（2026-12-01）

## 1. 验收环境与已部署身份

- **源码分支与基线**：独立 worktree 分支 `feat/rwi-windows-arm64-parity`（已干净 rebase 到 `origin/main` @ `4a002ad`，根工作区 `/Volumes/ChatGPT/Real World Interaction` 与 Mac `RWI Agent.app` 未改动）。
- **被测端（`win11-vm`）**：Windows 11 ARM64（OS `10.0.26200.0`，`aarch64`，`4096×2228` @ 192 DPI / PMv2），运行于 Session 1（`WinSta0\Default`），Medium IL（`8192`，`elevated: false`），监听 `10.211.55.3:45128`（入站防火墙严格限定宿主机 `10.211.55.2 -> TCP 45128`）。
  - 当前上线二进制：`C:\Users\vincentadamnemessis\AppData\Local\RealComputerUse\agent-62d07237b419c5f354025ac85410f5222334a5e232fe4dac8b9e6d379d1dda67\rwi-agent.exe`
  - SHA-256：`62d07237b419c5f354025ac85410f5222334a5e232fe4dac8b9e6d379d1dda67`
  - 可逆回滚保留目录：`C:\Users\vincentadamnemessis\AppData\Local\RealComputerUse\agent-e3adf9dfc619a7fd5eb8ec82a54035bf14423e73853f08ad3f472cc47f2a115f`（原生产代理未改动）。
- **宿主机适配器（`rwi-mcp`）**：
  - 当前上线二进制：`/Users/vincentadamnemessis/Library/Application Support/RealWorldInteraction/client-v1/bin/rwi-mcp`
  - SHA-256：`ceee1815ee7369503cf186d450cd5fddb905614aa431d0a51b0eef096e67a7a3`
  - 可逆回滚备份：`/Users/vincentadamnemessis/Library/Application Support/RealWorldInteraction/client-v1/rollback/rwi-mcp-before-windows-arm64-20261201`（SHA-256 `a53637dc767a2ea588dc9fbab8d17c16abed96aa9478625a2ef59d188f1d84c6`）。
- **并存健康端（`mac-host`）**：`127.0.0.1:45129`（`RWI Agent.app` 原签名与 TCC 权限完整保留，`availability: "available"`）。

## 2. 实机与 CI 过程中暴露的真实问题及修复（保留原始失败记录）

1. **GitHub Actions `windows-latest` 冷启动 runner 5 项测试 panic（已修复）**
   - 现象：`rwi-mcp::gateway::presentation::tests` 在刚开机 `< 300s` 的 Windows runner 上执行 `Instant::now() - TTL` 触发 `overflow when subtracting duration from instant`。
   - 修复：将 `Entry.at: Instant` 改为前向单调截止时间 `Entry.expires_at = Instant::now() + TTL`，消除冷启动下溢风险（本地 `rwi-mcp` `presentation::tests` 30/30 通过）。
2. **`computer.pointer_feedback(visible: false)` 首轮返回竞态（已修复并复测通过）**
   - 现象：首轮实机运行中，`set_feedback(false)` 立即唤醒呈现线程后不等刷新就返回 `status()`，导致回包出现 `applied_revision: 8, revision: 9, visible: true`。
   - 修复：在 `crates/rwi-windows/src/pointer_feedback/native.rs` 增加有界 150ms `wait_revision` 条件变量等待；复测后 `on.visible == true`、`off.visible == false` 且 `applied_revision == revision`。
3. **`computer.bring_to_front` 在 Windows 11 前台锁下被拒绝（已修复并复测通过）**
   - 现象：首轮实机运行中，后台 `rwi-agent` 对遮挡中的 Calculator 发起裸 `SetForegroundWindow` 返回 `foreground_lock_rejected`。
   - 修复：在 `crates/rwi-windows/src/native/foreground_ops.rs` 保留裸 `SetForegroundWindow` 优先策略，仅在被前台锁拒绝时执行一次严格 RAII 作用域的 `AttachThreadInput` + `SetForegroundWindow` + `BringWindowToTop`（附带双侧 UIPI 预检，零伪造按键、零窗口样式篡改，并在回执中诚实上报 `foreground_lock_attached` 与 `route`）；实机分别验证了锁态路径（`foreground_lock_attached: true`）与非锁态路径（`foreground_lock_attached: false`）。
4. **Windows 防火墙遗留弹窗被 RWI 遮挡检测诚实拦截（重要实机安全印证）**
   - 现象：新内容寻址二进制首次启动早于防火墙规则写入时，系统弹出 `PickerHost.exe (FirewallNotificationDialogServer)` 与全屏 `Shell_SystemDim` 顶层遮罩。在弹窗存续期间，RWI 的 `WindowFromPoint` 遮挡检测诚实将 168 个元素全部标记为 `occluded: true` 并拒绝 `computer.hover` 指针注入（`visibility_unknown`），同时后台 `PrintWindow` 与 UIA 语义读取/操作仍正常完成。关闭该过期通知后，Paint 前台 162/168 元素立即恢复 `occluded: false`，`computer.hover` 正常通过。
5. **验收脚本适配修正（非产品缺陷）**
   - 首次测试使用 Notepad 时其历史多标签自动恢复缺失文件弹窗，改用干净的 `Calculator` + `Paint`（含原生 `#32770` Open 模态对话框）。
   - `computer.focus_element` / `computer.set_text` 由 MCP 网关内部管理短租约并启用 `#[serde(deny_unknown_fields)]`，移除测试脚本中多余的 `lease` 参数并对齐 `computer.verify` 的 `predicate_matched` 字段后全量通过。

## 3. 时间序实机验收记录（最终轮：20/20 PASS）

原始结构化回执 `RESULT.json` 与原始 PNG 截图 `screenshots/` 均保留于本机验收目录（UTC `2026-12-01T14:29:22Z` – `14:29:55Z`），按仓库规范不入 Git。

| 序号 | 时间 (UTC) | 验收步骤 | 结果 | 关键实测证据与本地截图 |
| --- | --- | --- | --- | --- |
| 01 | `14:29:22` | 双端 `computer.targets` 与能力广告 | **PASS** | `mac-host` 与 `win11-vm` 均 `available`；`execution_arch: "aarch64"`、`uipi_precheck: true`、5 项 UIA 动作及 `focus_element`/`set_text`/`foreground_keyboard`/`pointer_move` 如实广告；实时上报 `current_foreground` 与 `user_input_recent_seconds: 346.0` |
| 02 | `14:29:29` | `computer.wait_for` 等待 Calculator 窗口 | **PASS** | `polls: 1`，`wait_elapsed_ms: 215`，命中 `hwnd:2e0470`（`ApplicationFrameWindow`，192 DPI PMv2） |
| 03 | `14:29:31` | `computer.wait_for` 等待 Paint 窗口（覆盖在 Calculator 之上） | **PASS** | `polls: 3`，`wait_elapsed_ms: 1113`，命中 `hwnd:3001cc`（`MSPaintApp`，成为前台 `z_index: 4`） |
| 04 | `14:29:32` | `computer.discover` 窗口完整枚举 | **PASS** | `native_windows_enumerated: 120`，`enumeration_complete: true`，同时精确识别前台 Paint（`z=4`）与被遮挡 Calculator（`z=6`） |
| 05 | `14:29:33` | 后台观测被 Paint 遮挡的 Calculator | **PASS** | `window_occluded: true`、`capture_backend: "win32_print_window_render_full_content"`、53 个 UIA 元素、识别 `UIAButton "Seven"`（含 `UIAInvoke`/`UIAScrollIntoView`）、观测期间前台始终保持 Paint；截图：`screenshots/01-background-calc-printwindow.png`（2404×1867，显示 `0`） |
| 06 | `14:29:34` | 后台 `UIAInvoke` 点击被遮挡 Calculator 的 `"Seven"` | **PASS** | `dispatch: "returned"`、`system_accepted: true`、`elapsed_us: 235171`；再次后台观测显示 `UIAText "Display is 7"`，且 `fg_before == fg_after == Paint (hwnd:3001cc)`（零抢焦点）；截图：`screenshots/02-background-calc-after-uia-invoke-7.png`（显示 `7`） |
| 07 | `14:29:35` | 显式 `computer.bring_to_front` 切前台至 Calculator | **PASS** | `activation.state: "foreground_observed"`，`after_foreground == hwnd:2e0470`，`native_requests: 1` |
| 08 | `14:29:36` | 后台观测被 Calculator 遮挡的 Paint | **PASS** | `window_occluded: true`、`capture_backend: "win32_print_window_render_full_content"`、168 个 UIA 元素，前台保持 Calculator；截图：`screenshots/03-background-paint-printwindow.png`（3050×1656） |
| 09 | `14:29:38` | 显式 `computer.bring_to_front` 切前台至 Paint | **PASS** | `activation.state: "foreground_observed"`，`after_foreground == hwnd:3001cc`；截图：`screenshots/04-foreground-paint-after-bring-to-front.png` |
| 10 | `14:29:38` | `computer.pointer_feedback` 显隐切换 | **PASS** | `on.visible: true`（`applied_revision == revision == 12`），`off.visible: false`（`applied_revision == revision == 13`） |
| 11 | `14:29:38` | `computer.hover` 无点击指针悬停 | **PASS** | Paint 162/168 元素 `occluded: false`；对 `UIAButton "Minimize"` 悬停成功（`dispatch: "returned"`，`system_accepted: true`，`hover_effect: "unverified"` 诚实不夸大） |
| 12 | `14:29:41` | `computer.move_window` 主屏居中移动 | **PASS** | `route: "win32_SetWindowPos_SWP_NOSIZE_SWP_NOZORDER_SWP_NOACTIVATE"`，`activated: false`，`elapsed_us: 3078`，位置移至 `[512, 280]`；截图：`screenshots/05-paint-after-move-window.png` |
| 13 | `14:29:42` | `computer.press_hotkey("Ctrl+O")` 唤起系统打开对话框 | **PASS** | `route: "win32_SendInput_foreground_chord"`，`posted_events: 4`，`paired_release_posted: true` |
| 14 | `14:29:43` | 父窗口模态阻塞与拥有弹窗盘点 | **PASS** | 父窗口 Paint 上报 `scene.blocked: true`、`scene.mutation_ready: false`、`window_hierarchy.blocked_by_owned_popup: true`、`active_owned_popup: "hwnd:de0228"`、`popups` 含 `Win32:#32770` `"Open"`（`subrole: "active_modal_popup"`）；截图：`screenshots/06-paint-with-open-modal-dialog.png` |
| 15 | `14:29:45` | 绑定 `#32770` Open 对话框并执行 `computer.focus_element` | **PASS** | 绑定 `owned_popup`（`hwnd:de0228`），命中 `UIAEdit "File name:"`（`occluded: false`）；对话框打开时该框已获焦，走 `write_plan: "no_write_already_focused"` 幂等路径并经 UIA 实读回证 `element_focused: true`、`os_foreground_unchanged: true`、`goal_verified: true`；截图：`screenshots/07-open-dialog-before-set-text.png` |
| 16 | `14:29:46` | `computer.set_text` 写入中文/ASCII 文本并 `computer.verify` 独立校验 | **PASS** | 向 `"File name:"` 写入 `"rwi-arm64-验收测试.txt"`（`153 ms`，`synthetic_keyboard_or_pointer_events_sent: false`，双次读取 SHA-256 一致，`state: "observed_ax_replacement"`）；独立 `computer.verify(predicate="element_value")` 返回 `predicate_matched: true`、`goal_verified: true`、`samples: 2`；截图：`screenshots/08-open-dialog-after-set-text.png`（输入框肉眼可见完整中文文件名） |
| 17 | `14:29:46` | `computer.reveal`（`UIAScrollIntoView`） | **PASS** | 对文件列表项 `UIAListItem "nemessix-reference"` 执行 `UIAScrollIntoView`，`dispatch: "returned"`、`system_accepted: true` |
| 18 | `14:29:47` | `computer.press_hotkey("Escape")` 关闭模态框 | **PASS** | `posted_events: 2`，`paired_release_posted: true`，Open 对话框干净关闭 |
| 19 | `14:29:50` | **UIPI 安全边界负例**：提权 High-IL 目标派发前拒绝 | **PASS** | 启动 `Administrator: RWI-UIPI-HighIL-Probe`（`target_integrity: "high"` / `12288` vs agent `medium` / `8192`）；只读观测正常且上报 `uipi_blocked: true`、`scene.mutation_ready: false`；调用 `computer.press_hotkey("Escape")` 在原生派发前 fail-closed 拒绝（`code: "uipi_integrity_mismatch"`、`dispatch: "rejected_before_dispatch"`、`native_dispatch_entered: false`）；截图：`screenshots/09-elevated-window-uipi-boundary.png`（窗口仍停在 `Press any key to continue . . .`） |
| 20 | `14:29:55` | 测试进程清理与双端最终健康复检 | **PASS** | 临时测试应用与计划任务全部清除；`mac-host` 与 `win11-vm` 均保持 `available` |

## 4. 诚实边界说明

- 步骤 15 的 `#32770` Open 对话框打开时默认已将焦点置于 `"File name:"`，因此实机验证的是 `focus_element` 预检 + `no_write_already_focused` 幂等回读路径，而非跨控件焦点迁移；跨控件 `IUIAutomationElement::SetFocus` 路径已实现并经编译与逻辑审查，可在后续复杂表单场景继续补充负/正例。
- 下列高级项保持诚实 `implemented: false` / `capability_unavailable`（本轮明确不在范围内）：`computer.live`、`computer.attach_window` / `detach_window`、`computer.select_window_local`、`drag_between`、Windows Graphics Capture（WGC）独占表面回退。
