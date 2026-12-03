# Windows 11 ARM64 RWI v2.5 目标应用原生图标极速缩略图提取与 Live View HUD 徽章实机验收报告

- **日期**：2026-12-04（UTC `2026-12-03T17:05:01Z`）
- **分支 / 提交**：`feat/rwi-windows-arm64-parity`
  - 双端基线合流：`03e8f38`（cherry-pick 自 Mac 端 `5033d67`，0 冲突）
  - Windows 原生加固与双层 HUD 修复：`1f00edf`
- **受测环境**：`win11-vm`（Windows 11 Pro ARM64，Parallels Desktop，200% HiDPI，Session 1）
- **已部署被测 `rwi-agent.exe`**：SHA-256 `b9cea35b584f0fe75b48c561b54496fc9706e3dd6d4f9fe985cca91b689eb54b`（PID `14556`，Session 1）
- **总体结论**：**PASS** — 全部 6 项离线门禁全绿、**9/9** 类真实 Windows 应用原生 48×48 RGBA 图标提取且 **9/9 SHA-256 哈希完全唯一**（MCP 热缓存 `0.12–0.34 ms`、Agent 端热缓存 `0.65–2.09 ms`）、4 大典型应用 Live View HUD（含真实点击与 900ms 翠绿 `✓ RWI DONE` 完成动画）及 `rwi://icon/{icon_id}`（`0.158 ms`）全部通过，23 张 PIL 校验截图 `BAD=0`，零触碰禁区应用，沙盒与计划任务彻底归零。

---

## 一、纯 Rust Windows 原生提取器加固与初测缺陷闭环（`1f00edf`）

合入双端基线 `5033d67`（`03e8f38`）后，针对 Windows 11 真实生态边缘场景及第一轮实机目检发现的 4 项问题，全部使用**纯 Rust Win32 / COM / AppX API**（零 PowerShell / .NET / Python 子进程）完成加固并拆分至 3 个职责清晰子模块（`app_icon.rs`、`app_icon/shell.rs`、`app_icon/gdi.rs`）：

1. **UWP `ApplicationFrameHost.exe` + MSIX/WinUI 3 高清透明提取与本地化名称**：
   - 先经 `EnumChildWindows` / `EnumWindows` 将 `ApplicationFrameHost.exe` 句柄解析至真实托管的 `Windows.UI.Core.CoreWindow` 子进程 PID（如 `CalculatorApp.exe`、`SystemSettings.exe`）；
   - 通过 `GetApplicationUserModelId` 获取打包应用 AUMID，并调用 `SHCreateItemFromParsingName("shell:AppsFolder\\<AUMID>")` → `IShellItemImageFactory::GetImage(48, 48, SIIGBF_ICONONLY)` 与 `IShellItem::GetDisplayName(SIGDN_NORMALDISPLAY)` 提取 48×48 Fluent 透明图标及准确名称；
   - 修复初版 `SHGetFileInfoW` 误带 `SHGFI_USEFILEATTRIBUTES` 导致忽略磁盘 `.exe` 内嵌图标的问题，并加入预乘 BGRA 反预乘与双线性预乘重采样。
2. **非 `.exe` PE 可执行文件与运行时宿主（`soffice.bin` / `python.exe` / `javaw.exe`）修复**：
   - 首轮实测目检发现 LibreOffice 进程实为 `soffice.bin`，直接喂给 `IShellItemImageFactory` 会返回 `542 B` 通用白纸 `.bin` 文档图标。
   - 修复后：仅对 `.exe` 路径直接走 Shell 文件图标；对 `soffice.bin` 等非 `.exe` 进程及通用运行时宿主，优先通过只读 `EnumWindows` 定位可见主窗句柄提取运行时 `WM_GETICON` 图标，若未返回则回退至同目录兄弟可执行文件（`soffice.exe`），成功产出 `2,916 B` 官方 LibreOffice 标志，彻底消除通用白纸回退。
3. **消除 Windows `Mode::Completing` 双重 HUD 胶囊重影 + 1:1 清晰绘制**：
   - 首轮实测目检 `lv-calc-3-done-badge.png` 发现 `CALCULATOR · ✓ DONE` 胶囊背后残留上一帧 `CALCULATOR · ACT` 残影：根因为 `live/native.rs` 将已叠加 HUD 的 `visual.png` 存为 `completing_frame`，导致 `worker.rs` 在其上二次叠加。
   - 修复后：在 `rwi-imaging` 导出 `resize_visual_rgb`，`live/native.rs` 先等比缩放至目标 `image_size` 再 1:1 叠加 HUD（同时消除缩图文字模糊），并将未叠加 HUD 的 `completing_clean_rgb` 单独提供给 `worker.rs` 生成完成动画帧；实机复测 `CALCULATOR · ✓ DONE` 与 `PAINT · ✓ DONE` 背景完全洁净零重影。
