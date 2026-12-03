# RWI v2.1 Windows 11 ARM64 全量验收、全类别弹窗/广告/提权 UIPI 实证、17 模型基准与 5 大竞品实机横评报告（2026-12-03）

## 1. 版本基线、代码修复与离线门禁

- **分支与 PR**：`feat/rwi-windows-arm64-parity`（[PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)），合入 RWI v2.1 基线 `49afad6` 后落地三次 Windows 端专项行为提交：**`e7927dd`**、**`bf192c8`** 与 **`30d2549`**。
- **被测生产环境**：`win11-vm`（Windows 11 Pro ARM64 Build `26200`，Parallels VM，Session 1，Medium IL `8192`，`4096×2228` @ 200% DPI，`10.211.55.3:45128`），运行最新部署 `rwi-agent.exe`（SHA-256 `90816efd137ac645b0be0968ecf154504c4ab6f6cf8e106d93ae40c3363d4293`，Session 1），搭配共享宿主机 `rwi-mcp`（以及 worktree 独立验证版 `target/release/rwi-mcp`）。全程严格隔离，未改动根工作区与 `mac-host`。
- **实机暴露并当场修复的四项 Windows 11 原生能力加固**：
  1. **全 Win32 Z-order 矩形相交遮挡与顶层中断透出（`e7927dd`）**（`capture.rs`、`native/capabilities.rs`、`snapshots.rs`）：由 5 点采样升级为自顶向下全 Z-order 矩形相交遍历，并镜像到顶层 `adapter_status`，让 `computer.snapshot` 原生透出 `window_occluded`/`occluding_windows`/`interruption`。
  2. **窗口内元素可见性与 macOS `scoped_visibility` 对齐（`e7927dd`）**（`uia.rs`、`uia/target.rs`、`uia/observation.rs`）：外层跨窗遮挡保留在窗口级（像素输入仍严格前台 + `hit_window` 守卫），窗口内 `element.occluded` 仅反映本窗模态阻塞或越界，打通后台 `Notepad` 在被外部窗口覆盖 `59.52%`～`100%` 下的零抢焦点 `set_text`。
  3. **Windows 11 通知带（`ZBID_IMMERSIVE_NOTIFICATION`）跨带枚举（`bf192c8`）**（`desktop.rs`、`capture.rs`）：实测发现 Win32 `EnumWindows()` 会静默跳过 Windows 11 `ShellExperienceHost` 沉浸式通知带；补充 `FindWindowExW` 全带遍历，打通原生 Win11 Toast（`Windows.UI.Core.CoreWindow` `"New notification"`）的发现、绑定、独立高清截图与 `UIAInvoke("Dismiss")` 关闭。
  4. **Windows 全生态 5 级弹窗分类、提权 UIPI fail-closed、`WDA_EXCLUDEFROMCAPTURE` 识别与穿透 HUD 防误报（`30d2549`）**（新增可移植模块 `crates/rwi-windows/src/popup_policy.rs`，加固 `desktop/integrity.rs`、`integrity_policy.rs`、`capture.rs`、`native/{observation,visual,capabilities,semantic}.rs`、`rwi-mcp/.../snapshots.rs`）：
     - 建立 **5 级中断优先级体系**：`protected_security_modal` > `elevated_uipi_modal` > `dismissible_os_dialog` > `app_popup_overlay` > `ordinary_app_interruption`；
     - 通过 `QueryFullProcessImageNameW` 解析进程镜像名（即使像 Win11 `OpenWith.exe` 或角落广告弹窗那样 Win32 标题为空 `""`，仍能精准归类）；
     - 修复 `inspect_target_process` 在 `OpenProcess`/`OpenProcessToken` 返回 `E_ACCESSDENIED (0x80070005)` 时 fail-open（`uipi_blocked: None`）缺陷，对非 SYSTEM 代理强制 fail-closed（`uipi_blocked: Some(true)`），并在所有 UIA 写路径（`semantic.rs`）前置 `require_uipi_compatible` 校验；
     - 调用 `GetWindowDisplayAffinity` 检测 `WDA_EXCLUDEFROMCAPTURE`（`0x11`）与 `WDA_MONITOR`（`0x01`），在遮挡列表与目标直拍 `snapshot` 顶层诚实透出 `capture_protected: true` 与 `display_affinity`，防止模型把 DWM 透底空白误当真实内容；
     - 过滤 `WS_EX_LAYERED | WS_EX_TRANSPARENT` 鼠标穿透 HUD 与 `MSCTFIME UI`/`IME`/`tooltips_class32` 等非阻塞浮层，实现零误报。
