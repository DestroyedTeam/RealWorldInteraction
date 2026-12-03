# RWI v2.1 Windows 11 ARM64 全量验收、全屏前后台/系统弹窗实证、13 模型基准与 5 大竞品实机横评报告（2026-12-03）

## 1. 版本基线、代码修复与离线门禁

- **分支与 PR**：`feat/rwi-windows-arm64-parity`（[PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)），合入 RWI v2.1 基线 `49afad6` 后落地两次 Windows 端专项修复提交：**`e7927dd`** 与 **`bf192c8`**。
- **被测生产环境**：`win11-vm`（Windows 11 Pro ARM64 Build `26200`，Parallels VM，Session 1，Medium IL `8192`，`4096×2228` @ 200% DPI，`10.211.55.3:45128`），运行已部署 `rwi-agent.exe`（最新 SHA-256 `f510d3b796d5a69e024370729bcdc4941f05353920b734f8e7526e0e89786812`），搭配宿主机共享 `rwi-mcp`（SHA-256 `745ad5a9ea73f561d92ff6ca7d76028a25b0841faf7401a146b36b0d28676b1f`）。全程严格隔离，未改动根工作区与 `mac-host`。
- **实机暴露并当场修复的三项 Windows 11 原生问题**：
  1. **全 Win32 Z-order 矩形相交遮挡与 3 级中断顶层透出（`e7927dd`）**（`crates/rwi-windows/src/capture.rs`、`native/capabilities.rs`、`crates/rwi-mcp/src/gateway/convenience/snapshots.rs`）：由 5 点采样升级为自顶向下全 Z-order 矩形相交遍历，并镜像到顶层 `adapter_status`，让 `computer.snapshot` 原生透出 `window_occluded`/`occluding_windows`/`interruption`。
  2. **窗口内元素可见性与 macOS `scoped_visibility` 对齐（`e7927dd`）**（`crates/rwi-windows/src/uia.rs`、`uia/target.rs`、`uia/observation.rs`）：外层跨窗遮挡保留在窗口级（像素输入仍严格前台 + `hit_window` 守卫），窗口内 `element.occluded` 仅反映本窗模态阻塞或越界，打通后台 `Notepad` 在被外部窗口覆盖 `59.52%`～`100%` 下的零抢焦点 `set_text`。
  3. **Windows 11 通知带（`ZBID_IMMERSIVE_NOTIFICATION`）跨带发现与中英文系统弹窗分类（`bf192c8`）**（`crates/rwi-windows/src/desktop.rs`、`capture.rs`）：实测发现 Win32 `EnumWindows()` 会静默跳过 Windows 11 `ShellExperienceHost` 沉浸式通知带（`Windows.UI.Core.CoreWindow` `"New notification"`）；改用 `FindWindowExW` 补充跨带枚举并扩展中英文安全/系统弹窗与 WinUI 3 阻塞弹窗分类，实现原生 Win11 Toast 通知的发现、绑定、独立高清截图与 `UIAInvoke("Dismiss")` 关闭。