4. **Rust 1.95 Clippy 清理与缓存键隔离**：
   - 修复 `crates/rwi-agent/src/runtime/app_icon.rs` 嵌套 `if` 警告；未解析 `ApplicationFrameHost` 图标改按 `id:<icon_id>` 落入缓存，保证 `rwi://icon/{icon_id}` 与 `computer.live_image` 永不漏命中且不同 UWP 应用绝不串键。

---

## 二、6 项离线门禁全绿记录（`1f00edf`）

| 门禁项 | 命令 / 范围 | 结果 |
| --- | --- | --- |
| 代码格式 | `cargo fmt --all -- --check` | **PASS** |
| 架构行数与依赖棘轮 | `tools/check_architecture.py --workspace . --rules architecture/baseline.json` | **PASS（0 违规）** |
| macOS 宿主机 Clippy | `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | **PASS（0 警告）** |
| Win11 ARM64 交叉 Clippy | `cargo xwin clippy --target aarch64-pc-windows-msvc -p rwi-windows -p rwi-agent --all-targets --locked --offline -- -D warnings` | **PASS（0 警告）** |
| 全工作区 Rust 单元测试 | `cargo test --workspace --locked --offline` | **1,644 passed, 0 failed, 11 ignored（49 suites）** |
| MCP Apps 前端单测 | `node --test live_ui.test.mjs` | **68/68 passed, 0 failed** |

---

## 三、9 类真实 Windows 11 应用原生图标提取实机结果

通过标准 MCP Resource `resources/read("rwi://icon/win11-vm/pid/<pid>")`（独立冷测 + 同会话 MCP 热缓存 + 全新 `rwi-mcp` 进程测 Agent 端热缓存）逐一验证；所有响应均严格校验为 `image/png`、`48×48 RGBA`、`<= 16 KiB` 且带真实透明背景（零截屏、零激活窗口）：

| 应用类别 | 窗口类 / 特征 | PID | 冷提取 (ms) | MCP 热缓存 (ms) | Agent 热缓存 (ms) | PNG 字节 | 透明像素比 | SHA-256 (前16位) | 结论 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Calculator（UWP `ApplicationFrameHost`） | `CalculatorApp.exe` | 15256 | 525.91 | 0.343 | 0.91 | 2,232 B | 25.2% | `d17a8e53dec16cc5` | **PASS** |
| Settings（UWP `ApplicationFrameHost`） | `SystemSettings.exe` | 22032 | 221.62 | 0.294 | 0.96 | 3,235 B | 40.2% | `fb2a2ed264663c6c` | **PASS** |
| Notepad（MSIX WinUI 3） | `Notepad` | 1924 | 78.04 | 0.253 | 0.79 | 2,210 B | 28.1% | `81e4218dadf3fdba` | **PASS** |
| Paint（MSIX WinUI 3） | `MSPaintApp` | 21000 | 86.84 | 0.257 | 0.81 | 3,478 B | 42.2% | `a2a6fc0dbf3f2944` | **PASS** |
| File Explorer（Win32 + WinUI 3） | `CabinetWClass` | 13888 | 27.61 | 0.210 | 0.71 | 2,571 B | 16.1% | `48c8296a49d3ca1d` | **PASS** |
| Windows Terminal / cmd | `CASCADIA_HOSTING_WINDOW_CLASS` | 19568 | 90.61 | 0.258 | 2.09 | 2,121 B | 25.2% | `649ea0f67fa5efa9` | **PASS** |
| VS Code（Electron） | `Chrome_WidgetWin_1` | 19880 | 126.28 | 0.140 | 0.65 | 2,174 B | 48.1% | `3d335a8cbfb235cb` | **PASS** |
| LibreOffice Calc（C++ VCL `soffice.bin`） | `SALFRAME` | 19740 | 389.20 | 0.122 | 1.06 | 2,916 B | 23.9% | `895ead32a82bf201` | **PASS** |
| Task Manager（High-IL WinUI 3） | `TaskManagerWindow` | 21296 | 38.50 | 0.188 | 0.78 | 2,696 B | 25.9% | `472ac8c7b1070169` | **PASS** |

- **协议与零污染校验**：
  - `resources/templates/list` 正确暴露 `rwi://icon/{device_id}/pid/{pid}` 与 `rwi://icon/{icon_id}`；
  - `computer.discover` 仅在顶层附加 `app_icon_uris`，`windows[*]` 零字段污染（`discover_windows_polluted: false`）；
  - `computer.bind_window` 与 `computer.attach_window` 均在顶层返回 `app_icon_uri`；
  - `resources/read("rwi://icon/2708358f4a1bf229")`（按内容 ID 回读）耗时 **`0.158 ms`** 命中。