- **离线门禁（`30d2549`）**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 主机与 `aarch64-pc-windows-msvc`（`cargo xwin`）双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` 全工作区通过（`0 failed`，`rwi-windows` `116 passed` 含 7 项 `popup_policy` + UIPI fail-closed 单测）。

---

## 2. RWI v2.1 前台/真后台（窗口遮挡 + 100% 全屏遮挡）与四大特性实机验收

| 验收项 | 场景与核心结论 | 关键实测指标 | 视觉实证截图（均经 PIL 校验） |
|---|---|---|---|
| **W-HUD** | 统一指针光晕 + 实时 `(x,y)` 坐标胶囊 + 边缘防裁切翻转 + `3200ms` 驻留 — **PASS** | `coordinates_badge: true`、`dwell_ms: 3200`、`fade_ms: 450`；`4096×2228` 清晰可见 `1501,998` 胶囊与右下角自动左翻 | [中心](screenshots/w-hud-desktop-center.png) · [放大](screenshots/w-hud-zoom-crop.png) · [边缘翻转](screenshots/w-hud-desktop-edge-flip.png) |
| **W-COOP** | 多会话协作租约 FIFO 排队与占用者归因 — **PASS** | `Session C`（`wait_ms=0`）收 `desktop_busy`（`cooperating_rwi_session`）；`Session B` FIFO 排队 **`waited_ms: 1825`** 接棒；并发便捷拖拽中 B 的旧像素锚点被安全拒止无盲写 | [双会话绘制](screenshots/w-coop-dual-session-paint.png) |
| **W-INT** | 意外前台中断分级分类 + 自主恢复 — **PASS** | `Calculator` 突袭 → `ordinary_app_interruption`（`overlap_ratio: 0.1741`）；`#32770` `"Save as"` → `dismissible_os_dialog`（`system_modal_present: true`）；自主恢复绘制 PASS | [应用中断](screenshots/w-int-1-app-interruption-desktop.png) · [弹窗中断](screenshots/w-int-2-os-dialog-desktop.png) · [恢复](screenshots/w-int-3-recovered-desktop.png) |
| **W-BG-TRUE（窗口遮挡）** | 前台窗口 `Paint` 物理覆盖 `Notepad` `59.52%` + `Calculator` `71.26%` 下并行零抢焦点 — **PASS** | 全程 **0 次焦点抢占**；后台 `Notepad` 零错 `WM_SETTEXT`、后台 `Calculator` 算出 **`8,712`**，`PrintWindow` 截屏零前景穿透 | [前桌面](screenshots/w-bg-true-1-guest-desktop-before.png) · [后台 Notepad](screenshots/w-bg-true-2-notepad-printwindow-clean.png) · [后台 Calc](screenshots/w-bg-true-3-calc-printwindow-clean.png) · [后桌面](screenshots/w-bg-true-4-guest-desktop-after.png) |
| **W-FS-BG（100% 全屏背后真后台）** | 前台 `Microsoft Edge --start-fullscreen` 铺满 `4096×2228`（`overlap_ratio: 1.0`）下后台操作 3 应用 — **PASS** | 全程 **0 次焦点抢占**（全屏桌面 PNG 前后字节完全一致 `152,343 B`）；后台 `Notepad` `set_text` 成功、`Calculator` `UIAInvoke` 算出 **`4,096`**、`Paint` `PrintWindow` 干净抓帧且**诚实拒止**后台像素拖拽（`input_foreground_unproven`） | [全屏前](screenshots/w-fs-1-fullscreen-edge-before.png) · [全屏后 Notepad](screenshots/w-fs-2-bg-notepad-behind-fullscreen.png) · [全屏后 Calc](screenshots/w-fs-3-bg-calc-behind-fullscreen.png) · [全屏后 Paint](screenshots/w-fs-4-bg-paint-behind-fullscreen.png) · [全屏未动](screenshots/w-fs-5-fullscreen-edge-untouched-after-bg.png) |
| **W-FS-FG（强抢全屏前台升级）** | `bring_to_front` 将 `Paint` 从 100% 全屏 `F11` Edge 后强拉至前台并绘制 — **PASS** | `bring_to_front` 零错切至前台（`paint_now_foreground: true`），实画对角笔迹覆盖在全屏 Edge 之上 | [拉起至全屏之上](screenshots/w-fs-6-paint-escalated-above-fullscreen-edge.png) |

