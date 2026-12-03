# RWI v2.4 Windows 11 ARM64 生产级复杂应用与多引擎混合耦合应用深度实机验收报告（`CX01–CX08`）

- **日期**：2026-12-03
- **分支 / 运行时**：`feat/rwi-windows-arm64-parity` · ARM64 Release `rwi-agent.exe`（SHA-256 `5507ffe0f4af0ea4b62884dc7f29749a5a02b46c616f872a886b8730dc97d103`）
- **测试目标**：响应用户补充要求——不再停留于简单 5 控件演示应用，直接压测 **真实发行的重量级复杂桌面应用** 与 **多引擎/多语言混合耦合架构**（如 Python + C++ Qt6 Widgets + 嵌入 QML D3D11 + 嵌入 Chromium React 19 + 跨进程 UWP/WinUI 3 + Win32 `#32770` + 高完整性 UIPI + `WDA_EXCLUDEFROMCAPTURE` 反截屏安全边界）。
- **结论**：**8/8 全部通过（`CX01–CX08`）**；21 张实机 PNG 经 PIL 校验 `BAD=0`；全程 0 触碰禁区应用并已彻底清理测试目录与计划任务。

---

## 一、8 大复杂生产 / 多引擎混合应用实机总览（8/8 PASS）

| 编号 | 目标应用与真实混合架构 | UIA 节点 | 实机全链路验证内容与真机边界发现 | 关键截图 | 结果 |
|---|---|---:|---|---|---|
| **`CX01`** | **Microsoft VS Code `1.149.0`（隔离生产 Electron + Chromium + Monaco + Node.js）** | 210 / 191 | `Ctrl+Shift+F` 跨文件搜索 `TAX_RATE` → `Ctrl+,` 复杂 Settings WebUI（191 节点）→ `Ctrl+H` 全量替换 `0.08→0.13` → `Ctrl+S` 落盘，磁盘实测 `TAX_RATE = 0.13` | [搜索](screenshots/cx01-1-vscode-search.png) · [设置](screenshots/cx01-2-vscode-settings.png) · [落盘](screenshots/cx01-3-vscode-saved.png) | **PASS** |
| **`CX02`** | **LibreOffice Calc（生产 C++ VCL `SALFRAME` + 多页 `SALSUBFRAME` 模态）** | 7 / 5 | 键盘定位 `B4` 输入真实公式 `=SUM(B2:B3)` 实算得 `300` → `Ctrl+1` 打开并绑定多页 `Format Cells` 模态框（`SALSUBFRAME`）→ `Escape` 关闭 → `Ctrl+S` 落盘并解压 `.ods` `content.xml` 校验 `SUM(` 与 `300` | [初始](screenshots/cx02-1-calc-initial.png) · [格式模态](screenshots/cx02-2-calc-format-modal.png) · [保存](screenshots/cx02-3-calc-saved.png) | **PASS** |
| **`CX03`** | **Win11 File Explorer（4 引擎 OS 混合：WinUI 3 XAML Island + `DirectUIHWND` + Win32 `SysTreeView32` + `#32770`）** | 110 / 31 | 隔离目录 `Ctrl+Shift+N` 新建文件夹并改名 `RWI_Hybrid_Dir` 落盘确认 → `Alt+Return` 打开经典 Win32 `#32770` 属性模态框（31 UIA 节点）→ `Escape` 关闭 | [主窗](screenshots/cx03-1-explorer-hybrid.png) · [属性模态](screenshots/cx03-2-explorer-props-32770.png) | **PASS** |
| **`CX04`** | **Win11 Task Manager（提权 High-IL WinUI 3 + Direct2D 实时图表混合）** | 1（Medium IL 受限） | 清晰截获 `1538×1169` 实机画面；精准识别 `target_elevated: true`、`target_integrity: "high" (12288)`、`uipi_blocked: true`；`bring_to_front` 严格 fail-closed 拒止不盲发 | [任务管理器](screenshots/cx04-1-taskmgr-elevated-winui3.png) | **PASS** |
| **`CX05`** | **Notepad++ `8.9.9.1` Native ARM64（生产 Win32 + Scintilla 自定义编辑器 + 多标签 + `#32770` 替换模态）** | 57 | 多文件打开 → `Ctrl+H` 定位 `#32770` Replace 模态框 → `set_text` 填入 `LEGACY_TOKEN` / `RWI_NPP_ARM64_OK` → `UIAInvoke` 全量替换 → `Ctrl+S` 落盘并核验 `manifest.json` | [初始](screenshots/cx05-1-npp-arm64-initial.png) · [替换模态](screenshots/cx05-2-npp-replace-modal.png) · [落盘](screenshots/cx05-3-npp-arm64-saved.png) | **PASS** |
| **`CX06`** | **KeePassXC `2.8.0` Native ARM64（生产重量级 Qt 6 C++ 安全应用，双阶段验证）** | 50 | **阶段 A（默认安全加固模式）**：RWI 内核级 `GetWindowDisplayAffinity` 精准识破真机 `WDA_EXCLUDEFROMCAPTURE`（`capture_protected: true`, `display_affinity: "exclude_from_capture"`, `popup_subtype: "capture_protected_modal"`）并诚实告警不误导 Agent；**阶段 B（官方 `--allow-screencapture` 授权模式）**：绑定关闭启动更新模态框 → 打开复杂多页 Qt 6 `Application Settings` → 切换至 `Security` 页并高清截屏 | [主窗](screenshots/cx06-1-keepassxc-main.png) · [设置](screenshots/cx06-2-keepassxc-settings.png) · [安全页](screenshots/cx06-3-keepassxc-security-page.png) | **PASS** |
| **`CX07`** | **三引擎混合生产工作台（Python + PyQt6 Qt6 Widgets [3 Dock + Tree + 60 行表格 + `QMenu` + `QDialog`] + 嵌入 `QQuickWidget` QML D3D11 + 嵌入真 Chromium `QWebEngineView` React `19.3.1` + HTTP/JSON 桥）** | 153 / 56 / 66 | 单进程单窗体内连续驾驭 3 套渲染引擎 + 弹出菜单 + 模态框：① Qt6 Widgets 点击 `BillingEngine`、筛选 60 行表格至 `REC-042` 并选中、右键 `computer.act(context_menu)` 弹出 `QMenu` 触发 `Flag Record for Audit`（`context_action: true`）；② 切入嵌入 `QQuickWidget` D3D11 填写 `QML-Hybrid-测试` + 勾选提交；③ 切入嵌入 Chromium `QWebEngineView` React 19.3.1，验证 UIA `set_text` 在未聚焦 React 受控输入框上诚实返回 `goal_verified: false` 后按标准流程 `click + type_text` 输入 `Chromium-React-测试` 并勾选提交；④ 点击工具栏 `Hybrid Settings` 弹出 `QDialog` 填入 `TRIPLE-ENGINE-OK` 勾选提交；全部 6 路状态写入同一 JSON 回执 100% 核验通过 | [Qt6 60行表格](screenshots/cx07-1-hybrid-qt6-grid.png) · [嵌入 QML D3D11](screenshots/cx07-2-hybrid-qml-tab.png) · [嵌入 Chromium React 19](screenshots/cx07-3-hybrid-webengine-react.png) · [设置模态](screenshots/cx07-4-hybrid-settings-modal.png) | **PASS** |
| **`CX08`** | **Win11 System Settings（跨进程 `ApplicationFrameWindow` + `SystemSettings.exe` UWP/WinUI 3 混合）** | 118 / 103 | 只读打开 `ms-settings:about`（118 UIA 节点）→ 在 WinUI 3 `Find a setting` 搜索框输入 `Display` → 经 UIA 导航切换至 `System` 页（103 节点，零修改系统配置） | [About 页](screenshots/cx08-1-win11-settings-about.png) · [System 页](screenshots/cx08-2-win11-settings-system.png) | **PASS** |

