# RWI v2.3 Windows 11 ARM64 全谱系 UI 框架、特殊系统面、真实防火墙弹窗与 Live View HUD 实机验收报告

- **日期**：2026-12-03
- **分支 / 提交**：`feat/rwi-windows-arm64-parity`（`2fc1f4c` Live HUD + 完成动画、`8e0c7a7` Skills 同步、`3062472` Windows 4 项底层缺陷修复、`a9d94a7` 扁平 `LiveAction` schema + HUD 密钥脱敏 + 1280px 完成动画实时流）
- **实机环境**：`win11-vm`（Windows 11 Pro 25H2 ARM64, Build `26200.9445`, Session 1, Medium IL `0x2000`），部署 ARM64 Release `rwi-agent.exe`（SHA-256 `090cd8f27b0cf626fe9a46c4ffeacdee66a3c91c75a06ac6308ee09bc673659d`）
- **红线与清理**：全程 **0 触碰** 微信/个人浏览器/密码库/宿主机 `mac-host`；验收结束后已彻底删除 `C:\Users\Public\rwi-fw-lab`（`LAB_EXISTS=False`）并清理全部临时计划任务（`REMAINING_ACCEPT_TASKS=0`）。
- **结论**：**17/17 全部通过（14 大 Windows UI 框架 + 4 类特殊系统面含真实 Win11 防火墙 `Shell_SystemDialog` 授权关闭 + Win11 Live View 全周期 HUD、密钥脱敏与 1280px 完成动画实时流）**；离线 5 项双端门禁全绿（`cargo test` **`1,632 passed, 0 failed, 11 ignored`**）；62 张实机 PNG 经 PIL 严格校验 `BAD=0`。

---

## 一、本轮实机暴露并当场修复的 4 项 `rwi-windows` 底层缺陷（`3062472`）

| 编号 | 暴露场景 | 根因 | 修复文件与机制 | 修复后实测 |
|---|---|---|---|---|
| **FIX-1** | `FW01` Win32、`FW02` WinForms、`FW10a` Tkinter、`FW10b` wxPython 被遮挡后台抓帧 | 200% HiDPI 下 `DPI_AWARENESS_UNAWARE` 窗口经 `PrintWindow` 仅把 96-DPI 画面绘于物理 DIB 左上 1/4，余下 75% 全黑 | `capture_policy.rs`、`capture_wgc.rs`、`capture.rs`：检测 `is_dpi_virtualized_window` 并直接路由至 DWM `Windows.Graphics.Capture`（`windows_graphics_capture_d3d11`）+ 满幅缩放裁剪 | 4 大 DPI 虚拟化框架后台截屏全部满幅清晰，彻底消除黑边 |
| **FIX-2** | `FW09b` JavaFX 21（`GlassWndClass`） | JavaFX UIA `ElementFromPoint` 返回父级 `UIAWindow` 容器而非叶子控件，导致控件被误判 `occluded: true` | `uia_semantics.rs`、`uia.rs`、`uia/observation.rs`：引入 `HitMatch::AncestorContainer`，仅在 `!window_blocked && offscreen == false && inside_window` 且命中非桌面祖先容器时清除误判，同级弹窗/遮挡仍严格 fail-closed | JavaFX 21 全控件 `occluded: false`，中英输入 + ComboBox + Toggle + 提交落盘一次通过 |
| **FIX-3** | Win11 24H2/25H2 前台真实防火墙弹窗 `Shell_SystemDialog` | `EnumWindows` 枚举在 `FindWindowExW` 之前，导致 Immersive Z-order 带窗口落到列表尾部 | `desktop.rs`：改为优先自前向后遍历 `FindWindowExW` 再补齐 `EnumWindows` | `Shell_SystemDialog` 与 `Shell_SystemDim` 准确保留真实顶层 Z-order |
| **FIX-4** | Win11 24H2/25H2 `PickerHost.exe` 防火墙弹窗分类 | 原策略将含 `"Windows Security"` 标题窗一律归为 `credential_or_hello_prompt` | `popup_policy.rs`：精准识别 `PickerHost.exe` + `Shell_SystemDialog` 为 `firewall_network_alert`、`Shell_SystemDim` 为 `system_modal_dim_backdrop` 并补全单测 | 真实前台防火墙窗准确识别为 `firewall_network_alert`（Medium IL、`uipi_blocked: false`） |

---

## 二、板块一：Windows 14 大构建框架实机覆盖（`FW01–FW11`，14/14 PASS）

每项均验证 **窗口发现绑定 → 被遮挡后台零抢焦抓帧（`attach_activated: false`）→ UIA 控件树/语义交互 + 像素拖拽 → 真实磁盘回执核验**。