---

## 3. Windows 11 全生态 12 类弹窗（系统/第三方广告/提权管理员/防截屏/穿透浮层）实机验收（12/12 PASS）

### 3.1 关键机制解答：管理员/提权弹窗为什么以前看不到鼠标、还能不能截到图？

基于 Microsoft Learn Win32 文档（UIPI / `GetWindowDisplayAffinity` / `PrintWindow` / `BitBlt`）与 `win11-vm`（Build 26200）实机探测验证，结论明确区分四种边界（**零安全绕过**）：

| 弹窗/窗口权限与保护边界 | Medium-IL 代理 (`0x2000`) 能否截图？ | Medium-IL 代理能否读取 UIA / 注入输入？ | High-IL 管理员代理 (`0x3000`) 行为 | 为什么曾出现「鼠标/HUD 显示不到」？ |
|---|---|---|---|---|
| **普通第三方广告/更新弹窗 / OS 对话框 / Win11 Toast / `OpenWith.exe`**（Medium IL） | **能**（可见 `BitBlt` / 被遮挡 `PrintWindow`→`WGC`） | **均能**（`UIAInvoke` / `set_text` / `SendInput`） | 均能 | 正常可见 |
| **同桌面提权 High-IL (`0x3000`) 弹窗**（如管理员安装器、防火墙网络授权、提权 `Taskmgr.exe`） | **能！** 可见时 **`BitBlt` 高清可读**；被遮挡时 `PrintWindow` 因 UIPI 失败（`print_window_returned_false`），RWI 自动回退 **`Windows.Graphics.Capture (D3D11)` 同样高清可读**（见 `AP3`/`AP4a`/`AP4b` 实证） | UIA 只读树可读；**输入严格被 UIPI 拒止**（`uipi_blocked: true`, `mutation_ready: false`, `requires_human_action: true`） | **同级匹配（`uipi_blocks(HIGH, false, HIGH) == false`）**：普通管理员安装器不再被 UIPI 阻断；但防火墙/SmartScreen 等安全确认仍保持 `protected_security_modal` 审慎告警 | Medium-IL 的 `RWI.PointerFeedback.v1`（`ZBID_DESKTOP`）低于高权限/UIAccess 置顶带且 UIPI 拦截跨级消息与 `SendInput` |
| **反截屏保护窗（`WDA_EXCLUDEFROMCAPTURE` `0x11` / `WDA_MONITOR` `0x01`）**（凭据/密码库/DRM） | **OS DWM 刻意排除像素**（截图透出底层画布或黑块） | UIA 视应用暴露；RWI 实测调用 `GetWindowDisplayAffinity` 主动透出 **`capture_protected: true`** + `display_affinity: "exclude_from_capture"`，归类 `protected_security_modal`，绝不误把空白图当内容 | 同左（DWM 策略独立于 IL） | 非鼠标问题，属于 DWM 防录屏边界 |
| **UAC 安全桌面（`WinSta0\Winlogon`） / `SYSTEM` IL (`0x4000`, `csrss.exe`/`lsass.exe`)** | **不能**（OS 切换至隔离安全桌面，常规桌面 `BitBlt`/`WGC` 不可见） | **不能**（`desktop::identity()` 检出 `desk != input_name` 返回 `inactive_or_locked_desktop`；`OpenProcessToken` `E_ACCESSDENIED` fail-closed 为 `uipi_blocked: true`） | **仍严格阻断**（`uipi_blocks(HIGH, false, SYSTEM) == true`，绝不绕过安全桌面或 SYSTEM 边界） | 安全桌面完全切断 `WinSta0\Default` 与所有普通/高权限 HUD 渲染 |