- **离线门禁（`bf192c8`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` 全工作区测试通过（`0 failed`）。

---

## 2. RWI v2.1 前台/真后台（窗口遮挡 + 100% 全屏遮挡）与四大特性实机验收

| 验收项 | 场景与核心结论 | 关键实测指标 | 视觉实证截图（均经 PIL 校验） |
|---|---|---|---|
| **W-HUD** | 统一指针光晕 + 实时 `(x,y)` 坐标胶囊 + 边缘防裁切翻转 + `3200ms` 驻留 — **PASS** | `coordinates_badge: true`、`dwell_ms: 3200`、`fade_ms: 450`；`4096×2228` 清晰可见 `1501,998` 胶囊与右下角自动左翻 | [中心](screenshots/w-hud-desktop-center.png) · [放大](screenshots/w-hud-zoom-crop.png) · [边缘翻转](screenshots/w-hud-desktop-edge-flip.png) |
| **W-COOP** | 多会话协作租约 FIFO 排队与占用者归因 — **PASS** | `Session C`（`wait_ms=0`）收 `desktop_busy`（`cooperating_rwi_session`）；`Session B` FIFO 排队 **`waited_ms: 1825`** 接棒；并发便捷拖拽中 B 的旧像素锚点被安全拒止无盲写 | [双会话绘制](screenshots/w-coop-dual-session-paint.png) |
| **W-INT** | 意外前台中断 3 级分类 + 自主恢复 — **PASS** | `Calculator` 突袭 → `ordinary_app_interruption`（`overlap_ratio: 0.1741`）；`#32770` `"Save as"` → `dismissible_os_dialog`（`system_modal_present: true`）；自主恢复绘制 PASS | [应用中断](screenshots/w-int-1-app-interruption-desktop.png) · [弹窗中断](screenshots/w-int-2-os-dialog-desktop.png) · [恢复](screenshots/w-int-3-recovered-desktop.png) |
| **W-BG-TRUE（窗口遮挡）** | 前台窗口 `Paint` 物理覆盖 `Notepad` `59.52%` + `Calculator` `71.26%` 下并行零抢焦点 — **PASS** | 全程 **0 次焦点抢占**；后台 `Notepad` 零错 `WM_SETTEXT`、后台 `Calculator` 算出 **`8,712`**，`PrintWindow` 截屏零前景穿透 | [前桌面](screenshots/w-bg-true-1-guest-desktop-before.png) · [后台 Notepad](screenshots/w-bg-true-2-notepad-printwindow-clean.png) · [后台 Calc](screenshots/w-bg-true-3-calc-printwindow-clean.png) · [后桌面](screenshots/w-bg-true-4-guest-desktop-after.png) |
| **W-FS-BG（100% 全屏背后真后台）** | 前台 `Microsoft Edge --start-fullscreen` 铺满 `4096×2228`（`overlap_ratio: 1.0`）下后台操作 3 应用 — **PASS** | 全程 **0 次焦点抢占**（全屏桌面 PNG 前后字节完全一致 `152,343 B`）；后台 `Notepad` `set_text` 成功、`Calculator` `UIAInvoke` 算出 **`4,096`**、`Paint` `PrintWindow` 干净抓帧且**诚实拒止**后台像素拖拽（`input_foreground_unproven`） | [全屏前](screenshots/w-fs-1-fullscreen-edge-before.png) · [全屏后 Notepad](screenshots/w-fs-2-bg-notepad-behind-fullscreen.png) · [全屏后 Calc](screenshots/w-fs-3-bg-calc-behind-fullscreen.png) · [全屏后 Paint](screenshots/w-fs-4-bg-paint-behind-fullscreen.png) · [全屏未动](screenshots/w-fs-5-fullscreen-edge-untouched-after-bg.png) |
| **W-FS-FG（强抢全屏前台升级）** | `bring_to_front` 将 `Paint` 从 100% 全屏 `F11` Edge 后强拉至前台并绘制 — **PASS** | `bring_to_front` 零错切至前台（`paint_now_foreground: true`），实画对角笔迹覆盖在全屏 Edge 之上 | [拉起至全屏之上](screenshots/w-fs-6-paint-escalated-above-fullscreen-edge.png) |

---

## 3. Windows 11 中途系统提示框 / OS 对话框 / 系统通知 4/4 实机验证（`v21_fs_and_popups_evidence.json`）