| 用例 | 框架 / 渲染管线 | 窗口类 | UIA 节点 | 后台遮挡抓帧后端 | 关键操作与磁盘落盘核验 | 结果 |
|---|---|---|---:|---|---|---|
| `FW01` | Classic Win32 ComCtl32（+ `SP02`） | `RwiWin32ComCtlLabClass` | 26 | `windows_graphics_capture_d3d11` | `RWI-Win32-测试` + 滑块 `40→80` + 顶栏 `HMENU` + 右键 `#32768` + `#32770` 模态关闭 | **PASS** |
| `FW02` | .NET WinForms（+ `SP01` 托盘） | `WindowsForms10.Window.8...` | 18 | `windows_graphics_capture_d3d11` | `RWI-WinForms-测试` + `NotifyIcon` 溢出区 `UIAInvoke` 触发 `TrayLeftClick` 回执 | **PASS** |
| `FW03` | .NET WPF（DirectX） | `HwndWrapper[fw03_wpf.exe...]` | 27 | `win32_print_window_render_full_content` | `RWI-WPF-测试` + `US-West` + Checkbox + 落盘 | **PASS** |
| `FW04a` | Electron `45.6.0` + React `19.3.1` + Node `24.23.0` IPC | `Chrome_WidgetWin_1` | 32 | `win32_print_window_render_full_content` | `RWI-Electron-React-测试` + `window.confirm()` 模态确认 + Node IPC 落盘 | **PASS** |
| `FW04b` | 隔离 VS Code `1.149.0`（生产 Electron） | `Chrome_WidgetWin_1` | 142 | — | `Ctrl+Shift+P` 命令面板 + 编辑器交互 | **PASS** |
| `FW05` | EdgeWebView2 + React `19.3.1` + Node.js 桥 | `WindowsForms10.Window.8...` | 32 | `win32_print_window_render_full_content` | `RWI-WebView2-React-测试` + `US-West` + `window.confirm()` + 落盘 | **PASS** |
| `FW06` | PyQt6 `6.12.1` Qt6 Widgets | `Qt6121QWindowIcon` | 23 | `win32_print_window_render_full_content` | `RWI-PyQt6-Widgets-测试` + Checkbox + 落盘 | **PASS** |
| `FW07` | PyQt6 `6.12.1` Qt Quick QML（D3D11 RHI） | `Qt6121QWindowIcon` | 19 | `win32_print_window_render_full_content` | `RWI-Qt6-QML-测试` + QML Controls + 落盘 | **PASS** |
| `FW08` | Flutter Desktop（Skia/ANGLE） | `FLUTTER_RUNNER_WIN32_WINDOW` | 8 | `win32_print_window_render_full_content` | `rwiflutter` + 复选框 + 滑块拖拽 `40→80` + 落盘 | **PASS** |
| `FW09a` | Java 21 Swing（AWT） | `SunAwtFrame` | 7 | `win32_print_window_render_full_content` | `rwiswing` + 复选框 + 滑块拖拽 `40→70` + 落盘 | **PASS** |
| `FW09b` | JavaFX 21（Prism 硬件加速） | `GlassWndClass-GlassWindowClass-2` | 27 | `win32_print_window_render_full_content` | **FIX-2 修复后** `RWI-JavaFX-测试` + `US-West` + 落盘 | **PASS** |
| `FW10a` | Python Tkinter（Tcl/Tk） | `TkTopLevel` | 19 | `windows_graphics_capture_d3d11` | `rwitk` + 复选框 + 滑块拖拽 `40→71` + 落盘 | **PASS** |
| `FW10b` | wxPython（wxWidgets Win32） | `wxWindowNR` | 22 | `windows_graphics_capture_d3d11` | `RWI-wxPython-测试` + `US-West` + 落盘 | **PASS** |
| `FW11` | Native ARM64 Avalonia 11（Skia） | `Avalonia-...` | 21 | `win32_print_window_render_full_content` | `RWI-Avalonia-测试` + `US-West` + 落盘 | **PASS** |

代表性时序实机截图（含后台 WGC 满幅抓帧与多框架提交态）：
- Classic Win32 后台 WGC 抓帧：[fw01-win32-0-bg-capture.png](screenshots/fw01-win32-0-bg-capture.png) · 提交后：[fw01-win32-2-after.png](screenshots/fw01-win32-2-after.png)
- Electron 45 + React 19 + confirm 模态：[fw04a-electron-react-1b-confirm-modal.png](screenshots/fw04a-electron-react-1b-confirm-modal.png) · 提交后：[fw04a-electron-react-2-after.png](screenshots/fw04a-electron-react-2-after.png)
- Flutter Desktop Skia 拖拽后：[fw08-flutter-2-after.png](screenshots/fw08-flutter-2-after.png) · JavaFX 21 修复后：[fw09b-javafx-2-after.png](screenshots/fw09b-javafx-2-after.png) · Avalonia 11 ARM64：[fw11-avalonia-2-after.png](screenshots/fw11-avalonia-2-after.png)

---

## 三、板块二：特殊系统面与真实 Win11 防火墙弹窗实测（`SP01–SP04`，4/4 PASS）