### 3.2 12 类真实弹窗逐项实机验收证据（`v21_fs_and_popups_evidence.json` + `v21_all_popups_evidence.json`）

| 编号 | 弹窗类别（实机进程/样式） | RWI 5 级分级与子类型 | 独立/桌面实证截图 | 实际处理与结果 | 结论 |
|---|---|---|---|---|---|
| **P1** | 跨进程置顶 Win32 `#32770` `"Windows System Prompt"` | `dismissible_os_dialog` | [桌面](screenshots/w-popup-1a-cross-process-alert-desktop.png) · [弹窗](screenshots/w-popup-1b-cross-process-alert-capture.png) | 拒止盲画 → 绑定截图读正文 → `UIAInvoke("OK")` 关闭 → Paint 恢复 | **PASS** |
| **P2** | Paint WinUI 3 `"Do you want to save your work?"` | 窗口内模态阻断 | [模态窗](screenshots/w-popup-2-winui3-save-changes-modal.png) | 读正文与按钮 → `UIAInvoke("Cancel")` 取消退出 → Paint 恢复 | **PASS** |
| **P3** | 嵌套 `#32770` `"Save as"` → `"Confirm Save As"` | `dismissible_os_dialog` | [覆盖确认](screenshots/w-popup-3-confirm-save-as-overwrite.png) | `UIAInvoke("Yes")` 确认覆盖，`4 B` 占位更新为 `2,691 B` PNG | **PASS** |
| **P4** | Win11 原生 Toast（`ShellExperienceHost` `"New notification"`） | `dismissible_os_dialog` / `win11_os_toast` | [桌面](screenshots/w-popup-4a-win11-toast-desktop.png) · [高清 Toast](screenshots/w-popup-4b-win11-toast-capture.png) | `FindWindowExW` 跨带发现 `hwnd:203b6` → 10 个 UIA 节点 → `UIAInvoke("Dismiss")` | **PASS** |
| **AP1** | **无标题角落广告弹窗**（`title=""`, `WS_EX_TOPMOST \| TOOLWINDOW \| NOACTIVATE`） | **`app_popup_overlay` / `borderless_topmost_ad_or_promo`** | [广告截图](screenshots/w-allpop-1a-corner-ad-capture.png) · [关闭后](screenshots/w-allpop-1b-paint-after-ad-dismissed.png) | 精准识别空标题浮窗广告 → 绑定并 `UIAInvoke("Close Ad")` 关掉 → Paint 恢复绘制 | **PASS** |
| **AP2** | **第三方应用升级/促销浮窗**（`"Acme Updater - Special Pro Upgrade"`, `FixedToolWindow`） | **`app_popup_overlay` / `floating_tool_or_ad_popup`** | [升级弹窗](screenshots/w-allpop-2-app-update-promo.png) | 识别第三方工具浮窗 → 绑定高清截图 → `UIAInvoke("Remind me later")` 关闭 | **PASS** |
| **AP3** | **提权 High-IL (`0x3000`) 防火墙网络授权弹窗**（`RunLevel=Highest`） | **`protected_security_modal` / `firewall_network_alert`**（`uipi_blocked: true`） | [提权防火墙截图](screenshots/w-allpop-3-elevated-firewall-capture.png) | Medium-IL 代理**成功高清截屏（`BitBlt`）+ 读出按钮**，且诚实拒止跨级点击（`mutation_ready: false`, `requires_human_action: true`） | **PASS** |
| **AP4a** | **提权 High-IL 非安全标题管理员安装器**（`"Admin Driver Setup Utility"`） | **`elevated_uipi_modal` / `elevated_uipi_window`**（`uipi_blocked: true`） | [管理员安装器](screenshots/w-allpop-4a-elevated-admin-uipi-modal.png) | 证明提权判定基于原生进程令牌完整性而非标题关键字；Medium IL 下拒止输入并建议人工介入或以匹配权限运行 | **PASS** |
| **AP4b** | **被遮挡的真实提权 `Taskmgr.exe`（High-IL 藏于 Paint 之后）** | `process_name: "Taskmgr.exe"`, `uipi_blocked: true` | [WGC 后台截取提权 Taskmgr](screenshots/w-allpop-4b-elevated-taskmgr-wgc-occluded.png) | `PrintWindow` 被 UIPI 拦截（`print_window_returned_false`）→ 自动回退 **`windows_graphics_capture_d3d11`**，从 Medium IL 高清截出被遮挡的高权限任务管理器 | **PASS** |
| **AP5** | **反截屏保护窗（`WDA_EXCLUDEFROMCAPTURE` `0x11`）** | **`protected_security_modal` / `capture_protected_modal`** | [DWM 排除截屏与告警](screenshots/w-allpop-5-wda-exclude-capture-warning.png) | 底层 Paint 遮挡列表与直拍 `snapshot` 均显式标出 **`capture_protected: true` / `display_affinity: "exclude_from_capture"`**，杜绝模型误判透底画布 | **PASS** |
| **AP6** | **真实 Win11 `OpenWith.exe` 系统打开方式弹窗**（空标题 `""`, `class: "Open With"`） | **`dismissible_os_dialog` / `os_open_with_dialog`** | [OpenWith 原生弹窗](screenshots/w-allpop-6-openwith-os-dialog.png) | 虽无 Win32 标题，凭 `process_name: "OpenWith.exe"` 精准识别 → PID 绑定高清截图 → `Escape` 干净关闭 | **PASS** |
| **AP7** | **鼠标穿透半透明 HUD 浮层（负例对照）**（`WS_EX_LAYERED \| WS_EX_TRANSPARENT`） | **跳过非阻塞浮层（`window_occluded: false`）** | [穿透浮层桌面](screenshots/w-allpop-7-clickthrough-hud-negative-control.png) | 蓝色半透明 HUD 覆盖 Paint 正中央，RWI 准确过滤，**0 误报** | **PASS** |