### 9 应用 4× 透明棋盘格实拍总览

![Win11 9 类真实应用 48x48 原生透明图标 4x 棋盘格拼图](screenshots/icon-contact-sheet.png)

> 目检结论：全部 9 枚图标均为真实原生图标（计算器、设置齿轮、记事本、画图调色盘、黄色文件夹、深色终端 `>_`、VS Code 蓝丝带、LibreOffice 官方折叠文档徽标、任务管理器蓝色波形图），透明边缘平滑无黑底/白边，0 通用白纸回退，9/9 哈希完全唯一。

---

## 四、Win11 Live View HUD 真实图标徽章、点击交互、零重影完成动画与 Grounding 隔离实拍

4 类典型架构窗口全部验证通过，`_meta["rwi/live_image"]["app_icon"]` 均携带有效 `id` / `label` / `uri` / `48×48` / `base64`：

| 场景 | `bind_icon_uri` / `attach_icon_uri` | `_meta` 图标标签与 ID | `complete` 耗时 & 结束原因 | Grounding `snapshot` 洁净 | 结论 |
| --- | --- | --- | --- | --- | --- |
| UWP Calculator（`ApplicationFrameWindow` 同宿主消歧 + `UIAInvoke("Eight")`） | `rwi://icon/win11-vm/pid/11972` | `Calculator` (`2708358f4a1bf229`) | `961.4 ms` / `completed` | 是（零 HUD） | **PASS** |
| MSIX WinUI 3 Paint（`MSPaintApp`） | `rwi://icon/win11-vm/pid/21000` | `Paint` (`2b03289c4435fd9d`) | `909.0 ms` / `completed` | 是（零 HUD） | **PASS** |
| C++ VCL LibreOffice Calc（`soffice.bin`） | `rwi://icon/win11-vm/pid/19740` | `soffice` (`70ff99459957e6bc`) | `943.0 ms` / `completed` | 是（零 HUD） | **PASS** |
| Electron VS Code（`Code.exe`） | `rwi://icon/win11-vm/pid/19880` | `Code` (`27f96739ed520ab5`) | `911.0 ms` / `completed` | 是（零 HUD） | **PASS** |

### 按时间线实拍关键帧

1. **UWP Calculator（同 `ApplicationFrameHost.exe` 下精准解析出计算器图标）— 点击 `8` 触发 `CALCULATOR · ACT` + 蓝环波纹**：
   ![UWP Calculator ACT HUD 帧](screenshots/lv-calc-2-click-badge.png)
2. **UWP Calculator — 900ms 翠绿 `✓ RWI DONE` 完成动画帧（修复后彻底零 `ACT` 重影）**：
   ![UWP Calculator DONE 完成动画帧](screenshots/lv-calc-3-done-badge.png)
3. **UWP Calculator — 同窗口 `computer.snapshot` Grounding 帧（100% 原始洁净，零 HUD 污染）**：
   ![UWP Calculator 洁净 Grounding 截图](screenshots/lv-calc-4-grounding-clean.png)
4. **MSIX WinUI 3 Paint — 彩色调色盘图标 `PAINT · LIVE` 与零重影 `PAINT · ✓ DONE` 完成帧**：
   ![WinUI 3 Paint LIVE 帧](screenshots/lv-paint-1-live-badge.png)
   ![WinUI 3 Paint DONE 帧](screenshots/lv-paint-3-done-badge.png)
5. **C++ VCL LibreOffice（`soffice.bin`）与 Electron VS Code — 实拍 `LIVE` 徽章帧**：
   ![LibreOffice Calc LIVE 帧](screenshots/lv-calc-lo-1-live-badge.png)
   ![VS Code Electron LIVE 帧](screenshots/lv-vscode-1-live-badge.png)

---

## 五、环境清理核验

- `C:\Users\Public\rwi-icon-lab`：`lab_exists=False`（已彻底删除）；
- 临时计划任务 `RwiLiveAccept-Icon*`：`tasks=0`（全部注销）；
- 受测目标应用全部正常关闭，零触碰微信及任何个人配置，`rwi-agent.exe`（PID `14556`，Session 1）持续健康在线。
- 完整原始实测数据：[app_icons_evidence.json](app_icons_evidence.json) · [metrics.json](metrics.json)。