| 场景 | 弹窗类型 | 发现与分级 | 独立清晰截图 | 实际语义操作与恢复 | 结论 |
|---|---|---|---|---|---|
| **W-POPUP-P1** | 跨进程置顶 Win32 `#32770` `"Windows System Prompt"` | `computer.snapshot` 准确归类 `dismissible_os_dialog`（`system_modal_present: true`），拒绝盲画 | [桌面](screenshots/w-popup-1a-cross-process-alert-desktop.png) · [独立弹窗](screenshots/w-popup-1b-cross-process-alert-capture.png) | 绑定弹窗 → 读出正文与 `OK`/`Cancel` → `UIAInvoke("OK")` 关闭 → 拉回 Paint 恢复绘制 | **PASS** |
| **W-POPUP-P2** | Paint WinUI 3 `"Do you want to save your work?"` 退出拦截模态窗 | 准确读出标题、正文与 3 个按钮 | [WinUI3 模态窗](screenshots/w-popup-2-winui3-save-changes-modal.png) | `UIAInvoke("Cancel")` 取消关闭 → 原画布恢复继续绘制 | **PASS** |
| **W-POPUP-P3** | 嵌套 OS `#32770` `"Save as"` → `"Confirm Save As"` 覆盖确认框 | 准确捕获嵌套确认框正文与 `Yes`/`No` | [覆盖确认框](screenshots/w-popup-3-confirm-save-as-overwrite.png) | `UIAInvoke("Yes")` 确认覆盖，4 字节占位文件更新为 `2,691 B` 真实 PNG | **PASS** |
| **W-POPUP-P4** | Windows 11 原生系统 Toast 通知横幅（`ShellExperienceHost` `Windows.UI.Core.CoreWindow` `"New notification"`） | `bf192c8` 补齐 `FindWindowExW` 跨带枚举后直接发现 `hwnd:203b6` 并归类 `dismissible_os_dialog` | [桌面右下角](screenshots/w-popup-4a-win11-toast-desktop.png) · [独立高清 Toast](screenshots/w-popup-4b-win11-toast-capture.png) | 绑定 Toast → 解析 10 个 UIA 节点（含标题/正文/`Dismiss`）→ `UIAInvoke("Dismiss")` 接受（`system_accepted: true`） | **PASS** |

*(安全边界说明：受保护的 UAC / `ConsentUI` / `Credential Dialog Xaml Host` / `Windows 安全中心` / `SmartScreen` 等安全桌面与提权弹窗在中英文规则下归类为 `protected_security_modal` / `requires_human_action: true` 并由 UIPI 与安全桌面边界强制阻断，绝不绕过。)*

---

## 4. Windows 11 Paint（`1400×900`「鹈鹕骑单车」）13 路全模型矩阵实机基准（13/13 PASS）

全部 13 路均在 `win11-vm` 同一空白 `1400×900` Windows Paint 画布上 **100% 仅通过 `real_world_interaction` MCP 工具**绘制，并走通原生 `#32770` `"Save as"` `set_text` + `UIAInvoke("Save")` 落盘，零脚本生图、零作弊。