---

## 4. Windows 11 Paint（`1400×900`「鹈鹕骑单车」）17 路全模型矩阵实机基准（17/17 PASS）

全部 17 路均在 `win11-vm` 同一空白 `1400×900` Windows Paint 画布上 **100% 仅通过 `real_world_interaction` MCP 工具**绘制，并走通原生 `#32770` `"Save as"` `set_text` + `UIAInvoke("Save")` 落盘，零脚本生图、零作弊。本轮已补齐先前缺失的 **DeepSeek V4.1 Flash（M14）**、**GLM-5.4 Claude Code 版（M15）**、**GLM-5.3（M16）** 与 **Step-5（M17）**。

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
| **V2.1-M9** | `magpie` (Claude Code) | `group/kimi-k3.1-pro[1m]` *(实跑 `group/kimi-k3.1-pro`)* | `effort=high, thinking=true` | **PASS** | `1649.6s` (`27m30s`) | 69 | 9/18 批 / 46 笔（10 曲线） | 4 | `25,860 B` | [窗口](screenshots/v21-claude-kimi-window.png) / [画布](screenshots/v21-claude-kimi-canvas.png) |
| **V2.1-M10** | `antigravity` | `claude-sonnet-5-5` | `thought_level=medium` | **PASS** | `350.0s` (`5m50s`) | 34 | 8 批 / 38 笔（9 曲线） | 4 | `46,706 B` | [窗口](screenshots/v21-agy-sonnet55-window.png) / [画布](screenshots/v21-agy-sonnet55-canvas.png) |
| **V2.1-M11** | `antigravity` | `gemini-4-neon` | `thought_level=medium` | **PASS** | `574.7s` (`9m35s`) | 38 | 6 批 / 38 笔（24 曲线） | 5 | `59,095 B` | [窗口](screenshots/v21-agy-neon-window.png) / [画布](screenshots/v21-agy-neon-canvas.png) |
| **V2.1-M12** | `antigravity` | `gemini-4-carbon` | `thought_level=medium` | **PASS** | `1094.3s` (`18m14s`) | 39 | 7 批 / 39 笔（23 曲线） | 5 | **`64,375 B`** | [窗口](screenshots/v21-agy-carbon-window.png) / [画布](screenshots/v21-agy-carbon-canvas.png) |
| **V2.1-M13** | `antigravity` | `gemini-4-hydrogen` | `thought_level=medium` | **PASS** | **`334.1s` (`5m34s`)** | 36 | 7 批 / 34 笔（15 曲线） | 4 | `43,948 B` | [窗口](screenshots/v21-agy-hydrogen-window.png) / [画布](screenshots/v21-agy-hydrogen-canvas.png) |
| **V2.1-M14** | `magpie` (Claude Code) | **`auto/deepseek-v4.1-flash[1m]`** *(实跑 `group/auto-deepseek-v4-1-flash`)* | `effort=high, thinking=true` | **PASS** | `386.0s` (`6m26s`) | **32** | 6 批 / 32 笔（8 曲线） | 5 | `42,257 B` | [窗口](screenshots/v21-claude-ds-v41-flash-window.png) / [画布](screenshots/v21-claude-ds-v41-flash-canvas.png) |
| **V2.1-M15** | `magpie` (Claude Code) | **`group/glm-5.4[1m]`** *(实跑 `group/glm-5.4`)* | `effort=high, thinking=true` | **PASS** | `1089.2s` (`18m09s`) | 47 | 9/12 批 / 43 笔（14 曲线） | 5 | `55,479 B` | [窗口](screenshots/v21-claude-glm54-window.png) / [画布](screenshots/v21-claude-glm54-canvas.png) |
| **V2.1-M16** | `magpie` (Claude Code) | **`group/glm-5.3[1m]`** *(实跑 `group/glm-5.3`)* | `effort=high, thinking=true` | **PASS** | `1991.1s` (`33m11s`) | 95 | 11 批 / 31 笔（14 曲线） | 5 | `26,429 B` | [窗口](screenshots/v21-claude-glm53-window.png) / [画布](screenshots/v21-claude-glm53-canvas.png) |
| **V2.1-M17** | `magpie` (Claude Code) | **`group/step-5[1m]`** *(实跑 `group/step-5`)* | `effort=medium, thinking=true` | **PASS** | `499.7s` (`8m20s`) | 41 | 6/10 批 / 36 笔（12 曲线） | 4 | `49,362 B` | [窗口](screenshots/v21-claude-step5-window.png) / [画布](screenshots/v21-claude-step5-canvas.png) |

