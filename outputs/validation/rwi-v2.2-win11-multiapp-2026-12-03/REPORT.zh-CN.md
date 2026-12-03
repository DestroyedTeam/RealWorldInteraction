# RWI v2.2 Windows 11 ARM64 多应用真实操作深度验收报告（A1–A6）

- **验收日期**：2026-12-03（UTC `10:20`–`10:46`）
- **分支与代码提交**：`feat/rwi-windows-arm64-parity` · `8587ab4`（`fix(windows): handle WinUI 3 XAML Island occlusion and enable local pixel anchors`）
- **实测目标环境**：`win11-vm`（Windows 11 Pro ARM64，Session 1，Medium IL `8192`，已部署 `rwi-agent.exe` SHA-256 `2e58eacd67d60617e1d7156c72219f1a5505ce988a241c9193342382ef04d56c`，PID `17808`）
- **离线门禁**：`cargo fmt --all -- --check` PASS、`tools/check_architecture.py` `0` 违规、macOS 与 `aarch64-pc-windows-msvc` 双目标 `clippy -D warnings` `0` 警告、`cargo test --workspace --locked --offline` **`1,623 passed, 0 failed, 11 ignored`**（49 suites）
- **截图完整性校验**：`screenshots/*.png` 共 **22 张**，全部经 `PIL.Image.verify()` + `load()`（`LOAD_TRUNCATED_IMAGES = False`）校验 **`BAD=0`**

> **安全边界与零越界声明**：本轮验收严格隔离在 `C:\Users\Public\rwi-multiapp-sandbox`、`rwi-multiapp-edge-profile`、`rwi-multiapp-lo-profile` 本地沙盒内；**全程未触碰、未启动、未枚举聚焦任何微信（`WeChat.exe`/`Weixin.exe`）或个人聊天、邮箱、密码管理器及用户浏览器配置，亦未触碰 `mac-host`**。验收完成后已清理全部测试进程、临时计划任务与沙盒目录（`sandbox_cleanup_leftover_exists: false`）。

---

## 一、总览结论（8/8 全部通过，覆盖 6 类 Windows UI 框架）

| 场景 | 目标应用与 UI 框架 | 核心验证动作 | 发现问题与当场修复 | 最终结论 |
|---|---|---|---|---|
| **A1** | **Notepad**（WinUI 3 + Win32 `RichEditD2DPT`） | 后台零抢焦点写入中英数字 27 行 → 前台 `Ctrl+H` 查找替换 → 滚轮滚动 → `Ctrl+S` 落盘校验 | 暴露并修复 **缺陷 #1**：WinUI 3 XAML Island `InputSiteWindowClass` 误判 `occluded: true`（`8587ab4`） | **PASS**（磁盘 `VERIFIED_2026` ×2、`DRAFT_TOKEN` ×0、`1403 B`） |
| **A2** | **Calculator**（UWP / WinUI NavigationView） | 严格后台（0 抢焦）打开导航抽屉 → `Standard → Scientific` → 算 `12² + 8 × 7 = 200` → 恢复 `Standard` | 调整导航抽屉展开等待 0.7s 后稳定一次通过 | **PASS**（`Display is 200`，后台 `PrintWindow` 洁净出图，0 抢焦） |
| **A3** | **File Explorer**（DirectUI + WinUI 3） | 隔离目录 UIA 枚举 `alpha.txt`/`beta.csv` → `Ctrl+Shift+N` 新建 → 行内 `UIAEdit` `set_text` 改名 `RWI-Verified-Folder` → `Enter` 进入 → `Alt+Left` 返回 | 一次通过 | **PASS**（标题 `RWI-Verified-Folder - File Explorer`，磁盘目录实存在） |
| **A4** | **Microsoft Edge**（Chromium 隔离配置 + UIA） | 本地 `HttpListener` `/form`：中英文本框 + `<select>` 下拉（`UIAExpandCollapse+UIASelect`）+ 复选框（`UIAToggle`）+ 滑块拖拽（`50→75`）+ `window.confirm()` OK | 隔离启动增加 `--disable-features=Translate` 避开翻译气泡 | **PASS**（DOM 与服务端 `http-receipts.jsonl` 双验证 `RWI-RCPT-1001`） |
| **A5a** | **Windows Settings**（WinUI 3 NavigationView） | 只读切换 `System → Personalization` + 真实滚轮 `computer.scroll`（零修改系统配置） | 暴露并修复 **缺陷 #2**：`NativeWindows` 启用 `local_pixel_anchor` 消除闪烁光标触发 `stale_reference`（`8587ab4`） | **PASS**（`103` UIA 节点、`scroll_error: false`） |
| **A5b** | **Snipping Tool**（WinUI 3 `XamlWindow`） | 枚举主窗口 20 节点 → `UIAToggle` 切换 `Capture mode`（`snipping → screen recording`）并恢复 | 注：`Windows Clock` 处于 MS Store 更新占位页，改测原生主窗口 `SnippingTool.exe` | **PASS**（模式双向切换验证通过） |
| **A5c** | **LibreOffice Writer**（Win32/VCL `SALFRAME`） | 验证传统 MSAA/IA2 非 UIA 窗口 fail-closed 边界 + 闪烁光标下 `local_pixel_anchor` 工具栏点击加粗 `B` + 键入 `Rwi 2026` + `Ctrl+Shift+S` `#32770` 保存 `.odt` | `local_pixel_anchor`（`8587ab4`）使带闪烁光标的 VCL 工具栏点击 100% 通过 | **PASS**（`a5c-writer.odt` `8,892 B`，解压 `content.xml` 实含 `<text:p>Rwi 2026</text:p>`） |
| **A6** | **跨应用真实 AI Agent 端到端闭环**（Notepad + Calculator + `show_native_live` + Edge） | 真实子代理（`antigravity · gemini-4-neon · medium`）**100% 纯 `real_world_interaction` MCP（70 次调用）**：后台读发票 → 后台 `show_native_live`（35 帧）+ Calculator 实算 `375×16+120=6,120` → Edge 填报销单+`confirm()` 获 `RWI-RCPT-1001` → Notepad 回写落盘 | 面对 Edge 意外弹出的翻译与恢复气泡，AI Agent 自主处理并完整走通 4 阶段 | **PASS**（Calculator `6,120` + 服务端回执 `RWI-RCPT-1001` + 磁盘发票全匹配） |