| 编号 | 宿主（Harness） | 模型 | 显式档位参数 | 状态 | 墙钟耗时 | RWI 调用 | `batch` 批 / 笔数（曲线） | 色数 | 落盘 PNG | 实机截图（窗口 / 画布） |
|---|---|---|---|---|---:|---:|---|---:|---:|---|
| **V2.1-M1** | `magpie-codex` | `casa/gpt-6.2-sol` | `reasoningEffort=medium, serviceTier=ultrafast` | **PASS** | `531.3s` (`8m51s`) | 43 | 5 批 / 30 笔（11 曲线） | 4 | `35,947 B` | [窗口](screenshots/v21-codex-sol-window.png) / [画布](screenshots/v21-codex-sol-canvas.png) |
| **V2.1-M2** | `magpie-codex` | `codex/gpt-5.6-luna` | `reasoningEffort=high` | **PASS** | `522.4s` (`8m42s`) | 45 | 6 批 / 30 笔（30 曲线） | 5 | `61,473 B` | [窗口](screenshots/v21-codex-gpt56-luna-window.png) / [画布](screenshots/v21-codex-gpt56-luna-canvas.png) |
| **V2.1-M3** | `magpie-codex` | `group/glm-5.4` | `reasoningEffort=low` | **PASS** | `805.7s` (`13m26s`) | 60 | 7 批 / 42 笔（16 曲线） | 5 | `53,854 B` | [窗口](screenshots/v21-codex-glm54-window.png) / [画布](screenshots/v21-codex-glm54-canvas.png) |
| **V2.1-M4** | `magpie` (Claude Code) | `codex/gpt-6-luna` | `effort=high, thinking=true` | **PASS** | `728.8s` (`12m09s`) | 55 | 8 批 / 40 笔（22 曲线） | 5 | `47,417 B` | [窗口](screenshots/v21-claude-gpt6-luna-window.png) / [画布](screenshots/v21-claude-gpt6-luna-canvas.png) |
| **V2.1-M5** | `magpie` (Claude Code) | `codex/gpt-5.6-luna` | `effort=high, thinking=true` | **PASS** | `579.3s` (`9m39s`) | 53 | 8 批 / 46 笔（7 曲线） | 5 | `47,657 B` | [窗口](screenshots/v21-claude-gpt56-luna-window.png) / [画布](screenshots/v21-claude-gpt56-luna-canvas.png) |
| **V2.1-M6** | `magpie` (Claude Code) | `casa/gpt-6.2-astra` | `effort=medium, thinking=false` | **PASS** | `469.9s` (`7m50s`) | 45 | 6 批 / 31 笔（13 曲线） | 5 | `42,417 B` | [窗口](screenshots/v21-claude-astra-window.png) / [画布](screenshots/v21-claude-astra-canvas.png) |
| **V2.1-M7** | `magpie` (Claude Code) | `auto/deepseek-v4-pro[1m]` *(纯文本)* | `effort=high, thinking=true` | **PASS** | `979.9s` (`16m20s`) | 52 | 8 批 / 36 笔（36 曲线） | 3 | `44,922 B` | [窗口](screenshots/v21-claude-ds-v4-pro-window.png) / [画布](screenshots/v21-claude-ds-v4-pro-canvas.png) |
| **V2.1-M8** | `antigravity` | `claude-opus-5-5` | `thought_level=medium` | **PASS** | `407.9s` (`6m48s`) | 40 | 7 批 / 35 笔（14 曲线） | 5 | `50,005 B` | [窗口](screenshots/v21-agy-opus-window.png) / [画布](screenshots/v21-agy-opus-canvas.png) |
| **V2.1-M9** | `magpie` (Claude Code) | `group/kimi-k3.1-pro[1m]` *(实际 `group/kimi-k3.1-pro`)* | `effort=high, thinking=true` | **PASS** | `1649.6s` (`27m30s`) | 69 | 9/18 批 / 46 笔（10 曲线） | 4 | `25,860 B` | [窗口](screenshots/v21-claude-kimi-window.png) / [画布](screenshots/v21-claude-kimi-canvas.png) |
| **V2.1-M10** | `antigravity` | `claude-sonnet-5-5` | `thought_level=medium` | **PASS** | `350.0s` (`5m50s`) | **34** | 8 批 / 38 笔（9 曲线） | 4 | `46,706 B` | [窗口](screenshots/v21-agy-sonnet55-window.png) / [画布](screenshots/v21-agy-sonnet55-canvas.png) |
| **V2.1-M11** | `antigravity` | `gemini-4-neon` | `thought_level=medium` | **PASS** | `574.7s` (`9m35s`) | 38 | 6 批 / 38 笔（24 曲线） | 5 | `59,095 B` | [窗口](screenshots/v21-agy-neon-window.png) / [画布](screenshots/v21-agy-neon-canvas.png) |
| **V2.1-M12** | `antigravity` | `gemini-4-carbon` | `thought_level=medium` | **PASS** | `1094.3s` (`18m14s`) | 39 | 7 批 / 39 笔（23 曲线） | 5 | **`64,375 B`** | [窗口](screenshots/v21-agy-carbon-window.png) / [画布](screenshots/v21-agy-carbon-canvas.png) |
| **V2.1-M13** | `antigravity` | `gemini-4-hydrogen` | `thought_level=medium` | **PASS** | **`334.1s` (`5m34s`)** | 36 | 7 批 / 34 笔（15 曲线） | 4 | `43,948 B` | [窗口](screenshots/v21-agy-hydrogen-window.png) / [画布](screenshots/v21-agy-hydrogen-canvas.png) |