**17 模型矩阵核心结论**：
- **17/17（100%）全量一次闭环保存**，所有模型均完整跑通 Paint 绘图 + 原生 `#32770` `set_text` + `UIAInvoke("Save")` 落盘，零脚本生图。
- **速度与效率榜**：`gemini-4-hydrogen`（**`334.1s` 最快**）、`claude-sonnet-5-5`（`350.0s` / 34 调用）、**`deepseek-v4.1-flash`（`386.0s` / `32` 次调用刷新全矩阵最少调用记录！）**、`claude-opus-5-5`（`407.9s`）、`gpt-6.2-astra`（`469.9s`）、`step-5`（`499.7s`）居第一梯队。
- **画质与稳定性观察**：
  - `gemini-4-carbon`（`64,375 B` 零错）、`codex/gpt-5.6-luna`（`61,473 B`）、`gemini-4-neon`（`59,095 B` 零错）、`glm-5.4` Claude Code 版（`55,479 B`，含链条/牙盘/羽纹细节；有一处中途 `mutation_ready` 中止后的轻微斜线）、`deepseek-v4.1-flash`（`42,257 B`，5 色构图极其干净）辨识度最高；
  - `glm-5.3`（`1991.1s`，`26,429 B`）中途遇到 `input_domain_fenced` 后主动调用 `computer.recover_input` 脱困并完成 31 笔落盘，但因中途切换 `2048` 视图缩放比例导致鸟头略偏紧；
  - `step-5`（`499.7s`，`49,362 B`，41 调用）动作紧凑且正确拒止 3 次过期/校验批次，但顶部鸟头与喙略贴近画布上沿；
  - `kimi-k3.1-pro` 与 `deepseek-v4-pro`（纯文本）均在复杂条件下一次闭环落盘。