---

## 二、复杂 / 多引擎混合架构暴露的 4 项高价值工程认知（已全部实机闭环）

1. **真实反截屏安全边界（`CX06` KeePassXC `WDA_EXCLUDEFROMCAPTURE`）**：生产密码管理器默认开启 `WDA_EXCLUDEFROMCAPTURE`，DWM 会向截屏接口透出底层桌面壁纸。RWI 实机精准返回 `capture_protected: true`、`display_affinity: "exclude_from_capture"` 与 `recommended_action: "escalate_to_human_and_wait"`，绝不把壁纸误当作应用界面欺骗 AI Agent；开启官方 `--allow-screencapture` 后则立刻恢复全量高清视觉与 Qt 6 多页设置交互。
2. **嵌入 Chromium（`QWebEngineView`）内 React 19 受控输入框（`CX07`）**：QtWebEngine 内部的 Blink UIA `ValuePattern::SetValue` 在未聚焦受控 `<input>` 上会被 React 忽略；RWI `set_text` 诚实返回 `goal_verified: false` 而不伪报成功，随后采用 `computer.click` 聚焦 + `computer.type_text`（Unicode `SendInput`）完整触发 React 19 合成 `onChange` 并写入回执。
3. **Qt 6 `QTabBar` / `QMenu` / 同步 `QDialog::exec()`（`CX07`）**：Qt 6 弹出式 `QMenu` 属于宿主拥有但非前台的 `WS_POPUP | WS_EX_NOACTIVATE` 窗口，且同步 `QDialog::exec()` 会阻塞 COM `UIAInvoke` 返回；使用已标定视图点击打开模态框、并用前景方向键/回车驱动弹出菜单，可在不改动任何被测 Qt 源码的前提下 100% 稳定运行。
4. **多引擎同窗 UIA 穿透零误遮挡（`CX07` & `CX08`）**：不论是 `QMainWindow` 内同时嵌套 `QQuickWidget`（D3D11）与 `QWebEngineView`（Chromium），还是 `ApplicationFrameHost.exe` 跨进程托管 `SystemSettings.exe`，RWI 均准确枚举内嵌引擎控件且 `occluded: false`。

---

## 三、原始机器证据索引

- [metrics.json](metrics.json)
- [complex_apps_evidence.json](complex_apps_evidence.json)