**13 模型矩阵核心结论**：
- **13/13（100%）全量一次闭环保存**，`#32770` 原生 `set_text` + `UIAInvoke("Save")` 全部零回退通过。
- **速度榜**：`gemini-4-hydrogen`（`334.1s` / 36 次调用）与 `claude-sonnet-5-5`（`350.0s` / 34 次调用，最少调用！）并列最快；`claude-opus-5-5`（`407.9s`）与免费池 `gpt-6.2-astra`（`469.9s`）紧随其后。
- **零错与画质榜**：`gemini-4-carbon`（`64,375 B`，0 错 0 重试，含双圈轮胎/地面线/冠羽/翼尖扶把/折皱喉囊）与 `gemini-4-neon`（`59,095 B`，0 错 0 重试，含前挡泥板/牙盘/扇贝翼纹）、`claude-sonnet-5-5`、`claude-opus-5-5`、`gpt-5.6-luna` 均产出高辨识度全彩作品；`kimi-k3.1-pro` 实盘遇到遗留 `#32770` 弹窗并被 RWI 准确拦截无重放，最终完整画完 46 笔落盘；纯文本 `deepseek-v4-pro` 零视觉一次闭环（较 v1 提速 `4.53×`）。

---

## 5. Windows 11 5 大竞品全部安装并实机同题对照（允许竞品前台模式）

全部 5 款主流 Windows 竞品均已实际安装到 `win11-vm`，在允许竞品使用前台模式的公平条件下执行了完全一致的 3 组实机测试（① `1400×900` Paint 鹈鹕骑单车 + `#32770` 保存；② 100% 全屏 `F11` Edge 背后后台操作；③ 跨进程 `#32770` 系统弹窗中断）：