---

## 二、实测暴露并当场修复的两项 `rwi-windows` 底层缺陷（`8587ab4`）

### 1. WinUI 3 / DirectComposition XAML Island 误判遮挡（`WIN-MULTIAPP-01`）
- **暴露现象**：`A1 Notepad` 前台按 `Ctrl+H` 打开查找替换浮层后，`Find`、`Replace`、`Replace all` 全部可见且 `Find` 持有键盘焦点，但均被标为 `occluded: true`，导致 `computer.set_text` 返回 `visibility_unknown` 拒绝写入。
- **根因定位**：Session 1 实机探针证实，Windows 11 Notepad 将查找替换浮层托管在 DirectComposition 子句柄 `InputSiteWindowClass`（`IsWindowVisible == false`，位于 `DesktopChildSiteBridge` 下，与主窗口共享 `GA_ROOT`），视觉合成于经典 Win32 `RichEditD2DPT` 之上；但传统 `WindowFromPoint`/`ElementFromPoint` 穿透非可见输入桥落到底层 `RichEditD2DPT`，触发 `hit_matches == false`。
- **修复方案**（`uia_semantics.rs`、`desktop/activity.rs`、`uia/observation.rs`）：新增 `same_window_xaml_island_fallthrough` 与 `resolve_same_window_occlusion`，仅在同顶层 `GA_ROOT` 窗口可见、未受模态阻塞、`offscreen == false`、`inside_window == true` 且元素宿主句柄属于已知 XAML Island 宿主类（`InputSiteWindowClass`、`DesktopChildSiteBridge`、`Xaml_WindowedPopupClass` 等）时消除误报；跨窗口遮挡与同 HWND 模态覆盖保持严格 fail-closed，并补齐离线单测。
- **复测结果**：`find_occluded` / `repl_occluded` / `replace_all_occluded` 全部转为 `false`，`computer.set_text` 一次完成查找替换并落盘验证通过。

### 2. Windows 端缺失 `local_pixel_anchor` 导致闪烁光标误报 `stale_reference`（`WIN-MULTIAPP-02`）
- **暴露现象**：`A5a Windows Settings` 滚轮滚动与 `A5c LibreOffice Writer` 工具栏点击触发 `stale_reference`（诊断信息：`content_changed: true`、`local_anchor_creation_reason: "backend_not_opted_in"`、`pixel_content_policy: "full_frame_equality"`），原因是窗口内闪烁输入光标改变了整帧哈希。
- **修复方案**（`crates/rwi-windows/src/native.rs`）：在 `impl Backend for NativeWindows` 中对齐 macOS 实现 `fn local_pixel_anchor(&self) -> bool { true }`，复用核心 `PixelAnchor` 局部纹理块校验（纯色低纹理区域仍保持整帧守卫，安全边界不降级）。
- **复测结果**：Windows Settings 滚动稳定通过；LibreOffice Writer 刻意跨 `550ms` 光标闪烁周期点击工具栏 `B`（加粗）按钮一次成功。