---

## 5. Windows 11 5 大竞品全部安装并实机同题对照（允许竞品前台模式）

全部 5 款主流 Windows 竞品均已实际安装到 `win11-vm`，在允许竞品使用前台模式的公平条件下执行了完全一致的 3 组实机测试（① `1400×900` Paint 鹈鹕骑单车 + `#32770` 保存；② 100% 全屏 `F11` Edge 背后后台操作；③ 跨进程 `#32770` 系统弹窗中断）：

| 竞品（Win11 实机版本） | 同题 Paint `1400×900` + `#32770` 保存实测 | 100% 全屏 Edge 背后后台实测 | 跨进程/全生态弹窗实测 | 架构能力短板对比 RWI v2.1 | 实机证据与截图 |
|---|---|---|---|---|---|
| **RWI v2.1 (`30d2549`)** *(Rust ARM64 MCP)* | **17/17 模型 100% PASS**；原生 `drag(points)` 多点曲线 + 24 步单租约 `batch` + `#32770` `set_text`+`UIAInvoke` | **PASS（0 抢焦点）**：`PrintWindow`→`WGC` 干净抓帧 + `Notepad set_text` + `Calc 4,096` + Paint 后台像素拖拽诚实拒止（`input_foreground_unproven`） | **12/12 PASS**：5 级中断（含广告浮窗、High-IL 提权 UIPI、WDA 防截屏、Win11 Toast、`OpenWith.exe`）+ 穿透 HUD 0 误报 | 基线参考（跨 3 宿主统一 MCP、指针 HUD、协作 FIFO 租约、禁重放） | [v21_fs_and_popups_evidence.json](v21_fs_and_popups_evidence.json) · [v21_all_popups_evidence.json](v21_all_popups_evidence.json) |
| **`trycua/cua` `cua-driver 0.73.0`** *(Rust ARM64，已装并跑完)* | **PASS（前台）**：`43.44s` / 20 次调用 / **69 笔直线段**（无多点曲线 API，圆轮呈 12 边形）/ `#32770` `set_value` 保存 **`39,422 B`** | **PASS（0 抢焦点）**：后台 `Notepad set_value`（exit 0）+ `Calc 256×16=4,096` 成功；但 Paint 后台拖拽未结构化拒止而是盲发（`effect: unverifiable`） | **无中断分类**：`get_window_state(Paint)` **不返回**任何遮挡/中断分类字段；仅靠 `list_windows` 手动找窗点 `OK` | 无多点曲线、Windows 尚不报告 `focused_element`、无 5 级中断/WDA/UIPI 透出、残留全屏 `Cua.AgentCursorOverlay`、无 FIFO 租约 | [JSON](competitor_cuadriver073_live.json) · [窗口](screenshots/competitor-cuadriver073-window.png) / [画布](screenshots/competitor-cuadriver073-canvas.png) |
| **`ZhipuAI ZCode 4.1.2`** *(`@zcode/zcode-cua 0.6.6` ARM64 `ax_native.node`，已装并跑完)* | **PASS（前台）**：`14.39s` / 82 次原生操作 / **69 笔直线段**（无多点曲线 API）/ `F12` 保存 **`33,460 B`** | **部分失败**：0 抢焦点，但 `captureWindowPngVerifiedAsync` 在全屏 Edge 背后报 **`invalid_target`**；`postMessageDragAsync` 静默返回 `ok: true` | **部分失败**：`listApplications` 可见弹窗，但 `windowsOperationScene(Paint)` 未列外进程遮挡，发送 `Return` 未关掉弹窗 | 无多点曲线、全屏后台截屏报 `invalid_target`、强依赖 ZCode 宿主 broker 进程树 | [JSON](competitor_zcode412_live.json) · [窗口](screenshots/competitor-zcode412-window.png) / [画布](screenshots/competitor-zcode412-canvas.png) |
| **`Anthropic Claude Desktop 6.28899.6`** *(`@ant/claude-native` Rust N-API ARM64，已装并跑完)* | **部分通过（前台）**：`12.44s` / 20 笔连续轨迹 / `cuWin32FileDialogs` 识别保存框 / 保存 **`32,786 B`**，但原始 `SendInput` 步进缺少同步栅栏导致**前轮圆弧丢事件** | **失败**：`cuAppCaptureWindow` 在全屏 Edge 背后报 **`capture_unavailable`**，`isOtherAppFullscreen()` 返回 `false` | **未发现**：`cuListOpenWindows()` **漏报**跨进程 `#32770` `"Windows System Prompt"` | 完整 Cowork UI 需交互登录账号（未绕过）；底层引擎全屏后台抓帧不可用、原始鼠标步进易丢帧、漏报跨进程系统弹窗 | [JSON](competitor_claude628_live.json) · [窗口](screenshots/competitor-claude628-window.png) / [画布](screenshots/competitor-claude628-canvas.png) |
| **`OpenAI Codex 26.1120.6357.0`** *(`@oai/sky 0.7.26` ARM64，已装并探测)* | 无头探测被宿主审批锁拦截（`Computer Use requires app approval but elicitations are unavailable`）；已归档授权 GUI 基线：Round 1 `#32770 set_value` 报 `0x80070057` 失败，Round 2 退回打字 `201s` / 100 请求 / 79 直线 | **不支持**：官方 `windows/SKILL.md` 明示输入自动 `activate_window` 抢前台；`windows-desktop` 默认禁用且无 UIA 树 | 无中断分类 | 强绑定 Codex Desktop 弹窗门禁、无 `batch`、无多点曲线、自动抢前台 | [JSON](competitor_sky0726_live.json) · [基线图](screenshots/competitor-codex-sky-nemessix.png) |
| **`Tencent WorkBuddy 5.9.3`** *(win32-x64，已装并审计)* | **无自主 GUI CUA 引擎**：仅内嵌 `@ban-dal/os-bridge`（通知诊断）与 `remote-desktop`（人工远程桌面管理，`SendInput=0, UIAutomation=0, BitBlt=0`） | 不适用 | 不适用 | Windows 版无本地自主桌面控制运行时 | [JSON](competitor_workbuddy593_probe.json) |

---

## 6. 产物清单（全部 73 张 PNG 均通过 `PIL.Image.verify()` + `load()` 严格校验，`BAD=0`）

- 汇总指标：[metrics.json](metrics.json)
- RWI v2.1 四特性实机证据：[v21_feature_evidence.json](v21_feature_evidence.json)
- RWI v2.1 全屏前后台 + 4 类系统弹窗/Toast 证据：[v21_fs_and_popups_evidence.json](v21_fs_and_popups_evidence.json)
- RWI v2.1 全生态 8 类弹窗/广告/提权 UIPI/WDA/穿透 HUD 实机证据：[v21_all_popups_evidence.json](v21_all_popups_evidence.json)
- 5 大竞品实机证据：[competitor_cuadriver073_live.json](competitor_cuadriver073_live.json) · [competitor_zcode412_live.json](competitor_zcode412_live.json) · [competitor_claude628_live.json](competitor_claude628_live.json) · [competitor_sky0726_live.json](competitor_sky0726_live.json) · [competitor_workbuddy593_probe.json](competitor_workbuddy593_probe.json)
- 全部 73 张 PIL 校验通过的实机截图位于 `outputs/validation/rwi-v2.1-windows-benchmark-2026-12-03/screenshots/`。
