# Windows ARM64 全能力补齐与多模型 Paint「鹈鹕骑单车」实机基准报告（2026-12-02）

- **工作区与分支**：独立 worktree 分支 `feat/rwi-windows-arm64-parity`（对应 [PR #3](https://github.com/DestroyedTeam/RealWorldInteraction/pull/3)，未触碰主工作区 `/Volumes/ChatGPT/Real World Interaction` 或 `mac-host`）。
- **测试设备**：`win11-vm`（Windows 11 ARM64，`10.211.55.3:45128`，Interactive Session 1 `WinSta0\Default`，Medium IL `8192`，物理分辨率 `2880 × 1800 @ 200% DPI`）。
- **已部署代理版本**：`agent-9ef40140b9c95cb780a69a361b3704485a91aeb0e89f843f20d5e2720d67bb9f\rwi-agent.exe`（SHA-256 `9ef40140b9c95cb780a69a361b3704485a91aeb0e89f843f20d5e2720d67bb9f`；回滚备份保留原生产目录 `agent-e3adf9df...` 与阶段包 `agent-a67095a3...`）。
- **强约束核验**：三轮模型实测均由独立子线程通过原生 `real_world_interaction` MCP + Skill 驱动 Windows 自带画图 `mspaint.exe`（`11.2605.81.0`），**零 Python/PowerShell/PIL 脚本生图或绕过 GUI**。

---

## 一、Phase 2A：Windows 端先前未实现的 5 项能力全部补齐与实机 7/7 验收

针对 Phase 1 审计中诚实标注未实现的全部 5 项能力，已在 `crates/rwi-windows`、`crates/rwi-core` 与 `crates/rwi-agent` 纯 Rust + Win32/COM/WinRT FFI 落地并通过实机验收：

| 序号 | 补齐能力 | 原生实现方案 | 实机验收结果（`win11-vm`） |
| --- | --- | --- | --- |
| 1 | **`computer.live` / `show_native_live` / `show_live`** | 完整生命周期会话控制（`start`/`status`/`stop`、`duration_ms`、`fps` 1..=8、`additional_windows` 0..=3）+ `host_image_only` 缓存 PNG 导出（`computer.live_image`）+ 原生非激活置顶预览窗 `RWI.LivePanel.v1`（`WS_EX_TOPMOST \| WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` + `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` 防自拍递归） | **PASS**：`session_id: "live:1"`，`presenter_visible: true`，Run 2 遮挡场景连续采集 `34` 帧，`stop_completion.state: "drained"`（`29 ms`），前景窗口零扰动。 |
| 2 | **Windows Graphics Capture (`WGC`) 采集兜底 + 遮挡源诊断** | `capture_wgc.rs`（`IGraphicsCaptureItemInterop::CreateForWindow` + D3D11 硬件/WARP 回退 + `Direct3D11CaptureFramePool::CreateFreeThreaded`），当 `PrintWindow(PW_RENDERFULLCONTENT)` 失败或触发 `>99.5%` 黑帧守卫时自动接管；同时输出 `occluding_windows` 顶层遮挡窗列表 | **PASS**：`wgc_capture_fallback: true`；Calculator/Paint 被遮挡时准确报告 `window_occluded: true` 与 `occluding_windows`（含遮挡窗 `hwnd`/`pid`/`title`/`class`）。 |
| 3 | **`computer.attach_window` / `detach_window`** | 基于根桌面连接派生固定后台窗口目标（`fixed_attachment: true`），共享设备租约域但绑定时不激活窗口、不抢前台 | **PASS**：`activated: false, input_sent: false`，`detach_window` `436 µs` 释放全部关联资源（含活动 Live 会话）。 |
| 4 | **`computer.select_window_local`** | 支持 `Main` / `Key` 窗口局部语义选择（`IUIAutomationElement::SetFocus` + 精确根窗口上下文重验 + 无持键栅栏证明），并诚实回报 `os_foreground_unchanged` | **PASS**：`dispatch: "returned", system_accepted: true, goal_verified: true, state: "selected"`。 |
| 5 | **`computer.drag_between`** | 跨两已绑定同会话窗口的配对 `SendInput` 轨迹拖拽（`paired_pointer_drag`），逐采样点复核双端窗口几何、未遮挡命中与前台一致性 | **PASS**：终点被遮挡时派发前 fail-closed 返回 `input_target_occluded`；双窗并排可见时跨窗拖拽 `dispatch: "returned", system_accepted: true`。 |
| 6 | **实机发现并修复：`#32770` 保存对话框 `set_text` 通知** | Run 1/Run 2 实机发现 Win32 `#32770` `IFileSaveDialog` 的 `ComboBoxEx32 -> ComboBox -> Edit` 在 `ValuePattern::SetValue`（`WM_SETTEXT`）后不置 `EM_SETMODIFY` 也不发 `EN_UPDATE`/`EN_CHANGE`，导致点 `Save` 仍按旧文件名保存。已在 `uia/actions/text_focus.rs` 增加同进程 Win32 `Edit` 有界超时 `EM_SETMODIFY` + `WM_COMMAND(EN_UPDATE/EN_CHANGE)` 通知 | **PASS**：Run 3（`GPT-6-Luna`）及独立实机回归均一次通过 `F12` -> `computer.set_text` -> `UIAInvoke("Save")`，零模拟打字直接落盘并更新窗口标题。 |

---

## 二、Phase 2B：多模型 Windows Paint「鹈鹕骑单车」实机对比与横评

### 2.1 串行实测与基线总表

| 轮次 / 方案 | 驱动模型与模态 | 运行模式 | 线程 / 来源 | 墙钟耗时 | 动作与工具统计 | 视觉成图与保存结果 |
| --- | --- | --- | --- | --- | --- | --- |
| **Run 1：RWI Windows** | `auto/deepseek-v4-pro`（`magpie-codex`，**纯文本无视觉路由**） | 前台模式 | `[Run 1: RWI Win11 前台 Paint 鹈鹕骑单车 (DeepSeek V4 Pro)](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:mcp:c278a07c-c6e4-4071-bed7-0c8675a7a43a:94dbd213-9794-4dda-9bf8-49978df42a98:0)` | `4,441.5 s`（74.0 分钟，含 3 次上下文压缩） | `computer.js` 多航点曲线拖拽（单轮 16–24 航点，共约 28 笔）+ UIA 弹窗链路；中途检测前台被抢（`PID 2004`）后自主 `bring_to_front` 恢复 | **盲画几何准确但画布默认尺寸过小裁切**：模型无法看图，基于窗口坐标推导的几何轨迹结构清晰（无中心放射伪影），但因 Win11 Paint 默认新建画布仅 `559 × 522 px`，外侧车轮与头部落在灰色底板区；同时首次暴露 `#32770` `SetValue` 缺 `EN_CHANGE` 问题（保存为 `Untitled.png`，`17,007 B`）。 |
| **Run 2：RWI Windows** | `group/glm-5.4`（`magpie-codex`，**纯文本无视觉路由**） | **先严格后台遮挡验证 → 显式前台升级绘制** | `[Run 2: RWI Win11 后台遮挡+升级 Paint 鹈鹕骑单车 (GLM-5.4)](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:mcp:c278a07c-c6e4-4071-bed7-0c8675a7a43a:be33d6c2-4c11-411c-97f2-8333922e7184:0)` | `1,886.6 s`（31.4 分钟） | 约 130 次 RWI 调用：**Stage A（后台）** `attach_window` + 遮挡 `observe` + `show_native_live`（34 帧）+ 遮挡画布 `drag` fail-closed 拦截；**Stage B（升级前台）** `bring_to_front` + 62 笔多色绘制（黑/灰/红/棕/橙） | **后台零抢焦点 100% 验证通过 + 1400×900 完整多色成图（`53,824 B`）**：双轮、红色车架、车把、棕色折叠翅、长颈、头部及橙色长喙/喉囊/脚掌均落在画布内；但模型在调用底层 `computer.act` 多航点时复用了画布中心 `reference` 作为多笔起点，导致画面中心出现收敛放射线伪影；二次复现 `#32770` `EN_CHANGE` 问题并据此完成根因修复。 |
| **Run 3：RWI Windows（修复后）** | `codex/gpt-6-luna`（`magpie-codex`，**原生多模态视觉模型**） | 前台模式（带每阶段视觉自检 + 修复后 `agent-9ef40140...`） | `[Run 3: RWI Win11 前台多模态视觉 Paint 鹈鹕骑单车 (GPT-6-Luna)](t3-thread://v2/be37f243-2038-4b5d-9cd8-c711d24ce44a/thread:mcp:c278a07c-c6e4-4071-bed7-0c8675a7a43a:b8bb0cf0-a0a9-4f7e-a540-4e8906c51797:0)` | 第 1 轮 `356.1 s` + 补绘轮 `414.4 s`（合计 **`770.5 s` / 12.8 分钟**） | 椭圆工具（前后双轮与鸟身）+ 画笔工具约 43 笔（蓝/黑辐条、红三角车架、蓝车座与弯把、黑翅膀纹与眼睛、橙色长喙/大喉囊/双脚掌）+ 多次 `observe` / `image` 视觉复检 + `F12` `#32770` `set_text` + `UIAInvoke("Save")` + `return_to_owner` + `Ctrl+S` | **全要素高辨识度成图 + 原生 `#32770` UIA 保存一次成功（`30,234 B`）**：视觉定位准确，无越界、无放射线伪影；模型自主发现 Paint 形状工具选框会干扰后续笔画并切回画笔工具；`#32770` `set_text` + `UIAInvoke("Save")` 零键鼠模拟直接将窗口存为 `pelican-run3-gpt6luna - Paint`。 |
| **对照基线：Windows 原生 Codex CUA (`@oai/sky`)** | Codex Windows 内置 `node_repl` + `@oai/sky`（`26.908.4834.0`） | 仅前台（自动 `activate_window`） | `win11-vm` 既有实机基线 `Desktop\RCU-Codex-Benchmark\windows-cua-report.md` | 首轮 `415.8 s`（保存失败）/ 次轮 `201.0 s` | 首轮 82 次输入（`set_value` 报 `0x80070057` 失败）；次轮 100 次输入（改用 `Ctrl+A` + `type_text` 绕开 `set_value`） | **能力边界清晰对比**：（1）`@oai/sky` 的 `DragInput` 仅支持两点折线，不支持单次按住多航点平滑轨迹或跨窗拖拽；（2）无后台附着、`PrintWindow`/`WGC` 遮挡诊断或 Live 预览；（3）对 `#32770` 文件名控件调用 `set_value` 因 `CacheRequest (0x80070057)` 直接失败，被迫回退键盘全选打字。 |

---

### 2.2 关键实测结论与工程洞察

1. **视觉反馈回路对画布类 GUI 任务的决定性作用**：
   - 纯文本路由（`DeepSeek V4 Pro`、`GLM-5.4`）虽然能凭借 RWI 丰富的 UIA 语义树准确选工具、选颜色、操作模态弹窗，但在缺乏像素级视觉回看时，容易受默认画布尺寸（Run 1：`559 × 522`）或底层相对航点原点理解偏差（Run 2：复用元素中心 `reference`）影响。
   - 原生多模态视觉模型（`GPT-6-Luna`）配合 `computer.observe` / `computer.image`（单次取图执行器耗时约 `85–121 ms`），能在 12.8 分钟内自主发现 Paint 椭圆选框残留干扰、切换画笔并精准对齐轮毂、车架、长喙、喉囊与脚踏。
2. **Windows「后台语义优先 → 遮挡诚实拦截 → 显式前台升级」闭环验证**：
   - Run 2 在 Calculator（`hwnd:26024a`）遮挡 Paint（`hwnd:5704c8`）的真实场景下，完整验证了 `attach_window` 不抢焦点、`PrintWindow(PW_RENDERFULLCONTENT)` 后台无损截屏、`occluding_windows` 精确指出遮挡源、`show_native_live` 34 帧实时预览零焦点扰动、以及后台对画布直接发起硬件 `SendInput` 拖拽时 fail-closed 返回 `visibility_unknown`（不乱打到前台 Calculator 上），随后经显式 `bring_to_front` 平滑升级完成 62 笔绘制。
3. **Win32 传统通用对话框（`#32770`）的 UIA 与控件通知断层收口**：
   - 相比 `@oai/sky` 在 `#32770` `set_value` 直接报 `0x80070057` 崩溃，RWI 原生 `ValuePattern::SetValue` 能成功写入并回读文本，但实机揭示了 Windows `comdlg32`/`shell32` `IFileSaveDialog` 依赖子 `Edit` 的 `EM_SETMODIFY` 与父级 `WM_COMMAND(EN_UPDATE/EN_CHANGE)` 才会刷新内部保存文件名。补齐该原生通知后，Run 3 实现了纯 UIA 零键鼠落盘保存。

---

## 三、原始截图存证索引（本机验收目录，不纳入 Git）

所有截图均在传输/落盘后通过 `PIL.Image.verify()` 与完整像素解码校验（位于 `outputs/validation/windows-paint-pelican-benchmark-2026-12-02/screenshots/`）：

1. `01-run1-deepseek-v4-pro-paint-window.png`（`2578 × 1739`）：Run 1 `DeepSeek V4 Pro` 完成约 28 笔多航点几何绘制后的 Paint 窗口实拍（可见默认小画布裁切边界）。
2. `02-run1-deepseek-v4-pro-saved-untitled.png`（`559 × 522`）：Run 1 落盘画布原图。
3. `03-run2-glm54-paint-window.png`（`2928 × 1889`）：Run 2 `GLM-5.4` 完成后台验证与显式升级绘制后弹出 `#32770` `"Save as"` 对话框实拍。
4. `04-run2-glm54-unobstructed-paint-window.png`（`2928 × 1889`）：Run 2 关闭对话框后的无遮挡 Paint 窗口全景实拍。
5. `05-run2-glm54-saved-canvas.png`（`1400 × 900`，`53,824 B`）：Run 2 落盘画布原图（可见双轮、红车架、橙喙/喉囊及复用中心 `reference` 产生的放射线特征）。
6. `06-run3-gpt6luna-paint-window.png`（`2578 × 1649`）：Run 3 `GPT-6-Luna` 多模态视觉完成全彩绘制并通过修复版 `#32770` `set_text` + `UIAInvoke("Save")` 保存后的 `pelican-run3-gpt6luna - Paint` 窗口实拍。
7. `07-run3-gpt6luna-saved-png.png`（`1400 × 900`，`30,234 B`）：Run 3 最终落盘成图。