### 3. 框架边界诚实记录：LibreOffice Writer（MSAA / IAccessible2）
- 调研并实机验证（含注入 `SAL_ACCESSIBILITY_ENABLED=1` / `SAL_FORCE_IACCESSIBLE2=1`）确认：Windows 版 LibreOffice 仅实现传统 MSAA/IAccessible2 桥而不提供原生 UIA 子控件树（仅暴露 `7` 个外框 UIA 节点）。RWI 的 `computer.type_text` / `computer.set_text` 遵循安全不盲打原则拒绝无 UIA 编辑框文本输入，而 `local_pixel_anchor` 视觉点击、`computer.press_hotkey` 接地输入与原生 `#32770` 保存对话框全链路运行正常。

---

## 三、按时间顺序的实际截图与逐项核验

### A1：WinUI 3 Notepad（后台零抢焦写入 → `Ctrl+H` 查找替换 → 滚轮 → `Ctrl+S` 落盘）
1. 哨兵 `Paint` 前台下后台 `attach_window`（`activated: false`）写入中英数字 27 行，`PrintWindow` 洁净抓帧且 0 抢焦点：  
   ![A1-1 Notepad 后台写入零抢焦](screenshots/a1-1-notepad-bg-write-zero-steal.png)
2. 显式前台升级并 `Ctrl+H` 打开查找替换条（修复 `8587ab4` 后 `Find`/`Replace`/`Replace all` 均 `occluded: false`）：  
   ![A1-2 Notepad 查找替换面板](screenshots/a1-2-notepad-find-replace-open.png)
3. 完成 `DRAFT_TOKEN → VERIFIED_2026` 全部替换、滚轮下滚至 `Line 07–27` 并 `Ctrl+S` 保存（字符数 `1,027 → 1,031`，标签无未保存圆点，磁盘 UTF-8 实检 `VERIFIED_2026` ×2、`DRAFT_TOKEN` ×0）：  
   ![A1-3 Notepad 替换滚动并保存](screenshots/a1-3-notepad-replaced-scrolled-saved.png)

### A2：UWP/WinUI Calculator（严格后台零抢焦切换 Scientific 模式并实算 `200`）
1. 后台 `attach_window`（`activated: false`）通过 `UIAInvoke("Open Navigation")` + `UIASelect("Scientific Calculator")` 切换科学模式：  
   ![A2-1 Calculator 后台切换科学模式](screenshots/a2-1-calc-bg-scientific-mode.png)
2. 后台 `UIAInvoke` 逐键输入 `12² + 8 × 7 =`，回读 `Expression is square (12) + 8 × 7=`、`Display is 200`，随后恢复 `Standard` 模式，全程 0 抢焦点：  
   ![A2-2 Calculator 后台计算结果 200](screenshots/a2-2-calc-bg-scientific-result-200.png)

### A3：Windows 11 File Explorer（隔离目录 UIA 枚举 → 新建改名 → 进入返回）
1. 打开隔离目录 `explorer-test`，UIA 读出 `alpha`、`beta.csv`：  
   ![A3-1 File Explorer 初始列表](screenshots/a3-1-explorer-initial-list.png)
2. `Ctrl+Shift+N` 新建文件夹并通过聚焦行内 `UIAEdit` `set_text` 改名为 `RWI-Verified-Folder`：  
   ![A3-2 File Explorer 新建与改名](screenshots/a3-2-explorer-folder-created.png)
3. `Enter` 进入新目录（标题 `RWI-Verified-Folder - File Explorer`），随后 `Alt+Left` 返回父目录，磁盘核验目录存在：  
   ![A3-3 File Explorer 进入新目录](screenshots/a3-3-explorer-inside-new-folder.png)

### A4：隔离 Microsoft Edge Chromium（HTML5 全控件表单 + `window.confirm()` + 服务端回执）
1. 隔离用户目录启动 Edge 打开本地 `/form`，UIA 完整发现 5 类控件：  
   ![A4-1 Edge 表单初始页](screenshots/a4-1-edge-form-initial.png)
2. 完成中英输入（`RWI-Win11-测试工程师`）、下拉选 `US-West (Oregon)`、勾选复选框、拖拽滑块至 `75`：  
   ![A4-2 Edge 表单填写完成](screenshots/a4-2-edge-form-filled-before-submit.png)