1. **`SP01` Win11 任务栏与托盘溢出区**：定位 `Shell_TrayWnd` → 展开 `TopLevelWindowForOverflowXamlIsland` → `UIAInvoke` 触发 `.NET WinForms NotifyIcon` 写入 `TrayLeftClick` 落盘回执。截图：[sp01-1-taskbar-shell-tray.png](screenshots/sp01-1-taskbar-shell-tray.png) · [sp01-2-tray-overflow-open.png](screenshots/sp01-2-tray-overflow-open.png)。
2. **`SP02` 顶栏 `HMENU` + 右键 `#32768` + `#32770` 模态**：完整走通 `Tools` 顶栏菜单展开触发、`computer.act(context_menu)` 弹出 `#32768` 右键菜单触发、以及 `#32770` 模态框识别与关闭。截图：[sp02-1-win32-hmenu-open.png](screenshots/sp02-1-win32-hmenu-open.png) · [sp02-2-win32-context-menu.png](screenshots/sp02-2-win32-context-menu.png) · [sp02-3-win32-modal-32770.png](screenshots/sp02-3-win32-modal-32770.png)。
3. **`SP03` 经典 `cmd.exe` + 真实 Windows Terminal TUI + CLI↔GUI 跨通道协作**：
   - Classic `cmd.exe`（`ConsoleWindowClass`，13 UIA 节点）：`type_text` 写入命令并落盘校验 `RWI_CMD_OK`；
   - 真实 Windows Terminal（`CASCADIA_HOSTING_WINDOW_CLASS`，20 UIA 节点）：交互式 Python TUI 经 `Down` / `Space` / `Return` 选择并落盘；
   - CLI 与 WPF GUI 并行交叉验证通过。截图：[sp03-2-classic-cmd-after.png](screenshots/sp03-2-classic-cmd-after.png) · [sp03-3-wt-tui-initial.png](screenshots/sp03-3-wt-tui-initial.png) · [sp03-cli-gui-wpf-2-after.png](screenshots/sp03-cli-gui-wpf-2-after.png)。
4. **`SP04` 真实前台 Win11 24H2/25H2 防火墙网络授权弹窗（`Shell_SystemDialog` / `PickerHost.exe`）**：
   - 用户明确询问并授权点击 `Allow`；经实测证实 Windows 11 新版防火墙弹窗由 `PickerHost.exe` 在 **Medium IL（`uipi_blocked: false`, `capture_protected: false`）** 承载，RWI 无需借道 Mac 宿主机即可直接抓帧、读取 17 个 UIA 节点，并按 `FIX-4` 精准归类为 `firewall_network_alert`；
   - 通过 `UIAInvoke` 点击 `Allow` 按钮（`hwnd:f2044e`），`allow_invoke_err: false`，复检 `dismissed_after_allow: true`，桌面会话身份未发生安全桌面切换。截图：[live-real-shell-system-dialog.png](screenshots/live-real-shell-system-dialog.png) · 证据：[sp04_real_firewall_allow_evidence.json](sp04_real_firewall_allow_evidence.json)。

---

## 四、板块三：Win11 Live View 全生命周期虚拟光标/键盘 HUD 与 900ms 完成动画（`LV01`，PASS）

合入双端共享 `crates/rwi-pointer/src/live_hud.rs` 与 `LiveAction::Complete`（`2fc1f4c`）并在 Windows 11 ARM64 原生实机跑通完整生命周期：
- **协议与显示层隔离**：经 MCP Apps `computer.show_live` + `computer.live_panel(visible=true)` + `computer.live_panel_image` 读取实时 1280px 合成帧；同步验证 `computer.snapshot` grounding 帧 100% 干净零 HUD 像素污染。
- **全流程实机核验（含 `a9d94a7` 升级）**：实时叠加虚拟鼠标光标 + 280ms 点击波纹 → 滑块拖拽多点轨迹 → 底部磨砂虚拟键盘/快捷键胶囊（`set_text`、`press_hotkey` 与 API Key `sk-live-99887766` 琥珀色 **`KEY SECURE` / `•••••• PROTECTED`** 脱敏）→ `LiveAction::Complete` 经 `completing_frame` 实时流式输出 **1280×727 满幅翠绿 `✓ RWI DONE` 完成动画帧**并优雅退场（实测 `922.7ms`，`stop_reason: "completed"`）。
- 时序实机截图：[lv01-1-cursor-ripple.png](screenshots/lv01-1-cursor-ripple.png) · [lv01-2-drag-trail.png](screenshots/lv01-2-drag-trail.png) · [lv01-3a-set-text-hud.png](screenshots/lv01-3a-set-text-hud.png) · [lv01-3b-hotkey-hud.png](screenshots/lv01-3b-hotkey-hud.png) · [lv01-4-protected-redaction.png](screenshots/lv01-4-protected-redaction.png) · [lv01-5-complete-animation.png](screenshots/lv01-5-complete-animation.png) · [lv01-grounding-clean.png](screenshots/lv01-grounding-clean.png)。

---

## 五、原始机器证据索引

- [metrics.json](metrics.json)
- [frameworks_evidence.json](frameworks_evidence.json)
- [live_firewall_popup_evidence.json](live_firewall_popup_evidence.json)
- [sp04_real_firewall_allow_evidence.json](sp04_real_firewall_allow_evidence.json)