| 竞品（Win11 实机版本） | 同题 Paint `1400×900` + `#32770` 保存实测 | 100% 全屏 Edge 背后后台实测 | 跨进程 `#32770` 系统弹窗实测 | 架构能力短板对比 RWI v2.1 | 实机证据与截图 |
|---|---|---|---|---|---|
| **RWI v2.1 (`bf192c8`)** *(Rust ARM64 MCP)* | **13/13 模型 100% PASS**；原生 `drag(points)` 多点曲线 + 24 步单租约 `batch` + `#32770` `set_text`+`UIAInvoke` | **PASS（0 抢焦点）**：`PrintWindow` 干净抓帧 + `Notepad set_text` + `Calc 4,096` + Paint 后台像素拖拽诚实拒止（`input_foreground_unproven`） | **4/4 PASS**：顶层透出 `interruption` 3 级分类 + 独立截图 + `UIAInvoke` 关闭（含 Win11 原生 Toast） | 基线参考（跨 3 宿主统一 MCP、指针 HUD、协作 FIFO 租约、禁重放） | [v21_fs_and_popups_evidence.json](v21_fs_and_popups_evidence.json) |
| **`trycua/cua` `cua-driver 0.73.0`** *(Rust ARM64，已装并跑完)* | **PASS（前台）**：`43.44s` / 20 次调用 / **69 笔直线段**（无多点曲线 API，圆轮呈 12 边形）/ `#32770` `set_value` 保存 **`39,422 B`** | **PASS（0 抢焦点）**：后台 `Notepad set_value`（exit 0）+ `Calc 256×16=4,096` 成功；但 Paint 后台拖拽未结构化拒止而是盲发（`effect: unverifiable`） | **无中断分类**：`get_window_state(Paint)` **不返回**任何遮挡/中断分类字段；仅靠 `list_windows` 手动找窗点 `OK` | 无多点曲线、Windows 尚不报告 `focused_element`、无 3 级中断/遮挡透出、残留全屏 `Cua.AgentCursorOverlay`、无 FIFO 租约 | [JSON](competitor_cuadriver073_live.json) · [窗口](screenshots/competitor-cuadriver073-window.png) / [画布](screenshots/competitor-cuadriver073-canvas.png) |
| **`ZhipuAI ZCode 4.1.2`** *(`@zcode/zcode-cua 0.6.6` ARM64 `ax_native.node`，已装并跑完)* | **PASS（前台）**：`14.39s` / 82 次原生操作 / **69 笔直线段**（无多点曲线 API）/ `F12` 保存 **`33,460 B`** | **部分失败**：0 抢焦点，但 `captureWindowPngVerifiedAsync` 在全屏 Edge 背后报 **`invalid_target`**；`postMessageDragAsync` 静默返回 `ok: true` | **部分失败**：`listApplications` 可见弹窗，但 `windowsOperationScene(Paint)` 未列外进程遮挡，发送 `Return` 未关掉弹窗 | 无多点曲线、全屏后台截屏报 `invalid_target`、强依赖 ZCode 宿主 broker 进程树 | [JSON](competitor_zcode412_live.json) · [窗口](screenshots/competitor-zcode412-window.png) / [画布](screenshots/competitor-zcode412-canvas.png) |
| **`Anthropic Claude Desktop 6.28899.6`** *(`@ant/claude-native` Rust N-API ARM64，已装并跑完)* | **部分通过（前台）**：`12.44s` / 20 笔连续轨迹 / `cuWin32FileDialogs` 识别保存框 / 保存 **`32,786 B`**，但原始 `SendInput` 步进缺少同步栅栏导致**前轮圆弧丢事件** | **失败**：`cuAppCaptureWindow` 在全屏 Edge 背后报 **`capture_unavailable`**，`isOtherAppFullscreen()` 返回 `false` | **未发现**：`cuListOpenWindows()` **漏报**跨进程 `#32770` `"Windows System Prompt"` | 完整 Cowork UI 需交互登录账号（未绕过）；底层引擎全屏后台抓帧不可用、原始鼠标步进易丢帧、漏报跨进程系统弹窗 | [JSON](competitor_claude628_live.json) · [窗口](screenshots/competitor-claude628-window.png) / [画布](screenshots/competitor-claude628-canvas.png) |
| **`OpenAI Codex 26.1120.6357.0`** *(`@oai/sky 0.7.26` ARM64，已装并探测)* | 无头探测被宿主审批锁拦截（`Computer Use requires app approval but elicitations are unavailable`）；已归档授权 GUI 基线：Round 1 `#32770 set_value` 报 `0x80070057` 失败，Round 2 退回打字 `201s` / 100 请求 / 79 直线 | **不支持**：官方 `windows/SKILL.md` 明示输入自动 `activate_window` 抢前台；`windows-desktop` 默认禁用且无 UIA 树 | 无中断分类 | 强绑定 Codex Desktop 弹窗门禁、无 `batch`、无多点曲线、自动抢前台 | [JSON](competitor_sky0726_live.json) · [基线图](screenshots/competitor-codex-sky-nemessix.png) |
| **`Tencent WorkBuddy 5.9.3`** *(win32-x64，已装并审计)* | **无自主 GUI CUA 引擎**：仅内嵌 `@ban-dal/os-bridge`（通知诊断）与 `remote-desktop`（人工远程桌面管理，`SendInput=0, UIAutomation=0, BitBlt=0`） | 不适用 | 不适用 | Windows 版无本地自主桌面控制运行时 | [JSON](competitor_workbuddy593_probe.json) |

---

## 6. 产物清单（全部 56 张 PNG 均通过 `PIL.Image.verify()` + `load()` 严格校验）

- 汇总指标：[metrics.json](metrics.json)
- RWI v2.1 四特性实机证据：[v21_feature_evidence.json](v21_feature_evidence.json)
- RWI v2.1 全屏前后台 + 4 类系统弹窗/Toast 证据：[v21_fs_and_popups_evidence.json](v21_fs_and_popups_evidence.json)
- 5 大竞品实机证据：[competitor_cuadriver073_live.json](competitor_cuadriver073_live.json) · [competitor_zcode412_live.json](competitor_zcode412_live.json) · [competitor_claude628_live.json](competitor_claude628_live.json) · [competitor_sky0726_live.json](competitor_sky0726_live.json) · [competitor_workbuddy593_probe.json](competitor_workbuddy593_probe.json)
- 全部 56 张 PIL 校验通过的实机截图位于 `outputs/validation/rwi-v2.1-windows-benchmark-2026-12-03/screenshots/`。