3. 点击提交触发原生 `window.confirm()` 对话框并通过 `UIAInvoke("OK")` 确认：  
   ![A4-3 Edge 原生 confirm 确认框](screenshots/a4-3-edge-confirm-dialog.png)
4. 页面显示 `RECEIPT_OK RWI-RCPT-1001`，与服务端 `http-receipts.jsonl` JSON 字段 100% 一致：  
   ![A4-4 Edge 提交回执](screenshots/a4-4-edge-submit-receipt.png)

### A5：系统工具与免登录办公套件（Settings + Snipping Tool + LibreOffice Writer）
1. **A5a Windows Settings**：初始 `System` 页（103 UIA 节点）→ 切换 `Personalization` 并 `computer.scroll` 下滚（`scroll_error: false`，零改动系统设置）：  
   ![A5a-1 Settings 初始 System 页](screenshots/a5a-1-settings-system.png)  
   ![A5a-2 Settings 切换 Personalization 并滚动](screenshots/a5a-2-settings-navigated-scrolled.png)
2. **A5b Snipping Tool**：主窗口初始截图模式 → `UIAToggle` 切换至录屏模式（`Capture mode set to screen recording`）并恢复：  
   ![A5b-1 Snipping Tool 初始态](screenshots/a5b-1-snipping-tool-initial.png)  
   ![A5b-2 Snipping Tool 切换录屏模式](screenshots/a5b-2-snipping-tool-mode-switched.png)
3. **A5c LibreOffice Writer**：隔离配置启动空白文档 → 跨 `550ms` 光标闪烁周期用 `local_pixel_anchor` 点击加粗 `B` 按钮并输入 `Rwi 2026` → `Ctrl+Shift+S` `#32770` 保存为 `a5c-writer.odt`（`8,892 B`，`content.xml` 实含 `Rwi 2026`）：  
   ![A5c-1 LibreOffice Writer 初始窗口](screenshots/a5c-1-libreoffice-writer-open.png)  
   ![A5c-2 LibreOffice Writer 加粗并输入文本](screenshots/a5c-2-libreoffice-writer-typed.png)

### A6：跨应用真实 AI Agent 自主端到端闭环（Notepad + Calculator + `show_native_live` + Edge）
- 子代理线程：[V2.2-A6: Win11 跨应用真实 Agent 端到端闭环 (Notepad+Calculator+Live+Edge)](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:delegated-task:command%3Amcp%3A5b140b47-4265-4d14-98f5-0ce46d74761a%3Adelegate-task%3Awin-rwi-v2-v22-a6-cross-app-e2e)（`antigravity · gemini-4-neon · thought_level=medium`，70 次纯 `real_world_interaction` MCP 调用，0 Shell/脚本作弊）
1. 初始前台隔离 Edge `/e2e`（可见初始自动弹出的翻译与恢复提示气泡，AI Agent 自主应对未中断）：  
   ![A6-1 初始隔离 Edge 报销单页](screenshots/a6-1-edge-initial.png)
2. 阶段 2 后台零抢焦启动 `computer_show_native_live`（`RWI_Agent_native_nonactivating_panel`，捕获/展示 `35/35` 帧）并在 Calculator 上通过 `UIAInvoke` 逐键实算 `375 × 16 = 6,000`、`6000 + 120 = 6,120`（右侧 History 清晰留痕）：  
   ![A6-2 Calculator 后台实算 6,120 历史留痕](screenshots/a6-2-calc-result-6120.png)
3. 阶段 3 隔离 Edge 填完单据号 `RWI-MULTI-2026`、总额 `6120`、类别 `Hardware Lab`、勾选复核并接受 `window.confirm()`，收到服务端回执 `E2E_CONFIRMED RWI-RCPT-1001 | total=6120`：  
   ![A6-3 Edge 跨应用报销单提交回执](screenshots/a6-3-edge-e2e-receipt.png)
4. 阶段 4 切换 Notepad 回写 `Receipt ID: RWI-RCPT-1001` 与 `Calculated Total: 6120 (Verified via Calculator UIA)` 并 `Ctrl+S` 保存（无未保存圆点，独立磁盘 UTF-8 与服务端日志 100% 吻合）：  
   ![A6-4 Notepad 回写服务端回执并落盘](screenshots/a6-4-notepad-receipt-saved.png)

---

## 四、原始数据文件索引

- 汇总指标：[metrics.json](metrics.json)
- A1–A5 结构化证据：[a1_a5_evidence.json](a1_a5_evidence.json)
- A6 跨应用真实 Agent 闭环证据：[a6_e2e_evidence.json](a6_e2e_evidence.json)
